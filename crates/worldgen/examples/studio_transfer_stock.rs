//! Exact stock transfers and ward forecasts, or a quick local receiver lookup.
//! cargo run --release -p worldgen --example studio_transfer_stock -- OUTPUT_DIR SEED [X Y]
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use worldgen::{Point, regional::RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() < 2 {
        return Err("provide OUTPUT_DIR SEED [X Y ... | --timings]".into());
    }
    let dir = PathBuf::from(&args[0]);
    let seed = args[1].parse()?;
    let start = Instant::now();
    let w = RegionalWorld::new(seed).ok_or("no world")?;
    eprintln!(
        "seed {seed}, {} wards, startup {:.3}s",
        w.studio_transfer_centers().count(),
        start.elapsed().as_secs_f64()
    );
    if args.get(2).is_some_and(|v| v == "--timings") {
        let centers: Vec<_> = w.studio_transfer_centers().collect();
        println!("seed,ward_x,ward_y,funded_units,first_lookup_us,warm_lookup_us,first_chunk_us");
        for &point in centers.iter().step_by((centers.len() / 128).max(1)) {
            let now = Instant::now();
            let Some(b) = w.studio_ward_budget_at(point) else {
                continue;
            };
            let cold = now.elapsed().as_micros();
            let now = Instant::now();
            std::hint::black_box(w.studio_ward_budget_at(point));
            let warm = now.elapsed().as_micros();
            let now = Instant::now();
            std::hint::black_box(w.chunk(point.chunk()));
            let chunk = now.elapsed().as_micros();
            println!(
                "{seed},{},{},{},{cold},{warm},{chunk}",
                point.x, point.y, b.funded_units
            );
        }
        return Ok(());
    }
    if args.len() > 2 {
        if !(args.len() - 2).is_multiple_of(2) {
            return Err("expected pairs of x y".into());
        }
        for xy in args[2..].chunks_exact(2) {
            let p = Point::new(xy[0].parse()?, xy[1].parse()?);
            println!("point {p:?} ward {:?}", w.studio_ward_budget_at(p));
            for t in w.studio_transfers_near(p) {
                println!(
                    "{:?} inward {:?} street {:?} {} homes, donors {:?}",
                    t.receiver.site.entrance,
                    t.receiver.site.inward,
                    t.receiver.street,
                    t.receiver.site.units,
                    t.donors
                        .iter()
                        .map(|d| (d.door, d.units, d.walking_metres))
                        .collect::<Vec<_>>()
                );
            }
        }
        eprintln!("lookup {:.3}s", start.elapsed().as_secs_f64());
        return Ok(());
    }
    let workers = std::thread::available_parallelism()?.get().min(12);
    w.resolve_studio_wards(workers);
    fs::create_dir_all(&dir)?;
    let file =
        |name: &str| File::create(dir.join(format!("{name}-{seed}.csv"))).map(BufWriter::new);
    let mut wards = file("wards")?;
    let mut sites = file("sites")?;
    let mut donors = file("donors")?;
    writeln!(
        wards,
        "seed,tier,settlement,x,y,baseline_units,baseline_5_9,baseline_50_up,estimated_land_m2,target_5_9,target_50_up,allocated_50_up,eligible_stacks,eligible_units,searched_blocks,fit_blocks,funded_projects,funded_units"
    )?;
    writeln!(
        sites,
        "seed,settlement,ward_x,ward_y,entrance_x,entrance_y,street_x,street_y,inward_x,inward_y,units,donors,max_walk"
    )?;
    writeln!(
        donors,
        "seed,entrance_x,entrance_y,old_x,old_y,units,walk_m,route"
    )?;
    for b in w.studio_ward_budgets() {
        writeln!(
            wards,
            "{seed},{:?},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            b.tier,
            b.settlement,
            b.center.x,
            b.center.y,
            b.baseline_units,
            b.baseline_small,
            b.baseline_large,
            b.estimated_land_m2,
            b.target_small,
            b.target_large,
            b.allocated_large,
            b.candidate_buildings,
            b.candidate_units,
            b.examined_frontages,
            b.fitted_frontages,
            b.funded_buildings,
            b.funded_units
        )?;
    }
    let mut n = 0;
    let mut homes = 0;
    for t in w.studio_transfers() {
        let b = &t.receiver;
        let e = b.site.entrance;
        n += 1;
        homes += usize::from(b.site.units);
        writeln!(
            sites,
            "{seed},{},{},{},{},{},{},{},{},{},{},{},{}",
            b.settlement,
            b.neighborhood.x,
            b.neighborhood.y,
            e.x,
            e.y,
            b.street.x,
            b.street.y,
            b.site.inward.x,
            b.site.inward.y,
            b.site.units,
            t.donors.len(),
            t.donors.iter().map(|d| d.walking_metres).max().unwrap()
        )?;
        for d in &t.donors {
            let route = d
                .route
                .iter()
                .map(|p| format!("{}:{}", p.x, p.y))
                .collect::<Vec<_>>()
                .join("|");
            writeln!(
                donors,
                "{seed},{},{},{},{},{},{},{}",
                e.x, e.y, d.door.x, d.door.y, d.units, d.walking_metres, route
            )?;
        }
    }
    eprintln!(
        "seed {seed}, {n} projects moving {homes} homes, total {:.3}s",
        start.elapsed().as_secs_f64()
    );
    Ok(())
}
