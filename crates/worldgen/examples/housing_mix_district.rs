//! Paired door-address census of two deliberately selected occupied belt districts.
//! One metre per tile. The half-open 1000 x 1000 m square is centred on the
//! first admitted block found by the deterministic west-first witness search.
//! Pass `--native` to centre the windows on the two captured native walk doors.
//! Pass `--native-map` to export seed 42 terrain and exterior heights as
//! contiguous row spans. Buildings are clipped by footprint, regardless of door.
//! Standard output contains one row per address, including nonresidential plans.
//! Standard error summarizes the census. Axial street components use v24 tiles
//! exclusively inside the square, so a route that leaves the square is excluded.
//! A house with no declared dwellings contributes one assumed dwelling. An
//! apartment with no declarations is identified as unknown. Declared dwellings
//! in other building types, including flats above shops, count in their band.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{self, Write},
    thread,
};
use worldgen::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Point, Terrain,
    region::{Settlement, SettlementKind},
    regional::{
        HOUSING_MIX_REGION_GENERATOR_VERSION, HousingMixPair, RegionalWorld,
        URBAN_DENSITY_REGION_GENERATOR_VERSION,
    },
};

const SIDE: i32 = 1000;
const BEFORE: u32 = URBAN_DENSITY_REGION_GENERATOR_VERSION;
const AFTER: u32 = HOUSING_MIX_REGION_GENERATOR_VERSION;
const NATIVE_42: Point = Point::new(52266, -212894);

#[derive(Clone, Copy)]
struct Window {
    min: Point,
}

impl Window {
    fn index(self, p: Point) -> Option<usize> {
        let x = p.x - self.min.x;
        let y = p.y - self.min.y;
        ((0..SIDE).contains(&x) && (0..SIDE).contains(&y)).then_some((y * SIDE + x) as usize)
    }

    fn last(self) -> Point {
        Point::new(self.min.x + SIDE - 1, self.min.y + SIDE - 1)
    }
}

fn witness(world: &RegionalWorld, tier: SettlementKind) -> (Settlement, HousingMixPair) {
    for &site in world
        .atlas()
        .settlements()
        .iter()
        .filter(|s| s.kind == tier)
        .take(3)
    {
        for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
            let x = site.center.x + dx * site.radius * 55 / 100;
            let y = site.center.y + dy * site.radius * 55 / 100;
            for py in (y - 500..y + 500).step_by(48) {
                for px in (x - 500..x + 500).step_by(48) {
                    if let Some(pair) = world.housing_mix_at(Point::new(px, py))
                        && pair.settlement == site.id
                    {
                        return (site, pair);
                    }
                }
            }
        }
    }
    panic!("no admitted {tier:?} belt block for seed {}", world.seed());
}

#[derive(Clone, Copy, Debug)]
struct Stock {
    kind: BuildingKind,
    storeys: u8,
    declared: usize,
}

impl Stock {
    fn from(plan: &BuildingPlan) -> Self {
        Self {
            kind: plan.kind,
            storeys: plan.storeys,
            declared: plan.dwellings.len(),
        }
    }
    fn units(self) -> usize {
        self.declared
            .max(usize::from(self.kind == BuildingKind::House))
    }
    fn band(self) -> &'static str {
        match self.units() {
            0 if self.kind == BuildingKind::Apartment => "unknown",
            0 => "no_dwelling_record",
            1 => "1",
            2 => "2",
            3..=4 => "3-4",
            5..=9 => "5-9",
            10..=19 => "10-19",
            20..=49 => "20-49",
            _ => "50+",
        }
    }
}

struct Address {
    door: Point,
    before: Stock,
    after: Stock,
    footprint_clipped: bool,
    pair: Option<HousingMixPair>,
}

#[derive(Default)]
struct Strip {
    addresses: Vec<Address>,
    public_tiles: Vec<usize>,
    water_tiles: usize,
    tiles: usize,
}

