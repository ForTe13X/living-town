//! Plumbing belongs to an address and storey. A trip, claim and settled
//! supply draw must refer to the same fitting. An outdoor drink can instead
//! come from a water measure, which the work buffer reserves and refunds.
use super::*;
use crate::ai::affordances::AdvertisedAffordance;

const URGENT: u8 = 72;

pub(super) fn can_finish_meal(service: u32, approach: u32, bladder: u8) -> bool {
    service < approach
        && u32::from(bladder) + service.div_ceil(CharacterDrivesPacked::BLADDER_TICKS as u32)
            < u32::from(URGENT)
}

/// Start a long trip early enough to cover the walk and a likely drink.
/// An acute meal or water need competes only with actual urgency. One
/// step across the projected drink boundary must not reverse that choice.
pub(super) fn restroom_threshold(approach: u32, acute: bool, may_drink: bool) -> u8 {
    if acute {
        return URGENT;
    }
    let drinking = may_drink && approach >= 60;
    82u32
        .saturating_sub(approach / CharacterDrivesPacked::BLADDER_TICKS as u32)
        .saturating_sub(u32::from(drinking) * 18)
        .clamp(40, u32::from(URGENT)) as u8
}

pub(super) fn bathroom(kind: AtomicKind) -> bool {
    matches!(
        kind,
        AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::WashHands
            | AtomicKind::BrushTeeth
            | AtomicKind::DrinkWater
    )
}

const PANTRY_DRINKS: [ItemKind; 3] = [ItemKind::OrangeJuice, ItemKind::Milk, ItemKind::Apple];

impl Sandbox {
    pub(super) fn drink_trip(
        &self,
        id: AgentId,
        cur: StoreyPosition,
        home: StoreyPosition,
        tap: Option<(StoreyPosition, Option<Point>)>,
    ) -> Option<(StoreyPosition, Option<Point>)> {
        let carried = |p: fn(ItemKind) -> bool| {
            self.agents
                .bag_of(id)
                .iter()
                .any(|s| s.quantity != 0 && p(s.item))
        };
        if carried(|i| matches!(i, ItemKind::WaterMeasure | ItemKind::Tea)) {
            return Some((cur, None));
        }
        tap.or_else(|| {
            if carried(|i| PANTRY_DRINKS.contains(&i)) {
                return Some((cur, None));
            }
            PANTRY_DRINKS
                .into_iter()
                .any(|i| self.economy.spoilage.site_qty(home.point, i) > 0)
                .then_some((home, Some(home.point)))
        })
    }
    pub(super) fn household_supply_point(&self, id: AgentId, kind: AffordanceKind) -> bool {
        let Some(hh) = self.household_of(id) else {
            return false;
        };
        let here = self.agent_position(id);
        if !self.resident_at_home(id, here)
            || !self.resident_in_reach(id, here, hh.slot_for_member(0))
            || self.resolve_non_grid_at(here.point).is_some()
        {
            return false;
        }
        // Some older homes and expedition outposts have no installed
        // bathroom. Only the household's own supply point can stand in
        // for a missing service. It never advertises a public fitting.
        self.home_services(id, kind).next().is_none()
            && (kind != AffordanceKind::Toilet
                || !hh.members.iter().any(|member| {
                    let other = member.agent;
                    other != id
                        && self.agents.is_alive(other)
                        && self.agent_routine(other).is_some_and(|state| {
                            state.claimed_affordance.is_none()
                                && state
                                    .active_atomic
                                    .as_ref()
                                    .is_some_and(|a| a.kind == AtomicKind::UseToilet)
                        })
                }))
    }

    /// The same dispenser and unopened reserves the wash draws from at
    /// completion. Inspecting a live basin does not reserve or spend a dose.
    pub fn can_lather(&self, user: FixtureUse) -> bool {
        if user.activity != AtomicKind::WashHands || user.running_water() != Some(WashOutlet::Basin)
        {
            return false;
        }
        let site = self.washroom_stock(user.actor, Some(user.site));
        self.venue_toiletry_units(site).1 > 0
            || self.economy.spoilage.site_qty(site, ItemKind::Soap) > 0
    }

    /// Pick a source before touching any inventory. A working tap is not
    /// a substitute for a shower, and carrying a bottle cannot run one.
    pub(super) fn needs_carried_water(
        &self,
        id: AgentId,
        kind: AtomicKind,
        required: AffordanceKind,
        service: Option<&AdvertisedAffordance>,
    ) -> Result<bool, ActionRejectReason> {
        if let Some(ad) = service {
            if ad.kind == required
                && self.building_has_water(ad.building)
                && (!ad.requires_power || self.building_has_power(ad.building))
            {
                return Ok(false);
            }
        } else if kind != AtomicKind::TakeShower
            && self.household_supply_point(id, required)
            && self.agent_water_available(id)
        {
            return Ok(false);
        }
        if kind == AtomicKind::DrinkWater
            && self
                .agents
                .bag_of(id)
                .iter()
                .any(|stack| stack.item == ItemKind::WaterMeasure && stack.quantity > 0)
        {
            return Ok(true);
        }
        Err(ActionRejectReason::Unavailable)
    }

    pub(super) fn wash_here(&mut self, id: AgentId, hands_only: bool) -> bool {
        if !hands_only && self.start_agent_atomic(id, AtomicKind::TakeShower).is_ok() {
            return true;
        }
        self.start_agent_atomic(id, AtomicKind::WashHands).is_ok()
    }

    /// Continuing a search after a small change of thirst is useful on a
    /// long walk. A served drink ends that search, even when it comes
    /// from the pantry and has no timed action to complete.
    pub(super) fn finish_drink_trip(&mut self, id: AgentId) {
        if let Some(state) = self.routines.agents.get_mut(&id)
            && state.active_goal == Some(AiGoal::DrinkWater)
        {
            state.active_goal = None;
            state.active_venue_target = None;
            state.goal_hold_until = 0;
        }
    }

    pub(super) fn drink_here(
        &mut self,
        id: AgentId,
        home: Point,
        drives: &mut CharacterDrivesPacked,
    ) {
        if self.start_agent_atomic(id, AtomicKind::DrinkWater).is_ok()
            || self.start_agent_atomic(id, AtomicKind::DrinkTea).is_ok()
        {
            return;
        }
        for bev in PANTRY_DRINKS {
            if self.agents.remove_bag_item(id, bev, 1) > 0
                || (self.resident_at_home(id, self.agent_position(id))
                    && self.economy.spoilage.consume_from_site(home, bev, 1) > 0)
            {
                drives.record_drink_intake(18);
                let mut n = self.agents.needs_of(id);
                n.thirst = n.thirst.saturating_sub(36);
                self.agents.set_needs(id, n);
                self.agents.set_current_atomic(id, atomic_code::DRINK_WATER);
                self.finish_drink_trip(id);
                return;
            }
        }
    }
}
#[cfg(test)]
mod tests;
