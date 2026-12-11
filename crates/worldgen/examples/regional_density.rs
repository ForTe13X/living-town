//! Area-weighted building and dwelling estimates for the generated region.
//! `--dense-pair` measures v22/v23 with exact, per-dwelling donor relocations.
//! `--mix-pair` measures v23/v24 and the signed change on matched sample cells.
//! `--attached-pair` measures v24/v25, including the one-unit attached subset.
//! `--compact-row-pair` measures v25/v26, distinguishing homes that share an occupied
//! floor/ceiling from one-unit dwellings separated by a ground-to-roof party wall.
//! `--studio-pair` measures v26/v27 with an exact census of new studio buildings.
//! `--transfer-pair` censuses every donor and receiver once and samples the remaining stock.
//! `--structure` also reports declared housing units by number of units in their building.
//! Run `cargo run --release --locked -p worldgen --example regional_density`
//! or append `--` followed by seeds and optional `--cells N` (per stratum).
//! `--tract-pair` repeats the same settlement sample for v20 and v21 and
//! accounts for donor and receiver buildings entirely through exact catalogues.
//!
//! The frame contains every metre-aligned 250 m square with at least one tile
//! in a settlement catchment. A cell's center assigns its stratum. Any lots in
//! the sampled cell count by street entrance, including lots from another tier.
//! Non-farm lot generation requires the complete footprint to be inside its
//! catchment, so the complement has no settlement entrances. Farm parcels,
//! freestanding industry, civic sites, fringe housing, employment estate, and
//! settlement tract buildings are counted from complete catalogues. Vacated donor
//! plots leave the sampled frame's count.
//!
//! SplitMix64 ranks cells without replacement. Estimates use equal inclusion
//! probabilities within each stratum and finite-population standard errors.
//! Errors measure spatial sampling variation, not missing unit definitions or
//! generator changes. A zero error for an unsurveyed count cannot rule out rare
//! buildings in other cells. Each unprogrammed house contributes one assumed
//! dwelling and is reported separately. Apartments without unit records remain unknown.
//! Farm dwelling counts use the catalogue's one-farmhouse-per-site definition.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point,
    region::{
        REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, Settlement,
        SettlementKind,
    },
    regional::{
        ATTACHED_HOMES_REGION_GENERATOR_VERSION, COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        ESTATE_REGION_GENERATOR_VERSION, HOUSING_MIX_REGION_GENERATOR_VERSION, RegionalWorld,
        STUDIO_REGION_GENERATOR_VERSION, STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
        TRACT_REGION_GENERATOR_VERSION, URBAN_DENSITY_REGION_GENERATOR_VERSION,
        URBAN_LINK_REGION_GENERATOR_VERSION,
    },
};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20261117];
const PITCH: i32 = 250;
const COLUMNS: i32 = REGION_WIDTH / PITCH;
const ROWS: i32 = REGION_HEIGHT / PITCH;
const CELL_KM2: f64 = (PITCH * PITCH) as f64 / 1_000_000.0;
const SAMPLE_SIZE: usize = 48;
const SAMPLE_SALT: u64 = 0xc6b9_573a_ef15_a201;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Cell {
    column: i32,
    row: i32,
}

impl Cell {
    fn at(point: Point) -> Self {
        Self {
            column: (point.x - REGION_MIN_X).div_euclid(PITCH),
            row: (point.y - REGION_MIN_Y).div_euclid(PITCH),
        }
    }

    fn min(self) -> Point {
        Point::new(
            REGION_MIN_X + self.column * PITCH,
            REGION_MIN_Y + self.row * PITCH,
        )
    }

    fn end(self) -> Point {
        let min = self.min();
        Point::new(min.x + PITCH - 1, min.y + PITCH - 1)
    }

    fn center(self) -> Point {
        let min = self.min();
        Point::new(min.x + PITCH / 2, min.y + PITCH / 2)
    }

