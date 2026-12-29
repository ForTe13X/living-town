//! Discover an ordinary walk from an occupied dwelling to a visitor
//! basin. The resident starts on their own floor with their existing needs.
use super::*;

pub(super) fn discover(world: &Sandbox, only: Option<AgentId>) -> Option<(AgentId, WashStop)> {
    let mut pairs = Vec::new();
    for household in world.households() {
        for member in &household.members {
            let actor = member.agent;
            if only.is_some_and(|id| id != actor) {
                continue;
            }
            let from = world.agent_position(actor);
            if from.level != 0 || !world.resident_at_home(actor, from) {
                continue;
            }
            for ad in world.public_washrooms_near(AffordanceKind::Vanity, from.point, 140) {
                let Some(standing) = ad.standing() else {
                    continue;
                };
                if standing.level != from.level
                    || ad.building == household.building
                    || !world
                        .ai_affordances()
                        .available(ad, world.inhabitant_tick(), Some(actor))
                {
                    continue;
                }
                let distance = crate::manhattan(from.point, standing.point);
                pairs.push(((distance, actor.0, ad.id), actor, ad, standing));
            }
        }
    }
    pairs.sort_unstable_by_key(|p| p.0);
    pairs.into_iter().find_map(|(_, actor, ad, standing)| {
        let route = world.local_actor_path(actor, standing.point)?;
        if route.last() != Some(&standing.point) {
            return None;
        }
        Some((
            actor,
            WashStop {
                site: ad.building,
                at: ad.at,
                standing,
                action: Control::Vanity,
                fitting: world.installed_wash_fitting(ad)?,
            },
        ))
    })
}

pub(super) fn enter(world: &mut Sandbox) -> Result<(), String> {
    let (id, stop) =
        discover(world, None).ok_or("No resident has a local route to a public basin")?;
    world
        .set_active_protagonist(id)
        .map_err(|e| format!("Cannot switch to the resident {e:?}"))?;
    eprintln!(
        "Public basin for resident {} from {:?} at {stop:?}",
        id.0,
        world.agent_position(id)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Options,
        assembly_view::{StationTask, station_pose},
        build_ordinary_expedition,
        town_visit::breakfast::follow,
    };
    use bevy::prelude::Vec3Swizzles;
    use sandbox_world::WORLD_TICK;

    // The site runs its own shift while the visitor is walking. Follow
    // the current route, and refresh it when someone steps into the aisle.
    fn walk_to(exp: &mut crate::Expedition, id: AgentId, goal: StoreyPosition) {
        let mut previous = None;
        let mut path = std::collections::VecDeque::new();
        for _ in 0..192 {
            let w = &mut exp.world;
            let at = w.agent_position(id);
            if at == goal {
                return;
            }
            if path.is_empty()
                && let Some(leg) = w.local_actor_path(id, goal.point)
            {
                path.extend(leg);
            }
            if let Some(p) = path.pop_front()
                && !follow(w, p)
            {
                assert!(!w.can_step_between(at.point, p));
                path.clear();
            }
            if w.player() != at.point {
                let to = w.player();
                let end = crate::explorer_position(w) - crate::ground(exp.render_origin);
                let start = crate::ground(at.point) - crate::ground(to);
                for i in 0..=6 {
                    let actor = end + start * (1. - i as f32 / 6.);
                    let eye = crate::room_camera::occupied(exp, actor, previous, None)
                        .unwrap_or_else(|| panic!("missing view {at:?} to {to:?} at {i}"));
                    let arm = (actor - eye.translation).xz().length();
                    assert!(
                        arm >= 0.62,
                        "{at:?} to {to:?} at {i} actor {actor:?} eye {eye:?}"
                    );
                    previous = Some((eye.translation, 0.16));
                }
            }
            exp.world.advance_time(WORLD_TICK);
        }
        panic!(
            "visitor {id:?} stopped at {:?} en route to {goal:?}",
            exp.world.agent_position(id)
        )
    }

    #[test]
    fn a_visitor_walks_to_a_basin_uses_its_soap_and_can_walk_home() {
        for (seed, atlas) in [(42, ""), (99173, "--classic-atlas"), (573114, "")] {
            let args = format!(
                "--region --residents 600 --visit grid-public-basin --seed {seed} --hour 12 --weather clear {atlas}"
            );
            let options = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = build_ordinary_expedition(&options).expect("occupied town");
            let w = &mut exp.world;
            let id = w.active_protagonist_id();
            let start = w.agent_position(id);
            let (_, stop) = discover(w, Some(id)).unwrap();
            let home = w.household_of(id).unwrap();
            assert_ne!(home.building, stop.site);
            assert!(w.resident_at_home(id, start));
            assert_ne!(stop.standing, stop.at);
            let path = w.local_actor_path(id, stop.standing.point).unwrap();
            assert!(!path.is_empty() && path.last() == Some(&stop.standing.point));
            eprintln!(
                "visitor on seed {seed} takes {} steps to {stop:?}",
                path.len()
            );
            walk_to(&mut exp, id, stop.standing);
            let w = &mut exp.world;
            assert_eq!(w.agent_position(id), stop.standing);
            assert!(!w.resident_at_home(id, stop.standing));
            let (paper, soap) = w.venue_toiletry_units(stop.site);
            assert!(soap > 0 && stop.select(w), "{seed} {stop:?}");
            let Some(crate::Interaction::Fixture(result)) =
                crate::try_world_interact(&mut exp, None, None)
            else {
                panic!("no fixture interaction for {seed} {}", exp.status)
            };
            assert!(result.accepted && result.kind == Control::Vanity && result.at == stop.at);
            let w = &mut exp.world;
            let task = w.agent_fixture_use(id).unwrap();
            assert_eq!((task.site, task.at), (stop.site, stop.at));
            assert_eq!(
                station_pose(w).expect("visitor pose").task,
                StationTask::Basin
            );
            for _ in 0..task.total_ticks {
                assert_eq!(w.venue_toiletry_units(stop.site), (paper, soap));
                w.advance_time(WORLD_TICK);
            }
            assert!(w.agent_fixture_use(id).is_none() && station_pose(w).is_none());
            assert_eq!(w.venue_toiletry_units(stop.site), (paper, soap - 1));
            walk_to(&mut exp, id, start);
            let w = &exp.world;
            assert_eq!(w.agent_position(id), start);
            assert!(w.resident_at_home(id, start));
        }
    }
}
