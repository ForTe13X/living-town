//! Assign a visit to one of the places that the floor survey proved
//! usable together. A free bed can be borrowed. Leave the working
//! side of every other service open for its users, even overnight.
use super::{AffordanceKind, AgentId, Sandbox, StoreyPosition};
use crate::routines::{atomic::AtomicKind, attendance::FixtureTraffic};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Support {
    Bed,
    Bedroll,
    ClearFloor,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Choice {
    support: Support,
    preference: u8,
    changes_route: bool,
    floors: u8,
    steps: u32,
    at: StoreyPosition,
}

impl Sandbox {
    /// The lease describes safe resting space. The registry says which
    /// of those places currently has a bed, or shares an approach with
    /// another service. An intention to visit is never a fixture claim.
    pub(in crate::routines) fn rest_stop(
        &self,
        id: AgentId,
        assigned: StoreyPosition,
        traffic: &FixtureTraffic,
    ) -> Option<StoreyPosition> {
        let here = self.agent_position(id);
        if self
            .agent_routine(id)
            .and_then(|s| s.active_atomic.as_ref())
            .is_some_and(|a| a.kind == AtomicKind::Sleep)
        {
            return Some(here);
        }
        let Some(home) = self.household_of(id) else {
            return Some(assigned);
        };
        let Some(lease) = self.leased_home(home.building, home.home) else {
            return Some(assigned);
        };
        let now = self.inhabitant_tick();
        let registry = self.ai_affordances();
        let approaching = self.routines.journeys.get(&id).map(|p| p.destination);
        let retiring = self
            .agent_routine(id)
            .is_some_and(|state| state.active_goal == Some(crate::ai::utility::AiGoal::Sleep));
        let mut best = None;
        // Old saves may have more occupants than planned places. A
        // legacy slot inside the home still has to pass the same checks.
        let fallback = (lease.contains(assigned) && !lease.rest_places().any(|p| p == assigned))
            .then_some(assigned);
        for at in lease.rest_places().chain(fallback) {
            if !traffic.first_at(at, id) || self.floor_in_use(at.point, at.level) {
                continue;
            }
            let mut bed = None;
            let mut shared = false;
            let mut busy = false;
            for ad in registry
                .at_destination(at)
                .filter(|ad| ad.building == home.building)
            {
                if ad.kind == AffordanceKind::Bed {
                    bed = Some(ad);
                } else {
                    shared = true;
                }
                if !registry.available(ad, now, Some(id)) {
                    busy = true;
                    break;
                }
            }
            if busy || shared && bed.is_none() || bed.is_some_and(|ad| self.bed_occupied(ad.at)) {
                continue;
            }
            // A sleeping member without a bed claim still occupies
            // their place until the ordinary wake or interruption.
            if home.members.iter().any(|m| {
                m.agent != id
                    && self
                        .agent_routine(m.agent)
                        .and_then(|s| s.active_atomic.as_ref())
                        .is_some_and(|a| a.kind == AtomicKind::Sleep)
                    && self.agent_position(m.agent) == at
            }) {
                continue;
            }
            // A preferred bed becoming free shouldn't pull a tired
            // resident away from another safe place on the way there.
            // Check occupancy and the queue first, just as on departure.
            if retiring && approaching == Some(at) {
                return Some(at);
            }
            let support = if bed.is_some() {
                Support::Bed
            } else if lease
                .extension(at)
                .and_then(|end| self.free_spread(at, end))
                .is_some()
            {
                Support::Bedroll
            } else {
                Support::ClearFloor
            };
            let rank = Choice {
                support,
                preference: self.rest_preference(id, at),
                changes_route: approaching != Some(at),
                floors: at.level.abs_diff(here.level),
                steps: at.point.x.abs_diff(here.point.x) + at.point.y.abs_diff(here.point.y),
                at,
            };
            if best.as_ref().is_none_or(|current| &rank < current) {
                best = Some(rank);
            }
        }
        best.map(|choice| choice.at)
    }
}

#[cfg(test)]
mod tests;
