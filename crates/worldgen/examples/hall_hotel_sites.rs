//! Export every actual low-rise indoor-hall hotel and every reserved named-road approach.
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use worldgen::{
    hall_hotel::HallHotelProgram,
    regional::{HALL_HOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("hall_hotel_sites OUTPUT [SEEDS]")?);
    let mut seeds: Vec<u64> = args.map(|v| v.parse()).collect::<Result<_, _>>()?;
    if seeds.is_empty() {
        seeds = vec![
            42, 731, 20261117, 101, 271828, 806573, 260319, 11282026, 31122026,
        ]
    }
    fs::create_dir_all(&dir)?;
    let mut sites = BufWriter::new(File::create(dir.join("sites.csv"))?);
    let mut budgets = BufWriter::new(File::create(dir.join("budgets.csv"))?);
    let mut times = BufWriter::new(File::create(dir.join("timing.csv"))?);
    writeln!(
        sites,
        "seed,program,tier,host,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,curb_x,curb_y,road_to,class,ordinary_50m,ordinary_150m,envelope_named_road_m,stalls,height_span_m"
    )?;
    writeln!(
        budgets,
        "seed,program,tier,host,road_to,road_faces,unsuitable_curbs,considered,protected,density,ground,parking,lower_rank,filled"
    )?;
    writeln!(
        times,
        "seed,create_ms,first_compact_ms,first_dining_ms,remaining_state_ms"
    )?;
    for seed in seeds {
        let t = Instant::now();
        let w = RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
        let creation = t.elapsed().as_millis();
        let t = Instant::now();
        let compact = w.first_hall_hotel(HallHotelProgram::Compact32);
        let first = t.elapsed().as_millis();
        let t = Instant::now();
        let dining = w.first_hall_hotel(HallHotelProgram::Dining34);
        let second = t.elapsed().as_millis();
        eprintln!(
            "{seed} first compact {:?}, dining {:?}",
            compact.map(|b| (b.site, b.street)),
            dining.map(|b| (b.site, b.street))
        );
        let t = Instant::now();
        for b in w.hall_hotels() {
            let s = b.site;
            let f = b.frontage;
            writeln!(
                sites,
                "{seed},{:?},{:?},{},{},{},{},{},{},{},{},{},{},{:?},{},{},{:.3},{},{}",
                s.program,
                b.tier,
                b.settlement,
                s.entrance.x,
                s.entrance.y,
                s.inward.x,
                s.inward.y,
                b.street.x,
                b.street.y,
                f.curb.x,
                f.curb.y,
                f.link[1],
                f.class,
                f.neighboring_plots_50m,
                f.neighboring_plots_150m,
                f64::from(f.road_separation_squared).sqrt(),
                b.parking_bays().count(),
                b.grade_variation_metres
            )?;
        }
        for (s, program, link, f) in w.hall_hotel_siting_stats() {
            writeln!(
                budgets,
                "{seed},{program:?},{:?},{},{},{},{},{},{},{},{},{},{},{}",
                s.kind,
                s.id,
                link[1],
                f.road_faces,
                f.unsuitable_curbs,
                f.frontages_examined,
                f.blocked_by_property,
                f.blocked_by_neighbors,
                f.blocked_by_ground,
                f.blocked_by_parking,
                f.lower_rank,
                f.sites
            )?;
        }
        writeln!(
            times,
            "{seed},{creation},{first},{second},{}",
            t.elapsed().as_millis()
        )?;
        sites.flush()?;
        budgets.flush()?;
        times.flush()?;
    }
    Ok(())
}