    fn intersects(self, site: Settlement) -> bool {
        let min = self.min();
        let end = self.end();
        let nearest = Point::new(
            site.center.x.clamp(min.x, end.x),
            site.center.y.clamp(min.y, end.y),
        );
        squared_distance(site.center, nearest) <= i64::from(site.radius).pow(2)
    }

    fn rank(self, seed: u64) -> u64 {
        let index = (self.row * COLUMNS + self.column) as u64;
        let mut bits = (seed ^ SAMPLE_SALT ^ index).wrapping_add(0x9e37_79b9_7f4a_7c15);
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bits ^ (bits >> 31)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stratum {
    MetroCore,
    MetroSuburb,
    RegionalCenter,
    RegionalBelt,
    Town,
    Village,
    CatchmentFringe,
}

impl Stratum {
    const ALL: [Self; 7] = [
        Self::MetroCore,
        Self::MetroSuburb,
        Self::RegionalCenter,
        Self::RegionalBelt,
        Self::Town,
        Self::Village,
        Self::CatchmentFringe,
    ];

    fn at(atlas: &RegionAtlas, cell: Cell) -> Self {
        let point = cell.center();
        let Some(site) = atlas.sample(point).and_then(|sample| sample.settlement) else {
            return Self::CatchmentFringe;
        };
        match site.kind {
            SettlementKind::Metro if is_core(point, site, 3) => Self::MetroCore,
            SettlementKind::Metro => Self::MetroSuburb,
            SettlementKind::Regional if is_core(point, site, 4) => Self::RegionalCenter,
            SettlementKind::Regional => Self::RegionalBelt,
            SettlementKind::Town => Self::Town,
            SettlementKind::Village => Self::Village,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::MetroCore => "metro_core",
            Self::MetroSuburb => "metro_suburb",
            Self::RegionalCenter => "regional_center",
            Self::RegionalBelt => "regional_belt",
            Self::Town => "town",
            Self::Village => "village",
            Self::CatchmentFringe => "catchment_fringe",
        }
    }
}

fn is_core(point: Point, site: Settlement, divisor: i32) -> bool {
    squared_distance(point, site.center) <= i64::from(site.radius / divisor).pow(2)
}

fn squared_distance(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

fn settle_frame(atlas: &RegionAtlas) -> [Vec<Cell>; Stratum::ALL.len()] {
    let mut cells = BTreeSet::new();
    for &site in atlas.settlements() {
        let min = Cell::at(Point::new(
            site.center.x - site.radius,
            site.center.y - site.radius,
        ));
        let max = Cell::at(Point::new(
            site.center.x + site.radius,
            site.center.y + site.radius,
        ));
        for row in min.row.max(0)..=max.row.min(ROWS - 1) {
            for column in min.column.max(0)..=max.column.min(COLUMNS - 1) {
                let cell = Cell { column, row };
                if cell.intersects(site) {
                    cells.insert(cell);
                }
            }
        }
    }
    let mut strata: [Vec<Cell>; Stratum::ALL.len()] = std::array::from_fn(|_| Vec::new());
    for cell in cells {
        strata[Stratum::at(atlas, cell) as usize].push(cell);
    }
    strata
}

#[derive(Clone, Copy)]
enum Metric {
    Buildings,
    Dwellings,
    DeclaredDwellings,
    FallbackHouses,
    UnresolvedApartments,
    Single,
    Duplex,
    ThreeFour,
    FiveNine,
    TenNineteen,
    TwentyFortyNine,
    FiftyPlus,
    AttachedSingle,
    Interlocking,
}

impl Metric {
    const ALL: [Self; 14] = [
        Self::Buildings,
        Self::Dwellings,
        Self::DeclaredDwellings,
        Self::FallbackHouses,
        Self::UnresolvedApartments,
        Self::Single,
        Self::Duplex,
        Self::ThreeFour,
        Self::FiveNine,
        Self::TenNineteen,
        Self::TwentyFortyNine,
        Self::FiftyPlus,
        Self::AttachedSingle,
        Self::Interlocking,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Buildings => "buildings",
            Self::Dwellings => "declared_plus_house_defaults",
            Self::DeclaredDwellings => "declared_dwellings",
            Self::FallbackHouses => "single_house_defaults",
            Self::UnresolvedApartments => "apartment_buildings_without_unit_records",
            Self::Single => "units_in_single_unit_buildings",
            Self::Duplex => "units_in_two_unit_buildings",
            Self::ThreeFour => "units_in_3_to_4_unit_buildings",
            Self::FiveNine => "units_in_5_to_9_unit_buildings",
            Self::TenNineteen => "units_in_10_to_19_unit_buildings",
            Self::TwentyFortyNine => "units_in_20_to_49_unit_buildings",
            Self::FiftyPlus => "units_in_50_plus_unit_buildings",
            Self::AttachedSingle => "one_unit_attached_subset",
            Self::Interlocking => "units_in_interlocking_pairs_subset",
        }
    }
}

type Counts = [i64; Metric::ALL.len()];

fn count_plan(counts: &mut Counts, plan: &BuildingPlan) {
    let declared = plan.dwellings.len() as i64;
    let default_house = i64::from(plan.kind == BuildingKind::House && declared == 0);
    counts[Metric::Buildings as usize] += 1;
    counts[Metric::DeclaredDwellings as usize] += declared;
    if declared > 0 {
        let band = match declared {
            1 => Metric::Single,
            2 => Metric::Duplex,
            3..=4 => Metric::ThreeFour,
            5..=9 => Metric::FiveNine,
            10..=19 => Metric::TenNineteen,
            20..=49 => Metric::TwentyFortyNine,
            _ => Metric::FiftyPlus,
        };
        counts[band as usize] += declared;
    }
    counts[Metric::Dwellings as usize] += declared + default_house;
    counts[Metric::FallbackHouses as usize] += default_house;
    counts[Metric::UnresolvedApartments as usize] +=
        i64::from(plan.kind == BuildingKind::Apartment && declared == 0);
}

fn census_cell(world: &RegionalWorld, cell: Cell, catalogue_doors: &BTreeSet<Point>) -> Counts {
    let min = cell.min().chunk();
    let max = cell.end().chunk();
    let mut seen = BTreeSet::new();
    let mut counts = Counts::default();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let chunk = ChunkCoord::new(x, y);
            for plan in world.buildings_in_chunk(chunk) {
                if plan.door.chunk() == chunk
                    && Cell::at(plan.door) == cell
                    && !catalogue_doors.contains(&plan.id)
                    && seen.insert(plan.id)
                {
                    count_plan(&mut counts, &plan);
                    if world.version() >= ATTACHED_HOMES_REGION_GENERATOR_VERSION
                        && plan.kind == BuildingKind::House
                        && let Some(bay) = world.attached_bay_at(plan.door)
                    {
                        assert_eq!(plan.dwellings.len(), 1);
                        if bay.compact && bay.rear_wall_offsets != [0, 0] {
                            // The adjacent ground and upper rights overlap horizontally.
                            // Each address contributes one home to this two-unit structure.
                            counts[Metric::Single as usize] -= 1;
                            counts[Metric::Duplex as usize] += 1;
                            counts[Metric::Interlocking as usize] += 1;
                        } else {
                            counts[Metric::AttachedSingle as usize] += 1;
                        }
                    }
                }
            }
        }
    }
    counts
}

