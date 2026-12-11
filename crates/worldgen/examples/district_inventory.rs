//! A diagnostic survey of exact generated parcels in equal-area sample windows.
//! Run with `cargo run --release --locked -p worldgen --example district_inventory`
//! or pass `--version N`, `--downtown`, and any explicit seeds after `--`.
//! `--walkup-pairs` compares identical suburban parcels between v14 and v15.
//! `--shop-pairs` surveys v18/v19 shops on the same addresses, including unfitted ones.
//! `--after-hours-pairs` tests sidewalk-to-bedroom routes on matched v32/v33 shops.
//!
//! `--transverse-court-pairs` compares v34/v35 shops by unchanged stock location.
//! `--street-stair-pairs` compares v33/v34 with exterior walks on the whole street block.
//!
//! Each seed contributes eight 400 × 400 m windows per tier. Metro windows
//! sample eight bearings at 20% or 67% of the metro radius. Other settlement
//! windows are centered at latitude quantiles of the settlement roster.
//! Countryside windows sample latitude quantiles of a 12 km grid after
//! rejecting windows that intersect any municipal catchment.
//!
//! Use and floor counts are assigned by entrance. Footprint and room floor
//! areas are clipped to the window, including buildings whose entrances are
//! elsewhere. Room floor area includes circulation and excludes walls, doors,
//! and stairwell openings. Residential planned floors refer to houses and
//! apartments. Dwelling units count explicit room programs, including shops
//! with upstairs dwellings, and one declared unit per detached house or
//! farmhouse. Assign the complete building's units by its street entrance.
//! Stacked storefront neighbors are counted on the same building frontage
//! line within the window and within 32 m of the shop entrance.
//! Apartment variety audits fitted stacks, including public and residential
//! entrances in their structural portal graph. Fingerprints ignore position,
//! rotation, reflection, and furnishings. Neighbor pairs are consecutive
//! apartment entrances on the same frontage line within 32 m.
//! Mass fingerprints include stair openings as part of the building envelope.
//! The optional downtown survey uses a contiguous 5 × 5 grid of 400 m
//! windows per metro. The inner 3 × 3 and outer ring are reported separately.

#[path = "district_inventory/after_hours.rs"]
mod after_hours;
#[path = "house_diversity/geometry.rs"]
mod geometry;
#[path = "district_inventory/shops.rs"]
mod shops;
#[path = "district_inventory/street_grid.rs"]
mod street_grid;
#[path = "district_inventory/walkups.rs"]
mod walkups;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, RoomKind,
    region::{
        REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, SettlementKind,
    },
    regional::{REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{BuildingStoreys, FloorCellKind, plan_building},
};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20261117];
const HALF_WINDOW: i32 = 200;
const AREA_M2: usize = (2 * HALF_WINDOW).pow(2) as usize;
const SAMPLE_COUNT: usize = 8;
const COARSE_GRID: i32 = 12_000;
const BEARINGS: [(i32, i32); SAMPLE_COUNT] = [
    (1000, 0),
    (707, 707),
    (0, 1000),
    (-707, 707),
    (-1000, 0),
    (-707, -707),
    (0, -1000),
    (707, -707),
];

#[derive(Clone, Copy)]
struct Window {
    center: Point,
    settlement: Option<u32>,
}

impl Window {
    fn min(self) -> Point {
        Point::new(self.center.x - HALF_WINDOW, self.center.y - HALF_WINDOW)
    }

    fn end(self) -> Point {
        Point::new(
            self.center.x + HALF_WINDOW - 1,
            self.center.y + HALF_WINDOW - 1,
        )
    }

    fn contains(self, point: Point) -> bool {
        let min = self.min();
        let end = self.end();
        (min.x..=end.x).contains(&point.x) && (min.y..=end.y).contains(&point.y)
    }
}

#[derive(Clone, Copy)]
enum Tier {
    MetroCore,
    Suburb,
    Regional,
    Town,
    Village,
    Countryside,
    DowntownCenter,
    DowntownRing,
}

