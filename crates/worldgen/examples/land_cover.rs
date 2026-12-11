//! Stratified 30 m land cover and downstream channel checks.
//!
//! Run `cargo run --release --locked -p worldgen --example land_cover`
//! or append seeds, `--samples N`, and an optional `--version V` after `--`. CSV counts use the whole
//! regional rectangle, including water. The 600 m blocks only assign strata.
//! Blocks intersecting tract masks or estate envelopes form their own strata. Settlement
//! strata then use the atlas at the block center. Other blocks use a rural
//! building entrance, an intersecting lake envelope, or the residual frame.
//! Every 30 m pixel belongs to one stratum and has equal inclusion probability
//! within it. Draw pixels without replacement and count all 900 projected tiles
//! in each draw. Observed area is the sum over sampled pixels. The reported SE
//! is one finite-population sampling standard
//! error. It measures neither uncertainty about class definitions nor variation
//! between seeds. A zero observed rare class is not proof of absence.
//!
//! Hard surface means floor, pavement, road, or bridge tiles. The developed
//! intensity bins use the USGS NLCD cut points (20%, 50%, 80%):
//! https://edcintl.cr.usgs.gov/downloads/sciweb1/shared/mrlc/metadata/landcover.html
//! This diagnostic does not reproduce remote sensing or its classification.
//! The conservative developed-open proxy requires <20% hard surface, at least
//! half dry grass, and >=9 m² of building footprint or >=45 m² of explicitly
//! managed public-court, civic, residential fringe, estate, or tract lawn in the same pixel.
//! Use `--civic-pairs` to census the same pixels before and after civic siting.
//! `--fringe-pairs` measures paired changes on the receiving parcels and former
//! house footprints. Set `--samples` above the population for an exact census.
//! `--compact-pairs` uses the same parcels and former plots to compare v17 and v18.
//! `--estate-pairs` is an exact v19/v20 census of all estate-touched pixels.
//! Its CSV includes paired square metres and developed-class transitions by band.
//! `--tract-pairs` and `--urban-pairs` census recipient and former-lot pixels
//! exactly across the v20/v21 and v21/v22 changes, respectively.
//! `--dense-pairs` compares upgraded v23 sites and their newly vacated homes to v22.
//! Developed categories exclude the unclassified remainder below 20%.
//! Road-only intensity isolates pixels with road and bridge tiles as their
//! only hard surfaces, including qualifying roads in the countryside.
//!
//! Channel checks visit every integer y on every directed segment, with one
//! nearest-centerline pixel per row and endpoints counted on both segments.
//! The fully projected surface is checked every 64 rows, at endpoints and at
//! lake transitions. Lake footprint overlap counts segment rows, including
//! endpoint caps, and is not a measure of unique flooded area.
//! The atlas exposes nonlake channel bed elevations but lake surface elevation.
//! Transitions between those heights are reported separately from river steps.

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    io::{self, Write},
};

use worldgen::{
    ChunkCoord, CivicTile, CourtTile, FringeTile, Point, Terrain,
    region::{
        LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas,
        RiverSegment, SettlementKind,
    },
    regional::{
        CIVIC_REGION_GENERATOR_VERSION, COMPACT_REGION_GENERATOR_VERSION, EstateTile,
        FRINGE_REGION_GENERATOR_VERSION, RegionalWorld, TractTile, WALKUP_REGION_GENERATOR_VERSION,
    },
};

#[path = "land_cover/estate.rs"]
mod estate;
#[path = "land_cover/tract.rs"]
mod tract;

const SEEDS: [u64; 3] = [42, 731, 20_261_117];
const DEFAULT_DRAWS: u32 = 384;
const PIXEL: i32 = 30;
const BLOCK: i32 = 600;
const BLOCK_COLUMNS: i32 = REGION_WIDTH / BLOCK;
const BLOCK_ROWS: i32 = REGION_HEIGHT / BLOCK;
const PIXELS_WIDE: i32 = BLOCK / PIXEL;
const PIXELS_PER_BLOCK: u32 = (PIXELS_WIDE * PIXELS_WIDE) as u32;
const PIXEL_AREA: usize = (PIXEL * PIXEL) as usize;
const PIXEL_KM2: f64 = PIXEL_AREA as f64 / 1_000_000.0;
const LOW_THRESHOLD: usize = PIXEL_AREA / 5;
const MEDIUM_THRESHOLD: usize = PIXEL_AREA / 2;
const HIGH_THRESHOLD: usize = PIXEL_AREA * 4 / 5;
const PROJECTION_STEP: i32 = 64;

#[derive(Clone, Copy)]
enum Stratum {
    MetroCore,
    MetroSuburb,
    RegionalCenter,
    RegionalBelt,
    Town,
    Village,
    RuralSites,
    LakeEnvelope,
    Other,
    EstateSites,
    TractSites,
    UrbanDistricts,
}

