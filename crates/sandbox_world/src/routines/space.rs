//! Space occupied by an action can be larger than the actor's navigation
//! cell. The routine owns the reservation. Movement queries a derived
//! reverse index, rebuilt on load and never baked into static routes.
use super::{AgentId, AtomicKind, Sandbox, StoreyPosition};
use serde::{Deserialize, Serialize};
use worldgen::Point;

/// The user remains at the first cell. The other end shares its storey.
/// Never infer an extension from a facing direction or an intended trip.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FloorSpan {
    pub anchor: StoreyPosition,
    pub end: Point,
}
impl FloorSpan {
    pub fn cells(self) -> [StoreyPosition; 2] {
        [
            self.anchor,
            StoreyPosition {
                point: self.end,
                ..self.anchor
            },
        ]
    }
}

impl Sandbox {
    /// Only a settled user can show a deployed item. A saved record
    /// belonging to an unloaded block can reserve space without rendering.
    pub fn agent_bedroll(&self, id: AgentId) -> Option<FloorSpan> {
        let s = self.agent_routine(id)?;
        let span = s.occupied_span?;
        (s.active_atomic.as_ref()?.kind == AtomicKind::Sleep
            && self.agents.is_alive(id)
            && self.agent_position(id) == span.anchor
            && span
                .cells()
                .iter()
                .all(|p| self.routines.uses.get(p) == Some(&id)))
        .then_some(span)
    }

    pub(crate) fn take_control_of_rest(&mut self, id: AgentId) {
        if (self.agent_bedroll(id).is_some()
            || self
                .agent_fixture_use(id)
                .is_some_and(|u| u.activity == AtomicKind::Sleep))
            && let Some(state) = self.routines.agents.get_mut(&id)
        {
            state.active_player_fixture = Some(crate::PlayerFixtureActionKind::Bed);
        }
    }

    #[inline]
    pub(crate) fn floor_in_use(&self, point: Point, level: i8) -> bool {
        // Site inhabitants and active routines own different ledgers.
        // Query both after reading the static route cost.
        let at = StoreyPosition { point, level };
        (!self.routines.uses.is_empty() && self.routines.uses.contains_key(&at))
            || self.resident_at(at)
    }

    /// No bedroll should cover the dry side of a shower or the space
    /// beneath a different appliance, even when its owner is away.
    pub(super) fn free_spread(
        &self,
        anchor: StoreyPosition,
        foot: StoreyPosition,
    ) -> Option<FloorSpan> {
        if anchor.level != foot.level || !crate::cardinal_neighbors(anchor.point, foot.point) {
            return None;
        }
        for at in [anchor, foot] {
            if self.floor_in_use(at.point, at.level)
                || self.ai_affordances().at_destination(at).next().is_some()
                || self.ai_affordances().at_position(at).next().is_some()
            {
                return None;
            }
        }
        Some(FloorSpan {
            anchor,
            end: foot.point,
        })
    }

    fn fitted_spread(&mut self, id: AgentId, anchor: StoreyPosition) -> Option<FloorSpan> {
        let h = self.household_of(id)?;
        let (building, home) = (h.building, h.home);
        let end = self.home_lease(building, home).extension(anchor)?;
        self.free_spread(anchor, end)
    }

    /// Unoccupied supports in a resident's own lease. This is a survey,
    /// never a claim or a promise about conditions upon arrival.
    pub fn home_bedrolls(&self, id: AgentId) -> impl Iterator<Item = FloorSpan> + '_ {
        self.household_of(id)
            .and_then(|h| self.leased_home(h.building, h.home))
            .into_iter()
            .flat_map(move |lease| {
                lease
                    .rest_places()
                    .filter_map(move |anchor| self.free_spread(anchor, lease.extension(anchor)?))
            })
            .filter(move |&span| self.spread_is_clear(id, span))
    }

    /// Inspect only the current position. A different member in the
    /// same apartment or on an adjacent storey cannot operate this spot.
    pub fn player_bedroll_offer(&self) -> Option<FloorSpan> {
        let id = self.active_protagonist_id();
        if !self.activity().is_free()
            || self
                .agent_routine(id)
                .is_some_and(|s| s.active_atomic.is_some())
        {
            return None;
        }
        let at = self.agent_position(id);
        let h = self.household_of(id)?;
        let end = self.leased_home(h.building, h.home)?.extension(at)?;
        self.free_spread(at, end)
            .filter(|&span| self.spread_is_clear(id, span))
    }

    /// Use the same duration, recovery and interruption rules as the
    /// household. Do not let a stale offer buy another service or silently
    /// turn into compact rest.
    pub fn rest_on_bedroll(&mut self, offered: FloorSpan) -> bool {
        let id = self.active_protagonist_id();
        if self.player_bedroll_offer() != Some(offered)
            || self.start_agent_atomic(id, AtomicKind::Sleep).is_err()
        {
            return false;
        }
        if self.agent_bedroll(id) != Some(offered) {
            self.abort_agent_atomic(id, true);
            return false;
        }
        self.take_control_of_rest(id);
        true
    }

    pub(super) fn deploy_bedroll(&mut self, id: AgentId) {
        if let Some(span) = self.fitted_spread(id, self.agent_position(id))
            && self.spread_is_clear(id, span)
        {
            self.hold_span(id, span);
        }
    }

    fn spread_is_clear(&self, id: AgentId, span: FloorSpan) -> bool {
        // Check both cells again for travellers. Even a disjoint floor
        // plan can be occupied briefly by someone passing through.
        let cells = span.cells();
        !cells.iter().any(|&p| {
            self.resident_at(p)
                || (!self.is_active_protagonist(id)
                    && self.player_level() == p.level
                    && self.player() == p.point)
        }) && !self.agents.kinematics().iter().enumerate().any(|(i, k)| {
            i != id.0 as usize
                && k.flags & crate::agents::FLAG_ALIVE != 0
                && k.level == span.anchor.level
                && cells
                    .iter()
                    .any(|p| (k.pos_x, k.pos_y) == (p.point.x, p.point.y))
        })
    }

    fn hold_span(&mut self, id: AgentId, span: FloorSpan) {
        self.routines.agents.entry(id).or_default().occupied_span = Some(span);
        for p in span.cells() {
            let prior = self.routines.uses.insert(p, id);
            debug_assert!(prior.is_none());
        }
    }

    pub(super) fn release_span(&mut self, id: AgentId) {
        if let Some(span) = self
            .routines
            .agents
            .get_mut(&id)
            .and_then(|state| state.occupied_span.take())
        {
            for p in span.cells() {
                if self.routines.uses.get(&p) == Some(&id) {
                    self.routines.uses.remove(&p);
                }
            }
        }
    }

    pub(crate) fn restore_spans(&mut self) {
        self.routines.uses.clear();
        let mut saved: Vec<_> = self
            .routines
            .agents
            .iter_mut()
            .filter_map(|(&id, s)| {
                let span = s.occupied_span.take()?;
                let a = s.active_atomic.as_ref()?;
                (s.claimed_affordance.is_none()
                    && a.kind == AtomicKind::Sleep
                    && a.remaining_ticks > 0)
                    .then_some((id, span))
            })
            .collect();
        saved.sort_unstable_by_key(|(id, _)| id.0);
        for (id, span) in saved {
            if self.fitted_spread(id, span.anchor) == Some(span) {
                self.hold_span(id, span);
            }
        }
    }
}

#[cfg(test)]
mod tests;
