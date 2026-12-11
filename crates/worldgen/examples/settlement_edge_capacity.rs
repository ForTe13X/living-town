//! Coarse census of the modeled settlement fringe at two fixed grid phases.
//! Run with `cargo run --release --locked -p worldgen --example settlement_edge_capacity`.
//! Append seeds after `--` to select worlds. Areas are projected square kilometres.
//!
//! The signed radial bands are [-1200,-300), [-300,0), [0,300), [300,1200) m.
//! A cell represents its 120 m square by center cover. Actual settlement ownership
//! takes precedence inside catchments, and the nearest edge owns overlapping
//! exterior samples. Each phase is a separate measurement on the same region.
//!
//! Access means a sampled straight dry approach to a dry projected road point
//! within 300 m, from a stitched link departing that settlement or a successful
//! county join. Narrow barriers between probes and other streets are unresolved.
//! A cell passes the candidate screen only if the center and four inset corners
//! are eligible and their sampled elevation range is <=6 m. One screen protects
//! crops, and the other allows them. Both exclude woods, water, wetlands,
//! built surfaces and registered managed sites. Residential grass without a
//! registered parcel overlay may still be in use.
//!
//! Patches connect cardinally adjacent eligible cells of the same settlement
//! across bands. Areas count only the belonging band, while counts and largest
//! patch can refer to the same full patch in several bands. Qualifying land area
//! is an upper budget for the stated screen: roads, setbacks, retained land and
//! exact parcel fits consume area. Grid shifts measure sensitivity to alignment.

use std::{
    collections::{HashMap, HashSet},
    env,
    error::Error,
    io::{self, Write},
};

use worldgen::{
    Point, Terrain,
    region::{LandUse, REGION_MIN_X, REGION_MIN_Y, RegionAtlas, RegionSample, Settlement},
    regional::RegionalWorld,
};

const SEEDS: [u64; 3] = [42, 731, 20_261_117];
const PITCH: i32 = 120;
const PHASES: [i32; 2] = [0, PITCH / 2];
const BAND_EDGE: i32 = 1200;
const BANDS: [(i32, i32); 4] = [(-BAND_EDGE, -300), (-300, 0), (0, 300), (300, BAND_EDGE)];
const TIERS: [&str; 4] = ["village", "town", "regional", "metro"];
const ACCESS: i32 = 300;
const ROAD_PROBE: usize = 30;
const COVER_NAMES: [&str; 9] = [
    "pasture",
    "crop",
    "woodland",
    "water",
    "wet_or_floodplain",
    "hard_surface",
    "registered_managed_ground",
    "dry_settlement_grass",
    "other",
];

#[derive(Clone, Copy)]
enum Cover {
    Pasture,
    Crop,
    Woodland,
    Water,
    Wet,
    Hard,
    Managed,
    SettlementGrass,
    Other,
}

impl Cover {
    fn allowed(self, crop_allowed: bool) -> bool {
        matches!(self, Self::Pasture | Self::SettlementGrass)
            || (crop_allowed && matches!(self, Self::Crop))
    }
}

#[derive(Clone, Copy)]
struct Zone {
    site: Settlement,
    band: usize,
    distance: i64,
}

impl Zone {
    fn rank(self) -> (bool, i64, u32) {
        (self.band >= 2, self.distance, self.site.id)
    }
}

fn squared(a: Point, b: Point) -> i64 {
    (i64::from(a.x) - i64::from(b.x)).pow(2) + (i64::from(a.y) - i64::from(b.y)).pow(2)
}

fn frame(sites: &[Settlement], phase: i32) -> HashMap<Point, Zone> {
    let mut cells = HashMap::new();
    let origin = Point::new(
        REGION_MIN_X + PITCH / 2 + phase,
        REGION_MIN_Y + PITCH / 2 + phase,
    );
    for &site in sites {
        let outer = site.radius + BAND_EDGE;
        let first =
            |center: i32, start: i32| start + (center - outer - start).div_euclid(PITCH) * PITCH;
        for y in (first(site.center.y, origin.y)..=site.center.y + outer).step_by(PITCH as usize) {
            for x in
                (first(site.center.x, origin.x)..=site.center.x + outer).step_by(PITCH as usize)
            {
                let point = Point::new(x, y);
                if !RegionAtlas::contains(point) {
                    continue;
                }
                let radius_sq = squared(point, site.center);
                let gap = if radius_sq == i64::from(site.radius).pow(2) {
                    -1
                } else {
                    radius_sq.isqrt() as i32 - site.radius
                };
                let Some(band) = BANDS
                    .iter()
                    .position(|&(start, end)| (start..end).contains(&gap))
                else {
                    continue;
                };
                let distance = if band < 2 { radius_sq } else { i64::from(gap) };
                let zone = Zone {
                    site,
                    band,
                    distance,
                };
                let selected = cells.entry(point).or_insert(zone);
                if zone.rank() < selected.rank() {
                    *selected = zone;
                }
            }
        }
    }
    cells
}

