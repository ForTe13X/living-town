//! Phase 4 (`v19`) / Wave 5: Multi-Cohort Lifetime-Track QA Engine & Real-Time Anomaly Detectors.
//!
//! Tracks a stratified sample of residents across `HouseholdKind × AgeBracket` over circadian and
//! seasonal cycles, recording physiological needs, `CharacterDrivesPacked` (`bladder`, `fun`,
//! `social`), personal wallet balance, toiletry/entertainment/work/pantry counters, and running
//! five automated defect detectors in real time:
//! 1. [`AnomalyKind::DoorwayPingPong`] — catches `A -> B -> A -> B` oscillation deadlocks.
//! 2. [`AnomalyKind::NavStall`] — catches residents frozen in transit (`FLAG_IN_TRANSIT` / `CommuteTravel`).
//! 3. [`AnomalyKind::ActionPlaceMismatch`] — catches indoor-only actions (`Sleep`, `TakeShower`,
//!    `UseToilet`, `PrepareBreakfast`) executed outdoors without a building shell.
//! 4. [`AnomalyKind::NeedsCritical`] — catches sustained critical hunger (`>= 92`), fatigue (`>= 95`),
//!    thirst (`>= 95`), bladder (`>= 98`), or hygiene (`<= 8`) indicating broken life-schedule fulfillment.
//! 5. [`AnomalyKind::TeleportJump`] — catches non-transit positional warps (`dist > max_step_per_tick`).

#![warn(clippy::unwrap_used)]

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};
use worldgen::Point;

use crate::{
    Sandbox,
    agents::{
        AgentId, FLAG_IN_TRANSIT, WARM_FLAG_VEHICLE_BICYCLE, WARM_FLAG_VEHICLE_CAR,
        WARM_FLAG_VEHICLE_FERRY, WARM_FLAG_VEHICLE_RV,
    },
    households::{AgeBracket, CohortRepresentative, HouseholdKind},
    routines::atomic::AtomicKind,
};

