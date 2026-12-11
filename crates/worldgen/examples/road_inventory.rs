//! Release audit of generated road lengths. Run
//! `cargo run --release --locked -p worldgen --example road_inventory`.
//! Pass seeds or `--step METRES` after the Cargo separator `--`.
//!
//! Nominal kilometres are exact within each source's integer vector catalogue
//! after collinear union. They overlap across rows and have no regional sum.
//! Rendered kilometres are centreline estimates using the composed tile.
//! When a road sits on a higher-priority road surface, the lower layer reports
//! shared kilometres. This includes junction shoulders as well as coincident
//! linework. A suppressed county axis within a settlement has its own column.
//! The two sampling phases' difference measures sensitivity to probe positions.
//! Farm drives, sidewalks, and isolated objective overlays are outside scope.

use std::{
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::regional::{
    RegionalWorld,
    road_inventory::{RoadLayer, RoadOutcome, measure},
};

const DEFAULT_SEEDS: [u64; 3] = [42, 731, 20261117];
const DEFAULT_STEP: u32 = 64;
const METRES_PER_MILE: f64 = 1609.344;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut seeds = Vec::new();
    let mut step = DEFAULT_STEP;
    while let Some(argument) = args.next() {
        if argument == "--step" {
            step = args
                .next()
                .ok_or("--step requires an interval in metres")?
                .parse()?;
        } else {
            seeds.push(argument.parse()?);
        }
    }
    if step == 0 {
        return Err("The maximum sampling interval must be positive".into());
    }
    let seeds = if seeds.is_empty() {
        &DEFAULT_SEEDS
    } else {
        seeds.as_slice()
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    write!(
        out,
        "generator_version,seed,layer,max_interval_m,unique_spans,probes,nominal_km,rendered_km,rendered_miles"
    )?;
    for outcome in RoadOutcome::ALL {
        write!(out, ",{}_km", outcome.name())?;
    }
    writeln!(out, ",rendered_phase_difference_km")?;
    for &seed in seeds {
        let world = RegionalWorld::new(seed)
            .ok_or_else(|| format!("Could not generate region for seed {seed}"))?;
        let inventory = measure(&world, step).ok_or("No stitched road catalogue available")?;
        for layer in RoadLayer::ALL {
            let row = inventory.layer(layer);
            write!(
                out,
                "{},{seed},{},{},{},{},{:.3},{:.3},{:.3}",
                world.version(),
                layer.name(),
                inventory.max_interval_m,
                row.unique_spans,
                row.probes,
                row.nominal_m / 1_000.0,
                row.rendered_m() / 1_000.0,
                row.rendered_m() / METRES_PER_MILE,
            )?;
            for outcome in RoadOutcome::ALL {
                write!(out, ",{:.3}", row.metres(outcome) / 1_000.0)?;
            }
            writeln!(out, ",{:.3}", row.phase_difference_m() / 1_000.0)?;
        }
        let probes = RoadLayer::ALL
            .iter()
            .map(|&layer| inventory.layer(layer).probes)
            .sum::<u64>();
        write!(
            out,
            "{},{seed},rendered_total,{step},,{probes},,{:.3},{:.3}",
            world.version(),
            inventory.rendered_m() / 1_000.0,
            inventory.rendered_m() / METRES_PER_MILE,
        )?;
        for outcome in RoadOutcome::ALL {
            if matches!(outcome, RoadOutcome::Paved | RoadOutcome::Bridge) {
                let metres = RoadLayer::ALL
                    .iter()
                    .map(|&layer| inventory.layer(layer).metres(outcome))
                    .sum::<f64>();
                write!(out, ",{:.3}", metres / 1_000.0)?;
            } else {
                write!(out, ",")?;
            }
        }
        writeln!(out, ",{:.3}", inventory.phase_difference_m() / 1_000.0)?;
        out.flush()?;
    }
    Ok(())
}
