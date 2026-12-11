//! Enumerate every reserved gateway and every actual mixed-use hotel on the v31 map.
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use worldgen::region::{RoadClass, SettlementKind};
use worldgen::regional::{HOTEL_INTERIOR_REGION_GENERATOR_VERSION, RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("hotel_frontages OUTPUT_DIR [SEEDS...]")?);
    let mut seeds = args.map(|n| n.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]
    }
    fs::create_dir_all(&out)?;
    let mut sites = BufWriter::new(File::create(out.join("sites.csv"))?);
    let mut budgets = BufWriter::new(File::create(out.join("budgets.csv"))?);
    let mut timing = BufWriter::new(File::create(out.join("timing.csv"))?);
    let mut hosts = BufWriter::new(File::create(out.join("hosts.csv"))?);
    writeln!(
        hosts,
        "seed,tier,settlements,hosts_with_collector_or_highway,reserved_approaches,fitted_hotels"
    )?;
    writeln!(
        sites,
        "seed,context,tier,settlement,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,curb_x,curb_y,road_to,road_class,ordinary_50m,ordinary_150m,link_grade_envelope_m,height_span_m"
    )?;
    writeln!(
        budgets,
        "seed,tier,host,road_to,class,blocks,road_faces,unsuitable_curbs,sampled_frontages,protected,terrain,density,lower_rank,filled"
    )?;
    writeln!(timing, "seed,create_ms,first_gateway_ms,rest_of_state_ms")?;
    for seed in seeds {
        let t = Instant::now();
        let w = RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION)
            .ok_or("no v31")?;
        let create = t.elapsed().as_millis();
        let t = Instant::now();
        let first = w.first_corridor_hotel();
        let first_ms = t.elapsed().as_millis();
        eprintln!(
            "{seed} first gateway {:?}",
            first.map(|b| (b.site.entrance, b.site.inward, b.street, b.frontage))
        );
        let t = Instant::now();
        for b in w.hotel_buildings() {
            let s = b.site;
            let (context, fields) = if let Some(f) = b.frontage {
                (
                    "Corridor",
                    format!(
                        "{},{},{},{:?},{},{},{:.3}",
                        f.curb.x,
                        f.curb.y,
                        f.link[1],
                        f.class,
                        f.neighboring_plots_50m,
                        f.neighboring_plots_150m,
                        f64::from(f.road_separation_squared).sqrt()
                    ),
                )
            } else {
                ("Core", ",,,,,,".into())
            };
            writeln!(
                sites,
                "{seed},{context},{:?},{},{},{},{},{},{},{},{fields},{}",
                b.tier,
                b.settlement,
                s.entrance.x,
                s.entrance.y,
                s.inward.x,
                s.inward.y,
                b.street.x,
                b.street.y,
                b.grade_variation_metres
            )?;
        }
        for (s, link, class, f) in w.hotel_corridor_stats() {
            writeln!(
                budgets,
                "{seed},{:?},{},{},{class:?},{},{},{},{},{},{},{},{},{}",
                s.kind,
                s.id,
                link[1],
                f.blocks_examined,
                f.road_faces,
                f.unsuitable_curbs,
                f.frontages_examined,
                f.blocked_by_property,
                f.blocked_by_ground,
                f.blocked_by_neighbors,
                f.lower_rank,
                f.sites
            )?;
        }
        for tier in [
            SettlementKind::Metro,
            SettlementKind::Regional,
            SettlementKind::Town,
        ] {
            let places: Vec<_> = w
                .atlas()
                .settlements()
                .iter()
                .filter(|s| s.kind == tier)
                .collect();
            let connected = places
                .iter()
                .filter(|s| {
                    w.atlas().roads().iter().any(|r| {
                        r.class >= RoadClass::Collector && (r.from == s.id || r.to == s.id)
                    })
                })
                .count();
            let reserved = w
                .hotel_corridor_stats()
                .filter(|(s, _, _, _)| s.kind == tier)
                .count();
            let fitted: usize = w
                .hotel_corridor_stats()
                .filter(|(s, _, _, _)| s.kind == tier)
                .map(|(_, _, _, f)| f.sites)
                .sum();
            writeln!(
                hosts,
                "{seed},{tier:?},{},{connected},{reserved},{fitted}",
                places.len()
            )?;
        }
        writeln!(
            timing,
            "{seed},{create},{first_ms},{}",
            t.elapsed().as_millis()
        )?;
        sites.flush()?;
        budgets.flush()?;
        timing.flush()?;
        hosts.flush()?;
    }
    Ok(())
}
