//! Export actual v29 motel gateway denominators, complete site addresses and five-lane road witnesses.
//! cargo run --release -p worldgen --example motel_siting -- OUT_DIR [SEEDS...]
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
use worldgen::regional::{MOTEL_REGION_GENERATOR_VERSION, RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("provide OUTPUT_DIR")?);
    fs::create_dir_all(&dir)?;
    let mut seeds = args.map(|s| s.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds.extend([42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]);
    }
    let writer = |name: &str| File::create(dir.join(name)).map(BufWriter::new);
    let mut sites = writer("sites.csv")?;
    let mut stats = writer("gateways.csv")?;
    let mut roads = writer("access.csv")?;
    writeln!(
        sites,
        "seed,settlement,other,tier,class,entrance_x,entrance_y,inward_x,inward_y,front_bays,rear_bays,parking_stalls,road_x,road_y,shoulder_x,shoulder_y,walkway_x,walkway_y,road_route_m,land_m2,min_x,min_y,max_x,max_y,context,ordinary_entrances_150m"
    )?;
    writeln!(
        stats,
        "seed,tier,eligible_directional_links,selected_directional_links,checked_frontages,placed_motels,guest_rooms,context"
    )?;
    writeln!(
        roads,
        "seed,entrance_x,entrance_y,role,lane,from_x,from_y,to_x,to_y"
    )?;
    for seed in seeds {
        let start = Instant::now();
        let w =
            RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).ok_or("no region")?;
        for v in w.motel_siting_stats() {
            writeln!(
                stats,
                "{seed},{:?},{},{},{},{},{},{:?}",
                v.tier,
                v.eligible_approaches,
                v.selected_approaches,
                v.checked_frontages,
                v.filled_sites,
                v.guest_rooms,
                v.context
            )?;
        }
        for b in w.motels() {
            let s = b.site;
            let e = s.entrance;
            let (lo, hi) = b.parcel_bounds();
            let paved_or_indoor = (lo.y..hi.y)
                .flat_map(|y| (lo.x..hi.x).map(move |x| worldgen::Point::new(x, y)))
                .filter(|&p| s.contains(p) || b.paving_at(p).is_some())
                .count();
            writeln!(
                sites,
                "{seed},{},{},{:?},{:?},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:?},{}",
                b.settlement,
                b.road[1],
                b.tier,
                b.road_class,
                e.x,
                e.y,
                s.inward.x,
                s.inward.y,
                s.front_bays,
                s.rear_bays,
                b.parking_bays().count(),
                b.street.x,
                b.street.y,
                b.access.x,
                b.access.y,
                b.sidewalk.x,
                b.sidewalk.y,
                b.approach_metres,
                paved_or_indoor,
                lo.x,
                lo.y,
                hi.x,
                hi.y,
                b.context,
                b.nearby_ordinary
                    .map_or_else(String::new, |n| n.to_string())
            )?;
            for (i, (a, z)) in b.vehicle_lanes().enumerate() {
                writeln!(
                    roads,
                    "{seed},{},{},vehicle,{i},{},{},{},{}",
                    e.x, e.y, a.x, a.y, z.x, z.y
                )?;
            }
            writeln!(
                roads,
                "{seed},{},{},pedestrian,0,{},{},{},{}",
                e.x, e.y, b.street.x, b.street.y, e.x, e.y
            )?;
        }
        println!(
            "seed {seed}: {} motels, {:.2} s including world startup",
            w.motels().len(),
            start.elapsed().as_secs_f64()
        );
    }
    Ok(())
}