fn survey_chunk(
    old: &RegionalWorld,
    new: &RegionalWorld,
    window: Window,
    chunk: ChunkCoord,
    strip: &mut Strip,
) {
    let owned =
        |plan: &BuildingPlan| plan.door.chunk() == chunk && window.index(plan.door).is_some();
    let mut baseline = BTreeMap::new();
    for plan in old.buildings_in_chunk(chunk).into_iter().filter(owned) {
        assert!(baseline.insert(plan.door, plan).is_none());
    }
    for plan in new.buildings_in_chunk(chunk).into_iter().filter(owned) {
        let before = baseline
            .remove(&plan.door)
            .expect("added or duplicate v24 address");
        let mix = new
            .housing_mix_at(plan.door)
            .filter(|p| p.buildings.iter().any(|b| b.door == plan.door));
        assert_eq!(
            before != plan,
            mix.is_some(),
            "unexpected plan change at {:?}",
            plan.door
        );
        if let Some(pair) = mix {
            let building = pair.buildings.iter().find(|b| b.door == plan.door).unwrap();
            assert_eq!(before.dwellings.len(), usize::from(building.before_units));
            assert_eq!(plan.dwellings.len(), usize::from(building.units));
            assert_eq!(before.tiles, plan.tiles);
            let door = building.door;
            let sidewalk = building.sidewalk;
            assert_eq!(door.x, sidewalk.x);
            assert_eq!(new.tile(sidewalk).terrain, Terrain::Pavement);
            let dy = (sidewalk.y - door.y).signum();
            for step in 1..=(sidewalk.y - door.y).abs() {
                let p = Point::new(door.x, door.y + dy * step);
                let tile = new.tile(p);
                assert!(tile.walkable());
                assert_eq!(tile, old.tile(p));
            }
        }
        strip.addresses.push(Address {
            door: plan.door,
            before: Stock::from(&before),
            after: Stock::from(&plan),
            footprint_clipped: plan.tiles.iter().any(|p| window.index(*p).is_none()),
            pair: mix,
        });
    }
    assert!(baseline.is_empty(), "v23 address missing");
    let origin = chunk.origin();
    for (offset, tile) in new.chunk(chunk).tiles.into_iter().enumerate() {
        let p = Point::new(
            origin.x + offset as i32 % CHUNK_SIZE,
            origin.y + offset as i32 / CHUNK_SIZE,
        );
        if let Some(i) = window.index(p) {
            strip.tiles += 1;
            strip.water_tiles += usize::from(tile.terrain == Terrain::Water);
            if tile.walkable()
                && matches!(
                    tile.terrain,
                    Terrain::Road | Terrain::Pavement | Terrain::Bridge
                )
            {
                strip.public_tiles.push(i);
            }
        }
    }
}

// Assign each component the one-based offset of its first tile in row-major order.
fn label_components(streets: &mut [usize]) {
    let width = SIDE as usize;
    for start in 0..streets.len() {
        if streets[start] != usize::MAX {
            continue;
        }
        let label = start + 1;
        streets[start] = label;
        let mut open = VecDeque::from([start]);
        while let Some(i) = open.pop_front() {
            let x = i % width;
            for neighbor in [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then_some(i + 1),
                i.checked_sub(width),
                (i + width < streets.len()).then_some(i + width),
            ]
            .into_iter()
            .flatten()
            {
                if streets[neighbor] == usize::MAX {
                    streets[neighbor] = label;
                    open.push_back(neighbor);
                }
            }
        }
    }
}

