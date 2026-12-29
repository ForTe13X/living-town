use super::*;
use crate::{ai::utility::AiGoal, routines::test_visit::walk};
use std::collections::BTreeSet;

#[test]
fn room_occupancy_is_live_on_the_players_route_and_specific_to_one_floor() {
    let mut w = Sandbox::new(42);
    w.populate_regional_living_world(2);
    let id = w.active_protagonist_id();
    let from = w.player();
    let point = [(0, 1), (1, 0), (-1, 0), (0, -1)]
        .into_iter()
        .map(|(x, y)| Point::new(from.x + x, from.y + y))
        .find(|&q| w.can_step_between(from, q) && w.actor_step_cost(id, from, q, q).is_some())
        .expect("free cardinal step");
    let at = StoreyPosition { point, level: 0 };
    assert!(
        w.local_actor_path(id, point)
            .is_some_and(|path| path.last() == Some(&point))
    );
    w.set_resident_presence(at, true);
    assert!(!w.can_step_between(from, point));
    assert!(w.actor_step_cost(id, from, point, point).is_none());
    assert!(
        w.local_actor_path(id, point)
            .is_none_or(|path| !path.contains(&point))
    );
    assert!(w.floor_in_use(point, 0) && !w.floor_in_use(point, 1));
    w.set_resident_presence(at, false);
    assert!(w.can_step_between(from, point));
    assert!(
        w.local_actor_path(id, point)
            .is_some_and(|path| path.last() == Some(&point))
    );
}

