//! Measure the cold first regional query, warmed tile/owner lookup and full streamed plan queries.
use std::{env, error::Error, hint::black_box, time::Instant};
use worldgen::{Point, regional::RegionalWorld};

fn time_each(iterations: usize, mut action: impl FnMut(usize)) -> f64 {
    let start = Instant::now();
    for i in 0..iterations {
        action(i);
    }
    start.elapsed().as_secs_f64() * 1e9 / iterations as f64
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("hotel_timing SEED VERSION ENTRANCE_X ENTRANCE_Y".into());
    }
    let seed = args[0].parse()?;
    let version = args[1].parse()?;
    let entrance = Point::new(args[2].parse()?, args[3].parse()?);
    let start = Instant::now();
    let w = RegionalWorld::with_version(seed, version).ok_or("unsupported version")?;
    let init = start.elapsed().as_secs_f64();
    let start = Instant::now();
    black_box(w.tile(entrance));
    let cold = start.elapsed().as_secs_f64() * 1e3;
    let viewport: Vec<_> = (-20..=20)
        .flat_map(|dy| (-24..=24).map(move |dx| Point::new(entrance.x + dx, entrance.y + dy)))
        .collect();
    let chunks: Vec<_> = viewport
        .iter()
        .map(|p| p.chunk())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    for &c in &chunks {
        black_box(w.chunk(c));
        black_box(w.buildings_in_chunk(c));
    }
    let tile = time_each(viewport.len() * 48, |i| {
        black_box(w.tile(viewport[i % viewport.len()]));
    });
    let owner = time_each(viewport.len() * 48, |i| {
        black_box(w.building_id_at(viewport[i % viewport.len()]));
    });
    let chunk = time_each(chunks.len() * 8, |i| {
        black_box(w.chunk(chunks[i % chunks.len()]));
    }) / 1e3;
    let plans = time_each(chunks.len() * 8, |i| {
        black_box(w.buildings_in_chunk(chunks[i % chunks.len()]));
    }) / 1e3;
    println!(
        "seed,version,world_seconds,first_tile_ms,warm_tile_ns,warm_owner_ns,warm_chunk_us,warm_buildings_us"
    );
    println!("{seed},{version},{init:.3},{cold:.3},{tile:.1},{owner:.1},{chunk:.1},{plans:.1}");
    Ok(())
}