impl Stratum {
    const NAMES: [&str; 12] = [
        "metro_core",
        "metro_suburb",
        "regional_center",
        "regional_belt",
        "town",
        "village",
        "rural_site_blocks",
        "lake_envelope",
        "other_blocks",
        "employment_estate_blocks",
        "settlement_tract_blocks",
        "urban_district_blocks",
    ];
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Block {
    x: i32,
    y: i32,
}

impl Block {
    fn at(point: Point) -> Self {
        Self {
            x: (point.x - REGION_MIN_X).div_euclid(BLOCK),
            y: (point.y - REGION_MIN_Y).div_euclid(BLOCK),
        }
    }

    fn origin(self) -> Point {
        Point::new(REGION_MIN_X + self.x * BLOCK, REGION_MIN_Y + self.y * BLOCK)
    }

    fn covering(min: Point, end: Point) -> impl Iterator<Item = Self> {
        let min = Self::at(min);
        let max = Self::at(Point::new(end.x - 1, end.y - 1));
        (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| Self { x, y }))
    }

    fn pixel(self, index: u32) -> Point {
        let origin = self.origin();
        let index = index as i32;
        Point::new(
            origin.x + index.rem_euclid(PIXELS_WIDE) * PIXEL,
            origin.y + index.div_euclid(PIXELS_WIDE) * PIXEL,
        )
    }
}

fn sample_frame(world: &RegionalWorld) -> [Vec<Block>; Stratum::NAMES.len()] {
    let atlas = world.atlas();
    let rural_sites: BTreeSet<_> = world
        .farmsteads()
        .iter()
        .flat_map(|farm| [farm.house, farm.shed])
        .chain(world.industrial_sites().iter().map(|site| site.id))
        .map(Block::at)
        .collect();
    let estate_blocks: BTreeSet<_> = world
        .employment_estates()
        .iter()
        .flat_map(|site| Block::covering(site.min, site.max))
        .collect();
    let tract_blocks: BTreeSet<_> = world
        .settlement_tracts()
        .iter()
        .flat_map(|site| {
            Block::covering(site.min, site.max).chain(
                site.parcels
                    .iter()
                    .flat_map(|parcel| parcel.donor_tiles())
                    .map(Block::at),
            )
        })
        .collect();
    let urban_blocks: BTreeSet<_> = world
        .urban_districts()
        .iter()
        .flat_map(|site| {
            Block::covering(site.min, site.max).chain(
                site.dwelling_relocations()
                    .flat_map(|relocation| relocation.donor_tiles())
                    .map(Block::at),
            )
        })
        .collect();
    let mut strata = std::array::from_fn(|_| Vec::new());
    for y in 0..BLOCK_ROWS {
        for x in 0..BLOCK_COLUMNS {
            let block = Block { x, y };
            let min = block.origin();
            let center = Point::new(min.x + BLOCK / 2, min.y + BLOCK / 2);
            let land = atlas.sample(center).expect("center inside survey frame");
            let stratum = if urban_blocks.contains(&block) {
                Stratum::UrbanDistricts
            } else if tract_blocks.contains(&block) {
                Stratum::TractSites
            } else if estate_blocks.contains(&block) {
                Stratum::EstateSites
            } else if let Some(settlement) = land.settlement {
                match (settlement.kind, land.land_use) {
                    (SettlementKind::Metro, LandUse::Urban) => Stratum::MetroCore,
                    (SettlementKind::Metro, _) => Stratum::MetroSuburb,
                    (SettlementKind::Regional, LandUse::Urban) => Stratum::RegionalCenter,
                    (SettlementKind::Regional, _) => Stratum::RegionalBelt,
                    (SettlementKind::Town, _) => Stratum::Town,
                    (SettlementKind::Village, _) => Stratum::Village,
                }
            } else if rural_sites.contains(&block) {
                Stratum::RuralSites
            } else if atlas.lakes().iter().any(|lake| {
                let (a, b) = lake.bounds();
                min.x < b.x && a.x < min.x + BLOCK && min.y < b.y && a.y < min.y + BLOCK
            }) {
                Stratum::LakeEnvelope
            } else {
                Stratum::Other
            };
            strata[stratum as usize].push(block);
        }
    }
    strata
}

struct Draws(u64);

impl Draws {
    fn below(&mut self, limit: u32) -> u32 {
        let bound = u64::from(limit);
        loop {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut bits = self.0;
            bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            bits ^= bits >> 31;
            if bits >= bound.wrapping_neg() % bound {
                return (bits % bound) as u32;
            }
        }
    }

    // Floyd sampling needs work proportional to the draw count, not frame size.
    fn indices(&mut self, population: u32, draws: u32) -> BTreeSet<u32> {
        let mut indices = BTreeSet::new();
        for last in population - draws.min(population)..population {
            let candidate = self.below(last + 1);
            if !indices.insert(candidate) {
                indices.insert(last);
            }
        }
        indices
    }
}

#[derive(Clone, Copy, Default)]
struct Pixel {
    hard: usize,
    floor: usize,
    pavement: usize,
    field: usize,
    forest: usize,
    water: usize,
    lawn: usize,
    grass: usize,
    dry_grass: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Intensity {
    Unclassified,
    Open,
    Low,
    Medium,
    High,
}

impl Pixel {
    fn built_context(self) -> bool {
        self.floor >= 9 || self.lawn >= 45
    }