impl Tier {
    const ALL: [Self; 6] = [
        Self::MetroCore,
        Self::Suburb,
        Self::Regional,
        Self::Town,
        Self::Village,
        Self::Countryside,
    ];
    const DOWNTOWN: [Self; 2] = [Self::DowntownCenter, Self::DowntownRing];

    fn name(self) -> &'static str {
        match self {
            Self::MetroCore => "metro_core",
            Self::Suburb => "metro_suburb",
            Self::Regional => "regional_center",
            Self::Town => "town_center",
            Self::Village => "village_center",
            Self::Countryside => "countryside",
            Self::DowntownCenter => "downtown_center",
            Self::DowntownRing => "downtown_ring",
        }
    }

    fn windows(self, atlas: &RegionAtlas) -> Vec<Window> {
        match self {
            Self::MetroCore | Self::Suburb => {
                let metro = atlas
                    .settlements()
                    .iter()
                    .find(|site| site.kind == SettlementKind::Metro)
                    .expect("region has a metropolitan anchor");
                let radius = match self {
                    Self::MetroCore => metro.radius / 5,
                    _ => metro.radius * 2 / 3,
                };
                BEARINGS
                    .into_iter()
                    .map(|(x, y)| Window {
                        center: Point::new(
                            metro.center.x + radius * x / 1000,
                            metro.center.y + radius * y / 1000,
                        ),
                        settlement: Some(metro.id),
                    })
                    .collect()
            }
            Self::Regional => settlement_windows(atlas, SettlementKind::Regional),
            Self::Town => settlement_windows(atlas, SettlementKind::Town),
            Self::Village => settlement_windows(atlas, SettlementKind::Village),
            Self::DowntownCenter | Self::DowntownRing => {
                let metro = atlas
                    .settlements()
                    .iter()
                    .find(|site| site.kind == SettlementKind::Metro)
                    .expect("region has a metropolitan anchor");
                let outer = matches!(self, Self::DowntownRing);
                (-2_i32..=2)
                    .flat_map(|y| (-2_i32..=2).map(move |x| (x, y)))
                    .filter(|&(x, y)| (x.abs().max(y.abs()) == 2) == outer)
                    .map(|(x, y)| Window {
                        center: Point::new(
                            metro.center.x + x * 2 * HALF_WINDOW,
                            metro.center.y + y * 2 * HALF_WINDOW,
                        ),
                        settlement: Some(metro.id),
                    })
                    .collect()
            }
            Self::Countryside => {
                let mut candidates = Vec::new();
                for y in 0..REGION_HEIGHT / COARSE_GRID {
                    for x in 0..REGION_WIDTH / COARSE_GRID {
                        let window = Window {
                            center: Point::new(
                                REGION_MIN_X + x * COARSE_GRID + COARSE_GRID / 2,
                                REGION_MIN_Y + y * COARSE_GRID + COARSE_GRID / 2,
                            ),
                            settlement: None,
                        };
                        let min = window.min();
                        let end = window.end();
                        if atlas.settlements().iter().all(|site| {
                            let dx = i64::from(site.center.x - site.center.x.clamp(min.x, end.x));
                            let dy = i64::from(site.center.y - site.center.y.clamp(min.y, end.y));
                            dx * dx + dy * dy > i64::from(site.radius).pow(2)
                        }) {
                            candidates.push(window);
                        }
                    }
                }
                latitude_samples(candidates)
            }
        }
    }
}

fn settlement_windows(atlas: &RegionAtlas, kind: SettlementKind) -> Vec<Window> {
    latitude_samples(
        atlas
            .settlements()
            .iter()
            .filter(|site| site.kind == kind)
            .map(|site| Window {
                center: site.center,
                settlement: Some(site.id),
            })
            .collect(),
    )
}

fn latitude_samples(mut candidates: Vec<Window>) -> Vec<Window> {
    assert!(candidates.len() >= SAMPLE_COUNT);
    candidates.sort_unstable_by_key(|window| (window.center.y, window.center.x));
    (0..SAMPLE_COUNT)
        .map(|index| candidates[(2 * index + 1) * candidates.len() / (2 * SAMPLE_COUNT)])
        .collect()
}

