//! Equal-area geometry survey of the transition outside settlement catchments.
//!
//! Run `cargo run --release --locked -p worldgen --example fringe_capacity`.
//! Pass seeds, `--version N`, `--step N`, or `--no-roads` after `--`.
//! A center phase and a shifted phase sample the same area before reporting
//! any selections. Their differences are grid sensitivity, not error bars.
//!
//! Distance bands use the minimum distance to the edge of all original
//! settlement circles. For road proximity, measure exact point-to-vector
//! distance to county axes, then require its nearest integer projected foot
//! to compose as Road in this version. This tests real surfaces on those axes,
//! rather than inspecting the sample tile itself. Stitched and other roads,
//! bridges, and alternate feet along clipped axes are outside this estimate.
//! A near-road dry tile is geometric opportunity only. Parcel admission,
//! ownership, existing uses, utilities, and access are separate constraints.

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    Point, Terrain,
    region::{
        CountyRoadSegment, LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH,
        Settlement,
    },
    regional::{CIVIC_REGION_GENERATOR_VERSION, RegionalWorld},
};

const DISTRICTS: i32 = 6_000;
const ROAD_BINS: i32 = 1_500;
const RIM_LIMITS: [i32; 5] = [0, 1_000, 3_000, 6_000, 12_000];
const BANDS: [&str; 6] = ["inside", "0-1km", "1-3km", "3-6km", "6-12km", "over-12km"];
const COVER: [&str; 6] = [
    "dry_pasture",
    "dry_cropland",
    "dry_woodland",
    "floodplain_or_bank",
    "water",
    "other",
];
const ROAD_SCOPES: [&str; 3] = ["all", "road_within_100m", "road_within_200m"];
type Counts = [[[u64; COVER.len()]; ROAD_SCOPES.len()]; BANDS.len()];

struct Grid<T> {
    side: i32,
    columns: usize,
    rows: usize,
    bins: Vec<Vec<T>>,
}

impl<T: Copy> Grid<T> {
    fn new(side: i32) -> Self {
        let columns = (REGION_WIDTH / side) as usize;
        let rows = (REGION_HEIGHT / side) as usize;
        Self {
            side,
            columns,
            rows,
            bins: vec![Vec::new(); columns * rows],
        }
    }

    fn indices(&self, point: Point) -> (usize, usize) {
        let x = ((point.x - REGION_MIN_X).div_euclid(self.side)).clamp(0, self.columns as i32 - 1);
        let y = ((point.y - REGION_MIN_Y).div_euclid(self.side)).clamp(0, self.rows as i32 - 1);
        (x as usize, y as usize)
    }

    fn insert(&mut self, min: Point, max: Point, record: T) {
        let (x0, y0) = self.indices(min);
        let (x1, y1) = self.indices(max);
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.bins[y * self.columns + x].push(record);
            }
        }
    }

    fn at(&self, point: Point) -> &[T] {
        let (x, y) = self.indices(point);
        &self.bins[y * self.columns + x]
    }
}

fn settlement_index(sites: &[Settlement]) -> Grid<Settlement> {
    let mut index = Grid::new(DISTRICTS);
    for &site in sites {
        let padding = site.radius + RIM_LIMITS[RIM_LIMITS.len() - 1];
        let corner = |offset| Point::new(site.center.x + offset, site.center.y + offset);
        index.insert(corner(-padding), corner(padding), site);
    }
    index
}

fn boundary_band(point: Point, options: &[Settlement]) -> usize {
    let mut band = BANDS.len() - 1;
    for site in options {
        let dx = i64::from(point.x - site.center.x);
        let dy = i64::from(point.y - site.center.y);
        let distance_squared = dx * dx + dy * dy;
        if let Some(candidate) = RIM_LIMITS[..band]
            .iter()
            .position(|&margin| distance_squared <= i64::from(site.radius + margin).pow(2))
        {
            if candidate == 0 {
                return 0;
            }
            band = candidate;
        }
    }
    band
}

fn county_index(world: &RegionalWorld) -> Grid<CountyRoadSegment> {
    let mut grid = Grid::new(ROAD_BINS);
    for road in world.atlas().county_segments() {
        let from = road.from;
        let to = road.to;
        grid.insert(
            Point::new(from.x.min(to.x) - 200, from.y.min(to.y) - 200),
            Point::new(from.x.max(to.x) + 200, from.y.max(to.y) + 200),
            road,
        );
    }
    grid
}