    fn intensity(self) -> Intensity {
        match self.hard {
            HIGH_THRESHOLD.. => Intensity::High,
            MEDIUM_THRESHOLD.. => Intensity::Medium,
            LOW_THRESHOLD.. => Intensity::Low,
            _ if self.built_context() && self.dry_grass >= PIXEL_AREA / 2 => Intensity::Open,
            _ => Intensity::Unclassified,
        }
    }

    fn areas(self) -> [usize; METRICS.len()] {
        let category_area = |value| usize::from(value) * PIXEL_AREA;
        let intensity = self.intensity();
        [
            self.hard,
            self.floor,
            self.field,
            self.forest,
            self.water,
            self.lawn,
            category_area(intensity == Intensity::Open),
            category_area(intensity == Intensity::Low),
            category_area(intensity == Intensity::Medium),
            category_area(intensity == Intensity::High),
            category_area(matches!(
                intensity,
                Intensity::Low | Intensity::Medium | Intensity::High
            )),
            category_area(intensity != Intensity::Unclassified),
            category_area(self.hard >= LOW_THRESHOLD && self.floor == 0 && self.pavement == 0),
        ]
    }

    fn values(self) -> [f64; METRICS.len()] {
        self.areas().map(|area| area as f64 / PIXEL_AREA as f64)
    }
}

fn measure_pixel(world: &RegionalWorld, min: Point) -> Pixel {
    let end = Point::new(min.x + PIXEL - 1, min.y + PIXEL - 1);
    let first = min.chunk();
    let last = end.chunk();
    let inside =
        |point: Point| (min.x..=end.x).contains(&point.x) && (min.y..=end.y).contains(&point.y);
    let mut pixel = Pixel::default();
    let mut grass = Vec::with_capacity(PIXEL_AREA);
    let mut courts = BTreeSet::new();
    let mut civic_sites = BTreeSet::new();
    for cy in first.y..=last.y {
        for cx in first.x..=last.x {
            let coord = ChunkCoord::new(cx, cy);
            let chunk = world.chunk(coord);
            let fringe = world.fringe_sites_in_chunk(coord);
            let estates = world.employment_estates_in_chunk(coord);
            let tracts = world.settlement_tracts_in_chunk(coord);
            let districts = world.urban_districts_in_chunk(coord);
            let origin = coord.origin();
            for y in min.y.max(origin.y)..=end.y.min(origin.y + worldgen::CHUNK_SIZE - 1) {
                for x in min.x.max(origin.x)..=end.x.min(origin.x + worldgen::CHUNK_SIZE - 1) {
                    let point = Point::new(x, y);
                    let tile = chunk.tile(point).expect("point in projected chunk");
                    match tile.terrain {
                        Terrain::Floor => {
                            pixel.floor += 1;
                            pixel.hard += 1;
                        }
                        Terrain::Pavement => {
                            pixel.pavement += 1;
                            pixel.hard += 1;
                        }
                        Terrain::Road | Terrain::Bridge => pixel.hard += 1,
                        Terrain::Field => pixel.field += 1,
                        Terrain::Forest => pixel.forest += 1,
                        Terrain::Water => pixel.water += 1,
                        Terrain::Grass => {
                            grass.push(point);
                            if fringe
                                .iter()
                                .any(|site| site.tile(point) == Some(FringeTile::Lawn))
                                || estates
                                    .iter()
                                    .any(|site| site.tile(point) == Some(EstateTile::Lawn))
                                || tracts
                                    .iter()
                                    .any(|site| site.tile(point) == Some(TractTile::Lawn))
                                || districts
                                    .iter()
                                    .any(|site| site.tile(point) == Some(TractTile::Lawn))
                            {
                                pixel.lawn += 1;
                            }
                        }
                        Terrain::Sand | Terrain::Rock => {}
                    }
                }
            }
            for court in world.courts_in_chunk(coord) {
                if courts.insert(court.id) {
                    pixel.lawn += court
                        .tiles()
                        .filter(|&(point, role)| inside(point) && role == CourtTile::Lawn)
                        .count();
                }
            }
            for site in world.civic_sites_in_chunk(coord) {
                if civic_sites.insert(site.id) {
                    pixel.lawn += site
                        .tiles()
                        .filter(|&(point, role)| inside(point) && role == CivicTile::Lawn)
                        .count();
                }
            }
        }
    }
    pixel.grass = grass.len();
    if pixel.hard < LOW_THRESHOLD && pixel.built_context() && pixel.grass >= PIXEL_AREA / 2 {
        pixel.dry_grass = grass
            .into_iter()
            .filter(|&point| world.atlas().is_dry_ground(point))
            .count();
    }
    pixel
}

const METRICS: [&str; 13] = [
    "hard_surface",
    "building_footprint",
    "cultivated_field_tiles",
    "forest_tiles",
    "exposed_water_tiles",
    "managed_lawn_tiles",
    "developed_open_proxy",
    "low_intensity_20_to_50",
    "medium_intensity_50_to_80",
    "high_intensity_80_to_100",
    "intensity_at_least_20",
    "developed_proxy_total",
    "road_only_intensity_at_least_20",
];

#[derive(Clone, Copy, Default)]
struct Moments {
    sum: f64,
    squared: f64,
}

impl Moments {
    fn observe(&mut self, value: f64) {
        self.sum += value;
        self.squared += value * value;
    }

