//! Export the actual v30 catalogue and central-district placement denominators.
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use worldgen::regional::{HOTEL_REGION_GENERATOR_VERSION, RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("hotel_siting OUTPUT_DIR [SEEDS...]")?);
    let mut seeds = args.map(|s| s.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]
    }
    fs::create_dir_all(&out)?;
    let mut sites = BufWriter::new(File::create(out.join("hotels.csv"))?);
    let mut districts = BufWriter::new(File::create(out.join("precincts.csv"))?);
    let mut time = BufWriter::new(File::create(out.join("timings.csv"))?);
    writeln!(
        sites,
        "seed,settlement,tier,block_x,block_y,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,old_entrances_150m,grade_variation_m"
    )?;
    writeln!(
        districts,
        "seed,tier,district,blocks,frontages,rejected_property,rejected_ground,rejected_neighbors,accepted"
    )?;
    writeln!(
        time,
        "seed,world_ms,first_fitted_precinct_ms,remaining_catalogue_ms"
    )?;
    for seed in seeds {
        let start = Instant::now();
        let w = RegionalWorld::with_version(seed, HOTEL_REGION_GENERATOR_VERSION)
            .ok_or("region unavailable")?;
        let world_ms = start.elapsed().as_millis();
        let start = Instant::now();
        let first = w.first_hotel();
        eprintln!(
            "seed={seed} first={:?}",
            first.map(|b| (b.site.entrance, b.site.inward, b.tier))
        );
        let first_ms = start.elapsed().as_millis();
        let start = Instant::now();
        for b in w.hotel_buildings() {
            writeln!(
                sites,
                "{seed},{},{:?},{},{},{},{},{},{},{},{},{},{}",
                b.settlement,
                b.tier,
                b.block.x,
                b.block.y,
                b.site.entrance.x,
                b.site.entrance.y,
                b.site.inward.x,
                b.site.inward.y,
                b.street.x,
                b.street.y,
                b.neighboring_entrances,
                b.grade_variation_metres
            )?;
        }
        for (i, (tier, s)) in w.hotel_siting_stats().enumerate() {
            writeln!(
                districts,
                "{seed},{tier:?},{i},{},{},{},{},{},{}",
                s.blocks_examined,
                s.frontages_examined,
                s.blocked_by_property,
                s.blocked_by_ground,
                s.blocked_by_neighbors,
                s.sites
            )?;
        }
        writeln!(
            time,
            "{seed},{world_ms},{first_ms},{}",
            start.elapsed().as_millis()
        )?;
        sites.flush()?;
        districts.flush()?;
        time.flush()?;
    }
    Ok(())
}
