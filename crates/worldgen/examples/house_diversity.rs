//! Compare detached houses in the same v7 and v8 settlement windows.
//! Run `cargo run --release --locked -p worldgen --example house_diversity`
//! or append unsigned seeds after `--`.
//!
//! The four sampled tiers use district_inventory's 400 × 400 m windows.
//! Each house with a planned height of two counts by its entrance and assigned
//! settlement. Eligible houses exclude the reserved objective lot. In v8,
//! eligible records without a fitted family count as fallback. Floor coverage
//! and fingerprints use output plans with a realized upper floor. Timing fields
//! measure chunk building queries and selected plan expansion on this host.
//!
//! Occupied and typed-partition fingerprints preserve the whole stack after
//! removing XY translation, rotation, and reflection. Occupied cells include
//! walls and doors and omit openings. The partition also tracks openings and
//! the room role on every cell. An independent graph groups adjacent same-role
//! cells and preserves open connections, doors, the street entry, and stairs.
//! Furnishings and art never participate. A repeated record shares its exact
//! fingerprint with at least one other house in the same output row.

#[path = "house_diversity/geometry.rs"]
mod geometry;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    io::{self, Write},
    time::{Duration, Instant},
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, DetachedHouseFamily, Point,
    region::{RegionAtlas, SettlementKind},
    regional::RegionalWorld,
    storeys::plan_building,
};

use geometry::{UpperCoverage, signatures};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20261117];
const BASELINE: u32 = 7;
const CANDIDATE: u32 = 8;
const HALF_WINDOW: i32 = 200;
const WINDOW_COUNT: usize = 8;
const WINDOW_AREA: usize = (2 * HALF_WINDOW).pow(2) as usize;
const BEARINGS: [(i32, i32); WINDOW_COUNT] = [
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
    owner: u32,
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
        let first = self.min();
        let last = self.end();
        (first.x..=last.x).contains(&point.x) && (first.y..=last.y).contains(&point.y)
    }
}

#[derive(Clone, Copy)]
enum Tier {
    Suburb,
    Regional,
    Town,
    Village,
}

impl Tier {
    const ALL: [Self; 4] = [Self::Suburb, Self::Regional, Self::Town, Self::Village];

