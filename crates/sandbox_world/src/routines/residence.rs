//! Household routines use the same signed rooms and stairs as the housing
//! survey. Rebuild this transient index from the same plan after a load.
mod night;

use crate::{
    Sandbox,
    agents::AgentId,
    ai::affordances::{AdvertisedAffordance, AffordanceKind},
    housing::{HomeFloor, HomeLease},
    stock::ItemKind,
};
use worldgen::{Point, storeys::StoreyPosition};

impl Sandbox {
    pub(crate) fn home_lease(&mut self, building: Point, home: StoreyPosition) -> HomeLease {
        if let Some(floor) = self.routines.home_leases.get(&home) {
            return floor.clone();
        }
        // A migrated pantry can be elsewhere within the same unit.
        let floor = self
            .units_at(building)
            .iter()
            .find(|u| u.lease.contains(home))
            .map_or_else(
                || HomeFloor::from_points(home.level, vec![home.point]).into(),
                |u| u.lease.clone(),
            );
        self.routines.home_leases.insert(home, floor.clone());
        floor
    }

    /// Includes the member's assigned slot on older saves without a lease index.
    pub fn resident_at_home(&self, agent: AgentId, at: StoreyPosition) -> bool {
        self.household_of(agent).is_some_and(|hh| {
            self.leased_home(hh.building, hh.home).map_or_else(
                || at == hh.home || hh.member_slots.contains(&at),
                |floor| floor.contains(at),
            )
        })
    }

    pub(super) fn resolve_home_fixture(
        &self,
        kind: AffordanceKind,
        building: Point,
        lease: &HomeLease,
        fallback: StoreyPosition,
    ) -> StoreyPosition {
        self.ai_state
            .affordances
            .affordances_in_building(building)
            .filter(|a| a.kind == kind && lease.contains(a.destination()))
            .min_by_key(|a| {
                let p = a.destination().point;
                (
                    a.at.level.abs_diff(fallback.level),
                    p.x.abs_diff(fallback.point.x) + p.y.abs_diff(fallback.point.y),
                    a.id,
                )
            })
            .map_or(fallback, AdvertisedAffordance::destination)
    }

    pub(crate) fn publish_home(&mut self, building: Point) {
        if let Some((_, fx)) = self.resolve_non_grid_at(building) {
            self.index_town_fixtures(&fx);
        } else {
            self.index_building_affordances(building);
        }
    }

    /// An outage changes the rate of spoilage, never the physical location
    /// of a batch. A powered outlet alone cannot store anything cold.
    pub(crate) fn has_home_fridge(&self, id: AgentId) -> bool {
        self.home_services(id, AffordanceKind::Fridge)
            .next()
            .is_some()
    }

    /// A breakfast or bedtime procedure belongs to the current household.
    /// A solid appliance may advertise its own tile, in which case its
    /// accessible working side must belong to this unit.
    pub(super) fn home_services(
        &self,
        id: AgentId,
        kind: AffordanceKind,
    ) -> impl Iterator<Item = &crate::ai::affordances::AdvertisedAffordance> {
        self.household_of(id).into_iter().flat_map(move |hh| {
            self.ai_affordances()
                .affordances_in_building(hh.building)
                .filter(move |a| a.kind == kind)
                .filter(move |a| self.home_side(id, a).is_some())
        })
    }

    pub(super) fn home_side(
        &self,
        id: AgentId,
        ad: &crate::ai::affordances::AdvertisedAffordance,
    ) -> Option<StoreyPosition> {
        let inside = |p| self.resident_at_home(id, p);
        if let Some(standing) = ad.standing() {
            return inside(standing).then_some(standing);
        }
        if inside(ad.at) {
            return Some(ad.at);
        }
        [(0, 1), (0, -1), (1, 0), (-1, 0)]
            .into_iter()
            .map(|(dx, dy)| StoreyPosition {
                point: Point::new(ad.at.point.x + dx, ad.at.point.y + dy),
                level: ad.at.level,
            })
            .find(|&q| inside(q) && self.touches_service(q, ad.at, ad.building))
    }

    /// Verify the service against the installation, including rooms whose
    /// working space lies inside one navigation cell of a rotated floor.
    pub fn installed_wash_fitting(
        &self,
        ad: &AdvertisedAffordance,
    ) -> Option<worldgen::furnishing::service::WashFitting> {
        use worldgen::{NonGridFixtureKind as Kind, furnishing::service::WashFitting as F};
        if ad.working.is_some() {
            return ad.wash_fitting();
        }
        let (building, rooms) = self.resolve_non_grid_at(ad.building)?;
        if rooms.door != ad.building || AffordanceKind::town_service(&rooms, ad.at)? != ad.kind {
            return None;
        }
        let floor = rooms.floor(ad.at.level)?;
        let fitting = floor.fitting_at(ad.at.point)?;
        if fitting.needs_working_side() {
            floor.working_side(&building, ad.at.point)?;
        }
        match fitting.kind {
            Kind::Toilet => Some(F::Toilet),
            Kind::Vanity => Some(F::Basin),
            Kind::Shower => Some(F::Shower),
            _ => None,
        }
    }

