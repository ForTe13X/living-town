//! Export exact v27 site and dwelling budgets and four matched one-kilometre district counts.
//! cargo run --locked --release -p worldgen --example studio_district -- OUTPUT_DIR [SEEDS...]
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
use worldgen::{
    BuildingKind, ChunkCoord, Point,
    region::SettlementKind,
    regional::{
        COMPACT_ATTACHED_REGION_GENERATOR_VERSION, RegionalWorld, STUDIO_REGION_GENERATOR_VERSION,
        STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
    },
};

const SEEDS: [u64; 7] = [42, 731, 20261117, 101, 271828, 806573, 260319];
const SIDE: i32 = 1000;
type Stock = BTreeMap<Point, (usize, usize)>;

fn output(dir: &Path, name: &str, header: &str) -> std::io::Result<BufWriter<File>> {
    let mut w = BufWriter::new(File::create(dir.join(name))?);
    writeln!(w, "{header}")?;
    Ok(w)
}

fn stock(world: &RegionalWorld, min: Point) -> Stock {
    let mut by_door = Stock::new();
    let start = min.chunk();
    let end = Point::new(min.x + SIDE - 1, min.y + SIDE - 1).chunk();
    for cy in start.y..=end.y {
        for cx in start.x..=end.x {
            let c = ChunkCoord::new(cx, cy);
            for p in world.buildings_in_chunk(c) {
                if p.door.chunk() != c
                    || !(min.x..min.x + SIDE).contains(&p.door.x)
                    || !(min.y..min.y + SIDE).contains(&p.door.y)
                {
                    continue;
                }
                assert!(p.kind != BuildingKind::Apartment || !p.dwellings.is_empty());
                let units = p
                    .dwellings
                    .len()
                    .max(usize::from(p.kind == BuildingKind::House));
                // The v26 regional census counts each vertically interlocked row
                // dwelling in the two-unit structure category.
                let size = if units == 1
                    && p.kind == BuildingKind::House
                    && world
                        .attached_bay_at(p.door)
                        .is_some_and(|b| b.compact && b.rear_wall_offsets != [0, 0])
                {
                    2
                } else {
                    units
                };
                assert!(by_door.insert(p.door, (units, size)).is_none());
            }
        }
    }
    by_door
}

fn capacity_mix(buildings: usize, units: usize) -> (usize, usize) {
    let large = (units - 52 * buildings) / 14;
    let small = buildings - large;
    assert_eq!(small * 52 + large * 66, units);
    (small, large)
}

