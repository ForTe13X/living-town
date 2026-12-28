//! Town beds reserve the bedside in the movement graph. The mattress
//! occupies a real rectangle beside it. Changing pose must never place
//! an actor inside the obstacle or move them through a wall.
use super::{BedRest, PlayerActivity, Point, Sandbox, StoreyPosition};
use crate::{agents::AgentId, ai::affordances::AffordanceKind};
use worldgen::regional::NonGridInteriorFixtures;

fn access(fx: &NonGridInteriorFixtures, rest: BedRest) -> bool {
    let at = rest.head;
    AffordanceKind::town_service(fx, at) == Some(AffordanceKind::Bed)
        && (rest.approach == at.point || fx.allows_step(at.level, rest.approach, at.point))
}

impl Sandbox {
    pub(crate) fn can_take_town_bed(&self, agent: AgentId, at: StoreyPosition) -> bool {
        let here = self.agent_position(agent);
        if here.level != at.level
            || self.player_resting_on(at)
            || self.actor_custody.beds.values().any(|x| x.head == at)
            || self.resident_at(at)
        {
            return false;
        }
        let Some((_, fx)) = self.resolve_non_grid_at(here.point) else {
            return false;
        };
        if !access(
            &fx,
            BedRest {
                head: at,
                approach: here.point,
            },
        ) || !self.can_use_town_bed(agent, &fx, at)
        {
            return false;
        }
        if self.ai_affordances().at_position(at).any(|a| {
            a.kind == AffordanceKind::Bed && !a.is_available_at(self.inhabitant_tick(), Some(agent))
        }) {
            return false;
        }
        if self.is_active_protagonist(agent) {
            self.activity.is_free()
        } else {
            self.agents.is_alive(agent) && self.actor_activity_of(agent).is_free()
        }
    }

    pub(super) fn take_town_bed(&mut self, agent: AgentId, point: Point) -> bool {
        let pos = self.agent_position(agent);
        let head = StoreyPosition {
            point,
            level: pos.level,
        };
        if !self.can_take_town_bed(agent, head) {
            return false;
        }
        let rest = BedRest {
            head,
            approach: pos.point,
        };
        if self.is_active_protagonist(agent) {
            self.activity = PlayerActivity::BedRest(rest);
        } else {
            self.actor_custody.beds.insert(agent, rest);
            self.actor_custody
                .activities
                .insert(agent, PlayerActivity::BedRest(rest));
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                k.flags |= crate::agents::FLAG_SLEEPING;
            }
        }
        true
    }

    pub(super) fn restore_town_bed(&mut self, at: StoreyPosition, rest: BedRest) -> bool {
        if !self.activity.is_free()
            || at.level != rest.head.level
            || rest.approach != at.point
            || !self.restore_position(at)
            || !self
                .active_non_grid_fixtures()
                .is_some_and(|fx| access(fx, rest))
        {
            return false;
        }
        self.activity = PlayerActivity::BedRest(rest);
        true
    }

    /// Run after the active protagonist and guest identities are back.
    pub(crate) fn validate_bed_owner(&self) -> Result<(), crate::SaveError> {
        if let Some(rest) = self.player_bed_rest()
            && let Some(fx) = self.active_non_grid_fixtures()
            && !self.can_use_town_bed(self.active_protagonist_id(), fx, rest.head)
        {
            return Err(crate::SaveError::InvalidBedRest(rest.head));
        }
        Ok(())
    }
}
