//! Integrate physical effects on the world clock. A long frame can skip
//! decisions. It cannot skip a meal's work, replay the final minute five
//! times or award hours that predate clock-in.
use super::*;
use crate::{agents::ApparelWearState, needs::NeedsPacked};

#[derive(Clone, Copy)]
struct Activity {
    sleeping: bool,
    working: bool,
    strenuous: bool,
}

impl Activity {
    fn at(state: Option<&AgentRoutineState>, tick: u64) -> Self {
        let active = state.and_then(|s| s.active_atomic.as_ref());
        if active.is_some_and(|a| a.started_tick > tick) {
            return Self {
                sleeping: false,
                working: false,
                strenuous: false,
            };
        }
        let cur_active_code = active.map_or(atomic_code::NONE, ActiveAtomic::effective_atomic_code);
        let is_working_now = matches!(
            cur_active_code,
            atomic_code::WORK_SHIFT
                | atomic_code::CLEAN_RESTROOM
                | atomic_code::TREAT_PATIENT
                | atomic_code::REPAIR_UTILITY
                | atomic_code::RESTOCK_SHELF
                | atomic_code::COOK_STOVE
                | atomic_code::DISPATCH_FREIGHT
        );
        // A generic shift covers both desk duties and production. Use
        // the actual assignment for strain while the contract is active.
        let heavy_labor = match cur_active_code {
            atomic_code::WORK_SHIFT => state
                .and_then(|s| s.active_shift)
                .is_some_and(employment::Shift::strenuous),
            atomic_code::CLEAN_RESTROOM
            | atomic_code::REPAIR_UTILITY
            | atomic_code::DISPATCH_FREIGHT
            | atomic_code::RESTOCK_SHELF => true,
            _ => false,
        };
        Self {
            sleeping: state.is_some_and(|s| s.sleeping),
            working: is_working_now,
            strenuous: heavy_labor,
        }
    }
}

pub(super) struct Interval {
    pub needs: NeedsPacked,
    pub flags: ConditionFlags,
    pub drives: CharacterDrivesPacked,
    pub apparel: ApparelWearState,
    pub environment: ConditionTriggerContext,
    pub finished: bool,
    pub disconnected: bool,
}

impl AgentRoutineState {
    fn progress_action(&mut self, needs: &mut NeedsPacked) -> bool {
        let Some(active) = &mut self.active_atomic else {
            return false;
        };
        let spec = atomic_spec(active.kind);
        // The physical job generates one dose of exertion every four minutes.
        if spec.working_tick(active)
            && (self.active_shift.is_none() || active.remaining_ticks.is_multiple_of(4))
        {
            needs.apply(spec.need_deltas_per_tick);
        }
        if active.allows_concurrent_media && self.media.channel != MediaChannel::None {
            needs.apply(self.media.channel.need_deltas());
            self.media.ticks_engaged = self.media.ticks_engaged.saturating_add(1);
        }
        if active.remaining_ticks <= 1 {
            return true;
        }
        active.remaining_ticks -= 1;
        false
    }
}