#[derive(Clone, Copy, Default)]
struct Estimate {
    observed: i64,
    total: f64,
    variance: f64,
}

impl Estimate {
    fn exact(count: i64) -> Self {
        Self {
            observed: count,
            total: count as f64,
            variance: 0.0,
        }
    }

    fn sampling(draws: &[Counts], metric: Metric, population: usize) -> Self {
        if draws.is_empty() {
            return Self::default();
        }
        let index = metric as usize;
        let observed = draws.iter().map(|counts| counts[index]).sum::<i64>();
        if draws.len() == population {
            return Self::exact(observed);
        }
        let n = draws.len() as f64;
        let population = population as f64;
        let mean = observed as f64 / n;
        let sum_of_squares = draws
            .iter()
            .map(|counts| (counts[index] as f64 - mean).powi(2))
            .sum::<f64>();
        // With a 48-cell design a one-cell stratum is always a census.
        let sample_variance = sum_of_squares / (n - 1.0);
        Self {
            observed,
            total: population * mean,
            variance: population.powi(2) * (1.0 - n / population) * sample_variance / n,
        }
    }

    fn add(self, rhs: Self) -> Self {
        Self {
            observed: self.observed + rhs.observed,
            total: self.total + rhs.total,
            variance: self.variance + rhs.variance,
        }
    }
}

