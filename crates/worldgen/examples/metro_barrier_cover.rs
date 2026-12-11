//! Split the survey's combined other-cover probes using only the base regional atlas.
//! Read the request CSV emitted by tools/metro_growth_barriers.py on stdin.
use std::error::Error;
use std::io::{self, BufRead, Write};
use worldgen::{
    Point,
    region::{LandUse, RegionAtlas},
};

const REQUEST_HEADER: &str = "seed,phase,left,top,other_probes,relief_m";

fn replay(atlas: &RegionAtlas, x: i32, y: i32) -> Result<([u16; 6], u16), Box<dyn Error>> {
    let mut cover = [0; 6];
    let (mut low, mut high) = (u16::MAX, u16::MIN);
    for j in 0..4 {
        for i in 0..4 {
            // Same exact metre coordinates and precedence as metro_land_budget.
            let point = Point::new(x + 125 + i * 250, y + 125 + j * 250);
            let sample = atlas.sample(point).ok_or("survey probe outside region")?;
            low = low.min(sample.elevation_m);
            high = high.max(sample.elevation_m);
            if sample.settlement.is_some() {
                continue;
            }
            let dry = atlas.is_dry_ground(point);
            let category = match sample.land_use {
                LandUse::Pasture | LandUse::Cropland if dry => continue,
                LandUse::Water if atlas.is_lake(point) => 0,
                LandUse::Water => 1,
                LandUse::Wetland => 2,
                LandUse::Woodland if dry => 3,
                LandUse::Woodland => 4,
                _ => 5,
            };
            cover[category] += 1;
        }
    }
    Ok((cover, high - low))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut input = io::stdin().lock().lines();
    let header = input.next().ok_or("missing cover probe header")??;
    if header.trim_start_matches('\u{feff}') != REQUEST_HEADER {
        return Err("unexpected cover probe columns".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,phase,left,top,lake,river,wetland,dry_woodland,nondry_woodland,other_nondry"
    )?;
    let mut active: Option<(u64, RegionAtlas)> = None;
    for row in input {
        let row = row?;
        let fields: Vec<_> = row.split(',').collect();
        let [seed, phase, x, y, expected_probes, expected_relief] = fields.as_slice() else {
            return Err(format!("invalid cover probe request {row:?}").into());
        };
        let seed: u64 = seed.parse()?;
        let (phase, x, y): (u16, i32, i32) = (phase.parse()?, x.parse()?, y.parse()?);
        let (expected_probes, expected_relief): (u16, u16) =
            (expected_probes.parse()?, expected_relief.parse()?);
        if active.as_ref().is_none_or(|(current, _)| *current != seed) {
            active = Some((seed, RegionAtlas::with_connected_lakes(seed)));
        }
        let (cover, relief) = replay(&active.as_ref().unwrap().1, x, y)?;
        if cover.iter().sum::<u16>() != expected_probes || relief != expected_relief {
            return Err(
                format!("cover or relief differs from survey at {seed}/{phase}/{x}/{y}").into(),
            );
        }
        let [
            lake,
            river,
            wetland,
            dry_woodland,
            nondry_woodland,
            other_nondry,
        ] = cover;
        writeln!(
            out,
            "{seed},{phase},{x},{y},{lake},{river},{wetland},{dry_woodland},{nondry_woodland},{other_nondry}"
        )?;
    }
    out.flush()?;
    Ok(())
}