    fn estimate(self, n: u32, population: u32) -> Estimate {
        let mean = self.sum / f64::from(n);
        let variance = if n == population {
            0.0
        } else {
            let sample_variance = (self.squared - self.sum * mean).max(0.0) / f64::from(n - 1);
            sample_variance * (1.0 - f64::from(n) / f64::from(population)) / f64::from(n)
        };
        let area = f64::from(population) * PIXEL_KM2;
        Estimate {
            observed: self.sum * PIXEL_KM2,
            area: mean * area,
            variance: variance * area.powi(2),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Estimate {
    observed: f64,
    area: f64,
    variance: f64,
}

impl Estimate {
    fn add(&mut self, other: Self) {
        self.observed += other.observed;
        self.area += other.area;
        self.variance += other.variance;
    }
}

fn land_cover(
    out: &mut impl Write,
    world: &RegionalWorld,
    samples: u32,
    frame: &[Vec<Block>],
) -> io::Result<()> {
    let mut totals = [Estimate::default(); METRICS.len()];
    let mut count = 0;
    let mut population_count = 0;
    for (index, blocks) in frame.iter().enumerate() {
        let population = blocks.len() as u32 * PIXELS_PER_BLOCK;
        if population == 0 {
            continue;
        }
        let mut rng = Draws(world.seed() ^ 0xbe23_5047_aea1_c811 ^ (index as u64).rotate_left(43));
        let mut moments = [Moments::default(); METRICS.len()];
        let sample = rng.indices(population, samples);
        let n = sample.len() as u32;
        for rank in sample {
            let position =
                blocks[(rank / PIXELS_PER_BLOCK) as usize].pixel(rank % PIXELS_PER_BLOCK);
            let values = measure_pixel(world, position).values();
            for (moment, value) in moments.iter_mut().zip(values) {
                moment.observe(value);
            }
        }
        count += n;
        population_count += population;
        for ((metric, moment), total) in METRICS.into_iter().zip(moments).zip(&mut totals) {
            let estimate = moment.estimate(n, population);
            total.add(estimate);
            land_row(
                out,
                world,
                Stratum::NAMES[index],
                metric,
                population,
                n,
                estimate,
            )?;
        }
    }
    for (metric, estimate) in METRICS.into_iter().zip(totals) {
        land_row(
            out,
            world,
            "whole_region",
            metric,
            population_count,
            count,
            estimate,
        )?;
    }
    Ok(())
}

fn land_row(
    out: &mut impl Write,
    world: &RegionalWorld,
    scope: &str,
    metric: &str,
    population: u32,
    draws: u32,
    estimate: Estimate,
) -> io::Result<()> {
    writeln!(
        out,
        "land,{},{},{scope},{metric},km2,{population},{draws},{:.6},{:.6},{:.6},{},,,,",
        world.seed(),
        world.version(),
        estimate.observed,
        estimate.area,
        estimate.variance.sqrt(),
        if population == 0 {
            String::new()
        } else {
            format!(
                "{:.6}",
                100.0 * estimate.area / (f64::from(population) * PIXEL_KM2)
            )
        },
    )
}

/// Measure both versions on every 30 m pixel touched by the civic catalogue.
/// A pixel that contains parts of two sites is counted once.
fn civic_pairs(out: &mut impl Write, seed: u64) -> Result<(), Box<dyn Error>> {
    let previous = RegionalWorld::with_version(seed, WALKUP_REGION_GENERATOR_VERSION)
        .ok_or_else(|| format!("No pre-civic region for seed {seed}"))?;
    let civic = RegionalWorld::with_version(seed, CIVIC_REGION_GENERATOR_VERSION)
        .ok_or_else(|| format!("No civic region for seed {seed}"))?;
    let origins: BTreeSet<_> = civic
        .civic_sites()
        .iter()
        .flat_map(|site| site.tiles())
        .map(|(point, _)| {
            Point::new(
                REGION_MIN_X + (point.x - REGION_MIN_X).div_euclid(PIXEL) * PIXEL,
                REGION_MIN_Y + (point.y - REGION_MIN_Y).div_euclid(PIXEL) * PIXEL,
            )
        })
        .collect();
    let count = u32::try_from(origins.len())?;
    for world in [&previous, &civic] {
        let mut totals = [0.0; METRICS.len()];
        for &origin in &origins {
            let pixel = measure_pixel(world, origin);
            for (total, observed) in totals.iter_mut().zip(pixel.values()) {
                *total += observed * PIXEL_KM2;
            }
        }
        for (metric, area) in METRICS.into_iter().zip(totals) {
            land_row(
                out,
                world,
                "civic_affected_pixels",
                metric,
                count,
                count,
                Estimate {
                    observed: area,
                    area,
                    variance: 0.0,
                },
            )?;
        }
    }
    Ok(())
}

fn rectangle_pixels(min: Point, end: Point) -> impl Iterator<Item = Point> {
    let x0 = (min.x - REGION_MIN_X).div_euclid(PIXEL);
    let x1 = (end.x - 1 - REGION_MIN_X).div_euclid(PIXEL);
    let y0 = (min.y - REGION_MIN_Y).div_euclid(PIXEL);
    let y1 = (end.y - 1 - REGION_MIN_Y).div_euclid(PIXEL);
    (y0..=y1).flat_map(move |y| {
        (x0..=x1).map(move |x| Point::new(REGION_MIN_X + x * PIXEL, REGION_MIN_Y + y * PIXEL))
    })
}

fn fringe_pairs(
    out: &mut impl Write,
    seed: u64,
    samples: u32,
    versions: (u32, u32),
) -> Result<(), Box<dyn Error>> {
    let old = RegionalWorld::with_version(seed, versions.0).ok_or("Missing baseline region")?;
    let new = RegionalWorld::with_version(seed, versions.1).ok_or("Missing candidate region")?;
    let mut receiving = BTreeSet::new();
    let mut former = BTreeSet::new();
    for site in new.fringe_sites() {
        receiving.extend(rectangle_pixels(site.min, site.max));
        let (min, end) = site.donor_bounds();
        former.extend(rectangle_pixels(min, end));
    }
    // Shared pixels belong to the receiving stratum once. They still include
    // all 900 tiles from both versions, including any vacated building.
    former.retain(|point| !receiving.contains(point));
    let mut combined = [Estimate::default(); METRICS.len()];
    let mut total_population = 0;
    let mut total_sample = 0;
    let mut rng = Draws(seed ^ 0x412d_7acb_d018_2e39);
    for (scope, frame) in [("receiving_parcels", receiving), ("former_plots", former)] {
        let frame: Vec<_> = frame.into_iter().collect();
        let population = u32::try_from(frame.len())?;
        let n = population.min(samples);
        if n == 0 {
            continue;
        }
        let mut moments = [[Moments::default(); METRICS.len()]; 3];
        for index in rng.indices(population, n) {
            let point = frame[index as usize];
            let before = measure_pixel(&old, point).values();
            let after = measure_pixel(&new, point).values();
            for metric in 0..METRICS.len() {
                moments[0][metric].observe(before[metric]);
                moments[1][metric].observe(after[metric]);
                moments[2][metric].observe(after[metric] - before[metric]);
            }
        }
        for (i, series) in moments.into_iter().enumerate() {
            let measured = if i == 0 { &old } else { &new };
            let label = if i == 2 {
                format!("{scope}_paired_change")
            } else {
                scope.to_owned()
            };
            for (k, moment) in series.into_iter().enumerate() {
                let estimate = moment.estimate(n, population);
                if i == 2 {
                    combined[k].add(estimate);
                }
                land_row(out, measured, &label, METRICS[k], population, n, estimate)?;
            }
        }
        total_population += population;
        total_sample += n;
    }
    for (metric, estimate) in METRICS.into_iter().zip(combined) {
        land_row(
            out,
            &new,
            "all_fringe_paired_change",
            metric,
            total_population,
            total_sample,
            estimate,
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct Channels {
    segments: u64,
    headwaters: u64,
    lake_headwaters: u64,
    south_outlets: u64,
    unmatched_endpoints: u64,
    invalid_direction: u64,
    centerline_rows: u64,
    missing_water_rows: u64,
    projected_checks: u64,
    missing_projected_water: u64,
    nonlake_rises: u64,
    nonlake_falls: u64,
    nonlake_level: u64,
    max_nonlake_rise_m: u64,
    min_nonlake_height_m: Option<u16>,
    max_nonlake_height_m: u16,
    lake_entries: u64,
    rising_lake_entries: u64,
    max_lake_entry_rise_m: u64,
    lake_exits: u64,
    rising_lake_exits: u64,
    max_lake_exit_drop_m: u64,
    lake_centerline_rows: u64,
    lake_footprint_rows: u64,
    lake_footprint_segments: u64,
    lake_level_mismatches: u64,
    lake_shore_rows: u64,
    invalid_lake_shore_rows: u64,
    transitions: Vec<LakeTransition>,
}

struct LakeTransition {
    segment: usize,
    point: Point,
    entering: bool,
    previous_m: u16,
    current_m: u16,
}

impl Channels {
    fn audit(world: &RegionalWorld) -> Self {
        let atlas = world.atlas();
        let starts: BTreeSet<_> = atlas.rivers().iter().map(|segment| segment.from).collect();
        let ends: BTreeSet<_> = atlas.rivers().iter().map(|segment| segment.to).collect();
        let south_edge = REGION_MIN_Y + REGION_HEIGHT - 1;
        let mut south_outlets = 0;
        let mut unmatched_endpoints = 0;
        for point in ends.difference(&starts) {
            if point.y == south_edge {
                south_outlets += 1;
            } else {
                unmatched_endpoints += 1;
            }
        }
        let mut result = Self {
            segments: atlas.rivers().len() as u64,
            headwaters: starts.difference(&ends).count() as u64,
            lake_headwaters: starts
                .difference(&ends)
                .filter(|&&point| atlas.is_lake(point))
                .count() as u64,
            south_outlets,
            unmatched_endpoints,
            ..Self::default()
        };
        for (index, &segment) in atlas.rivers().iter().enumerate() {
            if segment.from.y >= segment.to.y {
                result.invalid_direction += 1;
                continue;
            }
            result.audit_segment(world, index, segment);
            let lake_rows = lake_footprint_rows(atlas, segment);
            result.lake_footprint_rows += lake_rows;
            result.lake_footprint_segments += u64::from(lake_rows > 0);
        }
        for lake in atlas.lakes() {
            let (min, max) = lake.bounds();
            for y in min.y..max.y {
                if let Some(x) = lake.shoreline_x(y) {
                    result.lake_shore_rows += 1;
                    let is_level_water = |point| {
                        atlas.sample(point).is_some_and(|sample| {
                            sample.water && sample.elevation_m == lake.surface_elevation_m
                        })
                    };
                    if lake.contains(Point::new(x - 1, y))
                        || !lake.contains(Point::new(x, y))
                        || !is_level_water(Point::new(x, y))
                        || !is_level_water(Point::new(max.x - 1, y))
                    {
                        result.invalid_lake_shore_rows += 1;
                    }
                }
            }
        }
        result
    }

    fn audit_segment(&mut self, world: &RegionalWorld, index: usize, segment: RiverSegment) {
        let mut previous = None;
        for y in segment.from.y..=segment.to.y {
            let point = Point::new(center_x(segment, y), y);
            self.centerline_rows += 1;
            let atlas = world.atlas();
            let Some(sample) = atlas.sample(point).filter(|sample| sample.water) else {
                self.missing_water_rows += 1;
                previous = None;
                continue;
            };
            let in_lake = atlas.lake_at(point);
            let level = sample.elevation_m;
            if let Some(lake) = in_lake {
                self.lake_centerline_rows += 1;
                self.lake_level_mismatches += u64::from(level != lake.surface_elevation_m);
            } else {
                self.min_nonlake_height_m =
                    Some(self.min_nonlake_height_m.unwrap_or(level).min(level));
                self.max_nonlake_height_m = self.max_nonlake_height_m.max(level);
            }
            let lake = in_lake.is_some();
            let transition = previous.is_some_and(|(previous_lake, previous_level)| {
                self.observe_step(previous_lake, previous_level, lake, level);
                if previous_lake == lake {
                    return false;
                }
                self.transitions.push(LakeTransition {
                    segment: index,
                    point,
                    entering: lake,
                    previous_m: previous_level,
                    current_m: level,
                });
                true
            });
            if transition || y == segment.to.y || (y - segment.from.y) % PROJECTION_STEP == 0 {
                self.projected_checks += 1;
                self.missing_projected_water += u64::from(!matches!(
                    world.tile(point).terrain,
                    Terrain::Water | Terrain::Bridge
                ));
            }
            previous = Some((lake, level));
        }
    }

    fn observe_step(&mut self, was_lake: bool, prior: u16, in_lake: bool, level: u16) {
        match (was_lake, in_lake) {
            (false, false) if level > prior => {
                self.nonlake_rises += 1;
                self.max_nonlake_rise_m = self.max_nonlake_rise_m.max(u64::from(level - prior));
            }
            (false, false) if level < prior => self.nonlake_falls += 1,
            (false, false) => self.nonlake_level += 1,
            (false, true) => {
                self.lake_entries += 1;
                self.rising_lake_entries += u64::from(level > prior);
                self.max_lake_entry_rise_m = self
                    .max_lake_entry_rise_m
                    .max(u64::from(level.saturating_sub(prior)));
            }
            (true, false) => {
                self.lake_exits += 1;
                self.rising_lake_exits += u64::from(level > prior);
                self.max_lake_exit_drop_m = self
                    .max_lake_exit_drop_m
                    .max(u64::from(prior.saturating_sub(level)));
            }
            (true, true) => {}
        }
    }

    fn write(&self, out: &mut impl Write, world: &RegionalWorld) -> io::Result<()> {
        let counts = [
            ("segments", self.segments),
            ("headwaters", self.headwaters),
            ("lake_headwaters", self.lake_headwaters),
            ("south_outlets", self.south_outlets),
            ("unmatched_endpoints", self.unmatched_endpoints),
            ("invalid_direction", self.invalid_direction),
            ("centerline_rows", self.centerline_rows),
            ("missing_water_rows", self.missing_water_rows),
            ("projected_checks", self.projected_checks),
            ("missing_projected_water", self.missing_projected_water),
            ("nonlake_rises", self.nonlake_rises),
            ("nonlake_falls", self.nonlake_falls),
            ("nonlake_level_steps", self.nonlake_level),
            ("lake_entries", self.lake_entries),
            ("rising_lake_entries", self.rising_lake_entries),
            ("lake_exits", self.lake_exits),
            ("rising_lake_exits", self.rising_lake_exits),
            ("lake_centerline_rows", self.lake_centerline_rows),
            ("lake_footprint_rows", self.lake_footprint_rows),
            ("lake_footprint_segments", self.lake_footprint_segments),
            ("lake_level_mismatches", self.lake_level_mismatches),
            ("lake_shore_rows", self.lake_shore_rows),
            ("invalid_lake_shore_rows", self.invalid_lake_shore_rows),
        ];
        let heights = [
            (
                "min_nonlake_height",
                u64::from(self.min_nonlake_height_m.unwrap_or_default()),
            ),
            ("max_nonlake_height", u64::from(self.max_nonlake_height_m)),
            ("max_nonlake_rise", self.max_nonlake_rise_m),
            ("max_lake_entry_rise", self.max_lake_entry_rise_m),
            ("max_lake_exit_drop", self.max_lake_exit_drop_m),
        ];
        for (metric, value, unit) in counts
            .into_iter()
            .map(|(k, v)| (k, v, "count"))
            .chain(heights.into_iter().map(|(k, v)| (k, v, "m")))
        {
            writeln!(
                out,
                "channel,{},{},whole_region,{metric},{unit},,,{value},,,,,,,",
                world.seed(),
                world.version(),
            )?;
        }
        for transition in &self.transitions {
            let scope = transition.segment;
            let metric = if transition.entering { "entry" } else { "exit" };
            let delta = i32::from(transition.current_m) - i32::from(transition.previous_m);
            writeln!(
                out,
                "lake_transition,{},{},segment_{scope},{metric},m,,,{delta},,,,{},{},{},{}",
                world.seed(),
                world.version(),
                transition.point.x,
                transition.point.y,
                transition.previous_m,
                transition.current_m,
            )?;
        }
        Ok(())
    }
}

fn center_x(segment: RiverSegment, y: i32) -> i32 {
    let dx = i64::from(segment.to.x - segment.from.x);
    let dy = i64::from(segment.to.y - segment.from.y);
    let rise = i64::from(y.clamp(segment.from.y, segment.to.y) - segment.from.y);
    segment.from.x + ((dx * rise + dy / 2).div_euclid(dy)) as i32
}

fn lake_footprint_rows(atlas: &RegionAtlas, segment: RiverSegment) -> u64 {
    let radius = i32::from(segment.width_m.div_ceil(2));
    atlas
        .lakes()
        .iter()
        .map(|lake| {
            let (min, max) = lake.bounds();
            if segment.from.x.max(segment.to.x) + radius < min.x {
                return 0;
            }
            let first = min.y.max(segment.from.y - radius);
            let last = (max.y - 1).min(segment.to.y + radius);
            (first..=last)
                .filter(|&y| {
                    lake.shoreline_x(y).is_some_and(|shore| {
                        // The closest pixel on this wet half-row is at the channel
                        // axis clamped to the lake's shoreline and eastern edge.
                        let x = center_x(segment, y).clamp(shore, max.x - 1);
                        covers(segment, Point::new(x, y), radius)
                    })
                })
                .count() as u64
        })
        .sum()
}

fn covers(segment: RiverSegment, at: Point, radius: i32) -> bool {
    let dx = i64::from(segment.to.x - segment.from.x);
    let dy = i64::from(segment.to.y - segment.from.y);
    let px = i64::from(at.x - segment.from.x);
    let py = i64::from(at.y - segment.from.y);
    let projection = dx * px + dy * py;
    let length_sq = dx * dx + dy * dy;
    let radius_sq = i64::from(radius).pow(2);
    if projection <= 0 {
        px * px + py * py <= radius_sq
    } else if projection >= length_sq {
        (px - dx).pow(2) + (py - dy).pow(2) <= radius_sq
    } else {
        i128::from(dx * py - dy * px).pow(2) <= i128::from(radius_sq) * i128::from(length_sq)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = BTreeSet::new();
    let mut comparison = None;
    let mut version = None;
    let mut samples = DEFAULT_DRAWS;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        if matches!(
            argument.as_str(),
            "--civic-pairs"
                | "--fringe-pairs"
                | "--compact-pairs"
                | "--estate-pairs"
                | "--tract-pairs"
                | "--urban-pairs"
                | "--dense-pairs"
                | "--envelope-pairs"
                | "--envelope-sample"
        ) {
            if comparison
                .as_ref()
                .is_some_and(|previous| previous != &argument)
            {
                return Err("Select one paired survey".into());
            }
            comparison = Some(argument);
        } else if argument == "--version" {
            version = Some(
                args.next()
                    .ok_or("--version requires an integer")?
                    .parse::<u32>()?,
            );
        } else if argument == "--samples" {
            samples = args
                .next()
                .ok_or("--samples requires an integer")?
                .parse()?;
        } else {
            seeds.insert(argument.parse::<u64>()?);
        }
    }
    if samples < 2 {
        return Err("--samples must be at least 2 to estimate uncertainty".into());
    }
    if version.is_some() && comparison.is_some() {
        return Err("Paired surveys specify their own generator versions".into());
    }
    if seeds.is_empty() {
        seeds.extend(SEEDS);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    if comparison.as_deref() == Some("--estate-pairs") {
        estate::write_header(&mut out)?;
        for seed in seeds {
            estate::write_pair(&mut out, seed)?;
            out.flush()?;
        }
        return Ok(());
    }
    if let Some(mode @ ("--tract-pairs" | "--urban-pairs" | "--dense-pairs" | "--envelope-pairs")) =
        comparison.as_deref()
    {
        tract::write_header(&mut out)?;
        for seed in seeds {
            tract::write_pair(&mut out, seed, mode)?;
            out.flush()?;
        }
        return Ok(());
    }
    writeln!(
        out,
        concat!(
            "kind,seed,version,scope,metric,unit,population_pixels,sampled_pixels,observed,",
            "estimate,se,scope_share_percent,point_x,point_y,prior_height_m,height_m"
        )
    )?;
    for seed in seeds {
        match comparison.as_deref() {
            Some("--civic-pairs") => civic_pairs(&mut out, seed)?,
            Some("--envelope-sample") => {
                let version = worldgen::regional::FRINGE_ENVELOPE_REGION_GENERATOR_VERSION;
                let prior =
                    RegionalWorld::with_version(seed, version - 1).ok_or("Missing prior region")?;
                let next =
                    RegionalWorld::with_version(seed, version).ok_or("Missing fringe pilot")?;
                let frame = sample_frame(&prior);
                land_cover(&mut out, &prior, samples, &frame)?;
                land_cover(&mut out, &next, samples, &frame)?;
            }
            Some("--fringe-pairs") => fringe_pairs(
                &mut out,
                seed,
                samples,
                (
                    CIVIC_REGION_GENERATOR_VERSION,
                    FRINGE_REGION_GENERATOR_VERSION,
                ),
            )?,
            Some("--compact-pairs") => fringe_pairs(
                &mut out,
                seed,
                samples,
                (
                    FRINGE_REGION_GENERATOR_VERSION,
                    COMPACT_REGION_GENERATOR_VERSION,
                ),
            )?,
            _ => {
                let version = version.unwrap_or(worldgen::regional::REGION_GENERATOR_VERSION);
                let world = RegionalWorld::with_version(seed, version)
                    .ok_or_else(|| format!("No region for seed {seed} and version {version}"))?;
                land_cover(&mut out, &world, samples, &sample_frame(&world))?;
                Channels::audit(&world).write(&mut out, &world)?;
            }
        }
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_strata_draws_are_unique_reproducible_pixel_indices() {
        let first = Draws(731).indices(400, 80);
        assert_eq!(first, Draws(731).indices(400, 80));
        assert_eq!(first.len(), 80);
        assert!(first.iter().all(|index| *index < 400));
        assert_eq!(Draws(731).indices(12, 20), (0..12).collect());
        let block = Block {
            x: BLOCK_COLUMNS - 1,
            y: BLOCK_ROWS - 1,
        };
        let min = block.pixel(PIXELS_PER_BLOCK - 1);
        assert_eq!(
            min,
            Point::new(
                REGION_MIN_X + REGION_WIDTH - PIXEL,
                REGION_MIN_Y + REGION_HEIGHT - PIXEL
            )
        );
    }

    #[test]
    fn managed_or_built_grass_qualifies_before_twenty_percent() {
        let mut sample = Pixel {
            dry_grass: 700,
            hard: 179,
            ..Pixel::default()
        };
        assert_eq!(sample.intensity(), Intensity::Unclassified);
        sample.floor = 9;
        assert_eq!(sample.intensity(), Intensity::Open);
        for (hard, intensity) in [
            (180, Intensity::Low),
            (450, Intensity::Medium),
            (720, Intensity::High),
        ] {
            sample.hard = hard;
            assert_eq!(sample.intensity(), intensity);
        }
        sample.floor = 0;
        assert_eq!(sample.values()[METRICS.len() - 1], 1.0);
    }

    #[test]
    fn finite_population_variance_tends_to_zero_at_census() {
        let mut sample = Moments::default();
        sample.observe(0.0);
        sample.observe(1.0);
        let estimate = sample.estimate(2, 4);
        assert_eq!(estimate.area, 2.0 * PIXEL_KM2);
        assert_eq!(estimate.variance, (4.0 * PIXEL_KM2).powi(2) / 8.0);
        assert_eq!(sample.estimate(2, 2).variance, 0.0);
    }

    #[test]
    fn lake_overlap_checks_the_full_corridor_and_separates_height_datums() {
        let atlas = RegionAtlas::with_lakes(731);
        let lake = &atlas.lakes()[0];
        let (min, max) = lake.bounds();
        let y = (min.y + max.y) / 2;
        let x = lake.shoreline_x(y).unwrap();
        let segment = RiverSegment {
            from: Point::new(x - 8, y - 1),
            to: Point::new(x - 8, y + 1),
            width_m: 40,
        };
        assert!(!lake.contains(Point::new(x - 8, y)));
        assert!(lake_footprint_rows(&atlas, segment) >= 1);
        let mut channels = Channels::default();
        channels.observe_step(false, 158, true, 177);
        channels.observe_step(true, 177, false, 155);
        channels.observe_step(false, 155, false, 154);
        assert_eq!(channels.nonlake_falls, 1);
        assert_eq!(channels.nonlake_rises, 0);
        assert_eq!(channels.rising_lake_entries, 1);
        assert_eq!(channels.max_lake_entry_rise_m, 19);
        assert_eq!(channels.max_lake_exit_drop_m, 22);
    }
}
