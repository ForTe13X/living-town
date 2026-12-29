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