#[derive(Default)]
struct Inventory {
    windows: usize,
    entrances: usize,
    footprint_m2: usize,
    room_floor_m2: usize,
    massing_floors: usize,
    navigable_floors: usize,
    residential_floors: usize,
    dwelling_units: usize,
    dwelling_buildings: usize,
    dwelling_cells: usize,
    mixed_use_shops: usize,
    apartments_with_varying_floor_unit_counts: usize,
    house_cellars: usize,
    workshop_cellars: usize,
    cellar_room_m2: usize,
    cellar_crosses_seam: usize,
    stacked_storefronts: usize,
    stacked_frontage_m: usize,
    stacked_retail_room_m2: usize,
    stacked_storefronts_with_neighbor: usize,
    apartment_variety: ApartmentVariety,
    towers: [usize; 3],
    tower_dwellings: usize,
    tower_storefronts: usize,
    towers_with_tier: usize,
    tallest_storeys: u8,
    uses: [usize; 9],
    heights: [usize; 6],
}

impl Inventory {
    fn add(&mut self, other: &Self) {
        self.windows += other.windows;
        self.entrances += other.entrances;
        self.footprint_m2 += other.footprint_m2;
        self.room_floor_m2 += other.room_floor_m2;
        self.massing_floors += other.massing_floors;
        self.navigable_floors += other.navigable_floors;
        self.residential_floors += other.residential_floors;
        self.dwelling_units += other.dwelling_units;
        self.dwelling_buildings += other.dwelling_buildings;
        self.dwelling_cells += other.dwelling_cells;
        self.mixed_use_shops += other.mixed_use_shops;
        self.apartments_with_varying_floor_unit_counts +=
            other.apartments_with_varying_floor_unit_counts;
        self.house_cellars += other.house_cellars;
        self.workshop_cellars += other.workshop_cellars;
        self.cellar_room_m2 += other.cellar_room_m2;
        self.cellar_crosses_seam += other.cellar_crosses_seam;
        self.stacked_storefronts += other.stacked_storefronts;
        self.stacked_frontage_m += other.stacked_frontage_m;
        self.stacked_retail_room_m2 += other.stacked_retail_room_m2;
        self.stacked_storefronts_with_neighbor += other.stacked_storefronts_with_neighbor;
        self.apartment_variety.add(&other.apartment_variety);
        self.tower_dwellings += other.tower_dwellings;
        self.tower_storefronts += other.tower_storefronts;
        self.towers_with_tier += other.towers_with_tier;
        self.tallest_storeys = self.tallest_storeys.max(other.tallest_storeys);
        for (total, observed) in self.towers.iter_mut().zip(other.towers) {
            *total += observed;
        }
        for (total, observed) in self.uses.iter_mut().zip(other.uses) {
            *total += observed;
        }
        for (total, observed) in self.heights.iter_mut().zip(other.heights) {
            *total += observed;
        }
    }
}

#[derive(Default)]
struct ApartmentVariety {
    fitted: usize,
    setbacks: usize,
    exposed_roof: usize,
    lower_coverage: usize,
    top_coverage: usize,
    upper_only_coverage: usize,
    masses: BTreeSet<u128>,
    partitions: BTreeSet<u128>,
    routes: BTreeSet<u128>,
    neighbor_pairs: usize,
    neighbor_mass_repeats: usize,
}

impl ApartmentVariety {
    fn observe(&mut self, building: &BuildingPlan, plan: &BuildingStoreys) -> Option<u128> {
        if building.kind != BuildingKind::Apartment || building.resolved_storeys.is_none() {
            return None;
        }
        let top = plan.floors.last()?.level;
        let coverage = if top == 1 {
            geometry::UpperCoverage::of(plan)?
        } else {
            geometry::UpperCoverage::between(plan, top)?
        };
        let entrances = [
            building.door,
            building
                .storefront
                .map_or(building.door, |shop| shop.entrance),
        ];
        let keys = geometry::signatures(plan, &entrances, true);
        self.fitted += 1;
        self.setbacks += usize::from(coverage.omitted_beyond_stair_treads != 0);
        self.exposed_roof += coverage.omitted_beyond_stair_treads;
        self.lower_coverage += coverage.ground_tiles;
        self.top_coverage += coverage.upper_tiles;
        self.upper_only_coverage += coverage.upper_only_tiles;
        self.masses.insert(keys.occupied);
        self.partitions.insert(keys.partition);
        self.routes.insert(keys.portal_graph);
        Some(keys.occupied)
    }

