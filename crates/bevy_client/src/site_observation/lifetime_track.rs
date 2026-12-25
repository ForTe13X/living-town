//! Phase 4 (`v19`): Multi-Cohort Lifetime-Track QA Driver & Dual Ortho+ArchViz Frame Capture.
//!
//! Runs via `--lifetime-track [N]`: populates regional households, selects `N` stratified
//! `CohortRepresentative`s spanning `HouseholdKind × AgeBracket`, steps the living world through
//! a full 24-hour circadian day + non-destructive multi-year aging verification while running all
//! 4 real-time anomaly detectors, captures settled Ortho & ArchViz diagnostic PNGs across all `N`
//! cohort residents (waiting for GPU screenshot readback & IBL settle between every jump), and
//! emits `cohort-tracks.jsonl` + `lifetime-track-report.json`.

use std::{path::Path, time::Instant};

use bevy::prelude::*;
use sandbox_world::lifetime_track::LifetimeTrackHarness;
use worldgen::storeys::{FloorCellKind, StoreyPosition};

use crate::{
    CameraMode, Expedition, capture_frame, finished_demo_capture, site_observation::Observation,
};

/// 8 circadian checkpoints spanning a full ordinary day (`07:15 .. 22:00`).
const CHECKPOINT_MINUTES: [u16; 8] = [
    7 * 60 + 15,  // 07:15 morning wake / household start
    8 * 60 + 45,  // 08:45 commute / morning street
    10 * 60 + 30, // 10:30 mid-morning shift / indoor interior
    12 * 60 + 30, // 12:30 midday lunch / neighborhood
    14 * 60 + 30, // 14:30 afternoon indoor room / ArchViz
    16 * 60 + 45, // 16:45 golden-hour street & facade
    18 * 60 + 30, // 18:30 evening home interior / ArchViz
    21 * 60 + 30, // 21:30 night street lamps & residential glow
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stage {
    Init,
    PositionResident(usize),
    SettleFrames {
        idx: usize,
        frames: u8,
        started: Instant,
    },
    WaitReadback {
        idx: usize,
        filename: String,
        started: Instant,
    },
    Done,
}

#[derive(Resource)]
pub(crate) struct LifetimeTrackDriver {
    target_count: usize,
    stage: Stage,
    harness: Option<LifetimeTrackHarness>,
    captured_shots: Vec<String>,
    anomaly_shots: usize,
    elapsed_sim_minutes: u32,
    written: bool,
}

impl LifetimeTrackDriver {
    pub(crate) fn new(target_count: usize) -> Self {
        Self {
            target_count: target_count.clamp(1, 16),
            stage: Stage::Init,
            harness: None,
            captured_shots: Vec::new(),
            anomaly_shots: 0,
            elapsed_sim_minutes: 0,
            written: false,
        }
    }

    pub(crate) fn finished(&self) -> bool {
        self.stage == Stage::Done && self.written
    }

    pub(crate) fn shots_ready(&self, dir: &Path, started: std::time::SystemTime) -> bool {
        self.captured_shots
            .iter()
            .all(|name| finished_demo_capture(&dir.join(name), started))
    }

    pub(crate) fn write_report(&self, dir: &Path) -> Result<(), String> {
        if let Some(h) = &self.harness {
            let _ = h.write_artifacts(dir)?;
        }
        Ok(())
    }
}

/// Find a clean walkable interior room tile inside the resident's building for ArchViz inspection
/// (supporting both legacy grid `BuildingPlan`s and `v400 --non-grid-towns` `NonGridInteriorFixtures`).
fn find_indoor_room_tile(
    world: &sandbox_world::Sandbox,
    anchor: StoreyPosition,
) -> Option<StoreyPosition> {
    if let Some(bid) = world.effective_building_id_at(anchor.point)
        && let Some(plan) = world
            .buildings_in_chunk(bid.chunk())
            .into_iter()
            .find(|p| p.id == bid)
    {
        let storeys = worldgen::storeys::plan_building(&plan);
        if let Some(floor) = storeys.floor(anchor.level).or_else(|| storeys.floor(0)) {
            // Prefer an open Living / Kitchen / Rest room cell away from walls for wide 2-point framing.
            if let Some(cell) = floor
                .cells
                .iter()
                .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                .max_by_key(|c| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .into_iter()
                        .filter(|&(dx, dy)| {
                            matches!(
                                floor.cell(worldgen::Point::new(c.point.x + dx, c.point.y + dy)),
                                Some(FloorCellKind::Room(_))
                            )
                        })
                        .count()
                })
            {
                return Some(StoreyPosition {
                    point: cell.point,
                    level: floor.level,
                });
            }
        }
    }
    if let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && region.features().non_grid_towns
        && let Some(bldg) = region.non_grid_building_at_door_or_interior(anchor.point)
        && let Some(fx) = region.non_grid_interior_fixtures(bldg.id)
    {
        let pt = fx
            .interior_tiles
            .iter()
            .copied()
            .max_by_key(|&p| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .filter(|&(dx, dy)| {
                        fx.interior_tiles
                            .contains(&worldgen::Point::new(p.x + dx, p.y + dy))
                    })
                    .count()
            })
            .unwrap_or(fx.entry);
        return Some(StoreyPosition {
            point: pt,
            level: 0,
        });
    }
    None
}