fn windows(seed: u64, w: &RegionalWorld) -> Vec<(&'static str, Point)> {
    match seed {
        42 => vec![("metro_preflight", Point::new(51766, -213394))],
        101 => {
            let metro = w
                .atlas()
                .settlements()
                .iter()
                .find(|s| s.kind == SettlementKind::Metro)
                .unwrap();
            vec![
                ("metro_preflight", Point::new(43159, -205622)),
                ("regional_preflight", Point::new(-118977, 289669)),
                (
                    "metro_west55",
                    Point::new(
                        metro.center.x - metro.radius * 55 / 100 - 500,
                        metro.center.y - 500,
                    ),
                ),
            ]
        }
        _ => vec![],
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = args.next().ok_or("provide an output directory")?;
    let dir = Path::new(&out);
    fs::create_dir_all(dir)?;
    let mut selected = args.collect::<Vec<_>>();
    let transfer = selected.first().is_some_and(|s| s == "--transfer");
    if transfer {
        selected.remove(0);
    }
    let mut seeds = selected
        .into_iter()
        .map(|s| s.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    if seeds.is_empty() {
        seeds.extend(SEEDS);
    }
    if transfer {
        return transfer_windows(dir, &seeds);
    }
    let mut budgets = output(
        dir,
        "budgets.csv",
        "seed,settlement,tier,center_x,center_y,reserved_buildings,reserved_units,filled_buildings,filled_units,unfilled_buildings,unfilled_units,reserved_52,reserved_66,filled_52,filled_66",
    )?;
    let mut sites = output(
        dir,
        "sites.csv",
        "seed,settlement,center_x,center_y,block_x,block_y,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,sidewalk_x,sidewalk_y,units,displaced_units",
    )?;
    let mut areas = output(
        dir,
        "windows.csv",
        "seed,window,version,min_x,min_y,side,buildings,dwellings,new_studio_buildings,new_studio_units,units_1,units_2,units_3_4,units_5_9,units_10_19,units_20_49,units_50_plus",
    )?;
    for seed in seeds {
        let new = RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION)
            .ok_or("v27 unavailable")?;
        let studios = new.studio_buildings();
        for b in new.studio_budgets() {
            let (rs, rl) = capacity_mix(b.reserved_buildings, b.reserved_units);
            let (fs, fl) = capacity_mix(b.filled_buildings, b.filled_units);
            let live: Vec<_> = studios
                .iter()
                .filter(|s| s.settlement == b.settlement && s.neighborhood == b.center)
                .collect();
            assert_eq!(live.len(), b.filled_buildings);
            assert_eq!(live.iter().filter(|s| s.site.units == 52).count(), fs);
            assert_eq!(live.iter().filter(|s| s.site.units == 66).count(), fl);
            writeln!(
                budgets,
                "{seed},{},{:?},{},{},{},{},{},{},{},{},{rs},{rl},{fs},{fl}",
                b.settlement,
                b.tier,
                b.center.x,
                b.center.y,
                b.reserved_buildings,
                b.reserved_units,
                b.filled_buildings,
                b.filled_units,
                b.reserved_buildings - b.filled_buildings,
                b.reserved_units - b.filled_units
            )?;
        }
        for b in studios {
            let d = b.site;
            writeln!(
                sites,
                "{seed},{},{},{},{},{},{},{},{},{},{},{},{},{},{},0",
                b.settlement,
                b.neighborhood.x,
                b.neighborhood.y,
                b.block.x,
                b.block.y,
                d.entrance.x,
                d.entrance.y,
                d.inward.x,
                d.inward.y,
                b.street.x,
                b.street.y,
                b.sidewalk.x,
                b.sidewalk.y,
                d.units
            )?;
        }
        let districts = windows(seed, &new);
        if !districts.is_empty() {
            let old = RegionalWorld::with_version(seed, COMPACT_ATTACHED_REGION_GENERATOR_VERSION)
                .ok_or("v26 unavailable")?;
            for (name, min) in districts {
                let baseline = stock(&old, min);
                let revised = stock(&new, min);
                for (door, counts) in &baseline {
                    assert_eq!(revised.get(door), Some(counts));
                }
                for door in revised.keys().filter(|p| !baseline.contains_key(p)) {
                    assert_eq!(new.studio_building_at(*door).unwrap().site.entrance, *door);
                }
                for (version, stock) in [(old.version(), &baseline), (new.version(), &revised)] {
                    let mut bands = [0; 7];
                    let mut total = 0;
                    let mut gained = (0, 0);
                    for (&p, &(units, size)) in stock {
                        if units == 0 {
                            continue;
                        }
                        let band = match size {
                            1 => 0,
                            2 => 1,
                            3..=4 => 2,
                            5..=9 => 3,
                            10..=19 => 4,
                            20..=49 => 5,
                            _ => 6,
                        };
                        bands[band] += units;
                        total += units;
                        if !baseline.contains_key(&p) {
                            gained.0 += 1;
                            gained.1 += units;
                        }
                    }
                    let [a, b, c, d, e, f, g] = bands;
                    writeln!(
                        areas,
                        "{seed},{name},{version},{},{},{SIDE},{},{total},{},{},{a},{b},{c},{d},{e},{f},{g}",
                        min.x,
                        min.y,
                        stock.len(),
                        gained.0,
                        gained.1
                    )?;
                }
            }
        }
    }
    budgets.flush()?;
    sites.flush()?;
    areas.flush()?;
    Ok(())
}

/// Clip both sides by their own doors. A walk of up to 600 m may cross the census window.
fn transfer_windows(dir: &Path, seeds: &[u64]) -> Result<(), Box<dyn Error>> {
    let mut out = output(
        dir,
        "transfer-windows.csv",
        "seed,window,min_x,min_y,v27_total,v28_total,v27_5_9,v28_5_9,v27_50_plus,v28_50_plus,removed_stacks,removed_units,added_projects,added_units,net_units",
    )?;
    for &seed in seeds {
        let old =
            RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION).ok_or("no v27")?;
        let new = RegionalWorld::with_version(seed, STUDIO_TRANSFER_REGION_GENERATOR_VERSION)
            .ok_or("no v28")?;
        for (name, min) in windows(seed, &old) {
            let a = stock(&old, min);
            let b = stock(&new, min);
            let total = |s: &Stock| s.values().map(|v| v.0).sum::<usize>();
            let band = |s: &Stock, lo, hi| {
                s.values()
                    .filter(|v| (lo..=hi).contains(&v.1))
                    .map(|v| v.0)
                    .sum::<usize>()
            };
            let removed: Vec<_> = a.iter().filter(|(p, _)| !b.contains_key(p)).collect();
            let added: Vec<_> = b.iter().filter(|(p, _)| !a.contains_key(p)).collect();
            for &(_, &(n, _)) in &removed {
                assert!((5..=9).contains(&n));
            }
            for &(p, &(n, _)) in &added {
                assert!(matches!(n, 52 | 66));
                assert_eq!(new.studio_building_at(*p).unwrap().site.units as usize, n);
            }
            for (p, n) in &a {
                if let Some(m) = b.get(p) {
                    assert_eq!(n, m);
                }
            }
            let lost = removed.iter().map(|r| r.1.0).sum::<usize>();
            let built = added.iter().map(|r| r.1.0).sum::<usize>();
            let net = total(&b) as isize - total(&a) as isize;
            assert_eq!(net, built as isize - lost as isize);
            writeln!(
                out,
                "{seed},{name},{},{},{},{},{},{},{},{},{},{lost},{},{built},{net}",
                min.x,
                min.y,
                total(&a),
                total(&b),
                band(&a, 5, 9),
                band(&b, 5, 9),
                band(&a, 50, usize::MAX),
                band(&b, 50, usize::MAX),
                removed.len(),
                added.len()
            )?;
        }
    }
    Ok(())
}