type RoadProbes = HashMap<(u32, Point), Vec<Point>>;

fn road_bin(point: Point) -> Point {
    Point::new(point.x.div_euclid(ACCESS), point.y.div_euclid(ACCESS))
}

fn road_probes(world: &RegionalWorld) -> RoadProbes {
    let atlas = world.atlas();
    let sites: HashMap<_, _> = atlas
        .settlements()
        .iter()
        .map(|site| (site.id, *site))
        .collect();
    let mut probes = RoadProbes::new();
    let mut add = |site: Settlement, points: &mut dyn Iterator<Item = Point>| {
        let outer = i64::from(site.radius + BAND_EDGE + ACCESS).pow(2);
        let inner = i64::from((site.radius - BAND_EDGE - ACCESS).max(0)).pow(2);
        for point in points
            .take_while(|&point| squared(point, site.center) <= outer)
            .step_by(ROAD_PROBE)
        {
            if squared(point, site.center) >= inner
                && atlas.is_dry_ground(point)
                && world.tile(point).terrain == Terrain::Road
            {
                probes
                    .entry((site.id, road_bin(point)))
                    .or_default()
                    .push(point);
            }
        }
    };
    for link in atlas.roads() {
        if let Some(route) = world.road_link_route(link.from, link.to) {
            add(sites[&link.from], &mut route.iter().copied());
            add(sites[&link.to], &mut route.iter().rev().copied());
        }
    }
    for connection in world.county_connections() {
        if let Some(route) = connection.route() {
            add(sites[&connection.settlement], &mut route.into_iter());
        }
    }
    for bucket in probes.values_mut() {
        bucket.sort_unstable();
        bucket.dedup();
    }
    probes
}

fn access(world: &RegionalWorld, probes: &RoadProbes, site: u32, point: Point) -> (bool, bool) {
    let home = road_bin(point);
    let mut near = false;
    for y in home.y - 1..=home.y + 1 {
        for x in home.x - 1..=home.x + 1 {
            let Some(roads) = probes.get(&(site, Point::new(x, y))) else {
                continue;
            };
            for &road in roads {
                if squared(point, road) > i64::from(ACCESS).pow(2) {
                    continue;
                }
                near = true;
                let steps = squared(point, road).isqrt() as i32 / 30 + 1;
                if (1..steps).all(|step| {
                    let probe = Point::new(
                        point.x + (road.x - point.x) * step / steps,
                        point.y + (road.y - point.y) * step / steps,
                    );
                    if !world.atlas().is_dry_ground(probe) {
                        return false;
                    }
                    let tile = world.tile(probe);
                    tile.feature.is_none()
                        && matches!(
                            tile.terrain,
                            Terrain::Grass | Terrain::Field | Terrain::Pavement | Terrain::Road
                        )
                }) {
                    return (true, true);
                }
            }
        }
    }
    (near, false)
}

fn cover(world: &RegionalWorld, point: Point, sample: RegionSample) -> Cover {
    let tile = world.tile(point);
    match tile.terrain {
        Terrain::Floor | Terrain::Pavement | Terrain::Road | Terrain::Bridge => Cover::Hard,
        Terrain::Water => Cover::Water,
        _ if !world.atlas().is_dry_ground(point) => Cover::Wet,
        Terrain::Forest => Cover::Woodland,
        Terrain::Field => Cover::Crop,
        Terrain::Grass
            if tile.feature.is_some()
                || world.fringe_tile_at(point).is_some()
                || world.civic_site_at(point).is_some()
                || world.industrial_site_at(point).is_some()
                || world.employment_estate_tile_at(point).is_some()
                || world
                    .courts_in_chunk(point.chunk())
                    .iter()
                    .any(|court| court.tile(point).is_some()) =>
        {
            Cover::Managed
        }
        Terrain::Grass if sample.settlement.is_some() => Cover::SettlementGrass,
        Terrain::Grass if sample.land_use == LandUse::Pasture => Cover::Pasture,
        _ => Cover::Other,
    }
}