pub(crate) fn drive(
    mut driver: ResMut<LifetimeTrackDriver>,
    mut exp: ResMut<Expedition>,
    obs: Res<Observation>,
    mut commands: Commands,
) {
    let driver = &mut *driver;
    if !obs.render_ready() || driver.stage == Stage::Done {
        return;
    }

    match driver.stage.clone() {
        Stage::Init => {
            if exp.world.households().len() < driver.target_count {
                exp.world.populate_regional_living_world(160);
            }
            let cohort = exp
                .world
                .household_ledger()
                .cohort_sample(driver.target_count);
            // Non-destructively verify multi-year life-course aging rollover across the live region.
            let mut aging_probe = exp.world.household_ledger().clone();
            let y0 = exp.world.world_clock().year;
            let _ = aging_probe.maybe_rollover_year(y0);
            let rollover_transitions = aging_probe.maybe_rollover_year(y0.saturating_add(5));

            let mut harness = LifetimeTrackHarness::new(cohort);
            harness.year_rollover_transitions_verified = rollover_transitions;
            exp.world.set_clock_minute_of_day(6 * 60 + 30);
            let _ = harness.observe_world(&exp.world);
            driver.harness = Some(harness);
            if driver.harness.as_ref().is_some_and(|h| h.cohort.is_empty()) {
                driver.stage = Stage::Done;
                driver.written = true;
            } else {
                driver.stage = Stage::PositionResident(0);
            }
        }
        Stage::PositionResident(idx) => {
            let Some(harness) = driver.harness.as_mut() else {
                driver.stage = Stage::Done;
                return;
            };
            if idx >= harness.cohort.len() {
                // Ensure a complete 24-hour (1,440-minute) circadian cycle has been simulated and
                // sampled before writing `lifetime-track-report.json`, even when `target_count < 16`.
                while driver.elapsed_sim_minutes < 1_440 {
                    exp.world.step_living_world(15);
                    driver.elapsed_sim_minutes = driver.elapsed_sim_minutes.saturating_add(15);
                    let _ = harness.observe_world(&exp.world);
                }
                if !driver.written {
                    if let Err(err) = harness.write_artifacts(&exp.capture_dir) {
                        eprintln!("Lifetime-track artifact write error: {err}");
                    }
                    driver.written = true;
                }
                driver.stage = Stage::Done;
                return;
            }

            let target_min = CHECKPOINT_MINUTES[idx % CHECKPOINT_MINUTES.len()];
            let cur_min = exp.world.world_clock().minute_of_day;
            let mut advance_min = if target_min > cur_min {
                target_min - cur_min
            } else if target_min < cur_min {
                (1_440 - cur_min) + target_min
            } else {
                15
            };
            let mut new_anomalies = Vec::new();
            while advance_min > 0 {
                let slice = advance_min.min(15);
                exp.world.step_living_world(u64::from(slice));
                driver.elapsed_sim_minutes =
                    driver.elapsed_sim_minutes.saturating_add(u32::from(slice));
                new_anomalies.extend(harness.observe_world(&exp.world));
                advance_min -= slice;
            }

            let rep = harness.cohort[idx].clone();
            let focus_pt = exp
                .world
                .agent_store()
                .get_kinematic(rep.agent)
                .map(|k| StoreyPosition {
                    point: worldgen::Point::new(k.pos_x, k.pos_y),
                    level: k.level,
                })
                .unwrap_or(rep.home);

            // Alternate clean Ortho neighborhood/exterior shots & ArchViz indoor room inspection.
            let use_archviz = idx % 2 == 1;
            if use_archviz {
                let indoor = find_indoor_room_tile(&exp.world, rep.home)
                    .or_else(|| find_indoor_room_tile(&exp.world, focus_pt));
                if let Some(room_pos) = indoor {
                    let _ = exp.world.teleport_to_storey(room_pos);
                } else {
                    let _ = exp.world.move_near_outdoor(focus_pt.point, 24);
                }
                exp.camera_mode = CameraMode::ArchVizPerspective;
                exp.force_exterior = !exp.world.is_indoors();
                exp.zoom = 1.0;
            } else {
                // Step cleanly onto the sidewalk/street outside the resident's house so the full
                // roofline, front facade, street trees, and neighborhood read clearly (no roof clip).
                let _ = exp.world.move_near_outdoor(rep.home.point, 24);
                exp.camera_mode = CameraMode::Orthographic;
                exp.force_exterior = true;
                exp.zoom = 1.95;
            }
            exp.camera_snap = true;

            if !new_anomalies.is_empty() && driver.anomaly_shots < 4 {
                driver.anomaly_shots += 1;
            }
            driver.stage = Stage::SettleFrames {
                idx,
                frames: 0,
                started: Instant::now(),
            };
        }
        Stage::SettleFrames {
            idx,
            mut frames,
            started,
        } => {
            frames = frames.saturating_add(1);
            let chunk_ready = exp.views.contains_key(&exp.world.player().chunk());
            // Allow 24 frames (~0.5 s) so AtmosphereEnvironmentMapLight IBL, Projection switch,
            // and active interior ArchViz shell settle completely before firing GPU readback.
            if (frames >= 24 && chunk_ready && started.elapsed().as_secs_f32() >= 0.45)
                || started.elapsed().as_secs_f32() >= 4.5
            {
                let mode_tag = if exp.is_archviz() { "archviz" } else { "ortho" };
                let filename = format!("cohort-{idx:02}-{mode_tag}.png");
                capture_frame(&mut commands, &exp, &filename);
                driver.captured_shots.push(filename.clone());
                driver.stage = Stage::WaitReadback {
                    idx,
                    filename,
                    started: Instant::now(),
                };
            } else {
                driver.stage = Stage::SettleFrames {
                    idx,
                    frames,
                    started,
                };
            }
        }
        Stage::WaitReadback {
            idx,
            filename,
            started,
        } => {
            let ready = finished_demo_capture(&exp.capture_dir.join(&filename), obs.started);
            if ready || started.elapsed().as_secs_f32() >= 6.0 {
                driver.stage = Stage::PositionResident(idx + 1);
            }
        }
        Stage::Done => {}
    }
}
