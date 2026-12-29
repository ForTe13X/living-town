//! A control is one operation at an installation. Two operations can use
//! the same service, approach and physical capacity.
use super::*;

impl Sandbox {
    pub(super) fn operations(
        &self,
        id: AgentId,
        from: StoreyPosition,
        base: FixtureOffer,
    ) -> impl Iterator<Item = FixtureOffer> {
        let p = base.prompt;
        let hand_wash = (base.service == AffordanceKind::Vanity
            && self.may_wash_garment(id, from, p.building))
        .then(|| FixtureOffer {
            prompt: PlayerUsableFixture {
                kind: Action::LaundryWash,
                label: "Hand-wash clothes",
                cost_cents: 0,
                ..p
            },
            unavailable: base.unavailable.or_else(|| {
                (!self.building_has_water(p.building)).then_some("No running water at this basin")
            }),
            ..base
        });
        std::iter::once(base).chain(hand_wash)
    }

    pub(in crate::routines::player_parity) fn inspect_town(
        &self,
        fx: &NonGridInteriorFixtures,
        id: AgentId,
        from: StoreyPosition,
        probes: &[StoreyPosition],
        select: Option<PlayerUsableFixture>,
    ) -> Option<FixtureOffer> {
        let mut choices = probes
            .iter()
            .filter_map(|&at| self.town_offer(fx, from, at, id))
            .flat_map(|base| self.operations(id, from, base));
        if let Some(p) = select {
            return choices.find(|offer| offer.prompt == p);
        }
        let first = choices.next()?;
        if let Some((who, where_from, prompt)) = self.routines.control_selection
            && who == id
            && where_from == from
            && prompt != first.prompt
        {
            return choices.find(|o| o.prompt == prompt).or(Some(first));
        }
        Some(first)
    }

    pub(crate) fn control_for_action(
        &self,
        id: AgentId,
        at: StoreyPosition,
        action: Action,
    ) -> Option<PlayerUsableFixture> {
        let from = self.agent_position(id);
        if let Some((_, fx)) = self.resolve_non_grid_at(from.point) {
            let base = self.town_offer(&fx, from, at, id)?;
            return self
                .operations(id, from, base)
                .find(|o| o.prompt.kind == action)
                .map(|o| o.prompt);
        }
        self.grid_controls(id, from, &[at], None)
            .into_iter()
            .find(|o| o.prompt.kind == action)
            .map(|o| o.prompt)
    }

    /// Cycle accessible controls, including appliances sharing a worktop.
    /// Browsing is transient. Use requotes the selection and claims its space.
    pub fn cycle_player_fixture(&mut self) -> Option<PlayerUsableFixture> {
        let agent = self.active_protagonist_id();
        let from = self.agent_position(agent);
        let current = self.fixture_offer_from(agent, from)?;
        if current.prompt.kind == Action::ShopShelf {
            return self.cycle_player_shelf();
        }
        let probes = Self::fixture_probes(from);
        let controls = if let Some((_, fx)) = self.resolve_non_grid_at(from.point) {
            probes
                .iter()
                .filter_map(|&p| self.town_offer(&fx, from, p, agent))
                .flat_map(|offer| self.operations(agent, from, offer))
                .collect()
        } else {
            self.grid_controls(agent, from, &probes, None)
        };
        if controls.len() < 2 {
            return None;
        }
        let index = controls.iter().position(|f| f.prompt == current.prompt)?;
        let next = controls[(index + 1) % controls.len()];
        self.routines.control_selection = Some((agent, from, next.prompt));
        Some(next.prompt)
    }

    pub(in crate::routines::player_parity) fn resolve_offer(
        &mut self,
        id: AgentId,
        from: StoreyPosition,
        prompt: PlayerUsableFixture,
    ) -> Option<FixtureOffer> {
        if from.level != prompt.at.level
            || (from.point != prompt.at.point
                && !crate::cardinal_neighbors(from.point, prompt.at.point))
        {
            return None;
        }
        if let Some((_, fx)) = self.resolve_non_grid_at(from.point) {
            let offer = self.inspect_town(&fx, id, from, &[prompt.at], Some(prompt))?;
            self.index_town_fixtures(&fx);
            return Some(offer);
        }
        let offer = self.inspect_grid(id, from, &[prompt.at], Some(prompt))?;
        if self
            .ai_affordances()
            .affordances_in_building(prompt.building)
            .next()
            .is_none()
        {
            self.index_building_affordances(prompt.building);
            return self.inspect_grid(id, from, &[prompt.at], Some(prompt));
        }
        Some(offer)
    }
}
