//! Advertised services on historical floors use the same request and
//! current quote as fitted towns. A business address alone grants no action.
use super::*;
use crate::ai::affordances::{AdvertisedAffordance, AffordanceRegistry};

impl Sandbox {
    fn advertised_offer(
        &self,
        agent: AgentId,
        from: StoreyPosition,
        registry: &AffordanceRegistry,
        ad: &AdvertisedAffordance,
    ) -> Option<FixtureOffer> {
        let at = ad.at;
        let site = ad.building;
        let service = ad.kind;
        if !registry.available(ad, self.inhabitant_tick(), Some(agent))
            || !self.in_service_position(from, ad)
            || self.is_non_grid_door_or_interior(at.point)
            || self.has_checkout(site)
                && matches!(
                    service,
                    AffordanceKind::CafeTable
                        | AffordanceKind::ShopCounter
                        | AffordanceKind::RetailShelf
                        | AffordanceKind::ApparelRack
                        | AffordanceKind::ToiletryShelf
                )
        {
            return None;
        }
        let tenant = self
            .economy
            .production
            .role_of(site)
            .or_else(|| self.routines.facility_roles.get(&site).copied());
        let kind = map_affordance_to_player_fixture(service, tenant)?;
        if kind == Action::Bed && !self.bed_allows(agent, ad) {
            return None;
        }
        if kind.paid_work() {
            return self.grid_work_offer(agent, from, site, at, service);
        }
        let sale = if kind == Action::ShopShelf {
            self.first_stocked_retail_item(site).map(|item| ShelfLine {
                item,
                quantity: self.economy.spoilage.site_qty(site, item),
                unit_price_cents: self.economy.prices.price_cents(site, item),
                first_slot: None,
            })
        } else {
            None
        };
        Some(self.price_offer(
            agent,
            QuoteRequest {
                from,
                kind,
                at,
                site,
                service,
                tenant,
                sale,
            },
        ))
    }

    pub(in crate::routines::player_parity) fn inspect_grid(
        &self,
        agent: AgentId,
        from: StoreyPosition,
        probes: &[StoreyPosition],
        select: Option<PlayerUsableFixture>,
    ) -> Option<FixtureOffer> {
        if let Some(offer) = self.counter_offer(from, agent)
            && select.is_none_or(|prompt| prompt == offer.prompt)
        {
            return Some(offer);
        }
        let controls = self.grid_controls(agent, from, probes, select);
        let chosen = self.routines.control_selection;
        controls
            .iter()
            .find(|f| chosen == Some((agent, from, f.prompt)))
            .or_else(|| controls.first())
            .copied()
    }

    pub(super) fn grid_controls(
        &self,
        agent: AgentId,
        from: StoreyPosition,
        probes: &[StoreyPosition],
        select: Option<PlayerUsableFixture>,
    ) -> Vec<FixtureOffer> {
        let choose = |catalog: &AffordanceRegistry| {
            let mut found: Vec<_> = probes
                .iter()
                .flat_map(|&p| catalog.at_position(p))
                .filter(|a| select.is_none_or(|s| s.at == a.at && s.building == a.building))
                .filter_map(|ad| self.advertised_offer(agent, from, catalog, ad))
                .flat_map(|o| self.operations(agent, from, o))
                .filter(|o| select.is_none_or(|s| s == o.prompt))
                .collect();
            // A usable action takes precedence over a missing ingredient.
            // Position and service order break ties identically after a reload.
            found.sort_by_key(|o| {
                (
                    o.unavailable.is_some(),
                    o.prompt.at != from,
                    o.service,
                    o.prompt.at,
                )
            });
            found
        };
        let live = choose(self.ai_affordances());
        if !live.is_empty() {
            return live;
        }
        // The first visitor to a distant building can inspect its installed
        // equipment without loading an interior or creating a reservation.
        let Some(site) = self.effective_building_id_at(from.point) else {
            return live;
        };
        if select.is_some_and(|p| p.building != site)
            || self
                .ai_affordances()
                .affordances_in_building(site)
                .next()
                .is_some()
        {
            return live;
        }
        self.survey_grid_services(site)
            .map_or(live, |catalog| choose(&catalog))
    }
}
