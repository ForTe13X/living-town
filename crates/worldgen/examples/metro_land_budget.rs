//! Survey v21 ground and stitched public roads in a 65 km radius around each metro.
//! CSV records represent 1 km squares. Sixteen probes at a 250 m pitch estimate
//! land use. Road distances use actual dry road tiles every 100 route steps;
//! distances above 4 km are censored. This is a district planning frame.
use std::collections::HashMap;
use std::error::Error;
use std::io::{self, Write};
use worldgen::{
    Point, Terrain,
    region::{LandUse, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, SettlementKind},
    regional::{RegionalWorld, TRACT_REGION_GENERATOR_VERSION},
};

const RANGE: i32 = 65_000;
const PITCH: i32 = 1000;
const ROAD_BIN: i32 = 4000;

fn squared(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

type RoadIndex = HashMap<(i32, i32), Vec<Point>>;

fn road_index(world: &RegionalWorld, metro: Point) -> RoadIndex {
    let mut index = RoadIndex::new();
    for link in world.atlas().roads() {
        let route = world
            .road_link_route(link.from, link.to)
            .expect("stitched public route");
        for &p in route.iter().step_by(100).chain(route.last()) {
            if squared(p, metro) <= i64::from(RANGE + ROAD_BIN + PITCH).pow(2)
                && world.atlas().is_dry_ground(p)
                && world.tile(p).terrain == Terrain::Road
            {
                index
                    .entry((p.x.div_euclid(ROAD_BIN), p.y.div_euclid(ROAD_BIN)))
                    .or_default()
                    .push(p);
            }
        }
    }
    index
}

fn county_index(world: &RegionalWorld, metro: Point) -> RoadIndex {
    let mut index = RoadIndex::new();
    for line in world.atlas().county_segments() {
        let dx = line.to.x - line.from.x;
        let dy = line.to.y - line.from.y;
        let length = squared(line.from, line.to).isqrt() as i32;
        if squared(line.from, metro) > i64::from(RANGE + PITCH + length).pow(2) {
            continue;
        }
        let steps = (length / 100 + 1).max(1);
        for i in 0..=steps {
            let p = Point::new(line.from.x + dx * i / steps, line.from.y + dy * i / steps);
            if squared(p, metro) <= i64::from(RANGE + PITCH).pow(2)
                && world.atlas().is_dry_ground(p)
                && world.atlas().county_road(p)
                && world.tile(p).terrain == Terrain::Road
            {
                index
                    .entry((p.x.div_euclid(PITCH), p.y.div_euclid(PITCH)))
                    .or_default()
                    .push(p);
            }
        }
    }
    index
}

fn nearest_road(p: Point, roads: &RoadIndex, radius: i32) -> i64 {
    let x = p.x.div_euclid(radius);
    let y = p.y.div_euclid(radius);
    let mut best = i64::from(radius).pow(2) + 1;
    for by in y - 1..=y + 1 {
        for bx in x - 1..=x + 1 {
            for &road in roads.get(&(bx, by)).into_iter().flatten() {
                best = best.min(squared(p, road));
            }
        }
    }
    if best > i64::from(radius).pow(2) {
        -1
    } else {
        best.isqrt()
    }
}

fn survey(out: &mut impl Write, seed: u64) -> Result<(), Box<dyn Error>> {
    let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION).unwrap();
    let atlas = world.atlas();
    let metro = atlas
        .settlements()
        .iter()
        .find(|s| s.kind == SettlementKind::Metro)
        .unwrap();
    let roads = road_index(&world, metro.center);
    let county = county_index(&world, metro.center);
    for phase in [0, 500] {
        let first = |center: i32| (center - RANGE).div_euclid(PITCH) - 1;
        let last = |center: i32| (center + RANGE).div_euclid(PITCH) + 1;
        for y in first(metro.center.y)..=last(metro.center.y) {
            for x in first(metro.center.x)..=last(metro.center.x) {
                let left = x * PITCH + phase;
                let top = y * PITCH + phase;
                let center = Point::new(left + 500, top + 500);
                if left < REGION_MIN_X
                    || top < REGION_MIN_Y
                    || left + PITCH > REGION_MIN_X + REGION_WIDTH
                    || top + PITCH > REGION_MIN_Y + REGION_HEIGHT
                    || squared(center, metro.center) > i64::from(RANGE).pow(2)
                {
                    continue;
                }
                let mut land = [0u8; 5]; // metro, other settlement, dry pasture, dry cropland, protected or other
                let (mut low, mut high) = (u16::MAX, u16::MIN);
                for j in 0..4 {
                    for i in 0..4 {
                        let p = Point::new(left + 125 + i * 250, top + 125 + j * 250);
                        let s = atlas.sample(p).unwrap();
                        let class = match s.settlement {
                            Some(site) if site.id == metro.id => 0,
                            Some(_) => 1,
                            None if atlas.is_dry_ground(p) && s.land_use == LandUse::Pasture => 2,
                            None if atlas.is_dry_ground(p) && s.land_use == LandUse::Cropland => 3,
                            None => 4,
                        };
                        land[class] += 1;
                        low = low.min(s.elevation_m);
                        high = high.max(s.elevation_m);
                    }
                }
                writeln!(
                    out,
                    "{seed},{phase},{},{},{},{},{left},{top},{},{},{},{},{},{},{},{}",
                    metro.id,
                    metro.center.x,
                    metro.center.y,
                    metro.radius,
                    land[0],
                    land[1],
                    land[2],
                    land[3],
                    land[4],
                    high - low,
                    nearest_road(center, &roads, ROAD_BIN),
                    nearest_road(center, &county, PITCH)
                )?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut seeds = std::env::args()
        .skip(1)
        .map(|s| s.parse())
        .collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![42, 731, 20_261_117];
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,phase,metro_id,metro_x,metro_y,radius_m,left,top,metro_probes,other_settlement_probes,pasture_probes,crop_probes,other_probes,relief_m,nearest_stitched_road_m,nearest_county_road_m"
    )?;
    for seed in seeds {
        survey(&mut out, seed)?;
    }
    Ok(())
}
