//! Street-facing planting on the final owned lawn of a completed home.

use rustc_hash::FxHashMap;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

use crate::{
    BuildingKind, Point, Terrain,
    design::DesignSchool,
    region::MoistureRegime,
    sample,
    storeys::{FloorCellKind, FloorEdgeKind},
};

use super::{RegionalWorld, TractParcel, TractParcelKind, TractTile, tract::site::within};

const LAYOUT: u64 = 0xac78_eeb0_b9d1_17ab;
const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FrontGardenStyle {
    Formal,
    Cottage,
    Dry,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FrontGardenPlant {
    Evergreen,
    Flowering,
    Sedge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontGardenCell {
    pub point: Point,
    /// A centered root with a render envelope of at most 0.35 m radius
    /// and 0.65 m height.
    pub plant: Option<FrontGardenPlant>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResidentialFrontGarden {
    pub home: Point,
    pub forward: [i32; 2],
    pub style: FrontGardenStyle,
    /// Complete bed in rows from the street toward the house. The adjoining
    /// metre of lawn stays clear on every side.
    pub cells: Vec<FrontGardenCell>,
}

const MACRO_BIN_METRES: i32 = 24_000;

fn macro_bin(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(MACRO_BIN_METRES),
        point.y.div_euclid(MACRO_BIN_METRES),
    )
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct GardenSiteRef {
    is_urban: bool,
    index: usize,
}

#[derive(Default)]
struct FrontGardenBinData {
    gardens: BTreeMap<Point, ResidentialFrontGarden>,
    cells: FxHashMap<Point, (Point, usize)>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct FrontGardenMacroBin {
    sites: Vec<GardenSiteRef>,
    #[serde(skip)]
    resolved: OnceLock<FrontGardenBinData>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct FrontGardenAtlas {
    bins: BTreeMap<(i32, i32), FrontGardenMacroBin>,
    touching_bins: FxHashMap<(i32, i32), Vec<(i32, i32)>>,
}

impl RegionalWorld {
    pub fn residential_front_garden_at(
        &self,
        point: Point,
    ) -> Option<(&ResidentialFrontGarden, &FrontGardenCell)> {
        let bin_key = macro_bin(point);
        let owners = self
            .residential_front_gardens
            .touching_bins
            .get(&(bin_key.x, bin_key.y))?;
        for owner in owners {
            let bin = self.residential_front_gardens.bins.get(owner)?;
            let data = bin
                .resolved
                .get_or_init(|| FrontGardenAtlas::build_bin(self, &bin.sites));
            if let Some(&(home, index)) = data.cells.get(&point)
                && let Some(garden) = data.gardens.get(&home)
            {
                return Some((garden, &garden.cells[index]));
            }
        }
        None
    }

    pub fn residential_front_gardens(&self) -> impl Iterator<Item = &ResidentialFrontGarden> {
        let mut all: Vec<&ResidentialFrontGarden> = self
            .residential_front_gardens
            .bins
            .values()
            .flat_map(|bin| {
                bin.resolved
                    .get_or_init(|| FrontGardenAtlas::build_bin(self, &bin.sites))
                    .gardens
                    .values()
            })
            .collect();
        all.sort_unstable_by_key(|garden| garden.home);
        all.into_iter()
    }
}

impl FrontGardenAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let mut register = |is_urban: bool, index: usize, min: Point, max: Point| {
            let lo = macro_bin(min);
            let hi = macro_bin(Point::new((max.x - 1).max(min.x), (max.y - 1).max(min.y)));
            let owner = (lo.x, lo.y);
            atlas
                .bins
                .entry(owner)
                .or_default()
                .sites
                .push(GardenSiteRef { is_urban, index });
            for by in lo.y..=hi.y {
                for bx in lo.x..=hi.x {
                    let list = atlas.touching_bins.entry((bx, by)).or_default();
                    if !list.contains(&owner) {
                        list.push(owner);
                    }
                }
            }
        };
        for (index, site) in world.settlement_tracts().iter().enumerate() {
            register(false, index, site.min, site.max);
        }
        for (index, site) in world.urban_districts().iter().enumerate() {
            register(true, index, site.min, site.max);
        }
        atlas
    }

    fn build_bin(world: &RegionalWorld, sites: &[GardenSiteRef]) -> FrontGardenBinData {
        let mut data = FrontGardenBinData::default();
        for site in sites {
            if site.is_urban {
                let urban = &world.urban_districts()[site.index];
                data.fit_site(world, &urban.parcels, |p| urban.tile(p));
            } else {
                let tract = &world.settlement_tracts()[site.index];
                data.fit_site(world, &tract.parcels, |p| tract.tile(p));
            }
        }
        data
    }
}

impl FrontGardenBinData {
    fn fit_site(
        &mut self,
        world: &RegionalWorld,
        parcels: &[TractParcel],
        surface: impl Fn(Point) -> Option<TractTile>,
    ) {
        for home in parcels.iter().filter(|p| p.kind == TractParcelKind::Home) {
            let owns = |p| {
                parcels
                    .iter()
                    .find(|plot| within(p, plot.min, plot.max))
                    .is_some_and(|plot| plot.id == home.id)
            };
            let garden_clear = |p| !self.cells.contains_key(&p);
            let Some(garden) = fit_home(world, home, &surface, owns, garden_clear) else {
                continue;
            };
            for (index, cell) in garden.cells.iter().enumerate() {
                self.cells.insert(cell.point, (home.id, index));
            }
            self.gardens.insert(home.id, garden);
        }
    }
}

fn fit_home(
    world: &RegionalWorld,
    home: &TractParcel,
    surface: impl Fn(Point) -> Option<TractTile>,
    owns: impl Fn(Point) -> bool,
    garden_clear: impl Fn(Point) -> bool,
) -> Option<ResidentialFrontGarden> {
    let house = home.plan_ref()?;
    let floor = house.resolved_storeys.as_ref()?.floor(0)?;
    let [dx, dy] = home.forward;
    let at = |across: i32, depth: i32| {
        Point::new(
            home.id.x + across * dy + depth * dx,
            home.id.y - across * dx + depth * dy,
        )
    };
    let local_depth = |p: Point| (p.x - home.id.x) * dx + (p.y - home.id.y) * dy;
    let local_side = |p: Point| (p.x - home.id.x) * dy - (p.y - home.id.y) * dx;
    if house.kind != BuildingKind::House
        || home.compact_family().is_none()
        || house.door != home.id
        || !SIDES.contains(&home.forward)
        || floor.cell(home.id) != Some(FloorCellKind::Door)
        || surface(home.id) != Some(TractTile::Door)
        || home.approach != at(0, -1)
        || !home.residential_walk_contains(home.approach)
    {
        return None;
    }
    let corner = Point::new(home.max.x - 1, home.max.y - 1);
    let front = local_depth(home.min).min(local_depth(corner));
    let a = local_side(home.min);
    let b = local_side(corner);
    let sides = a.min(b) + 1..=a.max(b) - 1;
    if !home.residential_walk_contains(at(0, front))
        || [1, 2].into_iter().any(|step| {
            let point = at(0, front - step);
            surface(point) != Some(TractTile::Sidewalk)
                || world.unfitted_corner_tile(point).terrain != Terrain::Pavement
        })
    {
        return None;
    }
    let facade = floor
        .cells
        .iter()
        .map(|cell| local_depth(cell.point))
        .min()?;
    let mut egress = BTreeSet::new();
    for cell in floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
    {
        for side in SIDES {
            let outside = shift(cell.point, side);
            if floor.cell(outside).is_none() {
                egress.extend([outside, shift(outside, side)]);
            }
        }
    }
    for edge in floor
        .edges
        .iter()
        .filter(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
    {
        for (inside, outside) in [(edge.a, edge.b), (edge.b, edge.a)] {
            if floor.cell(inside).is_some() && floor.cell(outside).is_none() {
                let side = [outside.x - inside.x, outside.y - inside.y];
                egress.extend([outside, shift(outside, side)]);
            }
        }
    }
    let mut checked = BTreeMap::new();
    let mut lawn = |point| {
        *checked.entry(point).or_insert_with(|| {
            if !owns(point)
                || !garden_clear(point)
                || surface(point) != Some(TractTile::Lawn)
                || egress.contains(&point)
                || home.residential_walk_contains(point)
                || world.residential_drive_at(point).is_some()
                || world.parking_pavement_at(point)
                || world.unfitted_corner_ground_blocks_at(point)
            {
                return None;
            }
            let tile = world.unfitted_corner_tile(point);
            let ground = world.atlas().sample(point)?;
            (tile.terrain == Terrain::Grass && tile.feature.is_none() && !ground.water)
                .then_some(ground.elevation_m)
        })
    };
    let roll = sample(world.seed(), LAYOUT, home.id.x, home.id.y);
    let side = if roll & 1 == 0 { -1 } else { 1 };
    let fit = [(2, 6), (1, 5)].into_iter().find_map(|(depth, widest)| {
        (3..=widest).rev().find_map(|width| {
            let along = front + 1..=facade - depth - 1;
            let extreme = a.abs().max(b.abs());
            (3..=extreme)
                .flat_map(|distance| [side * distance, -side * distance])
                .find_map(|inside: i32| {
                    let outer = inside + inside.signum() * (width - 1);
                    let first = inside.min(outer);
                    let last = inside.max(outer);
                    if !sides.contains(&first) || !sides.contains(&last) {
                        return None;
                    }
                    along.clone().find_map(|lower| {
                        let upper = lower + depth - 1;
                        // The complete surrounding metre stays as lawn,
                        // including the corners beside owned circulation.
                        if !(lower - 1..=upper + 1)
                            .all(|y| (first - 1..=last + 1).all(|x| lawn(at(x, y)).is_some()))
                        {
                            return None;
                        }
                        let mut elevations = (lower..=upper)
                            .flat_map(|y| (first..=last).map(move |x| at(x, y)))
                            .filter_map(&mut lawn);
                        let start = elevations.next()?;
                        let (low, high) =
                            elevations.fold((start, start), |(lo, hi), h| (lo.min(h), hi.max(h)));
                        (high - low <= 1).then_some((first, lower, width, depth))
                    })
                })
        })
    })?;
    let style = if world.atlas().climate_at(home.id)?.regime == MoistureRegime::Dry {
        FrontGardenStyle::Dry
    } else {
        match world.design_school_at(home.id) {
            DesignSchool::ArtsAndCrafts => FrontGardenStyle::Cottage,
            DesignSchool::ArtDeco | DesignSchool::Bauhaus => FrontGardenStyle::Formal,
        }
    };
    let (first, lower, width, depth) = fit;
    let cells = (0..depth)
        .flat_map(|row| {
            (0..width).map(move |col| FrontGardenCell {
                point: at(first + col, lower + row),
                plant: planting(style, width, depth, row, col, roll >> 1 & 1 == 0),
            })
        })
        .collect();
    Some(ResidentialFrontGarden {
        home: home.id,
        forward: home.forward,
        style,
        cells,
    })
}

fn planting(
    style: FrontGardenStyle,
    width: i32,
    depth: i32,
    row: i32,
    column: i32,
    mirror: bool,
) -> Option<FrontGardenPlant> {
    use FrontGardenPlant::{Evergreen, Flowering, Sedge};
    let col = if mirror { width - 1 - column } else { column };
    let middle = width / 2;
    let end = col == 0 || col == width - 1;
    let back = row == depth - 1;
    match style {
        FrontGardenStyle::Formal if back && end => Some(Evergreen),
        FrontGardenStyle::Formal if !back && end => Some(Sedge),
        FrontGardenStyle::Formal if (2 * col + 1 - width).abs() <= 1 => Some(Flowering),
        FrontGardenStyle::Cottage if back && col == 0 => Some(Evergreen),
        FrontGardenStyle::Cottage if back && col == width - 1 => Some(Sedge),
        FrontGardenStyle::Cottage if !back && (1..=3).contains(&col) || col == middle => {
            Some(Flowering)
        }
        FrontGardenStyle::Dry if end && (back || col == 0) => Some(Sedge),
        FrontGardenStyle::Dry if back && col == middle => Some(Flowering),
        _ => None,
    }
}

fn shift(point: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(point.x + dx, point.y + dy)
}