#[test]
fn a_rolled_out_place_belongs_to_one_home_and_releases_both_ends() {
    let mut families = BTreeSet::new();
    let mut levels = BTreeSet::new();
    let mut orientations = BTreeSet::new();
    let mut layouts = BTreeSet::new();
    let mut visits = 0;
    for (version, seed) in [(215, 42), (300, 573114), (400, 99173), (400, 42)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("region");
        w.populate_regional_living_world(600);
        let mut choices = Vec::new();
        let mut slots = 0;
        let mut count = 0;
        let mut homes = 0;
        for h in w.households() {
            let lease = w.leased_home(h.building, h.home).expect("lease");
            let mut used: BTreeSet<_> = lease.rest_places().collect();
            let mut found = false;
            for at in lease.rest_places() {
                slots += 1;
                let Some(end) = lease.extension(at) else {
                    continue;
                };
                assert!(lease.contains(end));
                assert!(used.insert(end), "second cell replaces a neighbour");
                let Some(span) = w.free_spread(at, end) else {
                    continue;
                };
                assert!(crate::cardinal_neighbors(at.point, end.point));
                if !found {
                    let family = if let Some((b, _)) = w.resolve_non_grid_at(at.point) {
                        layouts.insert("town");
                        format!("{:?}", b.role())
                    } else {
                        layouts.insert("grid");
                        let b = w
                            .buildings_in_chunk(h.building.chunk())
                            .into_iter()
                            .find(|b| b.id == h.building)
                            .expect("plan");
                        format!("{:?}", b.kind)
                    };
                    families.insert(family);
                }
                orientations.insert((end.point.x - at.point.x, end.point.y - at.point.y));
                levels.insert(at.level);
                found = true;
                count += 1;
                for member in &h.members {
                    let id = member.agent;
                    let start = w.agent_position(id);
                    if start.level != at.level
                        || start == at
                        || w.is_active_protagonist(id)
                        || w.actor_step_cost(id, at.point, end.point, end.point)
                            .is_none()
                        || w.actor_step_cost(id, end.point, at.point, at.point)
                            .is_none()
                        || span.cells().iter().any(|p| {
                            w.resident_at(*p)
                                || p.point == w.player() && w.player_level() == p.level
                                || w.agents.kinematics().iter().enumerate().any(|(i, k)| {
                                    i != id.0 as usize
                                        && k.flags & crate::agents::FLAG_ALIVE != 0
                                        && k.level == p.level
                                        && (k.pos_x, k.pos_y) == (p.point.x, p.point.y)
                                })
                        })
                    {
                        continue;
                    }
                    choices.push((id, span));
                }
            }
            homes += usize::from(found);
        }
        eprintln!(
            "v{version} seed {seed} {homes} homes with {count} extensions in {slots} resting positions"
        );
        choices.sort_by_key(|(id, span)| {
            (
                (span.anchor.level == 0) == (seed != 42),
                span.anchor.level,
                *id,
            )
        });
        let Some((id, span)) = choices.into_iter().find(|(id, span)| {
            w.local_actor_path(*id, span.anchor.point)
                .is_some_and(|s| s.last() == Some(&span.anchor.point))
        }) else {
            continue;
        };
        let [at, end] = span.cells();
        let n = walk(&mut w, id, at);
        assert!(n > 0);
        // Another person takes the foot of the spread before arrival.
        // Compact rest remains possible without ever claiming that space.
        w.routines.agents.entry(id).or_default().active_goal = Some(AiGoal::Sleep);
        w.set_resident_presence(end, true);
        w.start_agent_atomic(id, AtomicKind::Sleep)
            .expect("compact rest");
        assert!(w.agent_bedroll(id).is_none());
        assert!(w.abort_agent_atomic(id, true));
        w.set_resident_presence(end, false);
        w.start_agent_atomic(id, AtomicKind::Sleep).expect("spread");
        assert_eq!(w.agent_bedroll(id), Some(span));
        assert!(w.agent_fixture_use(id).is_none());
        let check = |world: &Sandbox| {
            assert!(world.floor_in_use(at.point, at.level));
            assert!(world.floor_in_use(end.point, at.level));
            assert!(!world.floor_in_use(end.point, at.level + 1));
            assert!(
                world
                    .actor_step_cost(id, at.point, end.point, end.point)
                    .is_none()
            );
            assert!(
                world
                    .actor_step_cost(id, end.point, at.point, at.point)
                    .is_none()
            );
            assert_eq!(world.routines.uses.len(), 2);
        };
        check(&w);
        w.set_active_protagonist(id).expect("switch");
        assert_eq!(w.agent_bedroll(id), Some(span));
        assert_eq!(
            w.player_active_fixture_action(),
            Some(crate::PlayerFixtureActionKind::Bed)
        );
        assert!(w.agent_fixture_use(id).is_none());
        assert!(!w.can_step_between(at.point, end.point));
        let json = w.to_json().expect("save");
        let restored = w.restore_matching_json(&json).expect("read");
        assert_eq!(restored.agent_bedroll(id), Some(span));
        check(&restored);
        let mut loaded = restored
            .restore_matching_binary(&restored.to_binary().expect("pack"))
            .expect("unpack");
        assert_eq!(loaded.agent_bedroll(id), Some(span));
        check(&loaded);
        assert!(w.leave_bed());
        assert!(w.routines.uses.is_empty());
        let offer = w.player_bedroll_offer().expect("the spread is put away");
        assert_eq!(offer, span);
        w.set_resident_presence(end, true);
        assert!(w.player_bedroll_offer().is_none());
        assert!(!w.rest_on_bedroll(offer));
        assert!(w.agent_bedroll(id).is_none());
        w.set_resident_presence(end, false);
        assert!(!w.rest_on_bedroll(FloorSpan {
            anchor: end,
            end: at.point
        }));
        assert!(w.rest_on_bedroll(offer));
        assert!(!w.rest_on_bedroll(offer));
        assert!(w.agent_fixture_use(id).is_none());
        assert!(!w.step(end.point.x - at.point.x, end.point.y - at.point.y));
        check(&w);
        let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .find(|&(x, y)| {
                w.can_step_between(at.point, Point::new(at.point.x + x, at.point.y + y))
            })
            .expect("reserved wake route");
        assert!(w.step(dx, dy));
        assert!(w.routines.uses.is_empty());
        assert!(w.player_active_fixture_action().is_none());
        assert!(!w.rest_on_bedroll(offer));
        assert!(w.step(-dx, -dy));
        assert!(
            w.actor_step_cost(id, at.point, end.point, end.point)
                .is_some()
        );
        crate::routines::test_visit::tick(&mut loaded, id, 60);
        assert!(!loaded.routines.uses.values().any(|&owner| owner == id));
        assert!(loaded.agent_bedroll(id).is_none());
        assert!(
            loaded
                .actor_step_cost(id, at.point, end.point, end.point)
                .is_some()
        );
        eprintln!("v{version} {seed} {id:?} {n} steps to {span:?}");
        visits += 1;
    }
    eprintln!("{visits} walks through {layouts:?} {families:?} {orientations:?} levels {levels:?}");
    assert_eq!(layouts.len(), 2);
    assert!(levels.len() > 1 && families.len() >= 3 && orientations.len() == 4 && visits >= 3);
}