/// Both candidate modes share dry ground and the elevation check.
fn candidate(
    world: &RegionalWorld,
    point: Point,
    center: RegionSample,
    center_cover: Cover,
) -> [bool; 2] {
    const INSET: i32 = PITCH * 2 / 5;
    let mut low = center.elevation_m;
    let mut high = center.elevation_m;
    let mut crop_free = center_cover.allowed(false);
    for (dx, dy) in [
        (-INSET, -INSET),
        (-INSET, INSET),
        (INSET, -INSET),
        (INSET, INSET),
    ] {
        let point = Point::new(point.x + dx, point.y + dy);
        let Some(sample) = world.atlas().sample(point) else {
            return [false; 2];
        };
        let cover = cover(world, point, sample);
        if !cover.allowed(true) {
            return [false; 2];
        }
        crop_free &= cover.allowed(false);
        low = low.min(sample.elevation_m);
        high = high.max(sample.elevation_m);
    }
    let grade = high - low <= 6;
    [grade && crop_free, grade]
}

#[derive(Default)]
struct PatchStats {
    count: usize,
    largest: usize,
    witness: Option<(u32, Point)>,
    at_least_25ha: usize,
    at_least_100ha: usize,
    spanning_edge: usize,
}

type PatchGroups = [[PatchStats; BANDS.len()]; TIERS.len()];

fn patch_stats(mut eligible: HashMap<Point, Zone>) -> PatchGroups {
    let mut result: PatchGroups = Default::default();
    let mut points: Vec<_> = eligible.keys().copied().collect();
    points.sort_unstable();
    let mut stack = Vec::new();
    for point in points {
        let Some(zone) = eligible.remove(&point) else {
            continue;
        };
        stack.push((point, zone));
        let mut partial = [0; BANDS.len()];
        while let Some((point, cell)) = stack.pop() {
            partial[cell.band] += 1;
            for (dx, dy) in [(0, -PITCH), (-PITCH, 0), (PITCH, 0), (0, PITCH)] {
                let adjacent = Point::new(point.x + dx, point.y + dy);
                if eligible
                    .get(&adjacent)
                    .is_some_and(|next| next.site.id == cell.site.id)
                {
                    stack.push((adjacent, eligible.remove(&adjacent).expect("existing cell")));
                }
            }
        }
        let cells = partial.iter().sum::<usize>();
        let metres = cells * PITCH as usize * PITCH as usize;
        let spans =
            partial[..2].iter().sum::<usize>() > 0 && partial[2..].iter().sum::<usize>() > 0;
        for (stats, count) in result[zone.site.kind as usize].iter_mut().zip(partial) {
            if count == 0 {
                continue;
            }
            stats.count += 1;
            if cells > stats.largest {
                stats.largest = cells;
                stats.witness = Some((zone.site.id, point));
            }
            if metres >= 250_000 {
                stats.at_least_25ha += count;
            }
            if metres >= 1_000_000 {
                stats.at_least_100ha += count;
            }
            if spans {
                stats.spanning_edge += count;
            }
        }
    }
    result
}

#[derive(Default)]
struct Counts {
    cells: usize,
    sites: HashSet<u32>,
    cover: [usize; COVER_NAMES.len()],
    road_near: usize,
    dry_approach: usize,
    candidates: [usize; 2],
}

