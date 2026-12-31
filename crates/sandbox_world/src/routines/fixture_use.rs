//! Live use of a particular installed fixture. Presentation and simulation
//! share the same binding. Presence in a room or an intention to visit
//! is insufficient to start an animation, a water stream or a drive.
use super::*;
use crate::ai::affordances::AdvertisedAffordance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureUse {
    pub actor: AgentId,
    pub at: StoreyPosition,
    pub site: Point,
    pub service: AffordanceKind,
    pub activity: AtomicKind,
    pub remaining_ticks: u16,
    pub total_ticks: u16,
    pub timing: atomic::ActionTime,
}

/// Which tap an action can use, independent of room and building family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WashOutlet {
    Basin,
    Shower,
}

impl WashOutlet {
    pub fn for_activity(activity: AtomicKind) -> Option<Self> {
        match activity {
            AtomicKind::TakeShower => Some(Self::Shower),
            AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::DrinkWater
            | AtomicKind::BrushTeeth => Some(Self::Basin),
            _ => None,
        }
    }
}

impl FixtureUse {
    pub fn shower_phase(self) -> Option<atomic::ShowerPhase> {
        (self.service == AffordanceKind::Shower && self.activity == AtomicKind::TakeShower)
            .then(|| atomic::ShowerPhase::at(self.timing.fraction()))
    }

    /// Jet and foley share this valve. A shower runs only for the rinse.
    pub fn running_water(self) -> Option<WashOutlet> {
        let outlet = WashOutlet::for_activity(self.activity)?;
        match outlet {
            WashOutlet::Shower if self.shower_phase() == Some(atomic::ShowerPhase::Rinsing) => {
                Some(outlet)
            }
            WashOutlet::Basin if self.service == AffordanceKind::Vanity => Some(outlet),
            _ => None,
        }
    }
}

impl Sandbox {
    /// Resolve a live claim before setting aside an outfit. A planned
    /// trip, a shower in the next room or a dry tap cannot change it.
    pub fn agent_shower_phase(&self, actor: AgentId) -> Option<atomic::ShowerPhase> {
        if self.agent_routine(actor)?.active_atomic.as_ref()?.kind != AtomicKind::TakeShower {
            return None;
        }
        self.agent_fixture_use(actor)?.shower_phase()
    }

    /// The utility account belongs to the installation, even if its
    /// operator stands across a district boundary. Portable heat and
    /// carried water supply only their own operation.
    pub(super) fn action_supplied(
        &self,
        actor: AgentId,
        action: &ActiveAtomic,
        ad: Option<&AdvertisedAffordance>,
    ) -> bool {
        if action.kind == AtomicKind::WorkShift
            && action.effective_atomic_code() == atomic_code::REPAIR_UTILITY
        {
            return true;
        }
        let power = action.requires_power
            || (action.kind != AtomicKind::MakeCoffeeMokaPot
                && ad.is_some_and(|s| s.requires_power));
        let water = !action.used_water_measure
            && (action.requires_water
                || hygiene::bathroom(action.kind)
                || ad.is_some_and(|s| s.requires_water));
        if !power && !water {
            return true;
        }
        let site = ad.map_or_else(|| self.agent_position(actor).point, |s| s.building);
        let utilities = self.district_utilities_at(site);
        (!power || utilities.power_on) && (!water || utilities.water_on)
    }

    /// A fault can arrive after the last routine slice of a frame. End
    /// interrupted work before rendering, saving or releasing the district
    /// back to the scheduler. Use the same refund path as an interrupted trip.
    pub(crate) fn interrupt_unserved_actions(&mut self) {
        let mut interrupted: Vec<_> = self
            .routines
            .agents
            .iter()
            .filter_map(|(&id, state)| {
                let action = state.active_atomic.as_ref()?;
                let ad = state
                    .claimed_affordance
                    .and_then(|key| self.ai_affordances().get(key));
                (!self.action_supplied(id, action, ad)).then_some(id)
            })
            .collect();
        interrupted.sort_unstable_by_key(|id| id.0);
        for id in interrupted {
            self.abort_agent_atomic(id, true);
        }
    }