    fn add(&mut self, other: &Self) {
        self.fitted += other.fitted;
        self.setbacks += other.setbacks;
        self.exposed_roof += other.exposed_roof;
        self.lower_coverage += other.lower_coverage;
        self.top_coverage += other.top_coverage;
        self.upper_only_coverage += other.upper_only_coverage;
        self.masses.extend(&other.masses);
        self.partitions.extend(&other.partitions);
        self.routes.extend(&other.routes);
        self.neighbor_pairs += other.neighbor_pairs;
        self.neighbor_mass_repeats += other.neighbor_mass_repeats;
    }

    fn fields(&self) -> [usize; 11] {
        [
            self.fitted,
            self.setbacks,
            self.exposed_roof,
            self.lower_coverage,
            self.top_coverage,
            self.upper_only_coverage,
            self.masses.len(),
            self.partitions.len(),
            self.routes.len(),
            self.neighbor_pairs,
            self.neighbor_mass_repeats,
        ]
    }
}

fn inventory(world: &RegionalWorld, window: Window) -> Inventory {
    assert!(RegionAtlas::contains(window.min()) && RegionAtlas::contains(window.end()));
    let first = window.min().chunk();
    let last = window.end().chunk();
    let mut seen = BTreeSet::new();
    let mut footprint = BTreeSet::new();
    let mut storefront_rows = BTreeMap::<i32, Vec<i32>>::new();
    let mut apartment_rows = BTreeMap::<i32, Vec<(i32, u128)>>::new();
    let mut total = Inventory {
        windows: 1,
        ..Default::default()
    };
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            for building in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if !seen.insert(building.id) {
                    continue;
                }
                footprint.extend(
                    building
                        .tiles
                        .iter()
                        .copied()
                        .filter(|&point| window.contains(point)),
                );
                let interior = plan_building(&building);
                total.room_floor_m2 += interior
                    .floors
                    .iter()
                    .filter(|floor| floor.level >= 0)
                    .flat_map(|floor| &floor.cells)
                    .filter(|cell| {
                        matches!(cell.kind, FloorCellKind::Room(_)) && window.contains(cell.point)
                    })
                    .count();
                if let Some(cellar) = interior.floor(-1) {
                    total.cellar_room_m2 += cellar
                        .cells
                        .iter()
                        .filter(|cell| {
                            matches!(cell.kind, FloorCellKind::Room(_))
                                && window.contains(cell.point)
                        })
                        .count();
                    if window.contains(building.door) {
                        total.house_cellars += usize::from(building.kind == BuildingKind::House);
                        total.workshop_cellars +=
                            usize::from(building.kind == BuildingKind::Workshop);
                        if let Some(first) = cellar.cells.first() {
                            total.cellar_crosses_seam += usize::from(
                                cellar
                                    .cells
                                    .iter()
                                    .any(|cell| cell.point.chunk() != first.point.chunk()),
                            );
                        }
                    }
                }
                if window.contains(building.door) {
                    total.tallest_storeys = total.tallest_storeys.max(building.storeys);
                    if building.kind == BuildingKind::Apartment && building.storeys >= 7 {
                        let band = ((building.storeys - 7) / 3).min(2);
                        total.towers[usize::from(band)] += 1;
                        total.tower_dwellings += building.dwellings.len();
                        total.tower_storefronts += usize::from(building.storefront.is_some());
                        total.towers_with_tier +=
                            usize::from(interior.floors.iter().any(|floor| {
                                floor.level > 0 && floor.cells.len() < building.tiles.len()
                            }));
                    }
                    if let Some(mass) = total.apartment_variety.observe(&building, &interior) {
                        apartment_rows
                            .entry(building.door.y)
                            .or_default()
                            .push((building.door.x, mass));
                    }
                    if let Some(shop) = building.storefront {
                        total.stacked_storefronts += 1;
                        total.stacked_frontage_m +=
                            (shop.frontage_max_x - shop.frontage_min_x + 1) as usize;
                        if let Some(ground) = interior.floor(0) {
                            total.stacked_retail_room_m2 += ground
                                .cells
                                .iter()
                                .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Retail))
                                .count();
                        }
                        storefront_rows
                            .entry(shop.entrance.y)
                            .or_default()
                            .push(shop.entrance.x);
                    }
                    let use_index = match building.kind {
                        BuildingKind::House => 0,
                        BuildingKind::Apartment => 1,
                        BuildingKind::Shop => 2,
                        BuildingKind::Workshop => 3,
                        BuildingKind::Outpost(_) => 4,
                        BuildingKind::Civic => 5,
                        BuildingKind::Motel => 6,
                        BuildingKind::Hotel => 7,
                        BuildingKind::Hospital => 8,
                    };
                    total.entrances += 1;
                    total.uses[use_index] += 1;
                    total.heights[usize::from(building.storeys).clamp(1, 6) - 1] += 1;
                    total.massing_floors += usize::from(building.storeys);
                    total.navigable_floors += interior.above_ground_floors();
                    if matches!(building.kind, BuildingKind::House | BuildingKind::Apartment) {
                        total.residential_floors += interior.above_ground_floors();
                    }
                    if !building.dwellings.is_empty() {
                        total.dwelling_buildings += 1;
                        total.dwelling_units += building.dwellings.len();
                        total.dwelling_cells += building
                            .dwellings
                            .iter()
                            .map(|unit| unit.cells.len())
                            .sum::<usize>();
                        total.mixed_use_shops += usize::from(building.kind == BuildingKind::Shop);
                        if building.kind == BuildingKind::Apartment {
                            let counts = interior
                                .floors
                                .iter()
                                .filter(|floor| floor.level > 0)
                                .map(|floor| {
                                    building
                                        .dwellings
                                        .iter()
                                        .filter(|unit| unit.entrance.level == floor.level)
                                        .count()
                                })
                                .collect::<BTreeSet<_>>();
                            total.apartments_with_varying_floor_unit_counts +=
                                usize::from(counts.len() > 1);
                        }
                    }
                }
            }
        }
    }
    for entrances in storefront_rows.values_mut() {
        entrances.sort_unstable();
        for (index, &entrance) in entrances.iter().enumerate() {
            let prior = index > 0 && entrance - entrances[index - 1] <= 32;
            let next = entrances.get(index + 1).is_some_and(|x| x - entrance <= 32);
            total.stacked_storefronts_with_neighbor += usize::from(prior || next);
        }
    }
    for apartments in apartment_rows.values_mut() {
        apartments.sort_unstable();
        for pair in apartments.windows(2) {
            let [(left, mass), (right, other)] = [pair[0], pair[1]];
            if right - left <= 32 {
                total.apartment_variety.neighbor_pairs += 1;
                total.apartment_variety.neighbor_mass_repeats += usize::from(mass == other);
            }
        }
    }
    total.footprint_m2 = footprint.len();
    total
}

