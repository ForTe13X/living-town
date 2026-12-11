//! Measure two creations of the same world in one process plus equivalent streamed queries.
use std::{
    env,
    error::Error,
    fs::File,
    hint::black_box,
    io::{BufRead, BufReader},
    time::Instant,
};
use worldgen::{Point, regional::RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let seed: u64 = args.next().ok_or("SEED")?.parse()?;
    let version: u32 = args.next().ok_or("VERSION")?.parse()?;
    let file = File::open(args.next().ok_or("sites.csv")?)?;
    let input = BufReader::new(file);
    let mut probes = vec![];
    let mut road = vec![];
    let mut town = vec![];
    let mut lines = input.lines();
    let header = lines.next().ok_or("missing header")??;
    let cols: Vec<_> = header.split(',').collect();
    let find = |name| cols.iter().position(|v| *v == name).unwrap();
    let (s, x, y, dx, dy, rx, ry, c) = (
        find("seed"),
        find("entrance_x"),
        find("entrance_y"),
        find("inward_x"),
        find("inward_y"),
        find("road_x"),
        find("road_y"),
        find("context"),
    );
    for line in lines {
        let line = line?;
        let v: Vec<_> = line.split(',').collect();
        if v[s].parse::<u64>()? != seed {
            continue;
        }
        let e = Point::new(v[x].parse()?, v[y].parse()?);
        let inward = Point::new(v[dx].parse()?, v[dy].parse()?);
        let street = Point::new(v[rx].parse()?, v[ry].parse()?);
        for px in -12..=12 {
            for py in -12..=12 {
                probes.push(Point::new(e.x + px, e.y + py))
            }
        }
        road.push(street);
        if v[c] == "TownNeighborhood" {
            town.push(Point::new(
                street.x - 45 * inward.x,
                street.y - 45 * inward.y,
            ));
        }
    }
    if probes.is_empty() || town.is_empty() {
        return Err("no matched motel and town samples".into());
    }
    println!(
        "seed,version,creation,sites,create_ms,first_tile_us,tile_ns,warm_road_tile_ns,warm_adjacent_town_tile_ns,warm_owner_ns,chunk_us"
    );
    for creation in [1, 2] {
        let start = Instant::now();
        let w = RegionalWorld::with_version(seed, version).ok_or("no region")?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        let instant = Instant::now();
        black_box(w.tile(probes[0]));
        let first = instant.elapsed().as_secs_f64() * 1e6;
        let bench = |points: &[Point], passes: usize, owner: bool| {
            let start = Instant::now();
            for _ in 0..passes {
                for &p in points {
                    if owner {
                        black_box(w.building_id_at(p));
                    } else {
                        black_box(w.tile(p));
                    }
                }
            }
            start.elapsed().as_secs_f64() * 1e9 / (passes * points.len()) as f64
        };
        bench(&probes, 1, false);
        let tile = bench(&probes, 3, false);
        let road_ns = bench(&road, 100, false);
        let town_ns = bench(&town, 100, false);
        let owner = bench(&probes, 2, true);
        let start = Instant::now();
        for _ in 0..4 {
            for &p in &road {
                black_box(w.chunk(p.chunk()));
            }
        }
        let chunk = start.elapsed().as_secs_f64() * 1e6 / (4 * road.len()) as f64;
        println!(
            "{seed},{version},{creation},{},{elapsed:.3},{first:.3},{tile:.1},{road_ns:.1},{town_ns:.1},{owner:.1},{chunk:.2}",
            w.motels().len()
        );
    }
    Ok(())
}
