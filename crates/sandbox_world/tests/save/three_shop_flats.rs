use sandbox_world::{ActionResult, Sandbox, SaveError};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Point,
    regional::{RegionalWorld, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION},
    storeys::StoreyPosition,
};

fn route(world: &Sandbox, to: Point) -> Option<Vec<Point>> {
    let floor = world.active_interior()?.floor(world.player_level())?;
    let start = world.player();
    let mut queue = VecDeque::from([start]);
    let mut parent = BTreeMap::from([(start, start)]);
    while let Some(p) = queue.pop_front() {
        if p == to {
            let mut result = vec![];
            let mut q = to;
            while q != start {
                result.push(q);
                q = parent[&q];
            }
            result.reverse();
            return Some(result);
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if !parent.contains_key(&q) && floor.cell(q).is_some() && world.can_step_between(p, q) {
                parent.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    None
}
fn walk(world: &mut Sandbox, to: Point) {
    let steps =
        route(world, to).unwrap_or_else(|| panic!("no route from {:?} to {to:?}", world.player()));
    for q in steps {
        assert!(world.step(q.x - world.player().x, q.y - world.player().y));
    }
}
fn test_independence(id: Point, hall: bool) {
    let region = RegionalWorld::with_version(42, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION).unwrap();
    let a = region.shop_access_at(id).unwrap();
    let doors: [StoreyPosition; 3] = a.dwelling_doors().collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(a.gallery_hall_door.is_some(), hall);
    let sides = doors.map(|p| a.gallery_latch_side(p).unwrap());
    let approaches = [0, 1, 2].map(|i| {
        Point::new(
            2 * doors[i].point.x - sides[i].x,
            2 * doors[i].point.y - sides[i].y,
        )
    });
    let mut w = Sandbox::from_region_at(region, a.resident_entrance).unwrap();
    assert!(w.occupied_dwelling().is_none());
    assert!(w.use_stairs(true));
    let landing = w.player();
    assert!(w.occupied_dwelling().is_none());
    let mut gate_outside = None;
    if let Some(g) = a.gallery_hall_door {
        assert!(approaches.iter().all(|&q| route(&w, q).is_none()));
        assert_eq!(a.gallery_latch_side(g), None);
        let outside = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| Point::new(g.point.x + dx, g.point.y + dy))
            .find(|q| a.is_exterior_stair_cell(*q, 1) && route(&w, *q).is_some())
            .unwrap();
        walk(&mut w, outside);
        assert_eq!(w.toggle_door_lock(g.point), None);
        assert_eq!(w.interact(g.point), ActionResult::DoorOpened);
        assert!(approaches.iter().all(|&q| route(&w, q).is_some()));
        gate_outside = Some(outside);
    }
    for i in [1, 0, 2] {
        let d = doors[i];
        // Carry one independently opened door into the next save so open,
        // closed and latched units are present together at the same level.
        let prior = doors.map(|d| w.door_open_at(d));
        walk(&mut w, approaches[i]);
        assert!(w.occupied_dwelling().is_none());
        assert_eq!(w.toggle_door_lock(d.point), None);
        assert!(!w.can_step_between(w.player(), d.point));
        assert_eq!(w.interact(d.point), ActionResult::DoorOpened);
        walk(&mut w, sides[i]);
        assert_eq!(w.occupied_dwelling().unwrap().entrance, d);
        assert_eq!(w.toggle_door_lock(d.point), None);
        assert_eq!(w.interact(d.point), ActionResult::DoorClosed);
        assert_eq!(w.toggle_door_lock(d.point), Some(true));
        assert_eq!(w.interact(d.point), ActionResult::DoorLocked);
        let saved = w.to_json().unwrap();
        w = Sandbox::from_json(&saved).unwrap();
        assert_eq!(w.to_json().unwrap(), saved);
        assert_eq!(w.occupied_dwelling().unwrap().entrance, d);
        assert!(w.door_locked_at(d) && !w.door_open_at(d));
        for (n, neighbor) in doors.iter().enumerate().filter(|(n, _)| *n != i) {
            assert_eq!(w.door_open_at(*neighbor), prior[n]);
            assert!(!w.door_locked_at(*neighbor));
        }
        if let Some(g) = a.gallery_hall_door {
            assert!(w.door_open_at(g));
            let mut forged: Value = serde_json::from_str(&saved).unwrap();
            forged["changed_door_locks"] = json!([g]);
            assert!(matches!(
                Sandbox::from_json(&forged.to_string()),
                Err(SaveError::InvalidDoorLock(_))
            ));
        }
        assert_eq!(w.toggle_door_lock(d.point), Some(false));
        assert_eq!(w.interact(d.point), ActionResult::DoorOpened);
        walk(&mut w, approaches[i]);
        if i != 1 {
            assert_eq!(w.interact(d.point), ActionResult::DoorClosed);
        }
    }
    walk(&mut w, approaches[1]);
    assert_eq!(w.interact(doors[1].point), ActionResult::DoorClosed);
    if let (Some(g), Some(outside)) = (a.gallery_hall_door, gate_outside) {
        walk(&mut w, outside);
        assert_eq!(w.interact(g.point), ActionResult::DoorClosed);
        assert!(approaches.iter().all(|&q| route(&w, q).is_none()));
    }
    walk(&mut w, landing);
    assert!(w.use_stairs(false));
    assert!(!w.door_open(id));
}

#[test]
fn three_private_latches_restore_independently_on_an_open_gallery() {
    test_independence(Point::new(45284, -39208), false);
}
#[test]
fn shared_hall_gate_limits_all_three_flats_but_has_no_private_latch() {
    test_independence(Point::new(80105, -99107), true);
}

#[test]
fn active_shop_access_tracks_visits_to_the_shop_and_its_street() {
    for (version, seed, id) in [
        (38, 42, Point::new(80105, -99107)),
        (39, 31122026, Point::new(-52345, 100151)),
    ] {
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let access = region.shop_access_at(id).unwrap();
        let mut world = Sandbox::from_region_at(region, access.resident_entrance).unwrap();
        assert_eq!(world.active_shop_access(), Some(&access));
        assert!(world.use_stairs(true));
        let mut world = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
        assert_eq!(world.active_shop_access(), Some(&access));
        assert!(world.use_stairs(false));
        for &point in access.resident_approach.iter().rev() {
            assert!(world.step(point.x - world.player().x, point.y - world.player().y));
        }
        assert!(world.active_building_plan().is_none());
        assert!(world.active_shop_access().is_none());
        assert_eq!(world.shop_access_at(id), Some(access.clone()));
        for &point in access
            .resident_approach
            .iter()
            .skip(1)
            .chain([&access.resident_entrance])
        {
            assert!(world.step(point.x - world.player().x, point.y - world.player().y));
        }
        assert_eq!(world.active_shop_access(), Some(&access));
    }
}