    const fn name(self) -> &'static str {
        match self {
            Self::Suburb => "metro_suburb",
            Self::Regional => "regional_center",
            Self::Town => "town_center",
            Self::Village => "village_center",
        }
    }

    fn windows(self, atlas: &RegionAtlas) -> Vec<Window> {
        let kind = match self {
            Self::Suburb => {
                let metro = atlas
                    .settlements()
                    .iter()
                    .find(|site| site.kind == SettlementKind::Metro)
                    .expect("survey has a metropolitan anchor");
                let radius = metro.radius * 2 / 3;
                return BEARINGS
                    .into_iter()
                    .map(|(x, y)| Window {
                        center: Point::new(
                            metro.center.x + radius * x / 1000,
                            metro.center.y + radius * y / 1000,
                        ),
                        owner: metro.id,
                    })
                    .collect();
            }
            Self::Regional => SettlementKind::Regional,
            Self::Town => SettlementKind::Town,
            Self::Village => SettlementKind::Village,
        };
        let mut candidates = atlas
            .settlements()
            .iter()
            .filter(|site| site.kind == kind)
            .collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|site| (site.center.y, site.center.x));
        (0..WINDOW_COUNT)
            .map(|i| {
                let site = candidates[(2 * i + 1) * candidates.len() / (2 * WINDOW_COUNT)];
                Window {
                    center: site.center,
                    owner: site.id,
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Cohort {
    All,
    CenterHall,
    SideHallWing,
    RearStair,
    Legacy,
    Fallback,
    Protected,
}

impl Cohort {
    const ALL: [Self; 7] = [
        Self::All,
        Self::CenterHall,
        Self::SideHallWing,
        Self::RearStair,
        Self::Legacy,
        Self::Fallback,
        Self::Protected,
    ];

    fn of(world: &RegionalWorld, building: &BuildingPlan) -> Self {
        match building.detached_family {
            Some(DetachedHouseFamily::CenterHall) => Self::CenterHall,
            Some(DetachedHouseFamily::SideHallWing) => Self::SideHallWing,
            Some(DetachedHouseFamily::RearStair) => Self::RearStair,
            None if world.first_outpost() == building.door => Self::Protected,
            None if world.version() == BASELINE => Self::Legacy,
            None => Self::Fallback,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::CenterHall => "center_hall",
            Self::SideHallWing => "side_hall_wing",
            Self::RearStair => "rear_stair",
            Self::Legacy => "archived_generic",
            Self::Fallback => "unfitted",
            Self::Protected => "protected_objective",
        }
    }
}

#[derive(Default)]
struct Frequency(BTreeMap<u128, usize>);

impl Frequency {
    fn observe(&mut self, key: u128) {
        *self.0.entry(key).or_default() += 1;
    }

    fn add(&mut self, other: &Self) {
        for (&key, &count) in &other.0 {
            *self.0.entry(key).or_default() += count;
        }
    }

    fn summary(&self) -> [usize; 4] {
        [
            self.0.len(),
            self.0.values().filter(|&&n| n == 1).count(),
            self.0.values().filter(|&&n| n > 1).sum(),
            self.0.values().copied().max().unwrap_or(0),
        ]
    }
}

#[derive(Default)]
struct Variety {
    observed: usize,
    with_stairs: usize,
    omitted_beyond_treads: Vec<usize>,
    ground_area: usize,
    upper_area: usize,
    upper_only_area: usize,
    partitions: Frequency,
    occupied: Frequency,
    portals: Frequency,
    plan_time: Duration,
}

impl Variety {
    fn add(&mut self, other: &Self) {
        self.observed += other.observed;
        self.with_stairs += other.with_stairs;
        self.omitted_beyond_treads
            .extend(&other.omitted_beyond_treads);
        self.ground_area += other.ground_area;
        self.upper_area += other.upper_area;
        self.upper_only_area += other.upper_only_area;
        self.partitions.add(&other.partitions);
        self.occupied.add(&other.occupied);
        self.portals.add(&other.portals);
        self.plan_time += other.plan_time;
    }
}

#[derive(Default)]
struct Report {
    windows: usize,
    chunk_queries: usize,
    query_time: Duration,
    shared_entrances: usize,
    cohorts: [Variety; Cohort::ALL.len()],
}

impl Report {
    fn add(&mut self, other: &Self) {
        self.windows += other.windows;
        self.chunk_queries += other.chunk_queries;
        self.query_time += other.query_time;
        self.shared_entrances += other.shared_entrances;
        for (totals, sample) in self.cohorts.iter_mut().zip(&other.cohorts) {
            totals.add(sample);
        }
    }

    fn count(&self, cohort: Cohort) -> usize {
        self.cohorts[cohort as usize].observed
    }

    fn observe(&mut self, world: &RegionalWorld, building: &BuildingPlan) {
        let cohort = Cohort::of(world, building);
        let started = Instant::now();
        let plan = plan_building(building);
        let elapsed = started.elapsed();
        let coverage = UpperCoverage::of(&plan);
        let keys = coverage
            .as_ref()
            .map(|_| signatures(&plan, &[building.door], false));
        let climbable = plan
            .stairs
            .iter()
            .any(|flight| flight.lower.level == 0 && flight.upper.level == 1);
        for cohort in [Cohort::All, cohort] {
            let observed = &mut self.cohorts[cohort as usize];
            observed.observed += 1;
            observed.plan_time += elapsed;
            if let (Some(coverage), Some(keys)) = (&coverage, &keys) {
                observed.with_stairs += usize::from(climbable);
                observed
                    .omitted_beyond_treads
                    .push(coverage.omitted_beyond_stair_treads);
                observed.ground_area += coverage.ground_tiles;
                observed.upper_area += coverage.upper_tiles;
                observed.upper_only_area += coverage.upper_only_tiles;
                observed.partitions.observe(keys.partition);
                observed.occupied.observe(keys.occupied);
                observed.portals.observe(keys.portal_graph);
            }
        }
    }

    fn rows(&self, out: &mut impl Write, row: Row) -> io::Result<()> {
        let cohorts = if row.window.is_some() {
            &Cohort::ALL[..1]
        } else {
            &Cohort::ALL[..]
        };
        for &cohort in cohorts {
            if cohort == Cohort::All || self.count(cohort) > 0 {
                self.write_row(out, row, cohort)?;
            }
        }
        Ok(())
    }

    fn write_row(&self, out: &mut impl Write, row: Row, cohort: Cohort) -> io::Result<()> {
        let seed = row.seed.map(|seed| seed.to_string()).unwrap_or_default();
        write!(
            out,
            "{},{version},{seed},{},{}",
            row.scope,
            row.tier,
            cohort.name(),
            version = row.version
        )?;
        if let Some(window) = row.window {
            let lo = window.min();
            let hi = window.end();
            write!(
                out,
                ",{},{},{},{},{}",
                window.owner,
                lo.x,
                lo.y,
                hi.x + 1,
                hi.y + 1
            )?;
        } else {
            write!(out, ",,,,,")?;
        }
        let family_count = |selected| {
            if cohort == Cohort::All || cohort == selected {
                self.count(selected)
            } else {
                0
            }
        };
        let result = &self.cohorts[cohort as usize];
        let protected = family_count(Cohort::Protected);
        let eligible = result.observed - protected;
        write!(
            out,
            ",{},{},{},{eligible},{protected},{},{},{},{},{},{},{}",
            self.windows,
            self.windows * WINDOW_AREA,
            result.observed,
            family_count(Cohort::CenterHall),
            family_count(Cohort::SideHallWing),
            family_count(Cohort::RearStair),
            family_count(Cohort::Legacy),
            family_count(Cohort::Fallback),
            result.omitted_beyond_treads.len(),
            result.with_stairs
        )?;
        let differences = &result.omitted_beyond_treads;
        let more_than_stairs = differences.iter().filter(|&&tiles| tiles != 0).count();
        let omitted_total = differences.iter().sum::<usize>();
        write!(
            out,
            ",{},{},{},{more_than_stairs},{omitted_total}",
            result.ground_area, result.upper_area, result.upper_only_area
        )?;
        if differences.is_empty() {
            write!(out, ",,")?;
        } else {
            let mut sorted = differences.clone();
            sorted.sort_unstable();
            write!(
                out,
                ",{},{}",
                sorted[(sorted.len() - 1) / 2],
                sorted[(sorted.len() - 1) * 9 / 10]
            )?;
        }
        for frequency in [&result.portals, &result.occupied, &result.partitions] {
            for count in frequency.summary() {
                write!(out, ",{count}")?;
            }
        }
        if cohort == Cohort::All {
            write!(
                out,
                ",{},{},{:.3}",
                self.shared_entrances,
                self.chunk_queries,
                micros(self.query_time)
            )?;
        } else {
            write!(out, ",,,")?;
        }
        writeln!(out, ",{:.3}", micros(result.plan_time))
    }
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000_000.0
}

#[derive(Clone, Copy)]
struct Row {
    scope: &'static str,
    version: u32,
    seed: Option<u64>,
    tier: &'static str,
    window: Option<Window>,
}

fn survey(world: &RegionalWorld, window: Window) -> (Report, BTreeSet<Point>) {
    let first = window.min().chunk();
    let last = window.end().chunk();
    let mut doors = BTreeSet::new();
    let mut report = Report {
        windows: 1,
        ..Report::default()
    };
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            let coord = ChunkCoord::new(x, y);
            let stamp = Instant::now();
            let plans = world.buildings_in_chunk(coord);
            report.query_time += stamp.elapsed();
            report.chunk_queries += 1;
            for plan in plans {
                if plan.kind == BuildingKind::House
                    && plan.storeys == 2
                    && window.contains(plan.door)
                    && plan.door.chunk() == coord
                    && world
                        .atlas()
                        .sample(plan.door)
                        .and_then(|sample| sample.settlement)
                        .is_some_and(|owner| owner.id == window.owner)
                    && doors.insert(plan.door)
                {
                    report.observe(world, &plan);
                }
            }
        }
    }
    (report, doors)
}

fn main() -> Result<(), Box<dyn Error>> {
    let requested = env::args()
        .skip(1)
        .map(|arg| arg.parse::<u64>())
        .collect::<Result<BTreeSet<_>, _>>()?;
    let seeds = if requested.is_empty() {
        DEFAULT_SEEDS.to_vec()
    } else {
        requested.into_iter().collect()
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        concat!(
            "scope,version,seed,tier,family,settlement_id,min_x,min_y,max_x_exclusive,max_y_exclusive,",
            "windows,area_m2,planned_two_storey_detached,fit_eligible,protected_objective,center_hall,side_hall_wing,rear_stair,archived_generic,unfitted,",
            "realized_upper_floors,with_ground_to_upper_stair,ground_occupied_tiles,upper_occupied_tiles,upper_only_tiles,",
            "houses_with_upper_omissions_beyond_treads,upper_omitted_tiles_beyond_treads,upper_omitted_tiles_p50,upper_omitted_tiles_p90,",
            "portal_distinct,portal_singletons,portal_repeated_records,portal_largest_group,",
            "occupied_distinct,occupied_singletons,occupied_repeated_records,occupied_largest_group,",
            "partition_distinct,partition_singletons,partition_repeated_records,partition_largest_group,",
            "entrances_in_both_versions,chunk_queries,chunk_query_us,selected_plan_expand_us"
        )
    )?;
    let versions = [BASELINE, CANDIDATE];
    let mut pooled = std::array::from_fn::<_, 2, _>(|_| {
        std::array::from_fn::<_, { Tier::ALL.len() }, _>(|_| Report::default())
    });
    let mut overall = [Report::default(), Report::default()];
    for seed in seeds {
        let old = RegionalWorld::with_version(seed, BASELINE)
            .ok_or_else(|| format!("could not generate v{BASELINE}, seed {seed}"))?;
        let new = RegionalWorld::with_version(seed, CANDIDATE)
            .ok_or_else(|| format!("could not generate v{CANDIDATE}, seed {seed}"))?;
        for (index, tier) in Tier::ALL.into_iter().enumerate() {
            let mut subtotals = [Report::default(), Report::default()];
            for window in tier.windows(old.atlas()) {
                let (mut baseline, baseline_doors) = survey(&old, window);
                let (mut candidate, candidate_doors) = survey(&new, window);
                let common = baseline_doors.intersection(&candidate_doors).count();
                baseline.shared_entrances = common;
                candidate.shared_entrances = common;
                for (side, report) in [baseline, candidate].into_iter().enumerate() {
                    report.rows(
                        &mut out,
                        Row {
                            scope: "window",
                            version: versions[side],
                            seed: Some(seed),
                            tier: tier.name(),
                            window: Some(window),
                        },
                    )?;
                    subtotals[side].add(&report);
                }
            }
            for (side, report) in subtotals.iter().enumerate() {
                report.rows(
                    &mut out,
                    Row {
                        scope: "seed_tier",
                        version: versions[side],
                        seed: Some(seed),
                        tier: tier.name(),
                        window: None,
                    },
                )?;
                pooled[side][index].add(report);
                overall[side].add(report);
            }
        }
    }
    for (side, by_tier) in pooled.iter().enumerate() {
        for (tier, report) in Tier::ALL.into_iter().zip(by_tier) {
            report.rows(
                &mut out,
                Row {
                    scope: "all_seeds_tier",
                    version: versions[side],
                    seed: None,
                    tier: tier.name(),
                    window: None,
                },
            )?;
        }
        overall[side].rows(
            &mut out,
            Row {
                scope: "all_seeds",
                version: versions[side],
                seed: None,
                tier: "all",
                window: None,
            },
        )?;
    }
    out.flush()?;
    Ok(())
}