    pub fn agent_fixture_use(&self, actor: AgentId) -> Option<FixtureUse> {
        self.fixture_use_at_tick(actor, self.inhabitant_tick())
    }

    /// The exact control being operated, with the activity it supports.
    /// Callers can read the installed approach and support without
    /// interpreting routine intent or resolving a claim a second time.
    pub fn agent_fixture_binding(
        &self,
        actor: AgentId,
    ) -> Option<(FixtureUse, &AdvertisedAffordance)> {
        self.binding_at(actor, self.inhabitant_tick())
    }

    pub(super) fn fixture_use_at_tick(&self, actor: AgentId, tick: u64) -> Option<FixtureUse> {
        self.binding_at(actor, tick).map(|(session, _)| session)
    }

    fn binding_at(&self, actor: AgentId, tick: u64) -> Option<(FixtureUse, &AdvertisedAffordance)> {
        let state = self.agent_routine(actor)?;
        let action = state.active_atomic.as_ref()?;
        let ad = self.ai_affordances().get(state.claimed_affordance?)?;
        if action.remaining_ticks == 0
            || !self.agents.is_alive(actor)
            || !ad.held_at(actor, tick)
            || !self.in_service_position(self.agent_position(actor), ad)
            || !self.action_supplied(actor, action, Some(ad))
            || hygiene::bathroom(action.kind)
                && atomic_spec(action.kind).required_affordance != Some(ad.kind)
            || action.kind == AtomicKind::Sleep && ad.kind != AffordanceKind::Bed
            || action.kind == AtomicKind::WashGarment
                && (ad.kind != AffordanceKind::Vanity
                    || !self.may_wash_garment(actor, self.agent_position(actor), ad.building))
            || matches!(action.kind, AtomicKind::Kitchen(t) if t.service() != ad.kind
                || !self.meal_supplied(actor, self.agent_position(actor), ad.building, ad.at, t))
            || action.kind == AtomicKind::WarmUp
                && state.active_player_fixture.is_some()
                && ad.kind != AffordanceKind::HeatSource
        {
            return None;
        }
        Some((
            FixtureUse {
                actor,
                at: ad.at,
                site: ad.building,
                service: ad.kind,
                activity: action.kind,
                remaining_ticks: action.remaining_ticks,
                total_ticks: action.total_ticks,
                timing: action.timing(self),
            },
            ad,
        ))
    }

