//! Compare occupied v31 and v32 grade geometry and unchanged drivable named-road surfaces.
#[path = "common/building_context.rs"]
mod building_context;
#[path = "common/hotel_incident_roads.rs"]
mod hotel_incident_roads;
use building_context::{Box2, neighbors, road_surfaces, roads, strips};
use hotel_incident_roads::host_arterial_axes;
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};
use worldgen::{
    Terrain,
    regional::{
        HALL_HOTEL_REGION_GENERATOR_VERSION, HOTEL_INTERIOR_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("hall_hotel_context OUTPUT [SEEDS]")?);
    let mut seeds: Vec<u64> = args.map(|v| v.parse()).collect::<Result<_, _>>()?;
    if seeds.is_empty() {
        seeds = vec![
            42, 731, 20261117, 101, 271828, 806573, 260319, 11282026, 31122026,
        ]
    }
    fs::create_dir_all(&dir)?;
    let mut out = BufWriter::new(File::create(dir.join("context.csv"))?);
    let mut ledger = BufWriter::new(File::create(dir.join("neighbors.csv"))?);
    let mut history = BufWriter::new(File::create(dir.join("prior_hotels.csv"))?);
    writeln!(
        out,
        "seed,program,tier,host,entrance_x,entrance_y,inward_x,inward_y,link_to,class,other_grade_50m,other_grade_150m,prior_homes,current_homes,grade_m2,nearest_old_road_m,named_old_road_m,lobby_to_old_road_m,stalls,nearest_stall_m,vehicle_lanes,old_grade_grass,old_grade_field,grade_suites,storey1_suites,storey2_suites,host_collector_axis_m,host_highway_axis_m"
    )?;
    writeln!(
        ledger,
        "seed,hotel_x,hotel_y,prior_x,prior_y,kind,homes,distance_m"
    )?;
    writeln!(
        history,
        "seed,prior_grand_sites,prior_motels,added_hall_hotels"
    )?;
    for seed in seeds {
        let old =
            RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
        let now = RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
        let preserved: BTreeMap<_, _> = now
            .hotel_buildings()
            .iter()
            .map(|b| (b.site.entrance, b))
            .collect();
        assert_eq!(preserved.len(), old.hotel_buildings().len());
        for b in old.hotel_buildings() {
            let current = preserved[&b.site.entrance];
            assert_eq!(b.site, current.site);
            assert_eq!(b.frontage, current.frontage);
            assert_eq!(b.plan(), current.plan());
        }
        let motels: BTreeMap<_, _> = now.motels().iter().map(|b| (b.site.entrance, b)).collect();
        assert_eq!(motels.len(), old.motels().len());
        for b in old.motels() {
            let current = motels[&b.site.entrance];
            assert_eq!(b.site, current.site);
            assert_eq!(b.parcel_bounds(), current.parcel_bounds());
            assert_eq!(b.plan(), current.plan());
        }
        for b in now.hall_hotels() {
            let s = b.site;
            let p = s.entrance;
            let (lo, hi) = s.bounds();
            let bounds = Box2 { lo, hi };
            let plan = b.plan();
            assert!(plan.dwellings.is_empty());
            let plate = strips(plan.tiles.iter().copied());
            let before = neighbors(&old, p, &plate, bounds);
            let after = neighbors(&now, p, &plate, bounds);
            assert_eq!(before, after, "changed old neighbor {seed} {p:?}");
            let near = before.values().filter(|r| r.distance2 <= 50 * 50).count();
            let h0: usize = before.values().map(|r| r.units).sum();
            let h1: usize = after.values().map(|r| r.units).sum();
            let f = b.frontage;
            assert!(
                old.road_link_route(f.link[0], f.link[1])
                    .unwrap()
                    .contains(&b.street)
            );
            let (any, approach) = roads(&old, b.street, &[b.sidewalk], &plate, bounds);
            let (named, _) = road_surfaces(&old, b.street, &[b.sidewalk], &plate, bounds, |q| {
                old.road_link_covers(f.link[0], f.link[1], q)
            });
            let lots = b
                .parking_bays()
                .map(|(lo, hi)| Box2 { lo, hi })
                .collect::<Vec<_>>();
            let nearest = plate
                .iter()
                .flat_map(|r| lots.iter().map(|l| r.distance2(*l)))
                .min()
                .unwrap();
            let [collector, highway] = host_arterial_axes(&old, b.settlement, p, &plate);
            let mut grass = 0;
            let mut field = 0;
            for &q in &plan.tiles {
                match old.tile(q).terrain {
                    Terrain::Grass => grass += 1,
                    Terrain::Field => field += 1,
                    v => panic!("covered prior {v:?}"),
                }
            }
            writeln!(
                out,
                "{seed},{:?},{:?},{},{},{},{},{},{},{:?},{near},{},{h0},{h1},{},{any:.3},{named:.3},{:.3},{},{:.3},{},{grass},{field},{},{},{},{collector},{highway}",
                s.program,
                b.tier,
                b.settlement,
                p.x,
                p.y,
                s.inward.x,
                s.inward.y,
                f.link[1],
                f.class,
                before.len(),
                plan.tiles.len(),
                approach[0],
                lots.len(),
                f64::from(nearest).sqrt(),
                b.vehicle_lanes().count(),
                s.guest_rooms(seed, 0).len(),
                s.guest_rooms(seed, 1).len(),
                s.guest_rooms(seed, 2).len()
            )?;
            for (q, r) in before {
                writeln!(
                    ledger,
                    "{seed},{},{},{},{},{:?},{},{:.3}",
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    r.kind,
                    r.units,
                    f64::from(r.distance2).sqrt()
                )?;
            }
        }
        writeln!(
            history,
            "{seed},{},{},{}",
            preserved.len(),
            motels.len(),
            now.hall_hotels().len()
        )?;
        out.flush()?;
        ledger.flush()?;
        history.flush()?;
        eprintln!(
            "{seed}: {} added, {} prior grand + {} motels preserved",
            now.hall_hotels().len(),
            preserved.len(),
            motels.len()
        );
    }
    Ok(())
}
