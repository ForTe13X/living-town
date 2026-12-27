use super::super::{NonGridBuildingRole as Role, RegionalWorld, build_non_grid_interior_fixtures};
use super::*;
use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, geom::cardinal_step};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Independently clip a segment against two slabs, including corner contact.
fn touches(rect: FloorRect, a: Local, b: Local) -> bool {
    let mut enter = 0.0f64;
    let mut leave = 1.0f64;
    for i in 0..2 {
        let travel = b[i] - a[i];
        if travel == 0 {
            if a[i] < rect.min[i] || a[i] > rect.max[i] {
                return false;
            }
        } else {
            let near = f64::from(rect.min[i] - a[i]) / f64::from(travel);
            let far = f64::from(rect.max[i] - a[i]) / f64::from(travel);
            enter = enter.max(near.min(far));
            leave = leave.min(near.max(far));
        }
    }
    enter <= leave
}

fn audit_floor(b: &NonGridBuilding, fx: &NonGridInteriorFixtures, level: i8) -> usize {
    let floor = fx.floor(level).unwrap();
    let max = b
        .obb
        .half_extents
        .map(|h| (h * 1000.) as i32 - OUTER_WALL_MM);
    let shell = FloorRect {
        min: max.map(|h| -h),
        max,
    };
    let obstacles = floor.obstacles().collect::<Vec<_>>();
    for (i, &rect) in obstacles.iter().enumerate() {
        assert!(rect.size().iter().all(|&x| x > 0) && shell.encloses(rect));
        assert!(
            !obstacles[..i].iter().any(|&r| r.intersects(rect)),
            "{} {level} intruding solid {rect:?}",
            b.id
        );
    }
    if b.storeys > 1 {
        assert!(floor.core.is_some(), "{} stair not fitted", b.id);
        assert_eq!(floor.core, fx.floor(0).unwrap().core);
    }
    let cells = fx
        .interior_tiles
        .iter()
        .map(|&p| (p, local_point(b, p)))
        .collect::<BTreeMap<_, _>>();
    let mut used = BTreeSet::new();
    let mut visited = BTreeSet::from([fx.entry]);
    let mut todo = VecDeque::from([fx.entry]);
    let mut shut = 0;
    while let Some(p) = todo.pop_front() {
        assert!(fx.walkable(level, p));
        for direction in 0..4 {
            let q = cardinal_step(p, direction);
            let Some(&at) = cells.get(&q) else {
                continue;
            };
            let clear = obstacles
                .iter()
                .all(|&r| !touches(r.expanded(WALK_CLEARANCE_MM), cells[&p], at));
            assert_eq!(
                clear,
                fx.allows_step(level, p, q),
                "{} {level} {p:?}->{q:?}",
                b.id
            );
            assert_eq!(clear, fx.allows_step(level, q, p));
            shut += usize::from(!clear);
            if clear && visited.insert(q) {
                todo.push_back(q);
            }
        }
    }
    assert_eq!(fx.reachable_tiles(level).collect::<BTreeSet<_>>(), visited);
    assert!(fx.storey_count == 1 || visited.contains(&fx.stair_tile));
    assert_eq!(fx.allows_step(level, fx.door, fx.entry), level == 0);
    assert_eq!(fx.walkable(level, fx.door), level == 0);
    let mut advertised = fx
        .anchors
        .iter()
        .filter(|a| a.level == level)
        .map(|a| (a.point, a.kind))
        .collect::<BTreeSet<_>>();
    for f in &floor.fixtures {
        let room = floor.rooms[f.room];
        assert!(used.insert(f.point) && advertised.remove(&(f.point, f.kind)));
        assert!(f.point != fx.entry && (b.storeys == 1 || f.point != fx.stair_tile));
        assert!(
            visited.contains(&f.point) && room.contains(cells[&f.point]) && room.encloses(f.bounds)
        );
        for &r in &obstacles {
            assert!(!r.expanded(WALK_CLEARANCE_MM).contains(cells[&f.point]));
            if r != f.bounds {
                assert!(!touches(r, cells[&f.point], f.bounds.center()));
            }
        }
    }
    assert!(advertised.is_empty());
    assert_eq!(floor.openings.len() + 1, floor.rooms.len());
    for gap in &floor.openings {
        assert!(visited.contains(&gap.inside) && fx.allows_step(level, gap.inside, gap.outside));
        assert!(touches(gap.gap, cells[&gap.inside], cells[&gap.outside]));
        assert!(floor.rooms[gap.room].contains(cells[&gap.inside]));
        assert!(floor.rooms[0].contains(cells[&gap.outside]));
    }
    shut
}

#[test]
fn fitted_rooms_keep_clear_access_to_advertised_uses_on_every_floor() {
    for seed in [42, 573114, 99173] {
        let w = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for b in w.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            groups.entry(b.role()).or_default().push(b);
        }
        assert_eq!(groups.len(), 11);
        let (mut floors, mut divided, mut fittings, mut walls, mut tight, mut cores) =
            (0, 0, 0, 0, 0, 0);
        for (role, mut group) in groups {
            group.sort_by_key(|b| (b.id ^ seed).wrapping_mul(0x9e3779b97f4a7c15));
            let mut small = group.clone();
            small.sort_by_key(|b| (b.obb.half_extents[0] * b.obb.half_extents[1]).to_bits());
            for b in group.into_iter().take(14).chain(small.into_iter().take(4)) {
                let fx = w.shared_town_interior(b.id).unwrap();
                assert_eq!(*fx, build_non_grid_interior_fixtures(*b));
                assert!(
                    !fx.toilets.is_empty() && !fx.vanities.is_empty(),
                    "{} sanitation",
                    b.id
                );
                if matches!(
                    role,
                    Role::ApartmentBlock
                        | Role::ResidentialHouse
                        | Role::HotelLodging
                        | Role::ClinicApothecary
                ) {
                    assert!(!fx.beds.is_empty(), "{} {role:?} no beds", b.id);
                }
                if matches!(role, Role::ApartmentBlock | Role::ResidentialHouse) {
                    assert!(
                        !fx.showers.is_empty() && fx.stoves().next().is_some(),
                        "{} home",
                        b.id
                    );
                }
                if fx.interior_tiles.len() < 40 {
                    tight += 1;
                }
                assert!(fx.floor(-1).is_none() && fx.floor(fx.storey_count as i8).is_none());
                assert_eq!(fx.floors.len(), usize::from(fx.storey_count.min(2)));
                for level in 0..fx.storey_count as i8 {
                    let floor = fx.floor(level).unwrap();
                    floors += 1;
                    cores += usize::from(floor.core.is_some());
                    divided += usize::from(floor.rooms.len() > 1);
                    fittings += floor.fixtures.len();
                    walls += audit_floor(b, &fx, level);
                }
            }
        }
        eprintln!(
            "{seed} {floors} floors, {divided} divided, {fittings} accessible fittings, {cores} shared landings, {tight} tight buildings, {walls} blocked steps"
        );
        assert!(tight > 0 && cores > 0 && walls > 0 && divided * 10 > floors * 9);
    }
}
