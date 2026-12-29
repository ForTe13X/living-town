//! Locate a household that has room for portable bedding. No placement,
//! reservations or travel shortcuts are granted by the visit.
use sandbox_world::{Sandbox, agents::AgentId, routines::FloorSpan};

pub(crate) fn find(world: &Sandbox, id: AgentId, requested: Option<u8>) -> Option<FloorSpan> {
    let here = world.agent_position(id);
    if !world.resident_at_home(id, here) {
        return None;
    }
    world
        .home_bedrolls(id)
        .filter(|s| {
            requested.is_none_or(|l| l as i8 == s.anchor.level)
                && (s.anchor == here || world.floor_leg(here, s.anchor).is_some())
        })
        .min_by_key(|s| {
            (
                s.anchor == here,
                s.anchor.level == here.level,
                here.level.abs_diff(s.anchor.level),
                crate::manhattan(here.point, s.anchor.point),
                s.anchor,
            )
        })
}

/// Pick another currently clear place at the same address after an
/// arrival lost its working space. Keep the requested storey, if any.
/// A walk may examine each offer once. Never move another occupant.
#[derive(Default)]
pub(crate) struct Alternatives {
    tried: Vec<FloorSpan>,
    requested: Option<u8>,
}

impl Alternatives {
    pub(crate) fn new(requested: Option<u8>) -> Self {
        Self {
            requested,
            ..Self::default()
        }
    }

    pub(crate) fn next(
        &mut self,
        world: &Sandbox,
        id: AgentId,
        unavailable: FloorSpan,
    ) -> Option<FloorSpan> {
        self.tried.push(unavailable);
        let here = world.agent_position(id);
        world
            .home_bedrolls(id)
            .filter(|s| {
                !self.tried.contains(s)
                    && self
                        .requested
                        .is_none_or(|level| s.anchor.level == level as i8)
            })
            .filter_map(|s| {
                let at = s.anchor;
                let vertical = here.level.abs_diff(at.level);
                let distance = if at == here {
                    0
                } else if vertical == 0 {
                    world.local_actor_path(id, at.point)?.len()
                } else {
                    world.floor_leg(here, at)?;
                    crate::manhattan(here.point, at.point) as usize
                };
                Some(((vertical, distance, at), s))
            })
            .min_by_key(|(key, _)| *key)
            .map(|(_, s)| s)
    }
}

pub(super) fn enter(world: &mut Sandbox, requested: Option<u8>, grid: bool) -> Result<(), String> {
    let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
        return Err("This walk needs an occupied region".into());
    };
    let (.., id, stop) = world
        .households()
        .iter()
        .filter(|h| {
            let town = region
                .active_town_building_at(h.building, world.pinned_legacy_building())
                .is_some_and(|b| b.door_world == h.building);
            grid != town
        })
        .flat_map(|h| h.members.iter().map(move |m| (h, m.agent)))
        .filter_map(|(h, id)| {
            let stop = find(world, id, requested)?;
            let from = world.agent_position(id);
            Some((
                (
                    from == stop.anchor,
                    from.level == stop.anchor.level,
                    crate::manhattan(world.player(), h.home.point),
                    h.id,
                    id.0,
                ),
                id,
                stop,
            ))
        })
        .min_by_key(|s| s.0)
        .ok_or_else(|| "No occupied home with clear space for a bedroll".to_owned())?;
    world
        .set_active_protagonist(id)
        .map_err(|e| format!("Cannot select the resident {e:?}"))?;
    eprintln!(
        "Bedding for resident {} from {:?} at {stop:?}",
        id.0,
        world.agent_position(id)
    );
    Ok(())
}
