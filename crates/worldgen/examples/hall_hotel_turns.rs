//! Measure existing driveable highway turnoffs at a supplied catalogue of compact hotel sites.
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};
use worldgen::{
    Point,
    hall_hotel::{HallHotelProgram, HallHotelSite},
    regional::{HOTEL_INTERIOR_REGION_GENERATOR_VERSION, RegionalWorld},
};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let source = PathBuf::from(
        args.next()
            .ok_or("hall_hotel_turns SITES_CSV OUTPUT_CSV [SEEDS...]")?,
    );
    let file = PathBuf::from(args.next().ok_or("output required")?);
    let seeds: Vec<u64> = args.map(|s| s.parse()).collect::<Result<_, _>>()?;
    let content = fs::read_to_string(source)?;
    let mut lines = content.lines();
    let columns: Vec<_> = lines.next().ok_or("missing header")?.split(',').collect();
    let mut sites = BTreeMap::new();
    for line in lines {
        let values: Vec<_> = line.split(',').collect();
        let field = |name| {
            values[columns
                .iter()
                .position(|&v| v == name)
                .expect("unknown column")]
        };
        if field("program") != "Compact32" {
            continue;
        }
        let seed: u64 = field("seed").parse()?;
        if !seeds.is_empty() && !seeds.contains(&seed) {
            continue;
        }
        let site = HallHotelSite {
            entrance: Point::new(field("entrance_x").parse()?, field("entrance_y").parse()?),
            inward: Point::new(field("inward_x").parse()?, field("inward_y").parse()?),
            program: HallHotelProgram::Compact32,
        };
        let link = [field("host").parse()?, field("road_to").parse()?];
        sites
            .entry(seed)
            .or_insert_with(Vec::new)
            .push((site, link));
    }
    let mut w = BufWriter::new(File::create(file)?);
    writeln!(
        w,
        "seed,entrance_x,entrance_y,link_from,link_to,arm_selection,found_150m,first_arm_x,first_arm_y,direction_x,direction_y,width_m,run_m,municipal_grid,other_host_incident_class,grade_to_junction_m,grade_to_first_24m_lane_m"
    )?;
    for (seed, group) in sites {
        let old =
            RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
        for (site, link) in group {
            let turns = old.hall_hotel_road_turns(site, link, 150);
            for (name, out) in ["nearest", "same_side"].into_iter().zip(turns) {
                let p = site.entrance;
                write!(w, "{seed},{},{},{},{},{name}", p.x, p.y, link[0], link[1])?;
                if let Some(t) = out {
                    let class = t
                        .other_incident_link
                        .map(|v| format!("{v:?}"))
                        .unwrap_or_default();
                    writeln!(
                        w,
                        ",true,{},{},{},{},{},{},{},{class},{:.3},{:.3}",
                        t.branch.x,
                        t.branch.y,
                        t.direction.x,
                        t.direction.y,
                        t.width_metres,
                        t.run_metres,
                        t.municipal_street,
                        f64::from(t.junction_distance2).sqrt(),
                        f64::from(t.lane_distance2).sqrt()
                    )?;
                } else {
                    writeln!(w, ",false,,,,,,,,,,")?;
                }
            }
        }
        w.flush()?;
        eprintln!("measured prior road connections at seed {seed}");
    }
    Ok(())
}
