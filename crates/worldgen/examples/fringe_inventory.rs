//! Catalogue survey of the original region's relocated fringe houses.
//!
//! Run `cargo run --locked --release -p worldgen --example fringe_inventory`.
//! Optional seed arguments after `--` replace the three default seeds.
//! Compares the civic archive (v16) with the fringe release (v17).
//!
//! Counts include only declared units, and ground footprints count all 1 m²
//! building tiles, including walls and doors. Storeys count actual resolved
//! floors at and above grade. Normal setback measures from the boundary of the
//! known access-road tile to the first house tile on the same cardinal axis.
//! Neither end tile contributes to this distance.
//!
//! The separate minimum road clearance measures exact Euclidean distance from
//! the house tile union to the public Road/Bridge tile union, with touching
//! edges or corners at zero. The access-road tile gives an upper bound and a
//! footprint bounding box gives a lower bound for rejecting search points.
//! Driveway pavement is outside the public road class.
//!
//! A footprint centroid is the equal-area mean of its unit tile centers. Every
//! other fringe house in the same seed participates in the spacing and inclusive
//! 100 m counts, regardless of cluster, road side, or municipality. This sample
//! frame does not include legacy housing. Quartiles and deciles interpolate at
//! ranks p × (n − 1). The CSV total sums the observations for its row.
//!
//! Layout frequency rows group complete metre-grid signatures under translation
//! and quarter turns. The ground footprint ignores where the door is. All other
//! keys use the entry as origin and preserve signed floor levels. Partitions
//! include room functions, walls, doors and openings. Vertical arrangements
//! include floor openings and ordered stair treads and landings. Structural
//! layouts combine partitions and stairs, and furnished layouts also include
//! prop roles, locations and facing. Reflections, variants in dimensions, and
//! changed geometry can form separate classes. World placement, parcel IDs, asset
//! kits and runtime door states have no effect. Each frequency row uses `n` for
//! distinct classes and `max` for the frequency of its most common class. Fitted
//! family rows count the underlying templates independently of these classes.
//!
//! Grade indoor area counts the union of typed room cells on level zero at one
//! square metre per tile. It includes circulation and cells with fixtures, and
//! excludes door thresholds, wall cells and floor openings. Each room component
//! is a maximal cardinally connected set of cells with the same room function on
//! one floor. Diagonals, thresholds, other functions and stair links cannot join
//! components.
//! Whole-house counts sum them across floors. These graph-derived components are
//! measured descriptively alongside any reference inventory of authored labels.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
};

use worldgen::{
    BuildingKind, ChunkCoord, DetachedHouseFamily, Feature, Point, Terrain,
    region::SettlementKind,
    regional::{
        CIVIC_REGION_GENERATOR_VERSION, FRINGE_REGION_GENERATOR_VERSION, FringeSite, RegionalWorld,
    },
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCellKind, RoomNodeKind, StoreyPosition, plan_building,
    },
};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20_261_117];
const NEIGHBOR_RADIUS_M: i128 = 100;
const CUTS: [usize; 7] = [0, 10, 25, 50, 75, 90, 100];

#[derive(Clone, Copy)]
struct Rotation {
    facing_delta: u8,
    cos: i32,
    sin: i32,
}

const ROTATIONS: [Rotation; 4] = [
    Rotation {
        facing_delta: 0,
        cos: 1,
        sin: 0,
    },
    Rotation {
        facing_delta: 1,
        cos: 0,
        sin: 1,
    },
    Rotation {
        facing_delta: 2,
        cos: -1,
        sin: 0,
    },
    Rotation {
        facing_delta: 3,
        cos: 0,
        sin: -1,
    },
];