fn census(
    out: &mut impl Write,
    seed: u64,
    tier: SettlementKind,
    native_door: Option<Point>,
) -> io::Result<()> {
    let new = RegionalWorld::with_version(seed, AFTER).unwrap();
    let (site, pair, center) = if let Some(door) = native_door {
        let pair = new
            .housing_mix_at(door)
            .expect("captured door in an admitted belt block");
        assert!(pair.buildings.iter().any(|b| b.door == door));
        let site = new.atlas().sample(door).unwrap().settlement.unwrap();
        assert_eq!((site.id, site.kind), (pair.settlement, tier));
        (site, pair, door)
    } else {
        let (site, pair) = witness(&new, tier);
        let center = Point::new((pair.min.x + pair.max.x) / 2, (pair.min.y + pair.max.y) / 2);
        (site, pair, center)
    };
    let window = Window {
        min: Point::new(center.x - SIDE / 2, center.y - SIDE / 2),
    };
    let (lo, hi) = (window.min.chunk(), window.last().chunk());
    eprintln!(
        "seed {seed} {tier:?} {} center {:?} radius {} witness {:?} window {:?} through {:?} inclusive",
        site.id,
        site.center,
        site.radius,
        pair.block,
        window.min,
        window.last()
    );
    let old = RegionalWorld::with_version(seed, BEFORE).unwrap();
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let strips = thread::scope(|scope| {
        (0..workers)
            .map(|worker| {
                let (old, new) = (&old, &new);
                scope.spawn(move || {
                    let mut strip = Strip::default();
                    for y in (lo.y + worker as i32..=hi.y).step_by(workers) {
                        for x in lo.x..=hi.x {
                            survey_chunk(old, new, window, ChunkCoord::new(x, y), &mut strip);
                        }
                    }
                    strip
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        strips.iter().map(|s| s.tiles).sum::<usize>(),
        (SIDE * SIDE) as usize
    );
    let mut streets = vec![0; (SIDE * SIDE) as usize];
    let water = strips.iter().map(|s| s.water_tiles).sum::<usize>();
    let public = strips.iter().map(|s| s.public_tiles.len()).sum::<usize>();
    let mut addresses = Vec::new();
    for strip in strips {
        for i in strip.public_tiles {
            streets[i] = usize::MAX;
        }
        addresses.extend(strip.addresses);
    }
    label_components(&mut streets);
    addresses.sort_by_key(|a| a.door);

    let mut bands = BTreeMap::new();
    let mut floors = BTreeMap::new();
    let mut complete = BTreeSet::new();
    let mut split = BTreeSet::new();
    let mut components = BTreeMap::new();
    let mut boundary_change = 0;
    let mut totals = [0; 2];
    for a in &addresses {
        for (i, (v, stock)) in [(BEFORE, a.before), (AFTER, a.after)]
            .into_iter()
            .enumerate()
        {
            totals[i] += stock.units();
            let band = bands.entry((v, stock.band())).or_insert((0, 0));
            band.0 += 1;
            band.1 += stock.units();
            if stock.units() > 0 {
                *floors.entry((v, stock.storeys)).or_insert(0) += 1;
            }
        }
        write!(
            out,
            "{seed},{tier:?},{},{},{},{},{},{},{},{},{},{BEFORE},{AFTER},{},{},{:?},{:?},{},{},{},{},{},{},{},{},{}",
            site.id,
            site.center.x,
            site.center.y,
            site.radius,
            window.min.x,
            window.min.y,
            window.last().x + 1,
            window.last().y + 1,
            SIDE * SIDE,
            a.door.x,
            a.door.y,
            a.before.kind,
            a.after.kind,
            a.before.storeys,
            a.after.storeys,
            a.before.declared,
            a.after.declared,
            a.before.units(),
            a.after.units(),
            a.before.band(),
            a.after.band(),
            a.footprint_clipped
        )?;
        if let Some(pair) = a.pair {
            let key = (pair.settlement, pair.block);
            let building = pair.buildings.iter().find(|b| b.door == a.door).unwrap();
            let other = pair.buildings.iter().find(|b| b.door != a.door).unwrap();
            let both = window.index(other.door).is_some();
            let fully_inside = window.index(pair.min).is_some()
                && window
                    .index(Point::new(pair.max.x - 1, pair.max.y - 1))
                    .is_some();
            if both {
                complete.insert(key);
            } else {
                split.insert(key);
                boundary_change += a.after.units() as i64 - a.before.units() as i64;
            }
            let label = window.index(building.sidewalk).map(|i| {
                assert_ne!(streets[i], 0);
                streets[i]
            });
            if let Some(label) = label {
                *components.entry(label).or_insert(0) += 1;
            }
            writeln!(
                out,
                ",{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                pair.settlement,
                pair.block.x,
                pair.block.y,
                pair.min.x,
                pair.min.y,
                pair.max.x,
                pair.max.y,
                fully_inside,
                both,
                other.door.x,
                other.door.y,
                other.before_units,
                other.units,
                building.sidewalk.x,
                building.sidewalk.y,
                label.map(|v| v.to_string()).unwrap_or_default(),
                pair.street_route().len()
            )?;
        } else {
            writeln!(out, ",,,,,,,,,,,,,,,,,")?;
        }
    }
    assert_eq!(totals[1] as i64 - totals[0] as i64, boundary_change);
    assert!(!complete.is_empty());
    eprintln!(
        "seed {seed} addresses {} dwellings {totals:?}, complete address pairs {} split {}, boundary delta {boundary_change}; water tiles {water}, public surface tiles {public}, converted sidewalks by in-window public component {components:?}",
        addresses.len(),
        complete.len(),
        split.len()
    );
    eprintln!("seed {seed} (buildings, dwellings) by version and unit-size band {bands:?}");
    eprintln!("seed {seed} residential buildings by version and storeys {floors:?}");
    Ok(())
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct MapTile {
    terrain: Terrain,
    walkable: bool,
    building: Option<(Point, u8)>,
}

fn native_map(out: &mut impl Write) -> io::Result<()> {
    let world = RegionalWorld::with_version(42, AFTER).unwrap();
    let window = Window {
        min: Point::new(NATIVE_42.x - SIDE / 2, NATIVE_42.y - SIDE / 2),
    };
    let (lo, hi) = (window.min.chunk(), window.last().chunk());
    let mut tiles = vec![None; (SIDE * SIDE) as usize];
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let coord = ChunkCoord::new(x, y);
            let origin = coord.origin();
            for (offset, tile) in world.chunk(coord).tiles.into_iter().enumerate() {
                let p = Point::new(
                    origin.x + offset as i32 % CHUNK_SIZE,
                    origin.y + offset as i32 / CHUNK_SIZE,
                );
                if let Some(i) = window.index(p) {
                    tiles[i] = Some(MapTile {
                        terrain: tile.terrain,
                        walkable: tile.walkable(),
                        building: None,
                    });
                }
            }
            for plan in world.buildings_in_chunk(coord) {
                for p in plan.tiles.into_iter().filter(|p| p.chunk() == coord) {
                    if let Some(i) = window.index(p) {
                        let cell = tiles[i].as_mut().unwrap();
                        assert!(
                            cell.building.replace((plan.door, plan.storeys)).is_none(),
                            "overlapping footprints at {p:?}"
                        );
                    }
                }
            }
        }
    }
    writeln!(
        out,
        "y,x_min,x_max_exclusive,terrain,walkable,building_door_x,building_door_y,storeys"
    )?;
    for (y, row) in tiles.chunks_exact(SIDE as usize).enumerate() {
        let mut x = window.min.x;
        for run in row.chunk_by(|a, b| a == b) {
            let cell = run[0].unwrap();
            let end = x + run.len() as i32;
            write!(
                out,
                "{},{x},{end},{:?},{}",
                window.min.y + y as i32,
                cell.terrain,
                cell.walkable
            )?;
            if let Some((door, storeys)) = cell.building {
                writeln!(out, ",{},{},{}", door.x, door.y, storeys)?;
            } else {
                writeln!(out, ",,,")?;
            }
            x = end;
        }
    }
    out.flush()
}

fn main() -> io::Result<()> {
    use SettlementKind::{Metro, Regional};
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let windows = match args.as_slice() {
        [] => [(42, Metro, None), (101, Regional, None)],
        [mode] if mode == "--native" => [
            (42, Metro, Some(NATIVE_42)),
            (101, Metro, Some(Point::new(43659, -205122))),
        ],
        [mode] if mode == "--native-map" => return native_map(&mut out),
        _ => {
            return Err(io::Error::other(
                "usage: housing_mix_district [--native | --native-map]",
            ));
        }
    };
    writeln!(
        out,
        "seed,tier,settlement,center_x,center_y,radius_m,min_x,min_y,max_x_exclusive,max_y_exclusive,area_m2,version_before,version_after,door_x,door_y,kind_before,kind_after,storeys_before,storeys_after,declared_before,declared_after,units_before,units_after,band_before,band_after,footprint_clipped,pair_settlement,block_x,block_y,block_min_x,block_min_y,block_max_x_exclusive,block_max_y_exclusive,block_fully_inside,both_addresses_inside,other_door_x,other_door_y,other_before,other_after,sidewalk_x,sidewalk_y,public_component_v24,pair_route_tiles"
    )?;
    for (seed, tier, native_door) in windows {
        census(&mut out, seed, tier, native_door)?;
        out.flush()?;
    }
    Ok(())
}
