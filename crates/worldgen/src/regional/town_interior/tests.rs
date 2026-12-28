use super::super::{NonGridBuildingRole as Role, RegionalWorld, build_non_grid_interior_fixtures};
use super::*;
use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, geom::cardinal_step};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod auditoriums;
mod departments;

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
    let plate = b.structure().level(level as u8).unwrap();
    assert_eq!(plate, floor.plate);
    let shell = plate.bounds().expanded(-OUTER_WALL_MM);
    let court = plate.court().map(|r| r.expanded(OUTER_WALL_MM));
    for r in &floor.rooms {
        assert!(shell.encloses(r.bounds));
        assert!(court.is_none_or(|yard| !yard.intersects(r.bounds)));
    }
    for (i, room) in floor.rooms.iter().enumerate() {
        assert!(room.area_mm2() > 0);
        for cut in room.cutouts() {
            assert!(room.bounds.encloses(cut));
            assert_eq!(i, 0);
            assert_eq!(room.cutouts().filter(|c| c.intersects(cut)).count(), 1);
            assert_eq!(
                floor
                    .rooms
                    .iter()
                    .skip(1)
                    .filter(|r| {
                        // A sanitary bay can extend into a short return.
                        // Only its overlap with the hall belongs in the cut.
                        let overlap = FloorRect {
                            min: std::array::from_fn(|k| r.bounds.min[k].max(room.bounds.min[k])),
                            max: std::array::from_fn(|k| r.bounds.max[k].min(room.bounds.max[k])),
                        };
                        overlap.size().iter().all(|&d| d > 0) && cut.encloses(overlap)
                    })
                    .count(),
                1
            );
        }
    }
    let obstacles = floor.obstacles().collect::<Vec<_>>();
    for (i, &rect) in obstacles.iter().enumerate() {
        assert!(rect.size().iter().all(|&x| x > 0) && shell.encloses(rect));
        assert!(court.is_none_or(|yard| !yard.intersects(rect)));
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
    let landing = if level == 0 { fx.entry } else { fx.stair_tile };
    let mut visited = BTreeSet::from([landing]);
    let mut todo = VecDeque::from([landing]);
    let mut shut = 0;
    while let Some(p) = todo.pop_front() {
        assert!(fx.walkable(level, p));
        for direction in 0..4 {
            let q = cardinal_step(p, direction);
            let Some(&at) = cells.get(&q) else {
                continue;
            };
            let inside = |p| {
                (level == 0 && p == fx.entry)
                    || shell.expanded(-WALK_CLEARANCE_MM).contains(cells[&p])
            };
            let clear = inside(p)
                && inside(q)
                && court.is_none_or(|r| !touches(r.expanded(WALK_CLEARANCE_MM), cells[&p], at))
                && obstacles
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
        if f.kind == NonGridFixtureKind::Bed {
            match (fx.role, level) {
                (Role::HotelLodging, _) => assert_eq!(room.kind, RoomKind::Rest),
                (Role::ClinicApothecary, 0) => assert_eq!(room.kind, RoomKind::Examination),
                (Role::ClinicApothecary, _) => assert_eq!(room.kind, RoomKind::Ward),
                _ => {}
            }
        }
        assert!(used.insert(f.point) && advertised.remove(&(f.point, f.kind)));
        assert!((level > 0 || f.point != fx.entry) && (b.storeys == 1 || f.point != fx.stair_tile));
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
                let plan = b.structure();
                let templates = plan.bands().len() + usize::from(plan.bands()[0].end > 1);
                assert_eq!(fx.floors.len(), templates);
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

/// Narrow, oblique lots where centring a doorway strands the hall cell
/// behind a jamb. Also exercise the exact edge of a washroom cutout.
#[test]
fn tight_returns_connect_to_the_hall_before_the_furnishing_pass() {
    for (seed, addresses) in [
        (
            42,
            &[
                17871272714816026689u64,
                17870868315891343173,
                17872139057291552319,
                7981573945733527422,
            ][..],
        ),
        (99173, &[17874606385478790005][..]),
    ] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        for &id in addresses {
            let b = r.non_grid_building_by_id(id).unwrap();
            let fx = r.shared_town_interior(id).unwrap();
            assert!(fx.floors[0].plate.court().is_some());
            for level in 0..fx.storey_count as i8 {
                let f = fx.floor(level).unwrap();
                assert!(!f.fixtures.is_empty());
                audit_floor(&b, &fx, level);
            }
        }
    }
}

#[test]
fn tight_service_cores_preserve_enclosed_washrooms_and_the_common_stair() {
    use NonGridFixtureKind::*;
    let mut extended = 0;
    let mut levels = 0;
    // Exercise both a flat without a rear wing and a short return
    // that needs an extension before it can hold three appliances.
    for (seed, addresses) in [
        (
            42,
            &[
                17872742038147987424u64,
                17873388208549652431,
                17871554289495579298,
            ][..],
        ),
        (573114, &[17871822595777536259][..]),
        (99173, &[17871198025697545202][..]),
    ] {
        let region = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        for &id in addresses {
            let b = region.non_grid_building_by_id(id).unwrap();
            let fx = region.shared_town_interior(id).unwrap();
            assert_eq!(*fx, build_non_grid_interior_fixtures(b));
            for level in 0..fx.storey_count as i8 {
                audit_floor(&b, &fx, level);
                levels += 1;
                let plan = fx.floor(level).unwrap();
                let (index, room) = plan
                    .rooms
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r.kind == RoomKind::Bath)
                    .unwrap();
                let gap = plan.openings.iter().find(|g| g.room == index).unwrap();
                assert!(room.contains(b.interior_point_mm(gap.inside)));
                assert!(plan.rooms[0].contains(b.interior_point_mm(gap.outside)));
                assert!(fx.allows_step(level, gap.inside, gap.outside));
                for kind in [Bed, Stove, Shower, Toilet, Vanity] {
                    let item = plan.fixtures.iter().find(|f| f.kind == kind).unwrap();
                    assert_eq!(item.room == index, matches!(kind, Shower | Toilet | Vanity));
                }
                assert!(
                    plan.fixtures.iter().all(|f| {
                        matches!(f.kind, Shower | Toilet | Vanity) == (f.room == index)
                    })
                );
                for wing in plan.plate.inner_wings().into_iter().flatten() {
                    if room.bounds.encloses(wing) && room.bounds != wing {
                        assert!(
                            room.bounds
                                .intersects(plan.plate.main.expanded(-OUTER_WALL_MM))
                        );
                        extended += 1;
                    }
                }
            }
        }
    }
    assert!(
        extended > 0 && levels >= 10,
        "{levels} floors, {extended} extended baths"
    );
}

#[test]
fn small_clinics_and_hotels_separate_treatment_and_sleep_from_public_routes() {
    use NonGridFixtureKind::*;
    let mut nested = 0;
    let mut beds = 0;
    let mut floors = 0;
    for (seed, addresses) in [
        (
            42,
            &[
                11141938347714396032u64,
                9889902603272064400,
                17614354699998062821,
                13919588412148064965,
                11596648927114541604,
            ][..],
        ),
        (573114, &[7031200777301442797][..]),
        // These two need another landing or a smaller shaft to keep
        // a washroom and a private clinical room on each floor.
        (99173, &[3959615075027279565, 8671989349190429477][..]),
        // Less than 40 square metres, with ground-floor dispensing and examination.
        (8675309, &[7014433665112661694][..]),
    ] {
        let region = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        for &id in addresses {
            let b = region.non_grid_building_by_id(id).unwrap();
            let fx = region.shared_town_interior(id).unwrap();
            assert_eq!(*fx, build_non_grid_interior_fixtures(b));
            for level in 0..fx.storey_count as i8 {
                audit_floor(&b, &fx, level);
                let plan = fx.floor(level).unwrap();
                let count = |kind| plan.fixtures.iter().filter(|f| f.kind == kind).count();
                if level > 0 || b.role() == Role::ClinicApothecary {
                    assert!(count(Bed) > 0);
                }
                if b.role() == Role::ClinicApothecary {
                    assert!(count(Workstation) > 0);
                    if level == 0 {
                        assert!(count(RetailShelf) > 0 && count(Fridge) > 0);
                    }
                }
                assert!(count(Toilet) > 0 && count(Vanity) > 0);
                for (i, room) in plan.rooms.iter().enumerate().skip(1) {
                    if matches!(
                        room.kind,
                        RoomKind::Ward | RoomKind::Examination | RoomKind::Rest
                    ) {
                        assert!(plan.fixtures.iter().any(|f| f.room == i && f.kind == Bed));
                        assert!(plan.openings.iter().any(|g| g.room == i));
                    }
                }
                nested += usize::from(plan.rooms[0].cutouts().count() > 1);
                beds += count(Bed);
                floors += 1;
            }
        }
    }
    eprintln!("{floors} levels, {nested} with multiple recesses, {beds} enclosed beds");
    assert!(nested > 0 && beds > 0);
}