#[derive(Default)]
struct Census {
    frame_cells: usize,
    sampled_cells: usize,
    catalogued_farmsteads: usize,
    measures: [Estimate; Metric::ALL.len()],
}

impl Census {
    fn sample(
        seed: u64,
        mut cells: Vec<Cell>,
        sample_size: usize,
        counts: impl FnMut(Cell) -> Counts,
    ) -> Self {
        let frame_cells = cells.len();
        cells.sort_unstable_by_key(|&cell| cell.rank(seed));
        let draws = cells
            .into_iter()
            .take(sample_size)
            .map(counts)
            .collect::<Vec<_>>();
        Self {
            frame_cells,
            sampled_cells: draws.len(),
            catalogued_farmsteads: 0,
            measures: Metric::ALL.map(|metric| Estimate::sampling(&draws, metric, frame_cells)),
        }
    }

    fn farms(count: usize) -> Self {
        Self {
            catalogued_farmsteads: count,
            measures: Metric::ALL.map(|metric| {
                Estimate::exact(match metric {
                    Metric::Buildings => count as i64 * 2,
                    Metric::DeclaredDwellings | Metric::Dwellings | Metric::Single => count as i64,
                    _ => 0,
                })
            }),
            ..Self::default()
        }
    }

    fn nonresidential_buildings(count: usize) -> Self {
        Self {
            measures: Metric::ALL.map(|metric| {
                Estimate::exact(if matches!(metric, Metric::Buildings) {
                    count as i64
                } else {
                    0
                })
            }),
            ..Self::default()
        }
    }

    fn fringe_homes(count: usize) -> Self {
        Self {
            measures: Metric::ALL.map(|metric| {
                Estimate::exact(match metric {
                    Metric::Buildings
                    | Metric::Dwellings
                    | Metric::DeclaredDwellings
                    | Metric::Single => count as i64,
                    _ => 0,
                })
            }),
            ..Self::default()
        }
    }

    fn studios(capacities: impl Iterator<Item = u8>) -> Self {
        let mut counts = Counts::default();
        for units in capacities {
            assert!(matches!(units, 52 | 66));
            counts[Metric::Buildings as usize] += 1;
            for metric in [
                Metric::Dwellings,
                Metric::DeclaredDwellings,
                Metric::FiftyPlus,
            ] {
                counts[metric as usize] += i64::from(units);
            }
        }
        Self {
            measures: counts.map(Estimate::exact),
            ..Self::default()
        }
    }

    fn apartment_donors(units: impl Iterator<Item = u8>, sign: i64) -> Self {
        let mut counts = Counts::default();
        for n in units {
            assert!((5..=9).contains(&n));
            counts[Metric::Buildings as usize] += sign;
            for m in [
                Metric::Dwellings,
                Metric::DeclaredDwellings,
                Metric::FiveNine,
            ] {
                counts[m as usize] += sign * i64::from(n);
            }
        }
        Self {
            measures: counts.map(Estimate::exact),
            ..Self::default()
        }
    }
    fn plans(plans: &[BuildingPlan]) -> Self {
        let mut counts = Counts::default();
        for plan in plans {
            count_plan(&mut counts, plan);
        }
        Self {
            measures: counts.map(Estimate::exact),
            ..Self::default()
        }
    }

