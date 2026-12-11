use sandbox_world::Sandbox;
use serde::Deserialize;
use std::{env, error::Error, fs, hint::black_box, path::PathBuf, time::Instant};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Deserialize)]
struct Tour {
    seed: u64,
    version: u32,
    business: Point,
    positions: Vec<StoreyPosition>,
}

/// Compare two lookup paths on the same in-building positions from a native tour.
/// Timing covers the access query and stair classification on an already loaded checkpoint.
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let directory = PathBuf::from(args.next().ok_or("give a native shop tour directory")?);
    if args.next().is_some() {
        return Err("expected one tour directory".into());
    }
    let tour: Tour = serde_json::from_slice(&fs::read(directory.join("shop-flat-tour.json"))?)?;
    let world = Sandbox::from_json(&fs::read_to_string(
        directory.join("shop-flat-checkpoint.json"),
    )?)?;
    assert_eq!(
        (tour.seed, tour.version),
        (world.seed(), world.generation_version())
    );
    let building = world.active_interior().ok_or("checkpoint is outside")?;
    assert_eq!(tour.business, building.id);
    let positions: Vec<_> = tour
        .positions
        .into_iter()
        .filter(|at| {
            building
                .floor(at.level)
                .is_some_and(|f| f.cell(at.point).is_some())
        })
        .collect();
    let cached = world
        .active_shop_access()
        .ok_or("checkpoint needs a fitted shop")?;
    let addressed = world.shop_access_at(building.id).unwrap();
    assert_eq!(cached, &addressed);
    assert!(!positions.is_empty());

    let observe = |at: &StoreyPosition, borrowed: bool| {
        let world = black_box(&world);
        if borrowed {
            world
                .active_shop_access()
                .unwrap()
                .is_exterior_stair_cell(at.point, at.level)
        } else {
            world
                .shop_access_at(black_box(building.id))
                .unwrap()
                .is_exterior_stair_cell(at.point, at.level)
        }
    };
    for at in &positions {
        assert_eq!(observe(at, true), observe(at, false));
    }
    const PASSES_PER_BATCH: usize = 32;
    let mut times = [vec![], vec![]];
    for round in 0..6 {
        // Alternate which query sees the route first.
        for borrowed in [round % 2 == 0, round % 2 != 0] {
            let start = Instant::now();
            for _ in 0..PASSES_PER_BATCH {
                for at in &positions {
                    black_box(observe(black_box(at), borrowed));
                }
            }
            times[usize::from(borrowed)].push(start.elapsed().as_nanos());
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "seed": tour.seed, "version": tour.version, "building": building.id,
            "in_building_positions": positions.len(), "passes_per_batch": PASSES_PER_BATCH,
            "addressed_ns_per_batch": times[0], "cached_ns_per_batch": times[1]
        })
    );
    Ok(())
}
