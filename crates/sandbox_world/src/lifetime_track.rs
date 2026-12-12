//! Phase 4 (`v19`): Multi-Cohort Lifetime-Track QA Engine & Real-Time Anomaly Detectors.
//!
//! Tracks a stratified sample of residents across `HouseholdKind × AgeBracket` over circadian and
//! seasonal cycles, running four automated defect detectors in real time:
//! 1. [`AnomalyKind::DoorwayPingPong`] — catches `A -> B -> A -> B` oscillation deadlocks.
//! 2. [`AnomalyKind::NavStall`] — catches residents frozen in transit (`FLAG_IN_TRANSIT` / `CommuteTravel`).
//! 3. [`AnomalyKind::ActionPlaceMismatch`] — catches indoor-only actions (`Sleep`, `TakeShower`,
//!    `UseToilet`, `PrepareBreakfast`) executed outdoors without a building shell.
//! 4. [`AnomalyKind::NeedsCritical`] — catches sustained critical hunger (`>= 92`), fatigue (`>= 95`),
//!    or hygiene (`<= 8`) indicating broken life-schedule fulfillment.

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
    agents::{AgentId, FLAG_IN_TRANSIT},
    households::{AgeBracket, CohortRepresentative, HouseholdKind},
    routines::atomic::AtomicKind,
};

const POSITION_WINDOW: usize = 8;
const NAV_STALL_THRESHOLD: u16 = 10;
const CRITICAL_NEEDS_THRESHOLD: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyKind {
    DoorwayPingPong,
    NavStall,
    ActionPlaceMismatch,
    NeedsCritical,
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

#[derive(Clone, Debug)]
struct ResidentDetectorState {
    recent_tiles: VecDeque<(Point, i8)>,
    stall_streak: u16,
    critical_needs_streak: u16,
    distinct_tiles: BTreeSet<(i32, i32, i8)>,
    samples: usize,
    indoor_samples: usize,
    outdoor_samples: usize,
    anomaly_count: usize,
    min_hunger: u8,
    max_hunger: u8,
    max_fatigue: u8,
    min_hygiene: u8,
    last_emitted: BTreeMap<AnomalyKind, u64>,
}

impl Default for ResidentDetectorState {
    fn default() -> Self {
        Self {
            recent_tiles: VecDeque::new(),
            stall_streak: 0,
            critical_needs_streak: 0,
            distinct_tiles: BTreeSet::new(),
            samples: 0,
            indoor_samples: 0,
            outdoor_samples: 0,
            anomaly_count: 0,
            min_hunger: 100,
            max_hunger: 0,
            max_fatigue: 0,
            min_hygiene: 100,
            last_emitted: BTreeMap::new(),
        }
    }
}

/// Stateful multi-cohort observer running all 4 real-time anomaly detectors.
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
            let pos = Point::new(km.pos_x, km.pos_y);
            let level = km.level;
            let indoors = world.effective_building_id_at(pos).is_some();
            let needs = world.agents.needs_of(rep.agent);
            let atomic_kind = world
                .agent_routine(rep.agent)
                .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
            let in_transit = (km.flags & FLAG_IN_TRANSIT) != 0
                || matches!(atomic_kind, Some(AtomicKind::CommuteTravel));

            let ev = self.observe_sample(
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
        let st = self.states.entry(rep.agent).or_default();
        let prev_pos = st.recent_tiles.back().copied();
        st.recent_tiles.push_back((pos, level));
        if st.recent_tiles.len() > POSITION_WINDOW {
            st.recent_tiles.pop_front();
        }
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

        // Detector 1: DoorwayPingPong (`A -> B -> A -> B` oscillation over last 4 samples).
        if st.recent_tiles.len() >= 4 {
            let n = st.recent_tiles.len();
            let a = st.recent_tiles[n - 4];
            let b = st.recent_tiles[n - 3];
            let c = st.recent_tiles[n - 2];
            let d = st.recent_tiles[n - 1];
            if a == c && b == d && a != b {
                emit(
                    AnomalyKind::DoorwayPingPong,
                    format!(
                        "oscillating between ({},{},L{}) and ({},{},L{})",
                        a.0.x, a.0.y, a.1, b.0.x, b.0.y, b.1
                    ),
                    st,
                );
            }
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
        if hunger >= 92 || fatigue >= 95 || hygiene <= 8 {
            st.critical_needs_streak = st.critical_needs_streak.saturating_add(1);
            if st.critical_needs_streak >= CRITICAL_NEEDS_THRESHOLD {
                emit(
                    AnomalyKind::NeedsCritical,
                    format!(
                        "critical needs sustained ({} samples): hunger={} fatigue={} hygiene={}",
                        st.critical_needs_streak, hunger, fatigue, hygiene
                    ),
                    st,
                );
            }
        } else {
            st.critical_needs_streak = 0;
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
        let mut jsonl = String::with_capacity(self.points.len() * 180);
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
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::ChangeClothes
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
    fn detectors_catch_ping_pong_nav_stall_place_mismatch_and_critical_needs() {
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
                Point::new(20, 20),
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
            Point::new(25, 25),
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
                Point::new(10, 10),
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

        let report = harness.build_report();
        assert_eq!(report.total_anomalies, 4);
        assert_eq!(report.anomalies_by_kind.len(), 4);
    }
}