impl Sandbox {
    pub(super) fn integrate_interval(&mut self, agent: AgentId, span: u64, now: u64) -> Interval {
        let weather = self.weather();
        let ambient = weather.ambient_temp_c_tenths;
        let agent_pos = self.agent_position(agent);
        let sheltered = if self.is_active_protagonist(agent) {
            self.is_indoors() || self.is_indoor_or_building_tile(self.player)
        } else {
            agent_pos.level != 0 || self.is_indoor_or_building_tile(agent_pos.point)
        };
        let effective_indoor = self.effective_indoor_temp_tenths(agent_pos.point);
        let mut apparel = self.agents.apparel_of(agent);
        let mut needs = self.agents.needs_of(agent);
        let mut flags = self.agents.conditions_of(agent);
        let mut drives = self.agents.drives_of(agent);
        let mut environment = ConditionTriggerContext {
            tick: now,
            stable_id: self.economy_agent_id(agent),
            weather_kind: weather.kind,
            effective_temp_c_tenths: if sheltered { effective_indoor } else { ambient },
            sheltered,
            has_rain_gear: apparel.has_rain_gear,
            has_winter_coat: apparel.has_winter_coat,
            ..Default::default()
        };
        let raining_outdoors =
            !sheltered && matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);
        let disconnected = self.agent_routine(agent).is_some_and(|s| {
            let Some(a) = s.active_atomic.as_ref() else {
                return false;
            };
            if s.occupied_span.is_some() {
                // The portable support owns its occupied cells. There is
                // no installed fixture at this address to charge or renew.
                return self.agent_bedroll(agent).is_none();
            }
            let bathroom = hygiene::bathroom(a.kind) && !a.used_water_measure;
            if bathroom
                || matches!(a.kind, AtomicKind::Kitchen(_) | AtomicKind::WashGarment)
                || (a.kind == AtomicKind::WarmUp && s.active_player_fixture.is_some())
                || (a.kind == AtomicKind::Sleep
                    && (s.claimed_affordance.is_some() || s.active_player_fixture.is_some()))
            {
                if bathroom && s.claimed_affordance.is_none() {
                    return a.kind == AtomicKind::TakeShower
                        || !self.agent_water_available(agent)
                        || atomic_spec(a.kind)
                            .required_affordance
                            .is_none_or(|kind| !self.household_supply_point(agent, kind));
                }
                // Validate the final working minute when a time slice extends
                // beyond completion. An expired, inaccessible or unpowered
                // fitting cannot produce another minute's benefit.
                let last = a
                    .started_tick
                    .saturating_add(u64::from(a.total_ticks.saturating_sub(1)));
                return self.fixture_use_at_tick(agent, now.min(last)).is_none();
            }
            let ad = s
                .claimed_affordance
                .and_then(|key| self.ai_affordances().get(key));
            !self.action_supplied(agent, a, ad)
        });
        let mut state = self.routines.agents.get_mut(&agent);
        let mut finished = false;
        for tick in now.saturating_sub(span.saturating_sub(1))..=now {
            let activity = Activity::at(
                if finished || disconnected {
                    None
                } else {
                    state.as_deref()
                },
                tick,
            );
            // A fitted wash is one visit. Keep the chosen outfit through
            // the last working minute and through an interrupted claim.
            // Clothes set aside for a shower cannot get dirty or insulate.
            let wash = state.as_deref().and_then(|s| {
                s.active_atomic
                    .as_ref()
                    .filter(|a| !finished && a.started_tick <= tick && hygiene::bathroom(a.kind))
                    .map(|a| (a.kind, s.clothing))
            });
            let set_aside =
                !disconnected && wash.is_some_and(|(kind, _)| kind == AtomicKind::TakeShower);
            if !set_aside {
                apparel.tick_wear(
                    activity.working,
                    activity.strenuous,
                    raining_outdoors,
                    activity.sleeping,
                );
            }
            let clothing = if let Some((_, outfit)) = wash {
                outfit
            } else {
                apparel.select_weather_clothing_state(
                    environment.effective_temp_c_tenths,
                    raining_outdoors,
                    activity.working,
                    activity.sleeping,
                )
            };
            let insulated = !set_aside && (clothing.is_insulated() || apparel.has_winter_coat);
            needs.tick_baseline_with_indoor_temp(
                &mut flags,
                tick,
                ambient,
                effective_indoor,
                sheltered,
                activity.sleeping,
                insulated,
            );
            environment.heavy_labor = activity.strenuous;
            environment.tick = tick;
            if let Some(s) = state.as_deref_mut() {
                s.clothing = clothing;
                if !finished
                    && !disconnected
                    && s.active_atomic
                        .as_ref()
                        .is_some_and(|a| a.started_tick <= tick)
                {
                    finished = s.progress_action(&mut needs);
                }
            }
            // The last minute also sees changes from completion (a shower,
            // treatment, new clothing, or using a dirty restroom).
            if tick < now {
                needs.evaluate_condition_triggers(&mut flags, environment);
            }
        }
        drives.set_flag(
            CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
            apparel.needs_laundry(),
        );
        drives.set_flag(
            CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
            apparel.needs_replacement(),
        );
        self.agents.set_apparel(agent, apparel);
        Interval {
            needs,
            flags,
            drives,
            apparel,
            environment,
            finished,
            disconnected,
        }
    }
}

