use super::*;
use worldgen::regional::{NonGridBuilding as Building, NonGridTypology as Family};

/// Walk from outside the lot to a point formerly assigned to its indoor
/// survey. Both sides of the opening are ordinary outdoor ground.
fn courtyard_path(w: &Sandbox, b: &Building, r: &RegionalWorld) -> Option<Vec<Point>> {
    let p = b.structure().ground();
    let court = p.court()?;
    let [x, z] = b.survey_box(court).center;
    let target = Point::new(x.round() as i32, z.round() as i32);
    if !w.is_walkable(target)
        || r.town_lot_at(target)?.id != b.id
        || r.active_town_building_at(target, None).is_some()
    {
        return None;
    }
    let mut queue = VecDeque::from([target]);
    let mut prev = HashMap::from([(target, target)]);
    while let Some(at) = queue.pop_front() {
        if !b.contains_padded(at.x as f64, at.y as f64, 0.4) {
            let mut path = vec![at];
            let mut here = at;
            while here != target {
                here = prev[&here];
                path.push(here);
            }
            return Some(path);
        }
        for (dx, dy, _) in nav::DIRS {
            let next = Point::new(at.x + dx, at.y + dy);
            if !prev.contains_key(&next)
                && r.active_town_building_at(next, None).is_none()
                && w.is_walkable(next)
                && w.can_step_between(next, at)
            {
                prev.insert(next, at);
                queue.push_back(next);
            }
        }
    }
    None
}

#[test]
fn an_open_court_is_outdoors_even_though_earlier_saves_used_it_as_a_room() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, V3).unwrap();
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let mut walks = BTreeSet::new();
        let mut steps = 0;
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            if walks.contains(&b.typology) || b.structure().ground().court().is_none() {
                continue;
            }
            let Some(path) = courtyard_path(&w, b, r) else {
                continue;
            };
            if !w.move_near_outdoor(path[0], 0) {
                continue;
            }
            for &p in &path[1..] {
                step_to(&mut w, p);
                assert!(!w.is_indoors());
                steps += 1;
            }
            let target = w.player();
            let fx = r.shared_town_interior(b.id).unwrap();
            assert!(!fx.walkable(0, target) && !fx.interior_tiles.contains(&target));
            assert!(
                !r.non_grid_static_obstacles_in_chunk(target.chunk())
                    .iter()
                    .any(|s| s.id == b.id
                        && s.contains_padded(target.x as f64, target.y as f64, 0.23))
            );
            let save = w.to_json().unwrap();
            for restored in [
                w.restore_matching_json(&save).unwrap(),
                w.restore_matching_binary(&w.to_binary().unwrap()).unwrap(),
            ] {
                assert_eq!(restored.player(), target);
                assert!(!restored.is_indoors());
            }
            let mut old: serde_json::Value = serde_json::from_str(&save).unwrap();
            old["town_layout"] = serde_json::json!("FittedV1");
            let prior = w.restore_matching_json(&old.to_string()).unwrap();
            assert_eq!(prior.active_non_grid_building().unwrap().id, b.id);
            assert!(fx.walkable(0, prior.player()));
            assert_ne!(target, prior.player());
            for &p in path.iter().rev().skip(1) {
                step_to(&mut w, p);
                steps += 1;
            }
            walks.insert(b.typology);
            if walks.len() == 4 {
                break;
            }
        }
        eprintln!("{seed} {walks:?} courtyards, {steps} steps through open mouths and back");
        assert_eq!(walks.len(), 4);
    }
}

#[test]
fn every_occupied_band_has_a_live_route_to_the_common_stair_and_back() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, V3).unwrap();
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let mut visited = BTreeSet::new();
        let (mut floors, mut rooms, mut dropped) = (0, 0, 0);
        for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            if visited.contains(&b.typology) || b.storeys < 2 || b.storeys > 12 {
                continue;
            }
            let plan = b.structure();
            let selected = match b.typology {
                Family::SteppedPodiumTower => plan.bands().len() == 3,
                Family::PerimeterL | Family::PerimeterU | Family::RowhouseBay => {
                    plan.bands().len() == 2
                }
                _ => false,
            };
            if !selected || !w.move_near_outdoor(b.approach_world, 0) {
                continue;
            }
            let fx = r.shared_town_interior(b.id).unwrap();
            step_to(&mut w, fx.door);
            step_to(&mut w, fx.entry);
            for level in 0..fx.storey_count as i8 {
                if level > 0 {
                    assert!(w.use_stairs(true));
                }
                assert_eq!(w.player_level(), level);
                let floor = fx.floor(level).unwrap();
                for gap in &floor.openings {
                    walk_to(&mut w, gap.outside);
                    step_to(&mut w, gap.inside);
                    rooms += 1;
                }
                let item = floor.fixtures.first().unwrap();
                walk_to(&mut w, item.point);
                assert!(
                    w.player_usable_fixture_at_storey(StoreyPosition {
                        point: item.point,
                        level
                    })
                    .is_some()
                );
                if floor.start_level == level as u8 && level > 0 {
                    let before = fx.floor(level - 1).unwrap();
                    for p in fx.reachable_tiles(level - 1) {
                        if !floor.plate.covers(b.interior_point_mm(p), 0) {
                            assert!(before.plate.covers(b.interior_point_mm(p), 0));
                            assert!(!w.is_walkable(p));
                            dropped += 1;
                        }
                    }
                    let restored = w.restore_matching_binary(&w.to_binary().unwrap()).unwrap();
                    assert_eq!(
                        (restored.player(), restored.player_level()),
                        (item.point, level)
                    );
                }
                walk_to(&mut w, fx.stair_tile);
                floors += 1;
            }
            for _ in 1..fx.storey_count {
                assert!(w.use_stairs(false));
            }
            walk_to(&mut w, fx.entry);
            step_to(&mut w, fx.door);
            step_to(&mut w, fx.approach);
            assert!(!w.is_indoors());
            visited.insert(b.typology);
            if visited.len() == 4 {
                break;
            }
        }
        eprintln!(
            "{seed} {visited:?} {floors} storeys, {rooms} room doors, {dropped} removed tiles rejected"
        );
        assert_eq!(visited.len(), 4);
        assert!(dropped > 0 && rooms > 0);
    }
}