fn survey(
    out: &mut impl Write,
    world: &RegionalWorld,
    phase: i32,
    roads: &RoadProbes,
) -> io::Result<()> {
    let mut bands: [[Counts; BANDS.len()]; TIERS.len()] = Default::default();
    let mut viable: [HashMap<Point, Zone>; 2] = Default::default();
    for (point, zone) in frame(world.atlas().settlements(), phase) {
        let sample = world
            .atlas()
            .sample(point)
            .expect("point inside regional frame");
        if sample
            .settlement
            .is_some_and(|site| zone.band >= 2 || site.id != zone.site.id)
        {
            continue;
        }
        let stats = &mut bands[zone.site.kind as usize][zone.band];
        let cover = cover(world, point, sample);
        stats.cells += 1;
        stats.sites.insert(zone.site.id);
        stats.cover[cover as usize] += 1;
        if !cover.allowed(true) {
            continue;
        }
        let (near, dry) = access(world, roads, zone.site.id, point);
        stats.road_near += usize::from(near);
        stats.dry_approach += usize::from(dry);
        if dry {
            for (index, passes) in candidate(world, point, sample, cover)
                .into_iter()
                .enumerate()
            {
                if passes {
                    stats.candidates[index] += 1;
                    viable[index].insert(point, zone);
                }
            }
        }
    }
    let [protected, crop_allowed] = viable.map(patch_stats);
    let area = |cells| cells as f64 * f64::from(PITCH * PITCH) / 1_000_000.0;
    for (tier_index, (tier, stats)) in TIERS.into_iter().zip(bands).enumerate() {
        for (band_index, ((min, max), stats)) in BANDS.into_iter().zip(stats).enumerate() {
            let prefix = format!(
                "{},{},{PITCH},{phase},{tier},{min},{max}",
                world.seed(),
                world.version()
            );
            writeln!(out, "{prefix},settlements,count,{},,,", stats.sites.len())?;
            for (metric, count) in COVER_NAMES.into_iter().zip(stats.cover).chain([
                ("band_total", stats.cells),
                ("open_or_crop_within_road_range", stats.road_near),
                ("open_or_crop_with_dry_approach", stats.dry_approach),
                ("crop_protected_candidate", stats.candidates[0]),
                ("crop_allowed_candidate", stats.candidates[1]),
            ]) {
                writeln!(out, "{prefix},{metric},km2,{:.6},,,", area(count))?;
            }
            for (mode, patches) in [
                ("crop_protected", &protected[tier_index][band_index]),
                ("crop_allowed", &crop_allowed[tier_index][band_index]),
            ] {
                writeln!(
                    out,
                    "{prefix},{mode}_patches_touching_band,count,{},,,",
                    patches.count
                )?;
                for (metric, count) in [
                    ("area_in_patch_ge_25ha", patches.at_least_25ha),
                    ("area_in_patch_ge_100ha", patches.at_least_100ha),
                    ("area_in_straddling_patch", patches.spanning_edge),
                ] {
                    writeln!(out, "{prefix},{mode}_{metric},km2,{:.6},,,", area(count))?;
                }
                let witness = patches.witness.map_or_else(
                    || ",,".to_owned(),
                    |(site, point)| format!("{site},{},{}", point.x, point.y),
                );
                writeln!(
                    out,
                    "{prefix},{mode}_largest_patch,km2,{:.6},{witness}",
                    area(patches.largest)
                )?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args()
        .skip(1)
        .map(|seed| seed.parse())
        .collect::<Result<_, _>>()?;
    let seeds = if args.is_empty() {
        &SEEDS
    } else {
        args.as_slice()
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,version,pitch_m,phase_m,tier,band_min_m,band_max_m,metric,unit,value,witness_settlement,witness_x,witness_y"
    )?;
    for &seed in seeds {
        let world = RegionalWorld::new(seed).ok_or_else(|| format!("No region for seed {seed}"))?;
        let roads = road_probes(&world);
        for phase in PHASES {
            survey(&mut out, &world, phase, &roads)?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use worldgen::region::SettlementKind;

    use super::*;

    fn village(id: u32, x: i32) -> Settlement {
        Settlement {
            id,
            center: Point::new(x, 0),
            kind: SettlementKind::Village,
            radius: 360,
        }
    }

    #[test]
    fn an_edge_point_keeps_its_catchment_and_exterior_ties_use_site_id() {
        let left = village(1, 0);
        let right = village(2, 960);
        let cells = frame(&[right, left], PITCH / 2);
        assert_eq!(cells[&Point::new(360, 0)].site.id, left.id);
        assert_eq!(cells[&Point::new(360, 0)].band, 1);
        assert_eq!(cells[&Point::new(480, 0)].site.id, left.id);
        assert_eq!(cells[&Point::new(480, 0)].band, 2);
        assert_eq!(cells[&Point::new(600, 0)].site.id, right.id);
    }

    #[test]
    fn patch_qualifies_across_bands_and_excludes_the_neighboring_settlement() {
        let site = village(1, 0);
        let mut cells: HashMap<_, _> = (0..18)
            .map(|x| {
                (
                    Point::new(x * PITCH, 0),
                    Zone {
                        site,
                        band: if x < 10 { 1 } else { 2 },
                        distance: 0,
                    },
                )
            })
            .collect();
        cells.insert(
            Point::new(18 * PITCH, 0),
            Zone {
                site: village(2, 18 * PITCH),
                band: 2,
                distance: 0,
            },
        );
        let [_, inner, outer, _] = &patch_stats(cells)[SettlementKind::Village as usize];
        assert_eq!(inner.count, 1);
        assert_eq!(outer.count, 2);
        assert_eq!(outer.largest, 18);
        assert_eq!(inner.at_least_25ha, 10);
        assert_eq!(outer.at_least_25ha, 8);
        assert_eq!(outer.spanning_edge, 8);
    }
}