    /// Includes all active occupants of a shared fitting. Exact storeys
    /// distinguish vertically repeated plans. The registry excludes intent.
    pub fn fixture_users(
        &self,
        site: Point,
        at: StoreyPosition,
    ) -> impl Iterator<Item = FixtureUse> + '_ {
        self.ai_affordances()
            .at_position(at)
            .filter(move |ad| ad.building == site)
            .flat_map(move |ad| {
                ad.claimed_by.iter().filter_map(move |&actor| {
                    let (session, installed) = self.agent_fixture_binding(actor)?;
                    (installed.id == ad.id).then_some(session)
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WORLD_TICK;
    use std::time::Duration;

    #[test]
    fn only_the_held_shower_can_set_aside_clothes_or_run_the_rose() {
        use atomic::{ActionTime, ShowerPhase::*};
        let at = StoreyPosition {
            point: Point::new(-17, 4),
            level: 6,
        };
        for length in [4551, 4897, 5200] {
            let mut prior = None;
            let mut transitions = Vec::new();
            for ms in 0..length {
                let mut lease = FixtureUse {
                    actor: AgentId(7),
                    at,
                    site: at.point,
                    service: AffordanceKind::Shower,
                    activity: AtomicKind::TakeShower,
                    timing: ActionTime {
                        elapsed: Duration::from_millis(ms),
                        remaining: Duration::from_millis(length - ms),
                    },
                    total_ticks: 8,
                    remaining_ticks: 1,
                };
                let phase = lease.shower_phase().expect("shower");
                assert_eq!(
                    lease.running_water(),
                    (phase == Rinsing).then_some(WashOutlet::Shower)
                );
                if Some(phase) != prior {
                    transitions.push(phase);
                    prior = Some(phase);
                }
                assert_eq!(
                    phase.wearing_wrap(),
                    matches!(phase, Entering | Rinsing | Leaving)
                );
                lease.service = AffordanceKind::Toilet;
                assert!(lease.shower_phase().is_none());
                lease.service = AffordanceKind::Shower;
                lease.activity = AtomicKind::WashHands;
                assert!(lease.shower_phase().is_none());
                assert_eq!(lease.running_water(), None);
                lease.service = AffordanceKind::Vanity;
                assert_eq!(lease.running_water(), Some(WashOutlet::Basin));
            }
            assert_eq!(
                transitions,
                [Undressing, Entering, Rinsing, Leaving, Dressing]
            );
        }
    }

    #[test]
    fn the_first_and_last_frames_belong_to_the_actual_service_interval() {
        for (seed, phase) in [(42, 0), (99173, 325), (573114, 649)] {
            let mut w = Sandbox::new(seed);
            let id = w.ensure_player_agent();
            let at = w.agent_position(id);
            let offset = Duration::from_millis(phase);
            w.advance_time(offset);
            let key = w.ai_affordances_mut().register(
                AffordanceKind::Toilet,
                at,
                at.point,
                false,
                true,
                100,
                1,
            );
            let offer = w.usable_fixture_for(id).expect("fixture");
            assert!(w.start_fixture_action(id, offer).accepted);
            let find = |w: &Sandbox| w.agent_fixture_use(id).expect("occupied");
            let first = find(&w);
            let span = WORLD_TICK * u32::from(first.total_ticks) - offset;
            assert!(first.timing.elapsed.is_zero());
            assert_eq!(first.timing.remaining, span);
            assert_eq!(first.timing.fraction(), 0.);
            let half = span / 2;
            w.advance_time(half);
            let middle = find(&w);
            assert_eq!(middle.timing.elapsed, half);
            assert_eq!(middle.timing.fraction(), 0.5);
            let json = w
                .restore_matching_json(&w.to_json().expect("save"))
                .expect("JSON");
            let binary = w
                .restore_matching_binary(&w.to_binary().expect("save"))
                .expect("binary");
            for mut restored in [json, binary] {
                assert_eq!(find(&restored), middle);
                let last = Duration::from_millis(1);
                restored.advance_time(span - half - last);
                let end = find(&restored);
                assert_eq!(end.remaining_ticks, 1);
                assert_eq!(end.timing.remaining, last);
                assert!(end.timing.fraction() > 0.999);
                restored.advance_time(last);
                assert!(restored.agent_fixture_use(id).is_none());
                assert!(
                    restored
                        .ai_affordances()
                        .get(key)
                        .expect("control")
                        .claimed_by
                        .is_empty()
                );
                assert_eq!(restored.inhabitant_tick(), u64::from(first.total_ticks));
            }
        }
    }

    #[test]
    fn a_routine_can_start_on_the_tick_that_earns_its_first_credit() {
        let mut w = Sandbox::new(42);
        let id = w.ensure_player_agent();
        let at = w.agent_position(id);
        w.ai_affordances_mut()
            .register(AffordanceKind::Toilet, at, at.point, false, true, 100, 1);
        let offer = w.usable_fixture_for(id).expect("fixture");
        assert!(w.start_fixture_action(id, offer).accepted);
        w.step_agent_routine_tick(id);
        let at_start = w.agent_fixture_use(id).expect("contact");
        assert_eq!(at_start.total_ticks, at_start.remaining_ticks + 1);
        assert_eq!(at_start.timing.elapsed, Duration::ZERO);
        w.advance_time(WORLD_TICK / 3);
        let after = w.agent_fixture_use(id).expect("same action");
        assert_eq!(after.timing.elapsed, WORLD_TICK / 3);
        assert_eq!(
            after.timing.elapsed + after.timing.remaining,
            at_start.timing.remaining
        );
    }
}
