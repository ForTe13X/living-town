use super::{Tier, Window, geometry};
use std::{collections::BTreeMap, error::Error};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point,
    regional::{INDUSTRY_REGION_GENERATOR_VERSION, RegionalWorld, WALKUP_REGION_GENERATOR_VERSION},
    storeys::{BuildingStoreys, FloorCellKind},
};

fn apartments(world: &RegionalWorld, window: Window) -> BTreeMap<Point, BuildingPlan> {
    let mut plans = BTreeMap::new();
    let first = window.min().chunk();
    let last = window.end().chunk();
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            for plan in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if plan.kind == BuildingKind::Apartment && window.contains(plan.door) {
                    plans.entry(plan.id).or_insert(plan);
                }
            }
        }
    }
    plans
}

fn dwelling_counts(plan: &BuildingPlan) -> BTreeMap<i8, usize> {
    let mut counts = BTreeMap::new();
    for dwelling in &plan.dwellings {
        *counts.entry(dwelling.entrance.level).or_default() += 1;
    }
    counts
}

fn changed_floors(old: &BuildingStoreys, new: &BuildingStoreys) -> u16 {
    assert_eq!(old.stairs, new.stairs);
    assert_eq!(old.floors.len(), new.floors.len());
    let mut mask = 0;
    for (previous, current) in old.floors.iter().zip(&new.floors) {
        assert_eq!(previous.level, current.level);
        if previous == current {
            continue;
        }
        let level = current.level;
        assert!((1..16).contains(&level));
        assert!(
            previous
                .cells
                .iter()
                .map(|c| c.point)
                .eq(current.cells.iter().map(|c| c.point))
        );
        let doors = |floor: &worldgen::storeys::FloorPlan| {
            floor
                .cells
                .iter()
                .filter(|c| c.kind == FloorCellKind::Door)
                .count()
        };
        assert_eq!(doors(current), doors(previous) + 2);
        mask |= 1 << level;
    }
    mask
}

fn check_private_access(
    old: &BuildingPlan,
    new: &BuildingPlan,
    layout: &BuildingStoreys,
    mask: u16,
) {
    for (previous, unit) in old.dwellings.iter().zip(&new.dwellings) {
        let level = unit.entrance.level;
        if mask & (1 << level) == 0 {
            assert_eq!(previous, unit);
            continue;
        }
        let floor = layout.floor(level).unwrap();
        let landing = layout
            .stairs
            .iter()
            .find(|flight| flight.upper.level == level)
            .unwrap()
            .upper;
        let shared = previous.entrance;
        let private = unit.entrance;
        for gate in [shared, private] {
            // Closing either gate must isolate the entire dwelling even when
            // the neighbor and every possible route via other floors are open.
            let reached = layout.reachable_cells(landing, |door| door != gate);
            assert!(
                unit.cells
                    .iter()
                    .all(|&point| !reached
                        .contains(&worldgen::storeys::StoreyPosition { point, level })),
                "bypass at {gate:?}"
            );
        }
        let entered = layout.reachable_cells(landing, |door| door == shared || door == private);
        for &point in &unit.cells {
            if !floor.props.iter().any(|prop| prop.point == point) {
                assert!(
                    entered.contains(&worldgen::storeys::StoreyPosition { point, level }),
                    "unreachable private room at {point:?} on {level}"
                );
            }
        }
    }
}

pub(super) fn run(seeds: &[u64]) -> Result<(), Box<dyn Error>> {
    println!(
        "seed,window_x,window_y,apartments,selected,no_fit,modified,changed_storeys,dwellings,neighbor_pairs,v14_neighbor_graph_repeats,v15_neighbor_graph_repeats"
    );
    for &seed in seeds {
        let old = RegionalWorld::with_version(seed, INDUSTRY_REGION_GENERATOR_VERSION)
            .ok_or("v14 region")?;
        let new = RegionalWorld::with_version(seed, WALKUP_REGION_GENERATOR_VERSION)
            .ok_or("v15 region")?;
        for window in Tier::Suburb.windows(old.atlas()) {
            let previous = apartments(&old, window);
            let current = apartments(&new, window);
            assert!(previous.keys().eq(current.keys()));
            let mut selected = 0;
            let mut no_fit = 0;
            let mut modified = 0;
            let mut levels = 0;
            let mut dwellings = 0;
            let mut streets = BTreeMap::<i32, Vec<(i32, u128, u128)>>::new();
            for (id, base) in &previous {
                let revised = &current[id];
                assert!(
                    base.tiles == revised.tiles
                        && base.props == revised.props
                        && base.room_tiles == revised.room_tiles
                );
                assert_eq!(dwelling_counts(base), dwelling_counts(revised));
                dwellings += revised.dwellings.len();
                let a = base
                    .resolved_storeys
                    .as_ref()
                    .ok_or("unfitted suburban apartment")?;
                let b = revised
                    .resolved_storeys
                    .as_ref()
                    .ok_or("missing candidate plan")?;
                let fitted = old.walkup_candidate_levels(*id);
                let changed = changed_floors(a, b);
                check_private_access(base, revised, b, changed);
                assert_eq!(
                    changed,
                    fitted.unwrap_or_default(),
                    "seed {seed}, building {id:?}"
                );
                selected += usize::from(fitted.is_some());
                no_fit += usize::from(fitted == Some(0));
                modified += usize::from(changed != 0);
                levels += changed.count_ones();
                let before = geometry::signatures(a, &[*id], true);
                let after = geometry::signatures(b, &[*id], true);
                assert_eq!(before.occupied, after.occupied);
                assert_eq!(before.portal_graph != after.portal_graph, changed != 0);
                streets.entry(id.y).or_default().push((
                    id.x,
                    before.portal_graph,
                    after.portal_graph,
                ));
            }
            let (mut neighbors, mut repeat_before, mut repeat_after) = (0, 0, 0);
            for street in streets.values_mut() {
                street.sort_unstable();
                for pair in street.windows(2).filter(|pair| pair[1].0 - pair[0].0 <= 32) {
                    neighbors += 1;
                    repeat_before += usize::from(pair[0].1 == pair[1].1);
                    repeat_after += usize::from(pair[0].2 == pair[1].2);
                }
            }
            println!(
                "{seed},{},{},{},{selected},{no_fit},{modified},{levels},{dwellings},{neighbors},{repeat_before},{repeat_after}",
                window.center.x,
                window.center.y,
                current.len()
            );
        }
    }
    Ok(())
}