fn write_row(
    out: &mut impl Write,
    version: u32,
    seed: Option<u64>,
    tier: Tier,
    window: Option<Window>,
    total: &Inventory,
) -> io::Result<()> {
    let scope = match (seed, window) {
        (_, Some(_)) => "window",
        (Some(_), None) => "seed_tier",
        (None, None) => "all_seeds_tier",
    };
    let seed = seed.map(|value| value.to_string()).unwrap_or_default();
    write!(out, "{scope},{version},{seed},{}", tier.name())?;
    if let Some(window) = window {
        let settlement = window
            .settlement
            .map(|id| id.to_string())
            .unwrap_or_default();
        let min = window.min();
        let end = window.end();
        write!(
            out,
            ",{settlement},{},{},{},{}",
            min.x,
            min.y,
            end.x + 1,
            end.y + 1
        )?;
    } else {
        write!(out, ",,,,,")?;
    }
    let area = total.windows * AREA_M2;
    write!(
        out,
        ",{},{area},{},{:.3},{},{:.3},{},{},{},{}",
        total.windows,
        total.entrances,
        total.entrances as f64 * 1_000_000.0 / area as f64,
        total.footprint_m2,
        total.footprint_m2 as f64 * 100.0 / area as f64,
        total.room_floor_m2,
        total.massing_floors,
        total.navigable_floors,
        total.residential_floors,
    )?;
    for count in total.uses[..6].iter().chain(&total.heights) {
        write!(out, ",{count}")?;
    }
    write!(
        out,
        ",{},{:.3},{},{},{},{},{},{},{},{},{},{},{},{}",
        total.dwelling_units,
        total.dwelling_units as f64 * 1_000_000.0 / area as f64,
        total.dwelling_buildings,
        total.dwelling_cells,
        total.mixed_use_shops,
        total.apartments_with_varying_floor_unit_counts,
        total.house_cellars,
        total.workshop_cellars,
        total.cellar_room_m2,
        total.cellar_crosses_seam,
        total.stacked_storefronts,
        total.stacked_frontage_m,
        total.stacked_retail_room_m2,
        total.stacked_storefronts_with_neighbor,
    )?;
    for value in total.apartment_variety.fields() {
        write!(out, ",{value}")?;
    }
    writeln!(
        out,
        ",{},{},{},{},{},{},{},{},{},{}",
        total.towers[0],
        total.towers[1],
        total.towers[2],
        total.tower_dwellings,
        total.tower_storefronts,
        total.towers_with_tier,
        total.tallest_storeys,
        total.uses[6],
        total.uses[7],
        total.uses[8],
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut version = REGION_GENERATOR_VERSION;
    let mut tiers = Tier::ALL.as_slice();
    let mut walkup_pairs = false;
    let mut shop_pairs = false;
    let mut after_hours_pairs = false;
    let mut street_stair_pairs = false;
    let mut transverse_pairs = false;
    let mut seeds = BTreeSet::<u64>::new();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => {
                version = args
                    .next()
                    .ok_or("--version expects a generator version")?
                    .parse()?;
            }
            "--downtown" => tiers = &Tier::DOWNTOWN,
            "--walkup-pairs" => walkup_pairs = true,
            "--shop-pairs" => shop_pairs = true,
            "--after-hours-pairs" => after_hours_pairs = true,
            "--transverse-court-pairs" => transverse_pairs = true,
            "--street-stair-pairs" => street_stair_pairs = true,
            seed => {
                seeds.insert(seed.parse()?);
            }
        }
    }
    let seeds: Vec<_> = if seeds.is_empty() {
        DEFAULT_SEEDS.to_vec()
    } else {
        seeds.into_iter().collect()
    };
    if walkup_pairs {
        return walkups::run(&seeds);
    }
    if shop_pairs {
        return shops::run(&seeds, tiers);
    }
    if after_hours_pairs {
        return after_hours::run(&seeds, tiers, after_hours::Comparison::AfterHours);
    }
    if street_stair_pairs || transverse_pairs {
        let comparison = if transverse_pairs {
            after_hours::Comparison::Transverse
        } else {
            after_hours::Comparison::Street
        };
        return after_hours::run(&seeds, tiers, comparison);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        concat!(
            "scope,generator_version,seed,tier,settlement_id,min_x,min_y,max_x_exclusive,max_y_exclusive,",
            "windows,area_m2,entrances,entrances_per_km2,footprint_m2,footprint_percent,room_floor_m2,",
            "massing_floors,navigable_floors,residential_planned_floors,houses,apartments,shops,workshops,",
            "outposts,civic_buildings,storeys_1,storeys_2,storeys_3,storeys_4,storeys_5,storeys_6_plus,dwelling_units,",
            "dwelling_units_per_km2,dwelling_buildings,private_room_tiles,mixed_use_shops,",
            "apartments_with_varying_upper_floor_unit_counts,house_cellars,workshop_cellars,",
            "cellar_room_m2,cellars_crossing_chunk_seams,stacked_storefronts,stacked_frontage_m,",
            "stacked_retail_room_m2,stacked_storefronts_with_neighbor,",
            "fitted_apartments,apartments_with_setback,apartment_exposed_roof_m2,",
            "apartment_penultimate_coverage_m2,apartment_top_coverage_m2,apartment_unsupported_top_m2,",
            "apartment_unique_masses,apartment_unique_partitions,apartment_unique_portal_graphs,",
            "apartment_neighbor_pairs,apartment_neighbor_mass_repeats,",
            "towers_7_to_9,towers_10_to_12,towers_13_plus,tower_dwellings,tower_storefronts,",
            "towers_with_upper_inset,tallest_storeys,motels,hotels,hospitals"
        )
    )?;
    let mut combined: Vec<Inventory> = tiers.iter().map(|_| Inventory::default()).collect();
    for seed in seeds {
        let world = RegionalWorld::with_version(seed, version)
            .ok_or_else(|| format!("could not generate region {seed} version {version}"))?;
        for (&tier, combined) in tiers.iter().zip(&mut combined) {
            let mut subtotal = Inventory::default();
            for window in tier.windows(world.atlas()) {
                let measured = inventory(&world, window);
                write_row(&mut out, version, Some(seed), tier, Some(window), &measured)?;
                subtotal.add(&measured);
            }
            write_row(&mut out, version, Some(seed), tier, None, &subtotal)?;
            combined.add(&subtotal);
        }
    }
    for (&tier, inventory) in tiers.iter().zip(&combined) {
        write_row(&mut out, version, None, tier, None, inventory)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorEdgeKind;
    use worldgen::{CHUNK_SIZE, Feature, Terrain};

    // Thin-walled buildings put the door on a cell edge and leave the
    // interior threshold walkable as ordinary floor.
    fn has_anchored_grade_door(world: &RegionalWorld, point: Point) -> bool {
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .any(|(dx, dy)| {
                let neighbor = Point::new(point.x + dx, point.y + dy);
                let edge = world
                    .compact_edge_between(point, neighbor, 0)
                    .or_else(|| world.studio_edge_between(point, neighbor, 0))
                    .or_else(|| world.motel_edge_between(point, neighbor, 0))
                    .or_else(|| world.hotel_edge_between(point, neighbor, 0))
                    .or_else(|| world.hall_hotel_edge_between(point, neighbor, 0));
                edge.is_some_and(
                    |e| matches!(e.kind, FloorEdgeKind::Door { anchor } if anchor == point),
                )
            })
    }

    #[test]
    fn clipped_inventory_matches_the_tiles_in_a_chunk_spanning_window() {
        let world = RegionalWorld::new(731).unwrap();
        let window = Tier::MetroCore.windows(world.atlas())[1];
        let measured = inventory(&world, window);
        let first = window.min().chunk();
        let last = window.end().chunk();
        let mut doors = 0;
        let mut footprint = 0;
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let coord = ChunkCoord::new(x, y);
                let origin = coord.origin();
                for (index, tile) in world.chunk(coord).tiles.into_iter().enumerate() {
                    let index = index as i32;
                    let point =
                        Point::new(origin.x + index % CHUNK_SIZE, origin.y + index / CHUNK_SIZE);
                    if window.contains(point) {
                        footprint += usize::from(tile.terrain == Terrain::Floor);
                        if tile.terrain == Terrain::Floor
                            && world.building_id_at(point) == Some(point)
                        {
                            doors += usize::from(
                                tile.feature == Some(Feature::Door)
                                    || has_anchored_grade_door(&world, point),
                            );
                        }
                    }
                }
            }
        }
        assert!(doors > 0 && footprint > doors);
        assert_eq!(measured.entrances, doors);
        assert_eq!(measured.footprint_m2, footprint);
    }
}