    fn add(&mut self, entry: &Self) {
        self.frame_cells += entry.frame_cells;
        self.sampled_cells += entry.sampled_cells;
        self.catalogued_farmsteads += entry.catalogued_farmsteads;
        for (current, &added) in self.measures.iter_mut().zip(&entry.measures) {
            *current = current.add(added);
        }
    }

    fn write(
        &self,
        output: &mut impl Write,
        world: &RegionalWorld,
        scope: &str,
        structure: bool,
    ) -> io::Result<()> {
        let area = self.frame_cells as f64 * CELL_KM2;
        let surveyed_area = self.sampled_cells as f64 * CELL_KM2;
        for metric in Metric::ALL {
            if !structure && metric as usize >= Metric::Single as usize {
                break;
            }
            if matches!(metric, Metric::AttachedSingle)
                && world.version() < ATTACHED_HOMES_REGION_GENERATOR_VERSION
            {
                continue;
            }
            if matches!(metric, Metric::Interlocking)
                && world.version() < COMPACT_ATTACHED_REGION_GENERATOR_VERSION
            {
                continue;
            }
            let estimate = self.measures[metric as usize];
            write!(
                output,
                "{},{},{},{},{},{area:.4},{},{surveyed_area:.4},{},{},{:.3},{:.3},",
                world.version(),
                world.seed(),
                scope,
                metric.name(),
                self.frame_cells,
                self.sampled_cells,
                self.catalogued_farmsteads,
                estimate.observed,
                estimate.total,
                estimate.variance.sqrt(),
            )?;
            if self.frame_cells != 0 {
                write!(output, "{:.6}", estimate.total / area)?;
            }
            writeln!(output)?;
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut seeds = Vec::new();
    let mut sample_size = SAMPLE_SIZE;
    let mut pair_versions = None;
    let mut structure = false;
    while let Some(arg) = args.next() {
        if arg == "--structure" {
            structure = true;
        } else if arg == "--cells" {
            sample_size = args
                .next()
                .ok_or("--cells requires a sample size")?
                .parse()?;
            if sample_size < 2 {
                return Err("--cells must be at least 2 to estimate sampling error".into());
            }
        } else if matches!(
            arg.as_str(),
            "--tract-pair"
                | "--urban-pair"
                | "--dense-pair"
                | "--mix-pair"
                | "--attached-pair"
                | "--compact-row-pair"
                | "--studio-pair"
                | "--transfer-pair"
        ) {
            let versions = match arg.as_str() {
                "--tract-pair" => (
                    ESTATE_REGION_GENERATOR_VERSION,
                    TRACT_REGION_GENERATOR_VERSION,
                ),
                "--urban-pair" => (
                    TRACT_REGION_GENERATOR_VERSION,
                    URBAN_LINK_REGION_GENERATOR_VERSION,
                ),
                "--mix-pair" => (
                    URBAN_DENSITY_REGION_GENERATOR_VERSION,
                    HOUSING_MIX_REGION_GENERATOR_VERSION,
                ),
                "--attached-pair" => (
                    HOUSING_MIX_REGION_GENERATOR_VERSION,
                    ATTACHED_HOMES_REGION_GENERATOR_VERSION,
                ),
                "--transfer-pair" => (
                    STUDIO_REGION_GENERATOR_VERSION,
                    STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
                ),
                "--studio-pair" => (
                    COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
                    STUDIO_REGION_GENERATOR_VERSION,
                ),
                "--compact-row-pair" => (
                    ATTACHED_HOMES_REGION_GENERATOR_VERSION,
                    COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
                ),
                _ => (
                    URBAN_LINK_REGION_GENERATOR_VERSION,
                    URBAN_DENSITY_REGION_GENERATOR_VERSION,
                ),
            };
            if pair_versions.replace(versions).is_some() {
                return Err("select one version pair".into());
            }
        } else {
            seeds.push(arg.parse::<u64>()?);
        }
    }
    let seeds = if seeds.is_empty() {
        &DEFAULT_SEEDS
    } else {
        seeds.as_slice()
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    writeln!(
        output,
        "generator_version,seed,scope,measure,frame_cells,frame_km2,sampled_cells,sampled_km2,catalogued_farmsteads,observed,estimate,standard_error,estimate_per_frame_km2"
    )?;
    for &seed in seeds {
        if let Some((before, after)) = pair_versions {
            let old = RegionalWorld::with_version(seed, before).ok_or("Missing baseline region")?;
            let new = RegionalWorld::with_version(seed, after).ok_or("Missing candidate region")?;
            let donor_ids: BTreeSet<_> = if after == TRACT_REGION_GENERATOR_VERSION {
                new.settlement_tracts()
                    .iter()
                    .flat_map(|s| s.parcels.iter().filter_map(|p| p.donor))
                    .collect()
            } else {
                let old_donors: BTreeSet<_> = old
                    .urban_districts()
                    .iter()
                    .flat_map(|s| s.dwelling_relocations().map(|r| r.donor))
                    .collect();
                new.urban_districts()
                    .iter()
                    .flat_map(|s| s.dwelling_relocations().map(|r| r.donor))
                    .filter(|id| !old_donors.contains(id))
                    .collect()
            };
            let donors = donor_ids
                .into_iter()
                .map(|id| {
                    old.buildings_in_chunk(id.chunk())
                        .into_iter()
                        .find(|plan| plan.id == id)
                        .ok_or_else(|| format!("Missing old donor {id:?} for seed {seed}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut transfers = BTreeMap::new();
            if after >= STUDIO_TRANSFER_REGION_GENERATOR_VERSION {
                new.resolve_studio_wards(std::thread::available_parallelism()?.get().min(12));
                for d in new.studio_transfers().flat_map(|t| &t.donors) {
                    if transfers.insert(d.door, d.units).is_some() {
                        return Err(format!("Duplicate transfer donor {:?}", d.door).into());
                    }
                }
            }
            survey(
                &mut output,
                &old,
                &donors,
                &transfers,
                sample_size,
                structure,
            )?;
            survey(
                &mut output,
                &new,
                &[],
                &BTreeMap::new(),
                sample_size,
                structure,
            )?;
            if after >= HOUSING_MIX_REGION_GENERATOR_VERSION {
                mix_change(&mut output, &old, &new, sample_size, structure)?;
            }
        } else {
            let world = RegionalWorld::new(seed)
                .ok_or_else(|| format!("could not generate region for seed {seed}"))?;
            survey(
                &mut output,
                &world,
                &[],
                &BTreeMap::new(),
                sample_size,
                structure,
            )?;
        }
        output.flush()?;
    }
    Ok(())
}

/// The v24 and v25 programs can change only ordinary settlement lots. Exact catalogues cancel
/// spatially in each matched cell; the unsampled region outside the frame is unchanged.
fn mix_change(
    output: &mut impl Write,
    before: &RegionalWorld,
    after: &RegionalWorld,
    sample_size: usize,
    structure: bool,
) -> io::Result<()> {
    let new_studios = after.studio_buildings();
    let mut studio_doors: BTreeSet<_> = new_studios.iter().map(|b| b.site.entrance).collect();
    let previous: BTreeSet<_> = before
        .studio_buildings()
        .iter()
        .map(|b| b.site.entrance)
        .collect();
    let donors: Vec<_> = after
        .studio_transfers()
        .flat_map(|t| t.donors.iter().map(|d| (d.door, d.units)))
        .collect();
    studio_doors.extend(donors.iter().map(|&(p, _)| p));
    let mut total = Census::default();
    for (stratum, cells) in Stratum::ALL.into_iter().zip(settle_frame(before.atlas())) {
        let mut delta = Census::sample(before.seed(), cells, sample_size, |cell| {
            let a = census_cell(before, cell, &studio_doors);
            let b = census_cell(after, cell, &studio_doors);
            std::array::from_fn(|i| b[i] - a[i])
        });
        delta.add(&Census::studios(
            new_studios
                .iter()
                .filter(|s| {
                    !previous.contains(&s.site.entrance)
                        && Stratum::at(after.atlas(), Cell::at(s.site.entrance)) == stratum
                })
                .map(|s| s.site.units),
        ));
        delta.add(&Census::apartment_donors(
            donors
                .iter()
                .filter(|(p, _)| Stratum::at(before.atlas(), Cell::at(*p)) == stratum)
                .map(|&(_, u)| u),
            -1,
        ));
        delta.write(
            output,
            after,
            &format!("paired_change_{}", stratum.name()),
            structure,
        )?;
        total.add(&delta);
    }
    total.frame_cells = (COLUMNS * ROWS) as usize;
    total.write(output, after, "paired_change_region_total", structure)
}

fn survey(
    output: &mut impl Write,
    world: &RegionalWorld,
    donors: &[BuildingPlan],
    transfer_donors: &BTreeMap<Point, u8>,
    sample_size: usize,
    structure: bool,
) -> Result<(), Box<dyn Error>> {
    let seed = world.seed();
    let mut catalogue_doors: BTreeSet<_> = world
        .farmsteads()
        .iter()
        .flat_map(|site| [site.house, site.shed])
        .chain(world.industrial_sites().iter().map(|site| site.id))
        .chain(world.civic_sites().iter().map(|site| site.id))
        .chain(world.fringe_sites().iter().map(|site| site.id))
        .collect();
    catalogue_doors.extend(transfer_donors.keys().copied());
    for studio in world.studio_buildings() {
        if !catalogue_doors.insert(studio.site.entrance) {
            return Err(format!(
                "Duplicate studio building {:?} for seed {seed}",
                studio.site.entrance
            )
            .into());
        }
    }
    let mut estate_buildings = 0;
    for estate in world.employment_estates() {
        for building in estate.buildings {
            let plan = building.plan();
            if !catalogue_doors.insert(plan.id) {
                return Err(
                    format!("Duplicate estate building at {:?} for seed {seed}", plan.id).into(),
                );
            }
            if !plan.dwellings.is_empty()
                || matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment)
            {
                return Err(format!(
                    "Residential estate building at {:?} for seed {seed}",
                    plan.id
                )
                .into());
            }
            estate_buildings += 1;
        }
    }
    let tract_plans: Vec<_> = world
        .settlement_tracts()
        .iter()
        .flat_map(|tract| tract.parcels.iter().filter_map(|parcel| parcel.plan()))
        .collect();
    let urban_plans: Vec<_> = world
        .urban_districts()
        .iter()
        .flat_map(|s| s.parcels.iter().filter_map(|p| p.plan()))
        .collect();
    for plan in donors.iter().chain(&tract_plans).chain(&urban_plans) {
        if !catalogue_doors.insert(plan.id) {
            return Err(format!("Duplicate tract plan {:?} for seed {seed}", plan.id).into());
        }
    }
    let mut total = Census::default();
    for (stratum, cells) in Stratum::ALL.into_iter().zip(settle_frame(world.atlas())) {
        let census = Census::sample(seed, cells, sample_size, |cell| {
            census_cell(world, cell, &catalogue_doors)
        });
        census.write(output, world, stratum.name(), structure)?;
        total.add(&census);
    }
    total.write(output, world, "settlement_frame", structure)?;
    let catalogue = Census::farms(world.farmsteads().len());
    catalogue.write(output, world, "exact_farm_catalogue", structure)?;
    total.add(&catalogue);
    let industry = Census::nonresidential_buildings(world.industrial_sites().len());
    industry.write(output, world, "exact_industry_catalogue", structure)?;
    total.add(&industry);
    let civic = Census::nonresidential_buildings(world.civic_sites().len());
    civic.write(output, world, "exact_civic_catalogue", structure)?;
    total.add(&civic);
    let fringe = Census::fringe_homes(world.fringe_sites().len());
    fringe.write(output, world, "exact_fringe_homes", structure)?;
    total.add(&fringe);
    let estate = Census::nonresidential_buildings(estate_buildings);
    estate.write(output, world, "exact_estate_buildings", structure)?;
    total.add(&estate);
    if !transfer_donors.is_empty() {
        let moved = Census::apartment_donors(transfer_donors.values().copied(), 1);
        moved.write(
            output,
            world,
            "exact_5_to_9_unit_transfer_donors",
            structure,
        )?;
        total.add(&moved);
    }
    if !donors.is_empty() {
        let donors = Census::plans(donors);
        let scope = match world.version() {
            URBAN_LINK_REGION_GENERATOR_VERSION => "exact_dense_donor_homes",
            TRACT_REGION_GENERATOR_VERSION => "exact_urban_donor_homes",
            _ => "exact_tract_donor_homes",
        };
        donors.write(output, world, scope, structure)?;
        total.add(&donors);
    }
    if world.version() >= TRACT_REGION_GENERATOR_VERSION {
        let tracts = Census::plans(&tract_plans);
        tracts.write(output, world, "exact_tract_buildings", structure)?;
        total.add(&tracts);
    }
    if world.version() >= URBAN_LINK_REGION_GENERATOR_VERSION {
        let urban = Census::plans(&urban_plans);
        urban.write(output, world, "exact_urban_district_buildings", structure)?;
        total.add(&urban);
    }
    if world.version() >= STUDIO_REGION_GENERATOR_VERSION {
        let studios = Census::studios(world.studio_buildings().iter().map(|b| b.site.units));
        studios.write(output, world, "exact_studio_buildings", structure)?;
        total.add(&studios);
    }
    total.frame_cells = (COLUMNS * ROWS) as usize;
    total.write(output, world, "region_total", structure)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catchment_corner_is_counted_even_when_cell_center_is_outside() {
        let corner = Point::new(-PITCH, -PITCH);
        let cell = Cell::at(corner);
        let mut site = Settlement {
            id: 1,
            center: Point::new(20, 20),
            kind: SettlementKind::Village,
            radius: 30,
        };
        assert_eq!(cell.min(), corner);
        assert_eq!(cell.end(), Point::new(-1, -1));
        assert!(squared_distance(cell.center(), site.center) > i64::from(site.radius).pow(2));
        assert!(cell.intersects(site));
        assert_ne!(Cell::at(Point::new(0, -1)), cell);
        site.radius = 29;
        assert!(!cell.intersects(site));
    }

    #[test]
    fn finite_population_and_exact_catalogue_have_distinct_variance() {
        let mut draws = [Counts::default(); 2];
        draws[0][Metric::Buildings as usize] = 10;
        draws[1][Metric::Buildings as usize] = 20;
        let surveyed = Estimate::sampling(&draws, Metric::Buildings, 4);
        assert_eq!(surveyed.observed, 30);
        assert_eq!(surveyed.total, 60.0);
        assert_eq!(surveyed.variance, 200.0);
        let complete = Estimate::sampling(&draws, Metric::Buildings, 2);
        assert_eq!(complete.total, 30.0);
        assert_eq!(complete.variance, 0.0);
        let combined = surveyed.add(Census::farms(12).measures[Metric::Buildings as usize]);
        assert_eq!(combined.total, 84.0);
        assert_eq!(combined.variance, 200.0);
    }

    #[test]
    fn paired_cells_keep_signed_changes_and_their_sampling_variance() {
        let mut draws = [Counts::default(); 2];
        draws[0][Metric::Buildings as usize] = -8;
        draws[1][Metric::Buildings as usize] = 2;
        let delta = Estimate::sampling(&draws, Metric::Buildings, 4);
        assert_eq!(delta.observed, -6);
        assert_eq!(delta.total, -12.0);
        assert_eq!(delta.variance, 200.0);
        let unchanged = Estimate::sampling(&draws, Metric::Dwellings, 4);
        assert_eq!(unchanged.total, 0.0);
        assert_eq!(unchanged.variance, 0.0);
    }
}
