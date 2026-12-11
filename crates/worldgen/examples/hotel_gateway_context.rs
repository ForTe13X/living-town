//! Measure actual v30/v31 occupied polygons, housing units and the named road at each new hotel.
#[path = "common/building_context.rs"]
mod building_context;
use building_context::{Box2, neighbors, road_surfaces, roads, strips};
use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};
use worldgen::{
    Terrain,
    regional::{
        HOTEL_INTERIOR_REGION_GENERATOR_VERSION, HOTEL_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("hotel_gateway_context OUTPUT_DIR [SEEDS...]")?,
    );
    let mut seeds = args.map(|s| s.parse()).collect::<Result<Vec<u64>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![42, 731, 20261117, 101, 271828, 806573, 260319, 11282026]
    }
    fs::create_dir_all(&out)?;
    let mut context = BufWriter::new(File::create(out.join("context.csv"))?);
    let mut neighbors_file = BufWriter::new(File::create(out.join("neighbors.csv"))?);
    writeln!(
        context,
        "seed,tier,settlement,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,curb_x,curb_y,link_to,link_class,other_grade_50m,other_grade_150m,v30_homes_150m,v31_homes_150m,nearest_old_road_m,selected_old_link_m,lobby_to_selected_link_m,walk_steps,footprint_m2,single_entry_suites,terrace_suites"
    )?;
    writeln!(
        neighbors_file,
        "seed,hotel_x,hotel_y,prior_x,prior_y,kind,homes,separation_m"
    )?;
    for seed in seeds {
        let old = RegionalWorld::with_version(seed, HOTEL_REGION_GENERATOR_VERSION)
            .ok_or("v30 unavailable")?;
        let w = RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION)
            .ok_or("v31 unavailable")?;
        let original: BTreeSet<_> = old
            .hotel_buildings()
            .iter()
            .map(|b| (b.site.entrance, b.site.inward, b.street))
            .collect();
        assert_eq!(
            original,
            w.hotel_buildings()
                .iter()
                .filter(|b| b.frontage.is_none())
                .map(|b| (b.site.entrance, b.site.inward, b.street))
                .collect()
        );
        let mut sites = 0;
        for b in w.hotel_buildings() {
            let Some(f) = b.frontage else { continue };
            sites += 1;
            let site = b.site;
            let p = site.entrance;
            let (lo, hi) = site.bounds();
            let bounds = Box2 { lo, hi };
            let plan = b.plan();
            let plate = strips(plan.tiles.iter().copied());
            assert!(plan.dwellings.is_empty());
            let before = neighbors(&old, p, &plate, bounds);
            let after = neighbors(&w, p, &plate, bounds);
            assert_eq!(
                before, after,
                "changed active property beside {seed} / {p:?}"
            );
            let close = before.values().filter(|v| v.distance2 <= 50 * 50).count();
            let prior_homes: usize = before.values().map(|v| v.units).sum();
            let current_homes: usize = after.values().map(|v| v.units).sum();
            assert!(
                old.road_link_route(f.link[0], f.link[1])
                    .unwrap()
                    .contains(&b.street)
            );
            let actual = old
                .atlas()
                .roads()
                .iter()
                .find(|r| {
                    [r.from.min(r.to), r.from.max(r.to)]
                        == [f.link[0].min(f.link[1]), f.link[0].max(f.link[1])]
                })
                .unwrap();
            assert_eq!(actual.class, f.class);
            assert!(old.road_link_covers(f.link[0], f.link[1], f.curb));
            assert_eq!(old.tile(f.curb).terrain, Terrain::Road);
            let (any, _) = roads(&old, b.street, &[b.sidewalk], &plate, bounds);
            let (named, lobby) =
                road_surfaces(&old, b.street, &[b.sidewalk], &plate, bounds, |q| {
                    old.road_link_covers(f.link[0], f.link[1], q)
                });
            let walk = b.street_to_lobby().count() - 1;
            let strict: usize = (0..=7).map(|z| site.guest_rooms(seed, z).len()).sum();
            let terrace: usize = (0..=7).map(|z| site.terrace_rooms(seed, z).len()).sum();
            writeln!(
                context,
                "{seed},{:?},{},{},{},{},{},{},{},{},{},{},{:?},{close},{},{prior_homes},{current_homes},{any:.3},{named:.3},{:.3},{walk},{},{strict},{terrace}",
                b.tier,
                b.settlement,
                p.x,
                p.y,
                site.inward.x,
                site.inward.y,
                b.street.x,
                b.street.y,
                f.curb.x,
                f.curb.y,
                f.link[1],
                f.class,
                before.len(),
                lobby[0],
                plan.tiles.len()
            )?;
            for (id, prior) in before {
                writeln!(
                    neighbors_file,
                    "{seed},{},{},{},{},{:?},{},{:.3}",
                    p.x,
                    p.y,
                    id.x,
                    id.y,
                    prior.kind,
                    prior.units,
                    f64::from(prior.distance2).sqrt()
                )?;
            }
        }
        context.flush()?;
        neighbors_file.flush()?;
        eprintln!(
            "seed {seed}: {sites} new road frontages, {} prior addresses preserved",
            original.len()
        );
    }
    Ok(())
}
