//! Measure resident decisions in generated addresses and optional archived checkpoints.
//! cargo run --release -p sandbox_world --example resident_paths -- 731 [save.json ...]
//! Set RESIDENT_TRACE_DIR to compare the complete serialized state after every tick.
use sandbox_world::Sandbox;
use serde_json::json;
use std::{
    env,
    error::Error,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Instant,
};
use worldgen::regional::SiteKind;

fn measure(mut world: Sandbox, label: &str, traces: Option<&Path>) -> Result<(), Box<dyn Error>> {
    const TICKS: usize = 512;
    // Exclude geography creation, decoding, terrain streaming, disk I/O and serialization.
    let initial = world.to_json()?;
    let mut timings = Vec::new();
    for _ in 0..7 {
        world = world.restore_json(&initial)?;
        let start = Instant::now();
        for _ in 0..TICKS {
            world.advance_inhabitants();
        }
        timings.push(start.elapsed().as_nanos() / TICKS as u128);
        std::hint::black_box(world.inhabitants());
    }
    timings.sort_unstable();
    if let Some(dir) = traces {
        world = world.restore_json(&initial)?;
        let mut out = BufWriter::new(fs::File::create(dir.join(format!("{label}.jsonl")))?);
        for _ in 0..TICKS {
            world.advance_inhabitants();
            let snapshot: serde_json::Value = serde_json::from_str(&world.to_json()?)?;
            serde_json::to_writer(&mut out, &snapshot)?;
            out.write_all(b"\n")?;
        }
        out.flush()?;
    }
    println!(
        "{}",
        json!({"sample":label, "seed":world.seed(), "level":world.player_level(),
        "people":world.inhabitants().len(), "median_ns_tick":timings[timings.len()/2], "ns_tick":timings})
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let seed = args.next().unwrap_or_else(|| "731".into()).parse()?;
    let traces = env::var_os("RESIDENT_TRACE_DIR").map(PathBuf::from);
    if let Some(dir) = &traces {
        fs::create_dir_all(dir)?;
    }
    let region = Sandbox::new_region(seed).ok_or("region unavailable")?;
    for kind in SiteKind::ALL {
        let game = if kind == SiteKind::Outpost {
            Sandbox::new_site_visit(seed, kind)
        } else {
            region.fresh_site_visit(kind)
        }
        .ok_or("building unavailable")?;
        measure(game, kind.slug(), traces.as_deref())?;
    }
    for (i, p) in args.enumerate() {
        let game = Sandbox::from_json(&fs::read_to_string(p)?)?;
        measure(game, &format!("archive-{}", i + 1), traces.as_deref())?;
    }
    Ok(())
}
