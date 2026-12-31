//! Small farm compounds attached to retained county-road frontages.
//!
//! One descriptor represents a driveway, a farmhouse, and a working shed.
//! Footprints and rooms are expanded only for the tiles a caller needs.
mod work_court;

pub use work_court::{FarmWorkCourt, FarmWorkCourtKind, FarmWorkCourtZone};

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, Point, PropRole, PropSlot,
    RoomKind, Terrain,
    district::Rect,
    region::{CountyRoadSegment, LandUse, RegionAtlas, RoadClass},
    sample,
};

use super::{
    GROUNDED_NATURE_REGION_GENERATOR_VERSION, REFINED_GARDEN_REGION_GENERATOR_VERSION,
    RegionalWorld,
    county_joins::CountyJoins,
    roads::{Leg, StitchedRoads, bin_at as road_bin},
};

const BIN_METRES: i32 = 256;
const FRONTAGE: u64 = 0x29b0_8b38_b702_dfe3;
const COMPOUND: u64 = 0x815c_c3b9_0365_534d;
const GARDEN: u64 = 0x2664_5919_59ac_6533;
const GROWTH: u64 = 0x5432_f21e_8b39_55c7;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FarmsteadSite {
    /// Stable site key for this generator and seed.
    pub id: Point,
    /// The farmhouse door.
    pub house: Point,
    /// The working shed door.
    pub shed: Point,
    /// The driveway's entry on a retained county road.
    pub access: Point,
    /// An open tile in the working yard at the end of the driveway.
    pub yard: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FarmGardenCrop {
    Cabbage,
    Chard,
    Beans,
    Tomato,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FarmGardenCell {
    pub farm: Point,
    /// Column and row of this tile in the parcel's original frontage frame.
    pub column: u8,
    pub row: u8,
    pub width: u8,
    pub bearing: u8,
    /// End margins, the middle walk, and the rear turning area stay unplanted.
    pub crop: Option<FarmGardenCrop>,
    /// Relative maturity in the planted group. Older gardens use their fixed form.
    pub growth: Option<u8>,
}

impl RegionalWorld {
    /// Cultivation assigned to a tile of the farmstead's accepted rear garden.
    pub fn farm_garden_cell(&self, point: Point) -> Option<FarmGardenCell> {
        if self.version() < REFINED_GARDEN_REGION_GENERATOR_VERSION {
            return None;
        }
        let mature_beds = self.version() >= GROUNDED_NATURE_REGION_GENERATOR_VERSION;
        self.farmsteads
            .as_ref()?
            .garden_cell(self.seed(), point, mature_beds)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct FarmTile {
    pub(super) terrain: Terrain,
    pub(super) feature: Option<Feature>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct FarmsteadAtlas {
    parcels: Vec<FarmParcel>,
    sites: Vec<FarmsteadSite>,
    courts: Vec<FarmWorkCourt>,
    bins: FxHashMap<Point, Vec<usize>>,
}

impl FarmsteadAtlas {
    pub(super) fn new(
        atlas: &RegionAtlas,
        work_courts: bool,
        streets: Option<&StitchedRoads>,
        joins: Option<&CountyJoins>,
    ) -> Self {
        let local_half_width = RoadClass::Local.half_width_metres();
        let nearby_county_roads = |bounds: Rect| -> Vec<Leg> {
            covered_bins(bounds, road_bin)
                .flat_map(|bin| atlas.county_segments_in_road_bin(bin))
                .map(|segment| Leg {
                    from: segment.from,
                    to: segment.to,
                    half_width: local_half_width,
                })
                .filter(|leg| corridor_bounds(*leg).intersects(bounds.min, bounds.max))
                .collect()
        };
        let try_bearing =
            |access: Point, bearing: u8| -> Option<(FarmParcel, Option<FarmWorkCourt>)> {
                let parcel = FarmParcel::new(atlas.seed(), access, bearing);
                // Fetch intersecting road bins once per parcel. The lawn,
                // driveway, shed and optional court share the same reservation.
                let reserved: Vec<_> = covered_bins(parcel.bounds, road_bin)
                    .flat_map(|bin| {
                        streets
                            .into_iter()
                            .flat_map(move |r| r.legs_in_bin(bin))
                            .chain(joins.into_iter().flat_map(move |r| r.legs_in_bin(bin)))
                    })
                    .filter(|leg| {
                        corridor_bounds(*leg).intersects(parcel.bounds.min, parcel.bounds.max)
                    })
                    .collect();
                let nearby_roads = nearby_county_roads(parcel.bounds);
                if !parcel.fits(atlas, &reserved, &nearby_roads) {
                    return None;
                }
                let court = work_courts
                    .then(|| work_court::fit(&parcel, atlas, &reserved, &nearby_roads))
                    .flatten();
                Some((parcel, court))
            };

        let county: Vec<_> = atlas.county_segments().collect();
        let candidates: Vec<_> = county
            .into_par_iter()
            .map(|segment| {
                let (access, facing) = select_frontage(atlas, segment)?;
                let opposite = (facing + 2) % 4;
                if let Some(primary) = try_bearing(access, facing) {
                    Some((access, Some(opposite), primary))
                } else {
                    try_bearing(access, opposite).map(|alt| (access, None, alt))
                }
            })
            .collect();

        let mut farms = Self {
            parcels: Vec::new(),
            sites: Vec::new(),
            courts: Vec::new(),
            bins: FxHashMap::default(),
        };
        for candidate in candidates.into_iter().flatten() {
            let (access, fallback_bearing, (mut parcel, mut court)) = candidate;
            if farms.overlaps(parcel.bounds) {
                let Some(bearing) = fallback_bearing else {
                    continue;
                };
                let Some((alt_parcel, alt_court)) = try_bearing(access, bearing) else {
                    continue;
                };
                if farms.overlaps(alt_parcel.bounds) {
                    continue;
                }
                parcel = alt_parcel;
                court = alt_court;
            }
            if let Some(court) = court {
                parcel.court = Some(farms.courts.len());
                farms.courts.push(court);
            }
            let index = farms.parcels.len();
            for bin in covered_bins(parcel.bounds, bin_at) {
                farms.bins.entry(bin).or_default().push(index);
            }
            farms.sites.push(parcel.site());
            farms.parcels.push(parcel);
        }
        farms
    }

    pub(super) fn sites(&self) -> &[FarmsteadSite] {
        &self.sites
    }

    pub(super) fn sites_in_rect(&self, min: Point, max: Point) -> Vec<FarmsteadSite> {
        let mut indices = Vec::new();
        for bin in covered_bins(Rect { min, max }, bin_at) {
            if let Some(list) = self.bins.get(&bin) {
                indices.extend_from_slice(list);
            }
        }
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .map(|i| self.sites[i])
            .filter(|f| (min.x..max.x).contains(&f.shed.x) && (min.y..max.y).contains(&f.shed.y))
            .collect()
    }

    pub(super) fn tile(&self, point: Point) -> Option<FarmTile> {
        self.local_parcels(point).find_map(|parcel| {
            parcel.tile(point).or_else(|| {
                self.courts[parcel.court?].zone_at(point)?;
                Some(FarmTile {
                    terrain: Terrain::Pavement,
                    feature: None,
                })
            })
        })
    }

    fn garden_cell(&self, seed: u64, point: Point, mature_beds: bool) -> Option<FarmGardenCell> {
        self.local_parcels(point)
            .find_map(|parcel| parcel.garden_cell(seed, point, mature_beds))
    }

    pub(super) fn building_id_at(&self, point: Point) -> Option<Point> {
        self.local_parcels(point).find_map(|parcel| {
            let local = parcel.frame.local(point);
            parcel
                .buildings()
                .into_iter()
                .find(|building| building.contains(local))
                .map(|building| parcel.frame.world(building.door()))
        })
    }

    pub(super) fn buildings_in_chunk(&self, chunk: ChunkCoord) -> Vec<BuildingPlan> {
        let min = chunk.origin();
        let max = Point::new(
            min.x.saturating_add(CHUNK_SIZE),
            min.y.saturating_add(CHUNK_SIZE),
        );
        let mut plans = Vec::new();
        for bin in covered_bins(Rect { min, max }, bin_at) {
            for &index in self.bins.get(&bin).into_iter().flatten() {
                let parcel = &self.parcels[index];
                let shared = Point::new(
                    min.x.max(parcel.bounds.min.x),
                    min.y.max(parcel.bounds.min.y),
                );
                if bin_at(shared) != bin || !parcel.bounds.intersects(min, max) {
                    continue;
                }
                plans.extend(parcel.buildings().into_iter().filter_map(|building| {
                    parcel
                        .frame
                        .world_rect(building.shell)
                        .intersects(min, max)
                        .then(|| building.plan(parcel.frame))
                        .filter(|plan| plan.tiles.iter().any(|point| point.chunk() == chunk))
                }));
            }
        }
        plans.sort_unstable_by_key(|plan| plan.id);
        plans
    }

    fn local_parcels(&self, point: Point) -> impl Iterator<Item = &FarmParcel> {
        self.bins
            .get(&bin_at(point))
            .into_iter()
            .flatten()
            .map(|&index| &self.parcels[index])
            .filter(move |parcel| contains(parcel.bounds, point))
    }

    pub(super) fn overlaps(&self, bounds: Rect) -> bool {
        covered_bins(bounds, bin_at).any(|bin| {
            self.bins.get(&bin).is_some_and(|indices| {
                indices.iter().any(|&index| {
                    self.parcels[index]
                        .bounds
                        .intersects(bounds.min, bounds.max)
                })
            })
        })
    }
}

fn select_frontage(atlas: &RegionAtlas, segment: CountyRoadSegment) -> Option<(Point, u8)> {
    let dx = segment.to.x - segment.from.x;
    let dy = segment.to.y - segment.from.y;
    let crosswise = dy.abs() > dx.abs();
    let salt = if crosswise {
        FRONTAGE.rotate_left(19)
    } else {
        FRONTAGE
    };
    let roll = sample(atlas.seed(), salt, segment.from.x, segment.from.y);
    // Leave the county intersections clear for turning traffic and let
    // working compounds concentrate where the atlas supports agriculture.
    let fraction = 30 + ((roll >> 16) % 41) as i32;
    let access = Point::new(
        segment.from.x + dx * fraction / 100,
        segment.from.y + dy * fraction / 100,
    );
    let ground = atlas.sample(access)?;
    let likelihood = match ground.land_use {
        LandUse::Cropland => 45,
        LandUse::Pasture => 29,
        _ => return None,
    };
    if roll % 100 >= likelihood || !atlas.county_road(access) {
        return None;
    }
    let facing = u8::from(crosswise) + 2 * ((roll >> 8) & 1) as u8;
    Some((access, facing))
}

/// The parcel's y coordinate runs inward from the county road. Its four
/// rotations keep building walls and entry paths on the cardinal tile grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Frame {
    access: Point,
    facing: u8,
}

impl Frame {
    fn world(self, point: Point) -> Point {
        let (x, y) = match self.facing {
            0 => (point.x, point.y),
            1 => (-point.y, point.x),
            2 => (-point.x, -point.y),
            _ => (point.y, -point.x),
        };
        Point::new(self.access.x + x, self.access.y + y)
    }

    fn local(self, point: Point) -> Point {
        let (x, y) = (point.x - self.access.x, point.y - self.access.y);
        match self.facing {
            0 => Point::new(x, y),
            1 => Point::new(y, -x),
            2 => Point::new(-x, -y),
            _ => Point::new(-y, x),
        }
    }

    fn world_rect(self, area: Rect) -> Rect {
        let first = self.world(area.min);
        let last = self.world(Point::new(area.max.x - 1, area.max.y - 1));
        rect(
            first.x.min(last.x),
            first.y.min(last.y),
            first.x.max(last.x) + 1,
            first.y.max(last.y) + 1,
        )
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FarmParcel {
    frame: Frame,
    house: FarmBuilding,
    shed: FarmBuilding,
    drive: Rect,
    apron: Rect,
    walk: Rect,
    lawn: Rect,
    garden: Rect,
    bounds: Rect,
    court: Option<usize>,
}

impl FarmParcel {
    fn new(seed: u64, access: Point, facing: u8) -> Self {
        let frame = Frame { access, facing };
        let roll = sample(seed, COMPOUND, access.x, access.y);
        let house_front = 17 + ((roll >> 8) % 4) as i32;
        let house_width = 10 + ((roll >> 12) % 5) as i32;
        let house_back = house_front + 9 + ((roll >> 16) % 5) as i32;
        let house_right = -3 - ((roll >> 20) % 3) as i32;
        let house = FarmBuilding {
            shell: rect(
                house_right - house_width,
                house_front,
                house_right,
                house_back,
            ),
            // Some houses have a setback at one rear corner.
            recess: (roll & 3 == 1)
                .then(|| rect(house_right - 3, house_back - 3, house_right, house_back)),
            kind: BuildingKind::House,
            storeys: if roll & 12 == 0 { 2 } else { 1 },
        };
        let shed_front = 15 + ((roll >> 24) % 5) as i32;
        let shed_right = 13 + ((roll >> 28) % 5) as i32;
        let shed_back = shed_front + 10 + ((roll >> 32) % 7) as i32;
        let shed = FarmBuilding {
            shell: rect(3, shed_front, shed_right, shed_back),
            recess: None,
            kind: BuildingKind::Workshop,
            storeys: 1,
        };
        let drive_width = 1 + ((roll >> 36) & 1) as i32;
        let drive = rect(-drive_width, 0, drive_width + 1, 13);
        let apron = rect(-2, 12, shed_right + 1, shed_front + 1);
        let walk = rect(house.door().x, 13, 0, house_front);
        let garden = rect(
            house.shell.min.x + 1,
            house_back + 1,
            house_right - 2,
            house_back + 5,
        );
        let lawn = rect(house.shell.min.x - 1, 13, 2, garden.max.y + 1);
        let bounds = frame.world_rect(rect(lawn.min.x, 0, apron.max.x, lawn.max.y.max(shed_back)));
        Self {
            frame,
            house,
            shed,
            drive,
            apron,
            walk,
            lawn,
            garden,
            bounds,
            court: None,
        }
    }

    fn site(&self) -> FarmsteadSite {
        let house = self.frame.world(self.house.door());
        FarmsteadSite {
            id: house,
            house,
            shed: self.frame.world(self.shed.door()),
            access: self.frame.access,
            yard: self.frame.world(Point::new(0, 13)),
        }
    }

    fn buildings(&self) -> [FarmBuilding; 2] {
        [self.house, self.shed]
    }

    fn tile(&self, point: Point) -> Option<FarmTile> {
        self.local_tile(self.frame.local(point))
    }

    fn garden_cell(&self, seed: u64, point: Point, mature_beds: bool) -> Option<FarmGardenCell> {
        let local = self.frame.local(point);
        if !contains(self.garden, local) {
            return None;
        }
        let farm = self.frame.world(self.house.door());
        let column = (local.x - self.garden.min.x) as u8;
        let row = (local.y - self.garden.min.y) as u8;
        let width = (self.garden.max.x - self.garden.min.x) as u8;
        let crop = (column > 0 && column + 1 < width && (row == 0 || row == 2)).then(|| {
            let mix = sample(seed, GARDEN, farm.x, farm.y);
            let half = width / 2 + ((mix >> 6) & 1) as u8;
            let section = usize::from(column >= half);
            if mature_beds {
                [
                    FarmGardenCrop::Cabbage,
                    FarmGardenCrop::Chard,
                    FarmGardenCrop::Beans,
                    FarmGardenCrop::Tomato,
                ][((mix % 4) as usize + section + usize::from(row == 2) * 2) % 4]
            } else {
                [
                    FarmGardenCrop::Cabbage,
                    FarmGardenCrop::Chard,
                    FarmGardenCrop::Beans,
                ][((mix % 3) as usize + section + usize::from(row == 2)) % 3]
            }
        });
        let growth = (crop.is_some() && mature_beds)
            .then(|| 124 + (sample(seed, GROWTH, point.x, point.y) % 132) as u8);
        Some(FarmGardenCell {
            farm,
            column,
            row,
            width,
            bearing: self.frame.facing,
            crop,
            growth,
        })
    }

    fn local_tile(&self, local: Point) -> Option<FarmTile> {
        let building = self
            .buildings()
            .into_iter()
            .find(|building| building.contains(local));
        let (terrain, feature) = if let Some(building) = building {
            (Terrain::Floor, building.feature(local))
        } else if contains(self.drive, local) {
            (Terrain::Road, None)
        } else if contains(self.apron, local) || contains(self.walk, local) {
            (Terrain::Pavement, None)
        } else if contains(self.garden, local) {
            (Terrain::Field, None)
        } else if contains(self.lawn, local) {
            (Terrain::Grass, None)
        } else {
            return None;
        };
        Some(FarmTile { terrain, feature })
    }

    fn fits(&self, atlas: &RegionAtlas, reserved: &[Leg], county_roads: &[Leg]) -> bool {
        let Some(grade) = atlas
            .sample(self.site().yard)
            .filter(|sample| matches!(sample.land_use, LandUse::Cropland | LandUse::Pasture))
            .map(|sample| sample.elevation_m)
        else {
            return false;
        };
        // Accept the grade as a group only when the entire footprint is
        // within tolerance. Boundary cases retain every stamped-cell check.
        let last = Point::new(self.bounds.max.x - 1, self.bounds.max.y - 1);
        let grade_clear = atlas
            .rural_grade_bounds(self.bounds.min, last)
            .is_some_and(|bounds| bounds.into_iter().all(|height| height.abs_diff(grade) <= 4));
        // Only the driveway's first metres may meet the source county road.
        let county_reaches_yard = county_roads.iter().any(|leg| {
            self.frame.local(leg.from).y.max(self.frame.local(leg.to).y) + leg.half_width > 5
        });
        if grade_clear && reserved.is_empty() && !county_reaches_yard {
            return true;
        }
        for local in [self.drive, self.apron, self.lawn, self.shed.shell]
            .into_iter()
            .flat_map(points)
        {
            let point = self.frame.world(local);
            if (!grade_clear
                && !atlas.rural_cover(point).is_some_and(|(land_use, h)| {
                    land_use != LandUse::Wetland && h.abs_diff(grade) <= 4
                }))
                || reserved.iter().any(|leg| leg.covers(point))
                || (county_reaches_yard
                    && local.y > 5
                    && county_roads.iter().any(|leg| leg.covers(point)))
            {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct FarmBuilding {
    shell: Rect,
    recess: Option<Rect>,
    kind: BuildingKind,
    storeys: u8,
}

impl FarmBuilding {
    fn contains(self, point: Point) -> bool {
        contains(self.shell, point) && self.recess.is_none_or(|recess| !contains(recess, point))
    }

    fn door(self) -> Point {
        Point::new(
            (self.shell.min.x + self.shell.max.x).div_euclid(2),
            self.shell.min.y,
        )
    }

    fn divider(self) -> i32 {
        (self.shell.min.y + self.shell.max.y) / 2
    }

    fn feature(self, point: Point) -> Option<Feature> {
        if point == self.door() {
            return Some(Feature::Door);
        }
        let edge = [(0, -1), (-1, 0), (1, 0), (0, 1)]
            .into_iter()
            .any(|(dx, dy)| !self.contains(Point::new(point.x + dx, point.y + dy)));
        let partition = self.kind == BuildingKind::House
            && point.y == self.divider()
            && point.x != self.door().x;
        (edge || partition).then_some(Feature::Wall)
    }

    fn room(self, point: Point) -> RoomKind {
        let door_x = self.door().x;
        if point.x == door_x || point.y == self.shell.min.y + 1 {
            RoomKind::Circulation
        } else if self.kind == BuildingKind::Workshop {
            if point.y < self.shell.max.y - 3 {
                RoomKind::Workshop
            } else {
                RoomKind::Storage
            }
        } else if point.y < self.divider() {
            if point.x < door_x {
                RoomKind::Living
            } else {
                RoomKind::Kitchen
            }
        } else if self.recess.is_some() {
            if point.x >= door_x - 2 && point.x < door_x {
                RoomKind::Bath
            } else {
                RoomKind::Rest
            }
        } else if point.x > door_x {
            RoomKind::Bath
        } else {
            RoomKind::Rest
        }
    }

    fn plan(self, frame: Frame) -> BuildingPlan {
        let door = frame.world(self.door());
        let mut tiles = Vec::new();
        let mut room_tiles = Vec::new();
        for point in points(self.shell).filter(|&point| self.contains(point)) {
            let world = frame.world(point);
            tiles.push(world);
            if self.feature(point) != Some(Feature::Wall) {
                room_tiles.push((world, self.room(point)));
            }
        }
        let d = self.door();
        let left = self.shell.min.x + 1;
        let right = self.shell.max.x - 2;
        let back = self.shell.max.y - 2;
        let div = self.divider();
        let slots: Vec<(i32, i32, PropRole)> = match self.kind {
            BuildingKind::House => {
                let mut house_slots = vec![
                    (d.x - 2, d.y + 3, PropRole::Table),
                    (d.x - 3, d.y + 3, PropRole::Chair),
                    (right, d.y + 2, PropRole::Counter),
                    (right, d.y + 3, PropRole::Shelf),
                    (left, back, PropRole::Cot),
                    (left + 1, back, PropRole::Lamp),
                ];
                if self.recess.is_some() {
                    house_slots.push((d.x - 2, back, PropRole::Shelf));
                    house_slots.push((d.x - 2, back - 1, PropRole::Counter));
                    house_slots.push((d.x - 2, div + 1, PropRole::Chair));
                } else {
                    house_slots.push((right, back, PropRole::Shelf));
                    house_slots.push((right, back - 1, PropRole::Counter));
                    house_slots.push((right - 1, back, PropRole::Chair));
                }
                house_slots
            }
            _ => vec![
                (left, d.y + 2, PropRole::Counter),
                (left, d.y + 4, PropRole::Lamp),
                (right, d.y + 3, PropRole::Table),
                (right, d.y + 4, PropRole::Chair),
                (right, back, PropRole::Shelf),
                (left, back, PropRole::Shelf),
            ],
        };
        let props = slots
            .into_iter()
            .filter_map(|(x, y, role)| {
                let point = Point::new(x, y);
                (self.contains(point) && self.feature(point).is_none()).then_some(PropSlot {
                    point: frame.world(point),
                    role,
                    facing: frame.facing,
                })
            })
            .collect();
        let mut plan = BuildingPlan {
            id: door,
            kind: self.kind,
            storeys: self.storeys,
            door,
            supply: frame.world(Point::new(d.x - 1, back)),
            tiles,
            room_tiles,
            props,
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        plan.declare_detached_dwelling();
        plan
    }
}

fn rect(left: i32, front: i32, right: i32, back: i32) -> Rect {
    Rect {
        min: Point::new(left, front),
        max: Point::new(right, back),
    }
}

fn contains(rect: Rect, point: Point) -> bool {
    rect.min.x <= point.x && point.x < rect.max.x && rect.min.y <= point.y && point.y < rect.max.y
}

fn points(rect: Rect) -> impl Iterator<Item = Point> {
    (rect.min.y..rect.max.y)
        .flat_map(move |y| (rect.min.x..rect.max.x).map(move |x| Point::new(x, y)))
}

fn bin_at(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(BIN_METRES),
        point.y.div_euclid(BIN_METRES),
    )
}

fn covered_bins(area: Rect, point_to_bin: fn(Point) -> Point) -> impl Iterator<Item = Point> {
    let min = point_to_bin(area.min);
    let max = point_to_bin(Point::new(area.max.x - 1, area.max.y - 1));
    points(rect(min.x, min.y, max.x + 1, max.y + 1))
}

fn corridor_bounds(leg: Leg) -> Rect {
    rect(
        leg.from.x.min(leg.to.x) - leg.half_width,
        leg.from.y.min(leg.to.y) - leg.half_width,
        leg.from.x.max(leg.to.x) + leg.half_width + 1,
        leg.from.y.max(leg.to.y) + leg.half_width + 1,
    )
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use crate::storeys::plan_building;

    use super::*;

    #[test]
    fn working_farmstead_plans_connect_to_county_roads_across_chunks() {
        let atlas = RegionAtlas::new(731);
        let farms = FarmsteadAtlas::new(&atlas, false, None, None);
        assert!(
            (15_000..55_000).contains(&farms.sites().len()),
            "{}",
            farms.sites().len()
        );
        assert_eq!(
            farms
                .sites()
                .iter()
                .map(|site| site.id)
                .collect::<BTreeSet<_>>()
                .len(),
            farms.sites().len()
        );
        let mut footprints = BTreeSet::new();
        let mut facings = BTreeSet::new();
        let mut split_footprint = false;
        let mut two_storey_house = false;
        for (site, parcel) in farms.sites().iter().zip(&farms.parcels).step_by(173) {
            assert_eq!(site.id, site.house);
            assert!(atlas.county_road(site.access));
            assert_eq!(farms.tile(site.access).unwrap().terrain, Terrain::Road);
            assert_eq!(farms.tile(site.yard).unwrap().terrain, Terrain::Pavement);
            let blocked = Leg {
                from: site.house,
                to: site.house,
                half_width: 1,
            };
            assert!(!parcel.fits(&atlas, &[blocked], &[]));
            facings.insert(parcel.frame.facing);
            let reached = reachable(&farms, site.access);
            for (door, kind) in [
                (site.house, BuildingKind::House),
                (site.shed, BuildingKind::Workshop),
            ] {
                assert!(reached.contains(&door));
                let plan = farms
                    .buildings_in_chunk(door.chunk())
                    .into_iter()
                    .find(|plan| plan.id == door)
                    .unwrap();
                assert_eq!(plan.kind, kind);
                assert!(!plan.props.is_empty());
                assert!(plan.props.iter().all(|slot| reached.contains(&slot.point)
                    && farms.tile(slot.point).unwrap().feature.is_none()));
                let chunks: BTreeSet<_> = plan.tiles.iter().map(|point| point.chunk()).collect();
                for chunk in chunks {
                    assert_eq!(
                        farms
                            .buildings_in_chunk(chunk)
                            .iter()
                            .filter(|candidate| candidate.id == door)
                            .collect::<Vec<_>>(),
                        [&plan]
                    );
                }
                for &point in &plan.tiles {
                    assert_eq!(farms.building_id_at(point), Some(door));
                    assert_eq!(farms.tile(point).unwrap().terrain, Terrain::Floor);
                    let ground = atlas.sample(point).unwrap();
                    assert!(!ground.water && ground.settlement.is_none());
                    assert!(!atlas.county_road(point));
                }
                if kind == BuildingKind::House {
                    footprints.insert(plan.tiles.len());
                    split_footprint |= parcel.house.recess.is_some();
                    let floors = plan_building(&plan);
                    assert_eq!(floors.floors.len(), usize::from(plan.storeys));
                    two_storey_house |= plan.storeys == 2;
                }
            }
        }
        assert!(footprints.len() > 20);
        assert_eq!(facings.len(), 4);
        assert!(split_footprint && two_storey_house);
    }

    #[test]
    fn fitted_farm_gardens_keep_two_beds_and_walks_on_generated_parcels() {
        let mut orientations = BTreeSet::new();
        let mut split_garden = false;
        for seed in [42, 731] {
            let atlas = RegionAtlas::new(seed);
            let farms = FarmsteadAtlas::new(&atlas, false, None, None);
            assert!(farms.parcels.len() > 100);
            for parcel in farms.parcels.iter().step_by(211) {
                let garden = parcel.garden;
                let width = (garden.max.x - garden.min.x) as u8;
                let mut planted = 0;
                let mut chunks = BTreeSet::new();
                let reachable = reachable(&farms, parcel.site().access);
                for local in points(garden) {
                    let point = parcel.frame.world(local);
                    let cell = farms.garden_cell(seed, point, false).unwrap();
                    let current = farms.garden_cell(seed, point, true).unwrap();
                    chunks.insert(point.chunk());
                    orientations.insert(cell.bearing);
                    assert_eq!(cell.farm, parcel.site().id);
                    assert_eq!(cell.width, width);
                    let protected =
                        cell.column == 0 || cell.column == width - 1 || cell.row % 2 == 1;
                    assert_eq!(cell.crop.is_none(), protected);
                    assert_eq!(current.crop.is_none(), protected);
                    assert!(cell.growth.is_none());
                    assert_eq!(current.growth.is_none(), protected);
                    assert_eq!(farms.tile(point).unwrap().terrain, Terrain::Field);
                    assert!(farms.tile(point).unwrap().feature.is_none());
                    if protected {
                        assert!(reachable.contains(&point));
                    } else {
                        planted += 1;
                    }
                }
                split_garden |= chunks.len() > 1;
                assert_eq!(planted, 2 * (width - 2));
                assert!(farms.garden_cell(seed, parcel.site().yard, false).is_none());
            }
        }
        assert_eq!(orientations.len(), 4);
        assert!(split_garden);
    }

    fn reachable(farms: &FarmsteadAtlas, access: Point) -> BTreeSet<Point> {
        let mut seen = BTreeSet::from([access]);
        let mut queue = VecDeque::from([access]);
        while let Some(point) = queue.pop_front() {
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = Point::new(point.x + dx, point.y + dy);
                if farms
                    .tile(next)
                    .is_some_and(|tile| tile.feature != Some(Feature::Wall))
                    && seen.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
        seen
    }
}