impl Rotation {
    fn relative_to(self, origin: Point, point: Point) -> Point {
        let x = point.x - origin.x;
        let y = point.y - origin.y;
        Point::new(x * self.cos - y * self.sin, x * self.sin + y * self.cos)
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FloorPartition {
    level: i8,
    cells: Vec<(Point, u8)>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StairGeometry {
    lower: StoreyPosition,
    upper: StoreyPosition,
    treads: [Point; 3],
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct VerticalLayout {
    openings: Vec<StoreyPosition>,
    stairs: Vec<StairGeometry>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StructuralLayout {
    partitions: Vec<FloorPartition>,
    vertical: VerticalLayout,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FurnishedLayout {
    structure: StructuralLayout,
    fixtures: Vec<(StoreyPosition, u8, u8)>,
}

fn normalized_footprint(tiles: &[Point]) -> Vec<Point> {
    let Some(&anchor) = tiles.first() else {
        return Vec::new();
    };
    ROTATIONS
        .map(|rotation| {
            let mut points: Vec<_> = tiles
                .iter()
                .map(|&p| rotation.relative_to(anchor, p))
                .collect();
            let x = points.iter().map(|p| p.x).min().unwrap();
            let y = points.iter().map(|p| p.y).min().unwrap();
            for point in &mut points {
                *point = Point::new(point.x - x, point.y - y);
            }
            points.sort_unstable();
            points
        })
        .into_iter()
        .min()
        .expect("four rotations")
}

fn floor_cell_code(cell: FloorCellKind) -> u8 {
    match cell {
        FloorCellKind::Wall => 0,
        FloorCellKind::Door => 1,
        FloorCellKind::Opening => 2,
        FloorCellKind::Room(kind) => 3 + kind as u8,
    }
}

fn rotated_layout(entrance: Point, house: &BuildingStoreys, turn: Rotation) -> FurnishedLayout {
    let rotate = |point| turn.relative_to(entrance, point);
    let at = |level, point| StoreyPosition {
        level,
        point: rotate(point),
    };
    let mut partitions = Vec::with_capacity(house.floors.len());
    let mut vertical = VerticalLayout::default();
    let mut fixtures = Vec::new();
    for floor in &house.floors {
        let mut cells = Vec::with_capacity(floor.cells.len());
        for cell in &floor.cells {
            cells.push((rotate(cell.point), floor_cell_code(cell.kind)));
            if cell.kind == FloorCellKind::Opening {
                vertical.openings.push(at(floor.level, cell.point));
            }
        }
        cells.sort_unstable();
        partitions.push(FloorPartition {
            level: floor.level,
            cells,
        });
        fixtures.extend(floor.props.iter().map(|prop| {
            (
                at(floor.level, prop.point),
                prop.role as u8,
                (prop.facing + turn.facing_delta) % 4,
            )
        }));
    }
    vertical
        .stairs
        .extend(house.stairs.iter().map(|flight| StairGeometry {
            lower: at(flight.lower.level, flight.lower.point),
            upper: at(flight.upper.level, flight.upper.point),
            treads: flight.treads.map(rotate),
        }));
    partitions.sort_unstable();
    vertical.openings.sort_unstable();
    vertical.stairs.sort_unstable();
    fixtures.sort_unstable();
    FurnishedLayout {
        structure: StructuralLayout {
            partitions,
            vertical,
        },
        fixtures,
    }
}

fn normalized_layout(
    entrance: Point,
    house: &BuildingStoreys,
) -> (FurnishedLayout, VerticalLayout) {
    let rotations = ROTATIONS.map(|turn| rotated_layout(entrance, house, turn));
    let vertical = rotations
        .iter()
        .map(|plan| &plan.structure.vertical)
        .min()
        .expect("four rotations")
        .clone();
    // Field ordering chooses the canonical partition first, then structure,
    // then fixtures. That single representative serves all three counts.
    let furnished = rotations.into_iter().min().expect("four rotations");
    (furnished, vertical)
}

fn indoor_inventory(house: &BuildingStoreys) -> (usize, BTreeMap<i8, usize>) {
    let mut grade_area = 0;
    let mut components_by_level: BTreeMap<_, _> =
        house.floors.iter().map(|floor| (floor.level, 0)).collect();
    for node in house.room_topology().nodes() {
        if matches!(node.kind, RoomNodeKind::Room(_)) {
            let level = node.anchor.level;
            if level == 0 {
                grade_area += node.cells.len();
            }
            *components_by_level.entry(level).or_default() += 1;
        }
    }
    (grade_area, components_by_level)
}

#[derive(Clone, Copy)]
struct Centroid {
    /// Integer lower tile coordinates sum, with a common +1/2 m
    /// center offset that cancels when subtracting two means.
    x: i128,
    y: i128,
    count: i128,
}

#[derive(Clone, Copy)]
struct SquaredDistance {
    num: i128,
    den: i128,
}

impl Centroid {
    fn of(points: &[Point]) -> Self {
        Self {
            x: points.iter().map(|point| i128::from(point.x)).sum(),
            y: points.iter().map(|point| i128::from(point.y)).sum(),
            count: points.len() as i128,
        }
    }

    fn distance_squared(self, other: Self) -> SquaredDistance {
        let dx = self.x * other.count - other.x * self.count;
        let dy = self.y * other.count - other.y * self.count;
        SquaredDistance {
            num: dx * dx + dy * dy,
            den: (self.count * other.count).pow(2),
        }
    }
}

impl SquaredDistance {
    fn within(self, radius: i128) -> bool {
        self.num <= radius * radius * self.den
    }

    fn keep_nearest(self, best: &mut Option<Self>) {
        if best.is_none_or(|old| self.num * old.den < old.num * self.den) {
            *best = Some(self);
        }
    }

    fn metres(self) -> f64 {
        (self.num as f64 / self.den as f64).sqrt()
    }
}

#[derive(Clone, Copy, Default)]
struct Spacing {
    within_100: usize,
    nearest: Option<SquaredDistance>,
}

fn spacing(centroids: &[Centroid]) -> Vec<Spacing> {
    let mut result = vec![Spacing::default(); centroids.len()];
    for (index, &center) in centroids.iter().enumerate() {
        for (other_offset, &other) in centroids[index + 1..].iter().enumerate() {
            let distance = center.distance_squared(other);
            let count = usize::from(distance.within(NEIGHBOR_RADIUS_M));
            let other_index = index + 1 + other_offset;
            for entry in [index, other_index] {
                result[entry].within_100 += count;
                distance.keep_nearest(&mut result[entry].nearest);
            }
        }
    }
    result
}

fn distance_to_tile_box_squared(point: Point, min: Point, max: Point) -> u32 {
    let axis = |coordinate: i32, lo: i32, hi: i32| {
        (lo - coordinate)
            .max(coordinate - hi)
            .saturating_sub(1)
            .max(0) as u32
    };
    axis(point.x, min.x, max.x).pow(2) + axis(point.y, min.y, max.y).pow(2)
}

fn road_clearance(world: &RegionalWorld, access: Point, house: &BTreeSet<Point>) -> f64 {
    let min = Point::new(
        house.iter().map(|p| p.x).min().unwrap(),
        house.iter().map(|p| p.y).min().unwrap(),
    );
    let max = Point::new(
        house.iter().map(|p| p.x).max().unwrap(),
        house.iter().map(|p| p.y).max().unwrap(),
    );
    let rectangular = house.len() as i32 == (max.x - min.x + 1) * (max.y - min.y + 1);
    let edge: Vec<_> = if rectangular {
        Vec::new()
    } else {
        house
            .iter()
            .copied()
            .filter(|&point| {
                [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .any(|(dx, dy)| !house.contains(&Point::new(point.x + dx, point.y + dy)))
            })
            .collect()
    };
    let exact = |road: Point, lower: u32| {
        if rectangular {
            lower
        } else {
            edge.iter()
                .map(|&cell| distance_to_tile_box_squared(road, cell, cell))
                .min()
                .expect("nonempty edge of footprint")
        }
    };
    let mut best = exact(access, distance_to_tile_box_squared(access, min, max));
    let reach = best.isqrt() as i32 + 1;
    for y in min.y - reach..=max.y + reach {
        for x in min.x - reach..=max.x + reach {
            let point = Point::new(x, y);
            let lower = distance_to_tile_box_squared(point, min, max);
            if lower < best && matches!(world.tile(point).terrain, Terrain::Road | Terrain::Bridge)
            {
                best = best.min(exact(point, lower));
            }
        }
    }
    f64::from(best).sqrt()
}

struct Home {
    site: FringeSite,
    tier: SettlementKind,
    centroid: Centroid,
    old_dwellings: usize,
    new_dwellings: usize,
    old_storeys: usize,
    new_storeys: usize,
    old_area: usize,
    new_area: usize,
    setback: i32,
    road_clearance: f64,
    spacing: Spacing,
}

fn same_dwelling(old: &DwellingPlan, new: &DwellingPlan) -> bool {
    if old.entrance.level != new.entrance.level || old.cells.len() != new.cells.len() {
        return false;
    }
    let starts = old.entrance.point;
    let ends = new.entrance.point;
    let mut expected = new.cells.clone();
    expected.sort_unstable();
    let mut rotated = Vec::with_capacity(old.cells.len());
    ROTATIONS.into_iter().any(|turn| {
        rotated.clear();
        rotated.extend(old.cells.iter().map(|&point| {
            let relative = turn.relative_to(starts, point);
            Point::new(ends.x + relative.x, ends.y + relative.y)
        }));
        rotated.sort_unstable();
        rotated == expected
    })
}

fn retired_ground_matches(
    before: &RegionalWorld,
    after: &RegionalWorld,
    site: FringeSite,
    footprint: &BTreeSet<Point>,
) -> bool {
    let mut chunks = BTreeMap::<ChunkCoord, Vec<Point>>::new();
    for &point in footprint {
        chunks.entry(point.chunk()).or_default().push(point);
    }
    chunks.into_iter().all(|(coord, points)| {
        let old = before.chunk(coord);
        let new = after.chunk(coord);
        points.into_iter().all(|point| {
            after.fringe_donor_at(point) == Some(site.donor)
                && old
                    .tile(point)
                    .is_some_and(|tile| tile.terrain == Terrain::Floor)
                && new
                    .tile(point)
                    .is_some_and(|tile| tile.terrain == Terrain::Grass && tile.feature.is_none())
        })
    })
}

fn observe(
    before: &RegionalWorld,
    after: &RegionalWorld,
    site: FringeSite,
    tier: SettlementKind,
) -> Result<Home, String> {
    let fail = |reason| {
        format!(
            "Seed {} at new door {:?}, old door {:?}: {reason}",
            after.seed(),
            site.id,
            site.donor
        )
    };
    let original = before
        .buildings_in_chunk(site.donor.chunk())
        .into_iter()
        .find(|plan| plan.id == site.donor)
        .ok_or_else(|| fail("could not find archived house"))?;
    let relocated = site.plan();
    let ([old_unit], [new_unit]) = (
        original.dwellings.as_slice(),
        relocated.dwellings.as_slice(),
    ) else {
        return Err(fail(
            "the pair did not transfer one declared detached dwelling",
        ));
    };
    if original.kind != BuildingKind::House
        || relocated.kind != BuildingKind::House
        || original.detached_family.is_none()
        || original.detached_family != relocated.detached_family
        || original.door != site.donor
        || relocated.id != site.id
        || relocated.door != site.id
        || old_unit.entrance.point != original.door
        || new_unit.entrance.point != relocated.door
        || !same_dwelling(old_unit, new_unit)
    {
        return Err(fail(
            "the transferred dwelling's kind, entrance, or cells changed",
        ));
    }
    let old: BTreeSet<_> = original.tiles.iter().copied().collect();
    let new: BTreeSet<_> = relocated.tiles.iter().copied().collect();
    let donor_tiles: BTreeSet<_> = site.donor_tiles().collect();
    let projected: BTreeSet<_> = site
        .tiles()
        .filter_map(|(point, role)| role.is_building().then_some(point))
        .collect();
    if old.is_empty()
        || old != donor_tiles
        || new != projected
        || old.len() != new.len()
        || old.len() != original.tiles.len()
        || new.len() != relocated.tiles.len()
        || before.building_id_at(site.donor) != Some(site.donor)
        || after.building_id_at(site.donor).is_some()
        || !retired_ground_matches(before, after, site, &old)
        || new.iter().any(|&point| {
            before.building_id_at(point).is_some()
                || after.tile(point).terrain != Terrain::Floor
                || after.building_id_at(point) != Some(site.id)
        })
    {
        return Err(fail(
            "the donor and recipient footprints did not agree with terrain and chunk ownership",
        ));
    }
    let old_storeys = plan_building(&original).above_ground_floors();
    let new_storeys = plan_building(&relocated).above_ground_floors();
    if old_storeys != new_storeys || new_storeys == 0 {
        return Err(fail("the above-ground storey count changed in relocation"));
    }
    let [fx, fy] = site.forward;
    let depth = (site.id.x - site.access.x) * fx + (site.id.y - site.access.y) * fy;
    let normal = |steps| Point::new(site.access.x + fx * steps, site.access.y + fy * steps);
    if depth <= 0
        || normal(depth) != site.id
        || after.tile(site.access).terrain != Terrain::Road
        || before.tile(site.access) != after.tile(site.access)
        || after.tile(site.id).feature != Some(Feature::Door)
    {
        return Err(fail(
            "the entrance does not align with an unchanged public road tile",
        ));
    }
    let first_house_tile = (1..=depth)
        .find(|&step| new.contains(&normal(step)))
        .ok_or_else(|| fail("the frontage normal did not reach the house"))?;
    Ok(Home {
        site,
        tier,
        centroid: Centroid::of(&relocated.tiles),
        old_dwellings: original.dwellings.len(),
        new_dwellings: relocated.dwellings.len(),
        old_storeys,
        new_storeys,
        old_area: old.len(),
        new_area: new.len(),
        setback: first_house_tile - 1,
        road_clearance: road_clearance(after, site.access, &new),
        spacing: Spacing::default(),
    })
}

fn catalogue(before: &RegionalWorld, after: &RegionalWorld) -> Result<Vec<Home>, String> {
    let tiers: BTreeMap<_, _> = after
        .atlas()
        .settlements()
        .iter()
        .map(|site| (site.id, site.kind))
        .collect();
    let mut old = BTreeSet::new();
    let mut new = BTreeSet::new();
    let mut homes = Vec::new();
    for &site in after.fringe_sites() {
        if !old.insert(site.donor) || !new.insert(site.id) {
            return Err(format!(
                "Seed {} repeats a donor or recipient: {site:?}",
                after.seed()
            ));
        }
        let tier = tiers
            .get(&site.settlement)
            .copied()
            .ok_or_else(|| format!("Missing settlement for recipient {:?}", site.id))?;
        homes.push(observe(before, after, site, tier)?);
    }
    if homes.len() < 2 || !old.is_disjoint(&new) {
        return Err(format!(
            "Seed {} needs distinct donors and at least two fringe recipients",
            after.seed()
        ));
    }
    let centroids = homes.iter().map(|home| home.centroid).collect::<Vec<_>>();
    for (home, sample) in homes.iter_mut().zip(spacing(&centroids)) {
        home.spacing = sample;
    }
    Ok(homes)
}

struct Scope {
    name: &'static str,
    tier: Option<SettlementKind>,
    settlement: Option<u32>,
    cluster: Option<Point>,
    neighbor_bin: &'static str,
}

impl Scope {
    fn whole() -> Self {
        Self {
            name: "catalogue",
            tier: None,
            settlement: None,
            cluster: None,
            neighbor_bin: "all",
        }
    }
}

struct Report<'a, W> {
    out: &'a mut W,
    world: &'a RegionalWorld,
}

impl<W: Write> Report<'_, W> {
    fn metric(
        &mut self,
        scope: &Scope,
        metric: &str,
        unit: &str,
        mut values: Vec<f64>,
    ) -> io::Result<()> {
        values.sort_unstable_by(f64::total_cmp);
        let field = |value: Option<i32>| value.map_or(String::new(), |number| number.to_string());
        let tier = scope.tier.map_or(String::new(), |tier| {
            format!("{tier:?}").to_ascii_lowercase()
        });
        let settlement = scope
            .settlement
            .map_or(String::new(), |number| number.to_string());
        write!(
            self.out,
            "{},{},{},{},{},{},{},{},{},{metric},{unit},{},{:.3}",
            self.world.seed(),
            CIVIC_REGION_GENERATOR_VERSION,
            self.world.version(),
            scope.name,
            tier,
            settlement,
            field(scope.cluster.map(|p| p.x)),
            field(scope.cluster.map(|p| p.y)),
            scope.neighbor_bin,
            values.len(),
            values.iter().fold(0.0, |sum, &value| sum + value),
        )?;
        for cut in CUTS {
            if let Some(value) = percentile(&values, cut) {
                write!(self.out, ",{value:.3}")?;
            } else {
                write!(self.out, ",")?;
            }
        }
        writeln!(self.out)
    }

    fn distances(&mut self, scope: &Scope, homes: &[&Home]) -> io::Result<()> {
        self.metric(
            scope,
            "normal_outline_setback",
            "m",
            homes.iter().map(|home| f64::from(home.setback)).collect(),
        )?;
        self.metric(
            scope,
            "minimum_outline_to_public_road",
            "m",
            homes.iter().map(|home| home.road_clearance).collect(),
        )?;
        self.metric(
            scope,
            "nearest_fringe_centroid",
            "m",
            homes
                .iter()
                .filter_map(|home| home.spacing.nearest.map(SquaredDistance::metres))
                .collect(),
        )?;
        self.metric(
            scope,
            "other_fringe_homes_within_100m",
            "homes",
            homes
                .iter()
                .map(|home| home.spacing.within_100 as f64)
                .collect(),
        )
    }

    fn relocation(&mut self, scope: &Scope, homes: &[&Home]) -> io::Result<()> {
        type Measure = (&'static str, &'static str, fn(&Home) -> usize);
        let metrics: [Measure; 6] = [
            ("donor_declared_units", "dwellings", |home| {
                home.old_dwellings
            }),
            ("recipient_declared_units", "dwellings", |home| {
                home.new_dwellings
            }),
            ("donor_above_ground_floors", "storeys", |home| {
                home.old_storeys
            }),
            ("recipient_above_ground_floors", "storeys", |home| {
                home.new_storeys
            }),
            ("vacated_ground_footprint", "m2", |home| home.old_area),
            ("recipient_ground_footprint", "m2", |home| home.new_area),
        ];
        for (label, unit, value) in metrics {
            self.metric(
                scope,
                label,
                unit,
                homes.iter().map(|home| value(home) as f64).collect(),
            )?;
        }
        Ok(())
    }

    fn layout_diversity(&mut self, scope: &Scope, homes: &[Home]) -> io::Result<()> {
        let mut footprints = BTreeMap::<_, usize>::new();
        let mut partitions = BTreeMap::<_, usize>::new();
        let mut stairs = BTreeMap::<_, usize>::new();
        let mut structures = BTreeMap::<_, usize>::new();
        let mut furnished = BTreeMap::<_, usize>::new();
        let mut families = BTreeMap::<_, usize>::new();
        let mut indoor_areas = Vec::with_capacity(homes.len());
        let mut indoor_components = Vec::with_capacity(homes.len());
        let mut indoor_components_by_level = BTreeMap::<i8, Vec<f64>>::new();
        for home in homes {
            let plan = home.site.plan();
            let house = plan_building(&plan);
            let (layout, vertical) = normalized_layout(plan.door, &house);
            let (grade_area, components) = indoor_inventory(&house);
            indoor_areas.push(grade_area as f64);
            indoor_components.push(components.values().sum::<usize>() as f64);
            for (level, count) in components {
                indoor_components_by_level
                    .entry(level)
                    .or_default()
                    .push(count as f64);
            }
            let family = plan.detached_family.expect("validated detached family");
            *footprints
                .entry(normalized_footprint(&plan.tiles))
                .or_default() += 1;
            *partitions
                .entry(layout.structure.partitions.clone())
                .or_default() += 1;
            *stairs.entry(vertical).or_default() += 1;
            *structures.entry(layout.structure.clone()).or_default() += 1;
            *furnished.entry(layout).or_default() += 1;
            *families.entry(family).or_default() += 1;
        }
        self.metric(scope, "typed_indoor_area_at_grade", "m2", indoor_areas)?;
        self.metric(
            scope,
            "typed_room_components_whole_house",
            "components",
            indoor_components,
        )?;
        for (level, values) in indoor_components_by_level {
            self.metric(
                scope,
                &format!("typed_room_components_level_{level}"),
                "components",
                values,
            )?;
        }
        for (label, counts) in [
            (
                "homes_per_ground_footprint",
                footprints.into_values().collect::<Vec<_>>(),
            ),
            (
                "homes_per_room_partition_layout",
                partitions.into_values().collect(),
            ),
            ("homes_per_vertical_layout", stairs.into_values().collect()),
            (
                "homes_per_structural_layout",
                structures.into_values().collect(),
            ),
            (
                "homes_per_furnished_layout",
                furnished.into_values().collect(),
            ),
            (
                "homes_per_fitted_family",
                families.values().copied().collect(),
            ),
        ] {
            self.metric(
                scope,
                label,
                "homes",
                counts.into_iter().map(|count| count as f64).collect(),
            )?;
        }
        for (family, label) in [
            (DetachedHouseFamily::CenterHall, "center_hall_homes"),
            (DetachedHouseFamily::SideHallWing, "side_hall_wing_homes"),
            (DetachedHouseFamily::RearStair, "rear_stair_homes"),
        ] {
            let count = families.get(&family).copied().unwrap_or_default();
            self.metric(scope, label, "homes", vec![count as f64])?;
        }
        Ok(())
    }
}

fn percentile(values: &[f64], cut: usize) -> Option<f64> {
    let rank = values.len().checked_sub(1)? * cut;
    let index = rank / 100;
    let low = values[index];
    let high = values.get(index + 1).copied().unwrap_or(low);
    Some(low + (high - low) * (rank % 100) as f64 / 100.0)
}

fn write_survey(out: &mut impl Write, world: &RegionalWorld, homes: &[Home]) -> io::Result<()> {
    let mut report = Report { out, world };
    let whole = Scope::whole();
    let all: Vec<_> = homes.iter().collect();
    let mut clusters = BTreeMap::<_, usize>::new();
    for home in homes {
        *clusters
            .entry((home.tier, home.site.settlement, home.site.cluster))
            .or_default() += 1;
    }
    report.metric(
        &whole,
        "homes_per_cluster",
        "homes",
        clusters.values().map(|&count| count as f64).collect(),
    )?;
    report.relocation(&whole, &all)?;
    report.distances(&whole, &all)?;
    report.layout_diversity(&whole, homes)?;
    for tier in [
        SettlementKind::Metro,
        SettlementKind::Regional,
        SettlementKind::Town,
        SettlementKind::Village,
    ] {
        let selected: Vec<_> = homes.iter().filter(|home| home.tier == tier).collect();
        let scope = Scope {
            name: "settlement_kind",
            tier: Some(tier),
            ..Scope::whole()
        };
        report.metric(
            &scope,
            "homes_per_cluster",
            "homes",
            clusters
                .iter()
                .filter_map(|(&(kind, _, _), &count)| (kind == tier).then_some(count as f64))
                .collect(),
        )?;
        report.relocation(&scope, &selected)?;
        report.distances(&scope, &selected)?;
    }
    let bins = [
        (0..=2, "0_to_2"),
        (3..=11, "3_to_11"),
        (12..=usize::MAX, "12_or_more"),
    ];
    for (range, bin) in bins {
        let selected: Vec<_> = homes
            .iter()
            .filter(|home| range.contains(&home.spacing.within_100))
            .collect();
        let scope = Scope {
            name: "neighbor_bin",
            neighbor_bin: bin,
            ..Scope::whole()
        };
        report.distances(&scope, &selected)?;
    }
    for ((tier, settlement, cluster), count) in clusters {
        let scope = Scope {
            name: "cluster",
            tier: Some(tier),
            settlement: Some(settlement),
            cluster: Some(cluster),
            ..Scope::whole()
        };
        report.metric(&scope, "homes", "homes", vec![count as f64])?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = env::args()
        .skip(1)
        .map(|arg| arg.parse())
        .collect::<Result<BTreeSet<u64>, _>>()?;
    if seeds.is_empty() {
        seeds.extend(DEFAULT_SEEDS);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,baseline_version,generator_version,scope,settlement_kind,settlement_id,cluster_x,cluster_y,neighbor_bin,metric,unit,n,total,min,p10,p25,p50,p75,p90,max"
    )?;
    for seed in seeds {
        let before = RegionalWorld::with_version(seed, CIVIC_REGION_GENERATOR_VERSION)
            .ok_or("could not construct the archived region")?;
        let after = RegionalWorld::with_version(seed, FRINGE_REGION_GENERATOR_VERSION)
            .ok_or("could not construct the fringe region")?;
        let homes = catalogue(&before, &after)?;
        write_survey(&mut out, &after, &homes)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{
        PropRole, PropSlot, RoomKind,
        storeys::{FloorCell, FloorPlan, StairFlight},
    };

    #[test]
    fn ground_footprint_ignores_placement_and_turns() {
        let l = [
            Point::new(0, 0),
            Point::new(0, 1),
            Point::new(0, 2),
            Point::new(1, 2),
        ];
        let rotated = l.map(|p| Point::new(25 - p.y, -7 + p.x));
        let mirrored = l.map(|p| Point::new(-p.x, p.y));
        assert_eq!(normalized_footprint(&l), normalized_footprint(&rotated));
        assert_ne!(normalized_footprint(&l), normalized_footprint(&mirrored));
    }

    fn sample_house() -> BuildingStoreys {
        BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: Point::new(0, 0),
            floors: vec![
                FloorPlan {
                    edges: Vec::new(),
                    level: 0,
                    cells: vec![
                        FloorCell {
                            point: Point::new(0, 0),
                            kind: FloorCellKind::Door,
                        },
                        FloorCell {
                            point: Point::new(1, 0),
                            kind: FloorCellKind::Wall,
                        },
                        FloorCell {
                            point: Point::new(0, 1),
                            kind: FloorCellKind::Room(RoomKind::Living),
                        },
                    ],
                    props: vec![PropSlot {
                        point: Point::new(0, 1),
                        role: PropRole::Table,
                        facing: 3,
                    }],
                },
                FloorPlan {
                    edges: Vec::new(),
                    level: 1,
                    cells: vec![
                        FloorCell {
                            point: Point::new(0, 2),
                            kind: FloorCellKind::Opening,
                        },
                        FloorCell {
                            point: Point::new(1, 2),
                            kind: FloorCellKind::Room(RoomKind::Rest),
                        },
                    ],
                    props: Vec::new(),
                },
            ],
            stairs: vec![StairFlight {
                lower: StoreyPosition {
                    point: Point::new(0, 1),
                    level: 0,
                },
                upper: StoreyPosition {
                    point: Point::new(0, 5),
                    level: 1,
                },
                treads: [Point::new(0, 2), Point::new(0, 3), Point::new(0, 4)],
            }],
        }
    }

    #[test]
    fn layout_signatures_preserve_aligned_geometry_and_facing_under_rotation() {
        let house = sample_house();
        let turn = |p: Point| Point::new(100 - p.y, -50 + p.x);
        let mut moved = house.clone();
        moved.id = turn(house.id);
        for floor in &mut moved.floors {
            for cell in &mut floor.cells {
                cell.point = turn(cell.point);
            }
            floor.cells.reverse();
            for prop in &mut floor.props {
                prop.point = turn(prop.point);
                prop.facing = (prop.facing + 1) % 4;
            }
        }
        moved.floors.reverse();
        let stair = &mut moved.stairs[0];
        stair.lower.point = turn(stair.lower.point);
        stair.upper.point = turn(stair.upper.point);
        stair.treads = stair.treads.map(turn);
        assert_eq!(
            normalized_layout(house.id, &house),
            normalized_layout(moved.id, &moved)
        );
    }

    #[test]
    fn layout_signatures_detect_changes_at_the_appropriate_layer() {
        let house = sample_house();
        let (original, vertical) = normalized_layout(house.id, &house);

        let mut changed = house.clone();
        changed.floors[0].cells[2].kind = FloorCellKind::Room(RoomKind::Kitchen);
        let (layout, stairs) = normalized_layout(changed.id, &changed);
        assert_ne!(original.structure.partitions, layout.structure.partitions);
        assert_eq!(vertical, stairs);

        changed = house.clone();
        changed.floors[1].cells[0].kind = FloorCellKind::Wall;
        let (layout, stairs) = normalized_layout(changed.id, &changed);
        assert_ne!(original.structure.partitions, layout.structure.partitions);
        assert_ne!(vertical, stairs);

        changed = house.clone();
        changed.stairs[0].treads.swap(0, 1);
        let (layout, stairs) = normalized_layout(changed.id, &changed);
        assert_eq!(original.structure.partitions, layout.structure.partitions);
        assert_ne!(vertical, stairs);
        assert_ne!(original.structure, layout.structure);

        changed = house.clone();
        changed.floors[0].props[0].facing = 0;
        let (layout, stairs) = normalized_layout(changed.id, &changed);
        assert_eq!(original.structure, layout.structure);
        assert_eq!(vertical, stairs);
        assert_ne!(original, layout);
    }

    #[test]
    fn interior_inventory_counts_typed_area_and_cardinal_same_function_components() {
        let mut house = sample_house();
        let grade = &mut house.floors[0];
        grade.cells.extend([
            FloorCell {
                point: Point::new(0, 2),
                kind: FloorCellKind::Room(RoomKind::Living),
            },
            FloorCell {
                point: Point::new(1, 2),
                kind: FloorCellKind::Door,
            },
            FloorCell {
                point: Point::new(1, 3),
                kind: FloorCellKind::Room(RoomKind::Living),
            },
            FloorCell {
                point: Point::new(2, 3),
                kind: FloorCellKind::Room(RoomKind::Kitchen),
            },
        ]);
        grade.cells.sort_unstable_by_key(|cell| cell.point);
        assert_eq!(
            indoor_inventory(&house),
            (4, BTreeMap::from([(0, 3), (1, 1)]))
        );
    }

    #[test]
    fn spacing_uses_centroids_and_an_inclusive_radius() {
        let centroids = [
            Centroid::of(&[Point::new(-2, -3), Point::new(-1, -3)]),
            Centroid::of(&[Point::new(98, -3), Point::new(99, -3)]),
            Centroid::of(&[Point::new(99, -3)]),
        ];
        let samples = spacing(&centroids);
        assert_eq!(samples[0].within_100, 1);
        assert_eq!(samples[1].within_100, 2);
        assert_eq!(samples[2].within_100, 1);
        assert_eq!(samples[0].nearest.unwrap().metres(), 100.0);
        assert_eq!(samples[1].nearest.unwrap().metres(), 0.5);
        assert_eq!(samples[2].nearest.unwrap().metres(), 0.5);
    }

    #[test]
    fn outline_distances_use_tile_edges_and_corners() {
        let min = Point::new(-3, 5);
        let max = Point::new(-1, 7);
        for (x, y, squared) in [(-4, 6, 0), (0, 8, 0), (-6, 6, 4), (3, 12, 25)] {
            assert_eq!(
                distance_to_tile_box_squared(Point::new(x, y), min, max),
                squared
            );
        }
    }

    #[test]
    fn declared_dwelling_preserves_room_cells_under_translation_and_rotation() {
        let old = DwellingPlan {
            entrance: StoreyPosition {
                point: Point::new(-20, -30),
                level: 0,
            },
            cells: vec![
                Point::new(-20, -28),
                Point::new(-19, -28),
                Point::new(-20, -29),
            ],
        };
        let mut new = DwellingPlan {
            entrance: StoreyPosition {
                point: Point::new(100, 50),
                level: 0,
            },
            cells: vec![Point::new(99, 50), Point::new(98, 50), Point::new(98, 51)],
        };
        assert!(same_dwelling(&old, &new));
        new.cells[2].y = 49;
        assert!(!same_dwelling(&old, &new));
    }
}
