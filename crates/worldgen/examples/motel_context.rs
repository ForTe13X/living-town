//! Match former and generated grade building footprints within 50 and 150 metres of
//! every motel. Measure Euclidean guest approach / road-polygon distances separately.
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};
#[path = "common/building_context.rs"]
mod building_context;
use building_context::{Box2, neighbors, roads, strips};
use worldgen::regional::{
    MOTEL_REGION_GENERATOR_VERSION, RegionalWorld, STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("provide OUTPUT_DIR")?);
    fs::create_dir_all(&dir)?;
    let mut seeds = args.map(|s| s.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds.extend([42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]);
    }
    let mut stats = BufWriter::new(File::create(dir.join("context.csv"))?);
    let mut ledger = BufWriter::new(File::create(dir.join("neighbor-buildings.csv"))?);
    writeln!(
        stats,
        "seed,context,entrance_x,entrance_y,front_bays,rear_bays,indoor_m2,other_grade_50m,other_grade_150m,v28_homes_150m,v29_homes_150m,nearest_road_m,guest_road_p10_m,guest_road_median_m,guest_road_p90_m"
    )?;
    writeln!(
        ledger,
        "seed,motel_x,motel_y,other_x,other_y,kind,housing_units,polygon_distance_m"
    )?;
    for seed in seeds {
        let old = RegionalWorld::with_version(seed, STUDIO_TRANSFER_REGION_GENERATOR_VERSION)
            .ok_or("no v28")?;
        let w =
            RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).ok_or("no v29")?;
        for b in w.motels() {
            let e = b.site.entrance;
            let plan = b.plan();
            let plate = strips(plan.tiles.iter().copied());
            let (lo, hi) = b.site.bounds();
            let bounds = Box2 { lo, hi };
            let before = neighbors(&old, e, &plate, bounds);
            let after = neighbors(&w, e, &plate, bounds);
            assert_eq!(
                before, after,
                "changed old parcel around seed {seed}, {e:?}"
            );
            let homes: usize = before.values().map(|n| n.units).sum();
            let close = before.values().filter(|n| n.distance2 <= 50 * 50).count();
            let approaches: Vec<_> = b
                .site
                .guest_rooms(seed)
                .into_iter()
                .map(|g| g.outside)
                .collect();
            let (near, dist) = roads(&old, b.street, &approaches, &plate, bounds);
            let n = dist.len() - 1;
            let median = (dist[n / 2] + dist[n.div_ceil(2)]) / 2.0;
            writeln!(
                stats,
                "{seed},{:?},{},{},{},{},{},{close},{},{homes},{homes},{near:.3},{:.3},{median:.3},{:.3}",
                b.context,
                e.x,
                e.y,
                b.site.front_bays,
                b.site.rear_bays,
                plan.tiles.len(),
                before.len(),
                dist[n / 10],
                dist[n * 9 / 10]
            )?;
            for (id, v) in before {
                writeln!(
                    ledger,
                    "{seed},{},{},{},{},{:?},{},{:.3}",
                    e.x,
                    e.y,
                    id.x,
                    id.y,
                    v.kind,
                    v.units,
                    f64::from(v.distance2).sqrt()
                )?;
            }
        }
        stats.flush()?;
        ledger.flush()?;
        println!(
            "matched {} motel neighborhoods, seed {seed}",
            w.motels().len()
        );
    }
    Ok(())
}
