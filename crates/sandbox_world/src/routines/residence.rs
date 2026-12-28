//! Household routines share the signed floor and unit from the housing
//! survey. Rebuild this transient index from the same plan after a load.
use crate::{
    Sandbox, agents::AgentId, ai::affordances::AffordanceKind, housing::HomeFloor, stock::ItemKind,
};
use worldgen::{Point, storeys::StoreyPosition};

impl Sandbox {
    pub(crate) fn home_floor(&mut self, building: Point, home: StoreyPosition) -> HomeFloor {
        if let Some(floor) = self.routines.home_floors.get(&home) {
            return floor.clone();
        }
        // A migrated pantry can be elsewhere within the same unit.
        let floor = self
            .units_at(building)
            .iter()
            .find(|u| u.floor.contains(home))
            .map_or_else(
                || HomeFloor::from_points(home.level, vec![home.point]),
                |u| u.floor.clone(),
            );
        self.routines.home_floors.insert(home, floor.clone());
        floor
    }

    pub(crate) fn resident_at_home(&self, agent: AgentId, at: StoreyPosition) -> bool {
        self.household_of(agent).is_some_and(|hh| {
            self.routines.home_floors.get(&hh.home).map_or_else(
                || at == hh.home || hh.member_slots.contains(&at),
                |floor| floor.contains(at),
            )
        })
    }

    pub(super) fn resolve_home_fixture(
        &self,
        kind: AffordanceKind,
        building: Point,
        floor: &HomeFloor,
        fallback: StoreyPosition,
    ) -> StoreyPosition {
        self.ai_state
            .affordances
            .affordances_in_building(building)
            .filter(|a| a.kind == kind && floor.contains(a.at))
            .min_by_key(|a| {
                (
                    a.at.point.x.abs_diff(fallback.point.x)
                        + a.at.point.y.abs_diff(fallback.point.y),
                    a.id,
                )
            })
            .map_or(fallback, |a| a.at)
    }

    /// A breakfast or bedtime procedure belongs to the current household.
    /// A solid appliance may advertise its own tile, in which case its
    /// accessible working side must belong to this unit.
    pub(super) fn procedure_service(
        &self,
        id: AgentId,
        kind: AffordanceKind,
        now: u64,
    ) -> Option<&crate::ai::affordances::AdvertisedAffordance> {
        let here = self.agent_position(id);
        let registry = &self.ai_state.affordances;
        let Some(hh) = self.household_of(id) else {
            return registry.find_nearest_available(kind, here, None, now, Some(id));
        };
        let inside = |p| self.resident_at_home(id, p);
        registry
            .affordances_in_building(hh.building)
            .filter(|a| {
                a.kind == kind && a.is_available_at(now, Some(id)) && a.at.level == hh.home.level
            })
            .filter(|a| {
                inside(a.at)
                    || [(0, 1), (0, -1), (1, 0), (-1, 0)]
                        .into_iter()
                        .any(|(dx, dy)| {
                            let q = StoreyPosition {
                                point: Point::new(a.at.point.x + dx, a.at.point.y + dy),
                                level: a.at.level,
                            };
                            inside(q) && self.touches_service(q, a.at, a.building)
                        })
            })
            .min_by_key(|a| {
                (
                    here.point.x.abs_diff(a.at.point.x) + here.point.y.abs_diff(a.at.point.y),
                    a.id,
                )
            })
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
                let powered = self.building_has_power(home);
                self.economy
                    .spoilage
                    .record_produced(home, item, qty, powered);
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