const NAV_STALL_THRESHOLD: u16 = 10;
const CRITICAL_NEEDS_THRESHOLD: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyKind {
    DoorwayPingPong,
    NavStall,
    ActionPlaceMismatch,
    NeedsCritical,
    TeleportJump,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalyEvent {
    pub tick: u64,
    pub year: u32,
    pub day_of_year: u16,
    pub minute_of_day: u16,
    pub agent_id: u32,
    pub resident_name: String,
    pub kind: AnomalyKind,
    pub tile: [i32; 2],
    pub level: i8,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CohortTrackPoint {
    pub tick: u64,
    pub year: u32,
    pub day_of_year: u16,
    pub minute_of_day: u16,
    pub clock_hhmm: String,
    pub agent_id: u32,
    pub resident_name: String,
    pub household_kind: HouseholdKind,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub tile: [i32; 2],
    pub level: i8,
    pub indoors: bool,
    pub atomic: Option<String>,
    pub hunger: u8,
    pub fatigue: u8,
    pub hygiene: u8,
    pub morale: u8,
    #[serde(default)]
    pub thirst: u8,
    #[serde(default)]
    pub bladder: u8,
    #[serde(default)]
    pub fun: u8,
    #[serde(default)]
    pub social: u8,
    #[serde(default)]
    pub wallet_cents: i64,
    #[serde(default)]
    pub toiletry_uses: u32,
    #[serde(default)]
    pub entertainment_visits: u32,
    #[serde(default)]
    pub work_shifts_completed: u32,
    #[serde(default)]
    pub pantry_restocks: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentTrackSummary {
    pub agent_id: u32,
    pub resident_name: String,
    pub household_kind: HouseholdKind,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub samples: usize,
    pub distinct_tiles: usize,
    pub indoor_samples: usize,
    pub outdoor_samples: usize,
    pub anomaly_count: usize,
    pub min_hunger: u8,
    pub max_hunger: u8,
    pub max_fatigue: u8,
    pub min_hygiene: u8,
    #[serde(default)]
    pub max_thirst: u8,
    #[serde(default)]
    pub max_bladder: u8,
    #[serde(default)]
    pub min_fun: u8,
    #[serde(default)]
    pub max_fun: u8,
    #[serde(default)]
    pub min_social: u8,
    #[serde(default)]
    pub max_social: u8,
    #[serde(default)]
    pub final_wallet_cents: i64,
    #[serde(default)]
    pub toiletry_uses: u32,
    #[serde(default)]
    pub entertainment_visits: u32,
    #[serde(default)]
    pub work_shifts_completed: u32,
    #[serde(default)]
    pub pantry_restocks: u32,
    #[serde(default)]
    pub teleport_jumps: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifetimeTrackReport {
    pub cohort_size: usize,
    pub total_track_points: usize,
    pub total_anomalies: usize,
    pub anomalies_by_kind: BTreeMap<String, usize>,
    pub year_rollover_transitions_verified: usize,
    pub residents: Vec<ResidentTrackSummary>,
    pub anomalies: Vec<AnomalyEvent>,
}

/// Optional Wave 5 extended sample metrics passed to [`LifetimeTrackHarness::observe_sample_extended`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtendedTrackMetrics {
    pub thirst: u8,
    pub bladder: u8,
    pub fun: u8,
    pub social: u8,
    pub wallet_cents: i64,
    pub toiletry_uses: u32,
    pub entertainment_visits: u32,
    pub work_shifts_completed: u32,
    pub pantry_restocks: u32,
    pub using_vehicle_or_transit: bool,
}

type Location = (Point, i8);

/// A report can span several changes of venue or activity. Keep the
/// route through those stops separate from the two timed endpoints
/// used for distance, dwell, and sample counts.
#[derive(Clone, Debug, Default)]
struct DoorwayTrace {
    recent: VecDeque<Location>,
    detected: Option<(Location, Location)>,
    advanced: bool,
}

impl DoorwayTrace {
    fn record(&mut self, at: Location) {
        if self.recent.len() == 3 {
            let a = self.recent[0];
            let b = self.recent[1];
            if a == self.recent[2] && b == at && a != b {
                self.detected.get_or_insert((a, b));
            }
            self.recent.pop_front();
        }
        self.recent.push_back(at);
    }

    fn checkpoint(&mut self, at: Location) {
        if self.recent.back() != Some(&at) {
            self.record(at);
            self.advanced = true;
        }
    }

    fn activity(&mut self, at: Location, travelling: bool) {
        // With one observation per slice, a stationary interval spent
        // using a fixture separates two trips, even for a short drink.
        // A blocked step or a place in a queue is still part of a trip.
        if !travelling && self.recent.back() == Some(&at) {
            self.recent.clear();
        }
        self.checkpoint(at);
    }

    fn sample(&mut self, at: Location) -> Option<(Location, Location)> {
        // A checkpoint at the endpoint describes the same arrival.
        // Two whole reports spent standing still break an oscillation.
        if !self.advanced || self.recent.back() != Some(&at) {
            self.record(at);
        }
        self.advanced = false;
        self.detected.take()
    }
}

#[derive(Clone, Debug)]
struct ResidentDetectorState {
    doorway: DoorwayTrace,
    last_pos: Option<Location>,
    last_tick: Option<u64>,
    stall_streak: u16,
    critical_needs_streak: u16,
    distinct_tiles: BTreeSet<(i32, i32, i8)>,
    samples: usize,
    indoor_samples: usize,
    outdoor_samples: usize,
    anomaly_count: usize,
    teleport_jumps: usize,
    min_hunger: u8,
    max_hunger: u8,
    max_fatigue: u8,
    min_hygiene: u8,
    max_thirst: u8,
    max_bladder: u8,
    min_fun: u8,
    max_fun: u8,
    min_social: u8,
    max_social: u8,
    final_wallet_cents: i64,
    toiletry_uses: u32,
    entertainment_visits: u32,
    work_shifts_completed: u32,
    pantry_restocks: u32,
    last_emitted: BTreeMap<AnomalyKind, u64>,
}

impl Default for ResidentDetectorState {
    fn default() -> Self {
        Self {
            doorway: DoorwayTrace::default(),
            last_pos: None,
            last_tick: None,
            stall_streak: 0,
            critical_needs_streak: 0,
            distinct_tiles: BTreeSet::new(),
            samples: 0,
            indoor_samples: 0,
            outdoor_samples: 0,
            anomaly_count: 0,
            teleport_jumps: 0,
            min_hunger: 100,
            max_hunger: 0,
            max_fatigue: 0,
            min_hygiene: 100,
            max_thirst: 0,
            max_bladder: 0,
            min_fun: 100,
            max_fun: 0,
            min_social: 100,
            max_social: 0,
            final_wallet_cents: 0,
            toiletry_uses: 0,
            entertainment_visits: 0,
            work_shifts_completed: 0,
            pantry_restocks: 0,
            last_emitted: BTreeMap::new(),
        }
    }
}

/// Stateful multi-cohort observer running all 5 real-time anomaly detectors.
#[derive(Clone, Debug)]
pub struct LifetimeTrackHarness {
    pub cohort: Vec<CohortRepresentative>,
    pub points: Vec<CohortTrackPoint>,
    pub anomalies: Vec<AnomalyEvent>,
    pub year_rollover_transitions_verified: usize,
    states: BTreeMap<AgentId, ResidentDetectorState>,
}

impl LifetimeTrackHarness {
    pub fn new(cohort: Vec<CohortRepresentative>) -> Self {
        let mut states = BTreeMap::new();
        for rep in &cohort {
            states.insert(rep.agent, ResidentDetectorState::default());
        }
        Self {
            cohort,
            points: Vec::new(),
            anomalies: Vec::new(),
            year_rollover_transitions_verified: 0,
            states,
        }
    }

    /// Watch every simulation slice for reversals, then take one full
    /// report. Sparse activity stamps can skip a whole detour between
    /// two doorways, or miss a real reversal within one reporting period.
    pub fn step_and_observe(&mut self, world: &mut Sandbox, ticks: u64) -> Vec<AnomalyEvent> {
        world.step_living_world_with(ticks, |world| {
            for (&id, state) in &mut self.states {
                let Some(k) = world.agents.get_kinematic(id) else {
                    continue;
                };
                let at = (Point::new(k.pos_x, k.pos_y), k.level);
                let travelling = match world
                    .agent_routine(id)
                    .and_then(|r| r.active_atomic.as_ref())
                {
                    Some(action) => action.kind == AtomicKind::CommuteTravel,
                    None => {
                        k.flags & FLAG_IN_TRANSIT != 0
                            || k.blocked_ticks > 0
                            || world.routines.journeys.contains_key(&id)
                    }
                };
                state.doorway.activity(at, travelling);
            }
        });
        self.observe_world(world)
    }

    /// Inspect all tracked cohort residents against live `Sandbox` state and return any
    /// newly detected anomalies on this tick.
    pub fn observe_world(&mut self, world: &Sandbox) -> Vec<AnomalyEvent> {
        let clock = world.world_clock();
        let tick = clock.total_ticks;
        let mut newly_detected = Vec::new();

        for idx in 0..self.cohort.len() {
            let rep = self.cohort[idx].clone();
            let Some(km) = world.agents.get_kinematic(rep.agent) else {
                continue;
            };
            let warm = world.agents.get_warm(rep.agent);
            let pos = Point::new(km.pos_x, km.pos_y);
            let level = km.level;
            let indoors = level != 0 || world.is_indoor_or_building_tile(pos);
            let needs = world.agents.needs_of(rep.agent);
            let drives = world.agents.drives_of(rep.agent);
            let routine = world.agent_routine(rep.agent);
            let atomic_kind = routine.and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
            let in_transit = (km.flags & FLAG_IN_TRANSIT) != 0
                || matches!(atomic_kind, Some(AtomicKind::CommuteTravel));
            let vehicle_mask = WARM_FLAG_VEHICLE_BICYCLE
                | WARM_FLAG_VEHICLE_CAR
                | WARM_FLAG_VEHICLE_RV
                | WARM_FLAG_VEHICLE_FERRY;
            let using_vehicle_or_transit = warm.is_some_and(|w| (w.flags & vehicle_mask) != 0);
            let sid = warm.map_or(rep.stable_id, |w| w.stable_id);
            let wallet_cents = world.agent_wallet_cents(sid);

            let ext = ExtendedTrackMetrics {
                thirst: needs.thirst,
                bladder: drives.bladder,
                fun: drives.fun,
                social: drives.social,
                wallet_cents,
                toiletry_uses: routine.map_or(0, |r| r.toiletry_uses),
                entertainment_visits: routine.map_or(0, |r| r.entertainment_visits),
                work_shifts_completed: routine.map_or(0, |r| r.work_shifts_completed),
                pantry_restocks: routine.map_or(0, |r| r.pantry_restocks),
                using_vehicle_or_transit,
            };

            let ev = self.observe_sample_extended(
                &rep,
                tick,
                clock.year,
                clock.day_of_year,
                clock.minute_of_day,
                clock.format_hh_mm(),
                pos,
                level,
                indoors,
                in_transit,
                atomic_kind,
                needs.hunger,
                needs.fatigue,
                needs.hygiene,
                needs.morale,
                ext,
            );
            newly_detected.extend(ev);
        }
        newly_detected
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observe_sample(
        &mut self,
        rep: &CohortRepresentative,
        tick: u64,
        year: u32,
        day_of_year: u16,
        minute_of_day: u16,
        clock_hhmm: String,
        pos: Point,
        level: i8,
        indoors: bool,
        in_transit: bool,
        atomic_kind: Option<AtomicKind>,
        hunger: u8,
        fatigue: u8,
        hygiene: u8,
        morale: u8,
    ) -> Vec<AnomalyEvent> {
        self.observe_sample_extended(
            rep,
            tick,
            year,
            day_of_year,
            minute_of_day,
            clock_hhmm,
            pos,
            level,
            indoors,
            in_transit,
            atomic_kind,
            hunger,
            fatigue,
            hygiene,
            morale,
            ExtendedTrackMetrics::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observe_sample_extended(
        &mut self,
        rep: &CohortRepresentative,
        tick: u64,
        year: u32,
        day_of_year: u16,
        minute_of_day: u16,
        clock_hhmm: String,
        pos: Point,
        level: i8,
        indoors: bool,
        in_transit: bool,
        atomic_kind: Option<AtomicKind>,
        hunger: u8,
        fatigue: u8,
        hygiene: u8,
        morale: u8,
        ext: ExtendedTrackMetrics,
    ) -> Vec<AnomalyEvent> {
        let st = self.states.entry(rep.agent).or_default();
        let prev_pos = st.last_pos.replace((pos, level));
        let prev_tick = st.last_tick;
        st.last_tick = Some(tick);
        st.distinct_tiles.insert((pos.x, pos.y, level));
        st.samples += 1;
        if indoors {
            st.indoor_samples += 1;
        } else {
            st.outdoor_samples += 1;
        }
        st.min_hunger = st.min_hunger.min(hunger);
        st.max_hunger = st.max_hunger.max(hunger);
        st.max_fatigue = st.max_fatigue.max(fatigue);
        st.min_hygiene = st.min_hygiene.min(hygiene);
        st.max_thirst = st.max_thirst.max(ext.thirst);
        st.max_bladder = st.max_bladder.max(ext.bladder);
        st.min_fun = st.min_fun.min(ext.fun);
        st.max_fun = st.max_fun.max(ext.fun);
        st.min_social = st.min_social.min(ext.social);
        st.max_social = st.max_social.max(ext.social);
        st.final_wallet_cents = ext.wallet_cents;
        st.toiletry_uses = st.toiletry_uses.max(ext.toiletry_uses);
        st.entertainment_visits = st.entertainment_visits.max(ext.entertainment_visits);
        st.work_shifts_completed = st.work_shifts_completed.max(ext.work_shifts_completed);
        st.pantry_restocks = st.pantry_restocks.max(ext.pantry_restocks);

        self.points.push(CohortTrackPoint {
            tick,
            year,
            day_of_year,
            minute_of_day,
            clock_hhmm,
            agent_id: rep.agent.0,
            resident_name: rep.name.clone(),
            household_kind: rep.household_kind,
            age_years: rep.age_years,
            bracket: rep.bracket,
            tile: [pos.x, pos.y],
            level,
            indoors,
            atomic: atomic_kind.map(|k| format!("{k:?}")),
            hunger,
            fatigue,
            hygiene,
            morale,
            thirst: ext.thirst,
            bladder: ext.bladder,
            fun: ext.fun,
            social: ext.social,
            wallet_cents: ext.wallet_cents,
            toiletry_uses: ext.toiletry_uses,
            entertainment_visits: ext.entertainment_visits,
            work_shifts_completed: ext.work_shifts_completed,
            pantry_restocks: ext.pantry_restocks,
        });

        let mut detected = Vec::new();
        let mut emit = |kind: AnomalyKind, detail: String, state: &mut ResidentDetectorState| {
            // Cooldown of 30 ticks per resident per anomaly kind to avoid flooding reports.
            if state
                .last_emitted
                .get(&kind)
                .is_some_and(|&prev_t| tick.saturating_sub(prev_t) < 30)
            {
                return;
            }
            state.last_emitted.insert(kind, tick);
            state.anomaly_count += 1;
            if kind == AnomalyKind::TeleportJump {
                state.teleport_jumps += 1;
            }
            let event = AnomalyEvent {
                tick,
                year,
                day_of_year,
                minute_of_day,
                agent_id: rep.agent.0,
                resident_name: rep.name.clone(),
                kind,
                tile: [pos.x, pos.y],
                level,
                detail,
            };
            detected.push(event);
        };

        // Detector 1 includes visits between sparse observations.
        if let Some((a, b)) = st.doorway.sample((pos, level)) {
            emit(
                AnomalyKind::DoorwayPingPong,
                format!(
                    "oscillating between ({},{},L{}) and ({},{},L{})",
                    a.0.x, a.0.y, a.1, b.0.x, b.0.y, b.1
                ),
                st,
            );
        }

        // Detector 2: NavStall (stationary for >= 10 samples while actively in transit/commuting).
        if in_transit && prev_pos == Some((pos, level)) {
            st.stall_streak = st.stall_streak.saturating_add(1);
            if st.stall_streak >= NAV_STALL_THRESHOLD {
                emit(
                    AnomalyKind::NavStall,
                    format!(
                        "stalled in transit at ({},{},L{}) for {} samples",
                        pos.x, pos.y, level, st.stall_streak
                    ),
                    st,
                );
            }
        } else {
            st.stall_streak = 0;
        }

        // Detector 3: ActionPlaceMismatch (domestic indoor-only action executed outdoors).
        if !indoors
            && let Some(kind) = atomic_kind
            && is_indoor_only_atomic(kind)
        {
            emit(
                AnomalyKind::ActionPlaceMismatch,
                format!(
                    "indoor-only action {kind:?} executed outdoors at ({},{})",
                    pos.x, pos.y
                ),
                st,
            );
        }

        // Detector 4: NeedsCritical (sustained critical physiological neglect across >= 4 samples).
        if hunger >= 92 || fatigue >= 95 || hygiene <= 8 || ext.thirst >= 95 || ext.bladder >= 98 {
            st.critical_needs_streak = st.critical_needs_streak.saturating_add(1);
            if st.critical_needs_streak >= CRITICAL_NEEDS_THRESHOLD {
                emit(
                    AnomalyKind::NeedsCritical,
                    format!(
                        "critical needs sustained ({} samples): hunger={} thirst={} bladder={} fatigue={} hygiene={}",
                        st.critical_needs_streak, hunger, ext.thirst, ext.bladder, fatigue, hygiene
                    ),
                    st,
                );
            }
        } else {
            st.critical_needs_streak = 0;
        }

        // Detector 5: TeleportJump (`dist > max_step_per_tick` without vehicle/transit).
        if let (Some((prev_pt, prev_lvl)), Some(ptick)) = (prev_pos, prev_tick) {
            let dt = tick.saturating_sub(ptick);
            let horiz_dist = u64::from(pos.x.abs_diff(prev_pt.x))
                .saturating_add(u64::from(pos.y.abs_diff(prev_pt.y)));
            let max_allowed = if ext.using_vehicle_or_transit {
                if dt == 0 {
                    6
                } else {
                    dt.saturating_mul(6).saturating_add(16)
                }
            } else if dt == 0 {
                2
            } else {
                // Permits Tier-0 (1 m/tick) and staggered Tier-1 (up to 8 m on bucket tick)
                // while immediately catching any >= 11 m single-tick or >= 39 m / 15-tick snap.
                dt.saturating_mul(2).saturating_add(8)
            };
            let level_jump = level.abs_diff(prev_lvl);
            let bad_level_jump = dt <= 1 && level_jump > 1;
            if horiz_dist > max_allowed || bad_level_jump {
                emit(
                    AnomalyKind::TeleportJump,
                    format!(
                        "non-transit jump from ({},{},L{}) to ({},{},L{}) (dist={}m in dt={} ticks, limit={}m)",
                        prev_pt.x,
                        prev_pt.y,
                        prev_lvl,
                        pos.x,
                        pos.y,
                        level,
                        horiz_dist,
                        dt,
                        max_allowed
                    ),
                    st,
                );
            }
        }

        self.anomalies.extend(detected.iter().cloned());
        detected
    }

    pub fn build_report(&self) -> LifetimeTrackReport {
        let mut anomalies_by_kind: BTreeMap<String, usize> = BTreeMap::new();
        for ev in &self.anomalies {
            *anomalies_by_kind
                .entry(format!("{:?}", ev.kind))
                .or_insert(0) += 1;
        }
        let residents = self
            .cohort
            .iter()
            .map(|rep| {
                let st = self.states.get(&rep.agent);
                ResidentTrackSummary {
                    agent_id: rep.agent.0,
                    resident_name: rep.name.clone(),
                    household_kind: rep.household_kind,
                    age_years: rep.age_years,
                    bracket: rep.bracket,
                    samples: st.map_or(0, |s| s.samples),
                    distinct_tiles: st.map_or(0, |s| s.distinct_tiles.len()),
                    indoor_samples: st.map_or(0, |s| s.indoor_samples),
                    outdoor_samples: st.map_or(0, |s| s.outdoor_samples),
                    anomaly_count: st.map_or(0, |s| s.anomaly_count),
                    min_hunger: st.map_or(0, |s| if s.samples == 0 { 0 } else { s.min_hunger }),
                    max_hunger: st.map_or(0, |s| s.max_hunger),
                    max_fatigue: st.map_or(0, |s| s.max_fatigue),
                    min_hygiene: st.map_or(0, |s| if s.samples == 0 { 0 } else { s.min_hygiene }),
                    max_thirst: st.map_or(0, |s| s.max_thirst),
                    max_bladder: st.map_or(0, |s| s.max_bladder),
                    min_fun: st.map_or(0, |s| if s.samples == 0 { 0 } else { s.min_fun }),
                    max_fun: st.map_or(0, |s| s.max_fun),
                    min_social: st.map_or(0, |s| if s.samples == 0 { 0 } else { s.min_social }),
                    max_social: st.map_or(0, |s| s.max_social),
                    final_wallet_cents: st.map_or(0, |s| s.final_wallet_cents),
                    toiletry_uses: st.map_or(0, |s| s.toiletry_uses),
                    entertainment_visits: st.map_or(0, |s| s.entertainment_visits),
                    work_shifts_completed: st.map_or(0, |s| s.work_shifts_completed),
                    pantry_restocks: st.map_or(0, |s| s.pantry_restocks),
                    teleport_jumps: st.map_or(0, |s| s.teleport_jumps),
                }
            })
            .collect();
        LifetimeTrackReport {
            cohort_size: self.cohort.len(),
            total_track_points: self.points.len(),
            total_anomalies: self.anomalies.len(),
            anomalies_by_kind,
            year_rollover_transitions_verified: self.year_rollover_transitions_verified,
            residents,
            anomalies: self.anomalies.clone(),
        }
    }

    pub fn write_artifacts(&self, dir: &Path) -> Result<LifetimeTrackReport, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut jsonl = String::with_capacity(self.points.len() * 240);
        for pt in &self.points {
            let line = serde_json::to_string(pt).map_err(|e| e.to_string())?;
            jsonl.push_str(&line);
            jsonl.push('\n');
        }
        fs::write(dir.join("cohort-tracks.jsonl"), jsonl).map_err(|e| e.to_string())?;
        let report = self.build_report();
        let pretty = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
        fs::write(dir.join("lifetime-track-report.json"), pretty).map_err(|e| e.to_string())?;
        Ok(report)
    }
}

fn is_indoor_only_atomic(kind: AtomicKind) -> bool {
    matches!(
        kind,
        AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::PrepareBreakfast
            | AtomicKind::Kitchen(_)
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::ChangeClothes
            | AtomicKind::WashHands
            | AtomicKind::BrushTeeth
            | AtomicKind::Sleep
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::StoreyPosition;

    fn sample_rep(id: u32) -> CohortRepresentative {
        CohortRepresentative {
            agent: AgentId(id),
            stable_id: u64::from(id) + 500,
            name: format!("Test Resident {id}"),
            household_id: 1,
            household_kind: HouseholdKind::Family,
            age_years: 34,
            bracket: AgeBracket::Adult,
            home: StoreyPosition {
                point: Point::new(10, 10),
                level: 0,
            },
            workplace: Some(Point::new(40, 40)),
            dinner_minute: 19 * 60,
        }
    }

    #[test]
    fn an_action_between_reports_interrupts_an_oscillation_but_a_queue_does_not() {
        let a = (Point::new(4, 3), 1);
        let b = (Point::new(5, 3), 1);
        for walking in [false, true] {
            let mut trace = DoorwayTrace::default();
            trace.sample(a);
            trace.activity(b, true);
            trace.activity(a, true);
            trace.activity(a, walking);
            trace.activity(a, true);
            assert_eq!(trace.sample(b), walking.then_some((a, b)));
        }
    }

    #[test]
    fn intervening_stops_distinguish_a_return_trip_from_a_loop_between_reports() {
        let a = (Point::new(1, 2), 0);
        let b = (Point::new(0, 2), 0);
        for shelter in [(Point::new(0, 3), 0), (a.0, 1)] {
            let mut trace = DoorwayTrace::default();
            assert_eq!(trace.sample(a), None);
            trace.checkpoint(b);
            trace.checkpoint(shelter);
            assert_eq!(trace.sample(b), None);
            assert_eq!(trace.sample(a), None);
            assert_eq!(trace.sample(b), None);
        }
        let mut trace = DoorwayTrace::default();
        trace.sample(a);
        // An entire loop between two matching endpoints is still a fault.
        for stop in [b, a, b, a] {
            trace.checkpoint(stop);
        }
        assert_eq!(trace.sample(a), Some((a, b)));
        assert_eq!(trace.sample(a), None);
        for stop in [b, a] {
            trace.sample(stop);
        }
        assert_eq!(trace.sample(b), Some((a, b)));
    }

    #[test]
    fn detectors_catch_ping_pong_nav_stall_place_mismatch_critical_needs_and_teleport_jump() {
        let rep = sample_rep(1);
        let mut harness = LifetimeTrackHarness::new(vec![rep.clone()]);

        // 1. Doorway ping-pong (A -> B -> A -> B).
        let tiles = [
            Point::new(10, 10),
            Point::new(10, 11),
            Point::new(10, 10),
            Point::new(10, 11),
        ];
        let mut caught_pp = false;
        for (i, pt) in tiles.into_iter().enumerate() {
            let evs = harness.observe_sample(
                &rep,
                i as u64,
                1,
                0,
                420,
                "07:00".into(),
                pt,
                0,
                true,
                false,
                None,
                20,
                20,
                80,
                75,
            );
            if evs.iter().any(|e| e.kind == AnomalyKind::DoorwayPingPong) {
                caught_pp = true;
            }
        }
        assert!(caught_pp, "expected DoorwayPingPong detector to trigger");

        // 2. NavStall (11 consecutive stationary transit ticks).
        let mut caught_stall = false;
        for t in 10..22 {
            let evs = harness.observe_sample(
                &rep,
                t,
                1,
                0,
                500,
                "08:20".into(),
                Point::new(15, 11),
                0,
                false,
                true,
                Some(AtomicKind::CommuteTravel),
                25,
                25,
                80,
                75,
            );
            if evs.iter().any(|e| e.kind == AnomalyKind::NavStall) {
                caught_stall = true;
            }
        }
        assert!(caught_stall, "expected NavStall detector to trigger");

        // 3. ActionPlaceMismatch (TakeShower outdoors).
        let evs = harness.observe_sample(
            &rep,
            30,
            1,
            0,
            540,
            "09:00".into(),
            Point::new(20, 11),
            0,
            false,
            false,
            Some(AtomicKind::TakeShower),
            20,
            20,
            80,
            75,
        );
        assert!(
            evs.iter()
                .any(|e| e.kind == AnomalyKind::ActionPlaceMismatch),
            "expected ActionPlaceMismatch detector to trigger"
        );

        // 4. NeedsCritical (hunger >= 92 sustained for 4 samples).
        let mut caught_needs = false;
        for t in 40..45 {
            let evs = harness.observe_sample(
                &rep,
                t,
                1,
                0,
                600,
                "10:00".into(),
                Point::new(20, 11),
                0,
                true,
                false,
                None,
                96,
                30,
                70,
                50,
            );
            if evs.iter().any(|e| e.kind == AnomalyKind::NeedsCritical) {
                caught_needs = true;
            }
        }
        assert!(caught_needs, "expected NeedsCritical detector to trigger");

        // 5. TeleportJump (24 m jump in 1 tick on foot).
        let tp_evs = harness.observe_sample(
            &rep,
            46,
            1,
            0,
            606,
            "10:06".into(),
            Point::new(44, 11),
            0,
            true,
            false,
            None,
            20,
            20,
            80,
            75,
        );
        assert!(
            tp_evs.iter().any(|e| e.kind == AnomalyKind::TeleportJump),
            "expected TeleportJump detector to catch 24m 1-tick pedestrian snap"
        );

        let report = harness.build_report();
        assert_eq!(report.total_anomalies, 5);
        assert_eq!(report.anomalies_by_kind.len(), 5);
        assert_eq!(report.residents[0].teleport_jumps, 1);
    }
}
