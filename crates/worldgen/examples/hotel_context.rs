//! Compare every prior neighborhood and occupied grade footprint around generated v30 hotels.
#[path = "common/building_context.rs"]
mod building_context;
#[path = "common/hotel_incident_roads.rs"]
mod hotel_incident_roads;
use building_context::{Box2, neighbors, roads, strips};
use hotel_incident_roads::host_arterial_axes;
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};
use worldgen::{
    BuildingKind,
    regional::{HOTEL_REGION_GENERATOR_VERSION, MOTEL_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::FloorEdgeKind,
};

fn floor_counts(counts: &[usize]) -> String {
    counts
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("|")
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("hotel_context OUTPUT_DIR [SEEDS...]")?);
    let mut seeds = args.map(|s| s.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]
    }
    fs::create_dir_all(&out)?;
    let mut context = BufWriter::new(File::create(out.join("context.csv"))?);
    let mut ledger = BufWriter::new(File::create(out.join("neighbor-buildings.csv"))?);
    writeln!(
        context,
        "seed,settlement,tier,entrance_x,entrance_y,center_distance_m,grade_m2,storeys,guest_rooms,rooms_by_floor,other_v29_buildings_50m,other_v29_buildings_150m,v29_homes_150m,v30_homes_150m,other_v30_hotels_150m,hotel_grade_to_v29_road_m,lobby_approach_to_old_road_m,public_exterior_doors,old_grade_terrain,single_entry_guest_bath_pairs,terrace_suites,single_entry_by_floor,terrace_by_floor,host_collector_axis_m,host_highway_axis_m"
    )?;
    writeln!(
        ledger,
        "seed,hotel_x,hotel_y,existing_x,existing_y,kind,homes,grade_separation_m"
    )?;
    for seed in seeds {
        let old =
            RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).ok_or("no v29")?;
        let new =
            RegionalWorld::with_version(seed, HOTEL_REGION_GENERATOR_VERSION).ok_or("no v30")?;
        for b in new.hotel_buildings() {
            let e = b.site.entrance;
            let plan = b.plan();
            let floor = plan.resolved_storeys.as_ref().ok_or("missing storeys")?;
            let ground = floor.floor(0).ok_or("missing ground")?;
            let (lo, hi) = b.site.bounds();
            let bounds = Box2 { lo, hi };
            let plate = strips(plan.tiles.iter().copied());
            let before = neighbors(&old, e, &plate, bounds);
            let mut after = neighbors(&new, e, &plate, bounds);
            let n = after.len();
            after.retain(|_, v| v.kind != BuildingKind::Hotel);
            let other_hotels = n - after.len();
            assert_eq!(before, after, "changed neighborhood around {seed}/{e:?}");
            let count_50 = before.values().filter(|v| v.distance2 <= 50 * 50).count();
            let homes: usize = before.values().map(|v| v.units).sum();
            let (road, walks) = roads(&old, b.street, &[b.sidewalk], &plate, bounds);
            let entrances = ground
                .edges
                .iter()
                .filter(|edge| {
                    matches!(edge.kind, FloorEdgeKind::Door { .. })
                        && (ground.cell(edge.a).is_none() || ground.cell(edge.b).is_none())
                })
                .count();
            let strict: Vec<_> = floor
                .floors
                .iter()
                .map(|f| b.site.guest_rooms(seed, f.level).len())
                .collect();
            let terrace: Vec<_> = floor
                .floors
                .iter()
                .map(|f| b.site.terrace_rooms(seed, f.level).len())
                .collect();
            let rooms: Vec<_> = strict.iter().zip(&terrace).map(|(a, b)| a + b).collect();
            let total: usize = rooms.iter().sum();
            let per_level = floor_counts(&rooms);
            let [collector, highway] = host_arterial_axes(&old, b.settlement, e, &plate);
            let center = new
                .atlas()
                .settlements()
                .iter()
                .find(|s| s.id == b.settlement)
                .unwrap()
                .center;
            let center_distance =
                f64::from((e.x - center.x).pow(2) + (e.y - center.y).pow(2)).sqrt();
            let mut land = std::collections::BTreeMap::new();
            for &p in &plan.tiles {
                *land
                    .entry(format!("{:?}", old.tile(p).terrain))
                    .or_insert(0) += 1;
            }
            let terrain = land
                .iter()
                .map(|(t, count)| format!("{t}:{count}"))
                .collect::<Vec<_>>()
                .join("|");
            writeln!(
                context,
                "{seed},{},{:?},{},{},{center_distance:.1},{},{},{total},{per_level},{count_50},{},{homes},{homes},{other_hotels},{road:.3},{:.3},{entrances},{terrain},{},{},{},{},{collector},{highway}",
                b.settlement,
                b.tier,
                e.x,
                e.y,
                plan.tiles.len(),
                floor.floors.len(),
                before.len(),
                walks[0],
                strict.iter().sum::<usize>(),
                terrace.iter().sum::<usize>(),
                floor_counts(&strict),
                floor_counts(&terrace)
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
        context.flush()?;
        ledger.flush()?;
        eprintln!(
            "seed {seed}: {} matched hotel neighborhoods",
            new.hotel_buildings().len()
        );
    }
    Ok(())
}