fn foot(point: Point, road: CountyRoadSegment) -> (Point, f64) {
    let x = f64::from(point.x - road.from.x);
    let y = f64::from(point.y - road.from.y);
    let dx = f64::from(road.to.x - road.from.x);
    let dy = f64::from(road.to.y - road.from.y);
    let length_squared = dx * dx + dy * dy;
    let along = if length_squared > 0.0 {
        ((x * dx + y * dy) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let foot_x = along * dx;
    let foot_y = along * dy;
    let delta_x = x - foot_x;
    let delta_y = y - foot_y;
    (
        Point::new(
            road.from.x + foot_x.round() as i32,
            road.from.y + foot_y.round() as i32,
        ),
        delta_x * delta_x + delta_y * delta_y,
    )
}

fn road_nearness(world: &RegionalWorld, point: Point, options: &[CountyRoadSegment]) -> usize {
    let mut best = 40_001.0;
    for &road in options {
        let (projected, distance) = foot(point, road);
        if distance < best && distance <= 40_000.0 && world.tile(projected).terrain == Terrain::Road
        {
            best = distance;
            if best <= 10_000.0 {
                return 1;
            }
        }
    }
    usize::from(best <= 40_000.0) * 2
}

fn cover(world: &RegionalWorld, point: Point) -> usize {
    let atlas = world.atlas();
    match atlas
        .sample(point)
        .expect("grid points stay in the region")
        .land_use
    {
        LandUse::Water => 4,
        LandUse::Wetland => 3,
        _ if !atlas.is_dry_ground(point) => 3,
        LandUse::Pasture => 0,
        LandUse::Cropland => 1,
        LandUse::Woodland => 2,
        _ => 5,
    }
}

fn survey(
    world: &RegionalWorld,
    towns: &Grid<Settlement>,
    roads: Option<&Grid<CountyRoadSegment>>,
    step: i32,
    offset: Point,
) -> Counts {
    let mut counts = Counts::default();
    for y in (REGION_MIN_Y + offset.y..REGION_MIN_Y + REGION_HEIGHT).step_by(step as usize) {
        for x in (REGION_MIN_X + offset.x..REGION_MIN_X + REGION_WIDTH).step_by(step as usize) {
            let point = Point::new(x, y);
            let band = boundary_band(point, towns.at(point));
            let land = if band == 0 { 5 } else { cover(world, point) };
            counts[band][0][land] += 1;
            if band > 0
                && let Some(grid) = roads
            {
                match road_nearness(world, point, grid.at(point)) {
                    1 => {
                        counts[band][1][land] += 1;
                        counts[band][2][land] += 1;
                    }
                    2 => counts[band][2][land] += 1,
                    _ => {}
                }
            }
        }
    }
    counts
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut version = CIVIC_REGION_GENERATOR_VERSION;
    let mut step: i32 = 250;
    let mut roads = true;
    let mut seeds = BTreeSet::new();
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => version = args.next().ok_or("--version requires a number")?.parse()?,
            "--step" => step = args.next().ok_or("--step requires metres")?.parse()?,
            "--no-roads" => roads = false,
            _ => {
                seeds.insert(argument.parse()?);
            }
        }
    }
    if !(100..=1_000).contains(&step) || REGION_WIDTH % step != 0 || REGION_HEIGHT % step != 0 {
        return Err("Grid step must divide both dimensions and be 100–1000 metres".into());
    }
    if seeds.is_empty() {
        seeds.extend([42_u64, 731, 20261117]);
    }

    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "version,seed,grid_metres,offset_x,offset_y,boundary_band,road_scope,cover,samples,square_km"
    )?;
    let cell_area = f64::from(step).powi(2) / 1_000_000.0;
    for seed in seeds {
        let world = RegionalWorld::with_version(seed, version)
            .ok_or_else(|| format!("No region for seed {seed} and version {version}"))?;
        let towns = settlement_index(world.atlas().settlements());
        let county = roads.then(|| county_index(&world));
        for offset in [
            Point::new(step / 2, step / 2),
            Point::new(step / 4, step * 3 / 4),
        ] {
            let counts = survey(&world, &towns, county.as_ref(), step, offset);
            for (band, band_counts) in BANDS.into_iter().zip(counts) {
                for (scope, scope_counts) in ROAD_SCOPES.into_iter().zip(band_counts) {
                    if scope != "all" && (!roads || band == "inside") {
                        continue;
                    }
                    for (label, count) in COVER.into_iter().zip(scope_counts) {
                        let km2 = count as f64 * cell_area;
                        writeln!(
                            out,
                            "{version},{seed},{step},{},{},{band},{scope},{label},{count},{km2:.4}",
                            offset.x, offset.y
                        )?;
                    }
                }
            }
        }
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::region::SettlementKind;

    fn site(id: u32, x: i32, radius: i32) -> Settlement {
        Settlement {
            id,
            center: Point::new(x, 0),
            kind: SettlementKind::Town,
            radius,
        }
    }

    #[test]
    fn distance_is_to_the_nearest_boundary_and_excludes_all_interiors() {
        let settlements = [site(1, 0, 800), site(2, 5000, 4700)];
        let grid = settlement_index(&settlements);
        let overlap = Point::new(500, 0);
        assert_eq!(boundary_band(overlap, grid.at(overlap)), 0);
        let query = Point::new(-1500, 0);
        assert_eq!(boundary_band(query, grid.at(query)), 1);
        let large_edge = Point::new(1250, 5300);
        assert_eq!(boundary_band(large_edge, grid.at(large_edge)), 2);
        let distant = Point::new(-80_000, 51_100);
        assert_eq!(boundary_band(distant, grid.at(distant)), 5);
    }

    #[test]
    fn distance_uses_segment_foot_and_clamps_to_endpoints() {
        let road = CountyRoadSegment {
            from: Point::new(-500, 0),
            to: Point::new(500, 0),
        };
        assert_eq!(
            foot(Point::new(20, 200), road),
            (Point::new(20, 0), 40_000.0)
        );
        assert_eq!(
            foot(Point::new(620, -90), road),
            (Point::new(500, 0), 22_500.0)
        );
    }
}