    /// The daily itinerary and the interactive bed prompt share the
    /// lease's ordering, including upstairs rooms and overflow in old saves.
    pub(super) fn assigned_rest(&self, id: AgentId) -> Option<StoreyPosition> {
        let hh = self.household_of(id)?;
        let member = hh.members.iter().position(|m| m.agent == id)?;
        self.leased_home(hh.building, hh.home)?.rest_for(member)
    }

    /// Prefer a personal berth over distance. When it is already taken,
    /// borrow a spare before displacing another member of the household.
    fn rest_preference(&self, id: AgentId, at: StoreyPosition) -> u8 {
        if self.assigned_rest(id) == Some(at) {
            return 0;
        }
        let reserved = self.household_of(id).is_some_and(|h| {
            h.members
                .iter()
                .any(|m| m.agent != id && self.assigned_rest(m.agent) == Some(at))
        });
        1 + u8::from(reserved)
    }

    /// The preferred free service and its usable position in this home.
    /// Inspecting a route never acquires a lease or expands the registry.
    pub fn home_service(
        &self,
        id: AgentId,
        kind: AffordanceKind,
    ) -> Option<(&AdvertisedAffordance, StoreyPosition)> {
        self.household_of(id)?;
        let service = self.procedure_service(id, kind, self.inhabitant_tick())?;
        Some((service, self.home_side(id, service)?))
    }

    pub(super) fn procedure_service(
        &self,
        id: AgentId,
        kind: AffordanceKind,
        now: u64,
    ) -> Option<&crate::ai::affordances::AdvertisedAffordance> {
        let here = self.agent_position(id);
        let registry = &self.ai_state.affordances;
        if self.household_of(id).is_none() {
            return registry.find_nearest_available(kind, here, None, now, Some(id));
        }
        self.home_services(id, kind)
            .filter(|a| registry.available(a, now, Some(id)))
            .filter(|a| kind != AffordanceKind::Bed || !self.bed_occupied(a.at))
            .min_by_key(|a| {
                let at = a.destination();
                (
                    if kind == AffordanceKind::Bed {
                        self.rest_preference(id, at)
                    } else {
                        0
                    },
                    at.level.abs_diff(here.level),
                    a.uses_lap_tray(),
                    here.point.x.abs_diff(at.point.x) + here.point.y.abs_diff(at.point.y),
                    a.id,
                )
            })
    }

    /// Loss of storage changes a batch's future rate. A new installation
    /// cannot recover time already spent at ambient temperature.
    pub(crate) fn reconcile_home_storage(&mut self) {
        let ambient: rustc_hash::FxHashSet<_> = self
            .households
            .households
            .iter()
            .filter(|h| {
                !h.members
                    .first()
                    .is_some_and(|m| self.has_home_fridge(m.agent))
            })
            .map(|h| h.home.point)
            .collect();
        for lot in &mut self.economy.spoilage.batches {
            if ambient.contains(&lot.site) {
                lot.refrigerated = false;
            }
        }
    }

    pub(super) fn put_away_purchase(&mut self, id: AgentId, at: StoreyPosition) {
        let Some((item, expected)) = self
            .routines
            .agents
            .get(&id)
            .and_then(|s| s.carried_purchase)
        else {
            return;
        };
        if !self.resident_at_home(id, at) {
            return;
        }
        let Some(home) = self.household_of(id).map(|hh| hh.home.point) else {
            return;
        };
        let toiletry = matches!(
            item,
            ItemKind::BlankPaper | ItemKind::Soap | ItemKind::Shampoo | ItemKind::Detergent
        );
        // A snack eaten on the way home cannot be credited to the pantry.
        let qty = if item.is_food() || toiletry {
            self.agents.remove_bag_item(id, item, expected)
        } else {
            0
        };
        if qty > 0 {
            if toiletry {
                let (paper, soap) = if item == ItemKind::BlankPaper {
                    (qty.saturating_mul(4), 0)
                } else {
                    (0, qty.saturating_mul(8))
                };
                self.seed_venue_toiletry_stock(home, paper, soap);
            } else {
                let chilled = self.has_home_fridge(id)
                    && crate::economy::SupplySkuFamily::from_item_kind(item).is_refrigerated();
                self.economy
                    .spoilage
                    .record_produced(home, item, qty, chilled);
            }
        }
        if let Some(w) = self.agents.get_warm_mut(id) {
            w.set_carrying(None);
        }
        if let Some(st) = self.routines.agents.get_mut(&id) {
            st.carried_purchase = None;
            st.pantry_restocks = st.pantry_restocks.saturating_add(u32::from(qty > 0));
        }
    }
}

#[cfg(test)]
mod tests;