pub(super) fn drives_over(
    mut drives: CharacterDrivesPacked,
    now: u64,
    span: u64,
    stage: LifeCycleStage,
    active_atomic_kind_now: Option<AtomicKind>,
    was_sleeping: bool,
    cur_indoors: bool,
) -> CharacterDrivesPacked {
    let is_working = matches!(active_atomic_kind_now, Some(AtomicKind::WorkShift));
    let is_socializing = matches!(
        active_atomic_kind_now,
        Some(AtomicKind::LeisureActivity(
            LeisureActivity::Partying
                | LeisureActivity::Karaoke
                | LeisureActivity::Restaurants
                | LeisureActivity::Sports
        ))
    );
    for tick in now.saturating_sub(span.saturating_sub(1))..=now {
        let before = drives.bladder;
        drives.tick_drives(tick, was_sleeping, is_working, is_socializing, cur_indoors);
        // While settling in for the night, keep four of every nine
        // five-minute bladder pulses before sleep takes over.
        if stage == LifeCycleStage::BedtimeAndSleep
            && cur_indoors
            && !is_working
            && !was_sleeping
            && (tick / 5) % 9 >= 4
            && drives.bladder > before
        {
            drives.bladder = before;
        }
    }
    drives.set_flag(
        CharacterDrivesPacked::DRIVE_FLAG_RESTROOM_URGENT,
        drives.bladder_urgent(),
    );
    drives.set_flag(
        CharacterDrivesPacked::DRIVE_FLAG_WORK_SHIFT_ACTIVE,
        is_working,
    );
    drives.set_flag(
        CharacterDrivesPacked::DRIVE_FLAG_SOCIALIZING,
        is_socializing,
    );
    drives
}
/// The first warm room can dry clothing while a resident is still
/// travelling through it. Keep the shelter destination until recovery
/// or the end of the active warm-up, unless care is already underway or
/// their health drops into the urgent band.
pub(super) fn dry_before_clinic(
    health: u8,
    flags: ConditionFlags,
    goal: AiGoal,
    active: Option<AtomicKind>,
    in_care: bool,
) -> bool {
    health > 55
        && !in_care
        && (active == Some(AtomicKind::WarmUp)
            || (flags.has(ConditionFlags::COLD)
                && (flags.has(ConditionFlags::WET) || goal == AiGoal::SeekWarmth)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_a_heated_room_does_not_turn_a_wet_patient_back_to_the_rain() {
        let fever = ConditionFlags(ConditionFlags::FEVER);
        let damp = ConditionFlags(fever.0 | ConditionFlags::WET | ConditionFlags::COLD);
        let chilled = ConditionFlags(fever.0 | ConditionFlags::COLD);
        let warming = Some(AtomicKind::WarmUp);
        use AiGoal::{SeekMedical, SeekWarmth};
        assert!(dry_before_clinic(90, damp, SeekMedical, None, false));
        assert!(dry_before_clinic(90, chilled, SeekWarmth, None, false));
        assert!(dry_before_clinic(90, fever, SeekWarmth, warming, false));
        assert!(!dry_before_clinic(90, fever, SeekWarmth, None, false));
        assert!(!dry_before_clinic(55, damp, SeekWarmth, warming, false));
        assert!(!dry_before_clinic(90, damp, SeekMedical, None, true));
    }

    #[test]
    fn passive_rates_and_active_minutes_do_not_depend_on_the_slice_boundaries() {
        let run = |step: u64, sleep: bool| {
            let mut w = Sandbox::new(42);
            let agent = w.ensure_player_agent();
            let site = w.player();
            w.init_seeded_daily_chain(agent, site, None);
            let mut drives = w.agents.drives_of(agent);
            let stage = if sleep {
                LifeCycleStage::BedtimeAndSleep
            } else {
                LifeCycleStage::EveningLeisure
            };
            if !sleep {
                w.start_agent_atomic(agent, AtomicKind::CommuteTravel)
                    .expect("walk with a book");
            }
            let r = w.routines.agents.get_mut(&agent).expect("traveller");
            r.sleeping = sleep;
            r.media.start(MediaChannel::Reading(ItemKind::Paperback));
            // Hold weather and position fixed to isolate elapsed physiology.
            // No extra decision or travel edge is requested between samples.
            let mut start = 0_u64;
            while start < 240 {
                let span = step.min(240 - start);
                let end = start + span;
                let mut v = w.integrate_interval(agent, span, end);
                v.needs
                    .evaluate_condition_triggers(&mut v.flags, v.environment);
                w.agents.set_needs(agent, v.needs);
                w.agents.set_conditions(agent, v.flags);
                drives = drives_over(drives, end, span, stage, None, sleep, true);
                if v.finished {
                    assert!(start < 6 && end >= 6);
                    w.routines
                        .agents
                        .get_mut(&agent)
                        .expect("finished walk")
                        .active_atomic = None;
                }
                start = end;
            }
            let minutes = w.agent_routine(agent).expect("walk").media.ticks_engaged;
            assert_eq!(minutes, if sleep { 0 } else { 6 });
            (
                w.agents.needs_of(agent),
                w.agents.conditions_of(agent),
                drives,
                w.agents.apparel_of(agent),
            )
        };
        for sleeping in [false, true] {
            let every_minute = run(1, sleeping);
            for step in [2, 3, 5, 7, 15, 29] {
                assert_eq!(
                    run(step, sleeping),
                    every_minute,
                    "{step}-minute frame, sleeping={sleeping}"
                );
            }
        }
    }

    #[test]
    fn minutes_before_arrival_cannot_be_charged_as_work() {
        let mut w = Sandbox::new(42);
        let id = w.ensure_player_agent();
        w.start_agent_atomic(id, AtomicKind::CommuteTravel)
            .expect("trip");
        let state = w.routines.agents.get_mut(&id).expect("commuter");
        let task = state.active_atomic.as_mut().expect("travel in progress");
        task.started_tick = 37;
        state
            .media
            .start(MediaChannel::Reading(ItemKind::Paperback));
        let v = w.integrate_interval(id, 15, 39);
        assert!(!v.finished);
        let r = w.agent_routine(id).expect("trip");
        assert_eq!(r.media.ticks_engaged, 3);
        assert_eq!(
            r.active_atomic
                .as_ref()
                .expect("unfinished")
                .remaining_ticks,
            3
        );
    }
}
