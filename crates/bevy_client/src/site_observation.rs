//! Record ordinary gameplay at any generated site or saved position.
use super::*;
use bevy::{
    diagnostic::DiagnosticsStore,
    render::{diagnostic::RenderDiagnosticsPlugin, renderer::RenderAdapterInfo},
};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use worldgen::storeys::StoreyPosition;
#[path = "site_observation/daily_showcase.rs"]
pub(crate) mod daily_showcase;
#[path = "site_observation/lifetime_track.rs"]
pub(crate) mod lifetime_track;
#[path = "site_observation/patient_poses.rs"]
mod patient_poses;
#[path = "site_observation/route.rs"]
mod route;
pub(super) use route::install as install_route;
#[path = "site_observation/telemetry.rs"]
pub(crate) mod telemetry;
#[path = "site_observation/walk.rs"]
mod walk;
use serde_json::{Value, json};
use std::time::{Instant, SystemTime};

const ARRIVAL: &str = "01-arrival.png";
const LATER: &str = "02-later.png";
const PROFILE_WARMUP: Duration = Duration::from_secs(2);

#[derive(Default)]
struct RouteProfile {
    stream_ready_at: Option<Duration>,
    frames: Vec<ProfileFrame>,
    stream_us: Vec<u64>,
    outdoor_us: Vec<u64>,
    gpu_last_sample: FxHashMap<String, Instant>,
    gpu_passes_us: BTreeMap<String, Vec<u64>>,
}

struct ProfileFrame {
    interval_us: u64,
    at: StoreyPosition,
    focused: bool,
}

#[derive(SystemParam)]
struct ObservationView<'w, 's> {
    wall_time: Res<'w, Time<Real>>,
    storeys: Res<'w, ActiveStoreyView>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    diagnostics: Option<Res<'w, DiagnosticsStore>>,
}

impl RouteProfile {
    fn warmup_ready(&mut self, exp: &Expedition, now: Duration) -> bool {
        if !exp.views.contains_key(&exp.world.player().chunk())
            || exp.views.len() != exp.world.resident().len()
        {
            self.stream_ready_at = None;
            return false;
        }
        now.saturating_sub(*self.stream_ready_at.get_or_insert(now)) >= PROFILE_WARMUP
    }

    fn sample_gpu_diagnostics(&mut self, store: &DiagnosticsStore) {
        for diagnostic in store.iter() {
            let path = diagnostic.path().as_str();
            if !path.starts_with("render/") || !path.ends_with("/elapsed_gpu") {
                continue;
            }
            let Some(measurement) = diagnostic.measurement() else {
                continue;
            };
            if self.gpu_last_sample.get(path) == Some(&measurement.time) {
                continue;
            }
            self.gpu_last_sample
                .insert(path.to_owned(), measurement.time);
            let us = (measurement.value * 1000.0).max(0.0).round() as u64;
            self.gpu_passes_us
                .entry(path.to_owned())
                .or_default()
                .push(us);
        }
    }

    fn finish(
        &mut self,
        exp: &Expedition,
        itinerary: &route::Itinerary,
        view: &ObservationView,
    ) -> Result<(), String> {
        let world = &exp.world;
        let first = self.frames.first().map(|frame| frame.at);
        let last = self.frames.last().map(|frame| frame.at);
        let unfocused = self.frames.iter().filter(|frame| !frame.focused).count();
        let mut frame_us: Vec<_> = self.frames.iter().map(|f| f.interval_us).collect();
        let intervals = interval_percentiles(&mut frame_us);
        let stream = interval_percentiles(&mut self.stream_us);
        let outdoors = interval_percentiles(&mut self.outdoor_us);
        let gpu_passes_us: BTreeMap<String, Value> = self
            .gpu_passes_us
            .iter_mut()
            .map(|(path, samples)| (path.clone(), interval_percentiles(samples)))
            .collect();
        self.frames.sort_unstable_by_key(|frame| frame.interval_us);
        let slowest: Vec<_> = self.frames.iter().rev().take(5).map(|frame| {
            json!({"interval_us":frame.interval_us,"at":frame.at,"focused":frame.focused})
        }).collect();
        let window = view.windows.single().ok().map(|window| {
            json!({
                "width":window.physical_width(),"height":window.physical_height(),
                "requested_present_mode":format!("{:?}", window.present_mode),
            })
        });
        let adapter = view.adapter.as_ref().map(|info| {
            json!({
                "name":info.name,"backend":format!("{:?}", info.backend),
            })
        });
        let save = world.to_json().map_err(|e| e.to_string())?;
        let restored = world.restore_json(&save).map_err(|e| e.to_string())?;
        if restored.to_json().map_err(|e| e.to_string())? != save {
            return Err("Restoring the route changed the save state".into());
        }
        itinerary.write_report(&exp.capture_dir)?;
        fs::write(exp.capture_dir.join("route-save.json"), save).map_err(|e| e.to_string())?;
        let report = json!({
            "seed":world.seed(), "generator":world.generation_version(),
            "warmup_seconds":PROFILE_WARMUP.as_secs(),
            "metric":"wall interval between game updates",
            "frame_interval_us":intervals, "unfocused_samples":unfocused,
            "stream_view_cpu_us":stream,
            "outdoor_chunk_cpu_us":outdoors,
            "gpu_passes_us":gpu_passes_us,
            "first_sample_at":first, "last_sample_at":last, "slowest_frames":slowest,
            "window":window, "render_adapter":adapter, "save_round_trip":true,
        });
        fs::write(
            exp.capture_dir.join("route-profile.json"),
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
}

fn interval_percentiles(frames: &mut [u64]) -> Value {
    frames.sort_unstable();
    let percentile = |p: usize| {
        let rank = (frames.len() * p).div_ceil(100);
        frames.get(rank.saturating_sub(1)).copied()
    };
    json!({
        "samples":frames.len(), "p50":percentile(50), "p95":percentile(95),
        "p99":percentile(99),
    })
}

#[derive(Resource)]
pub(crate) struct Observation {
    started: SystemTime,
    render_ready: bool,
    probe_pending: bool,
    start_tick: Option<u64>,
    arrival: Option<Value>,
    pending_pose_shot: Option<&'static str>,
    draining: Option<Instant>,
    route_profile: Option<RouteProfile>,
}

impl Observation {
    pub(crate) fn render_ready(&self) -> bool {
        self.render_ready
    }

    pub(crate) fn profiling(&self) -> bool {
        self.route_profile.is_some()
    }

    pub(crate) fn finished(&self) -> bool {
        self.draining.is_some()
    }

    pub(crate) fn record_stream_work(&mut self, elapsed: Duration) {
        if let Some(profile) = &mut self.route_profile
            && !profile.frames.is_empty()
        {
            profile.stream_us.push(elapsed.as_micros() as u64);
        }
    }

    pub(crate) fn record_outdoor_work(&mut self, started: Instant) {
        if let Some(profile) = &mut self.route_profile
            && !profile.frames.is_empty()
        {
            profile
                .outdoor_us
                .push(started.elapsed().as_micros() as u64);
        }
    }
}

pub(super) fn install(
    app: &mut App,
    seconds: Option<u32>,
    profile_route: bool,
    routine_act: Option<daily_showcase::RoutineAct>,
    lifetime_track_count: Option<usize>,
) {
    if profile_route
        && app.is_plugin_added::<bevy::render::RenderPlugin>()
        && !app.is_plugin_added::<RenderDiagnosticsPlugin>()
    {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    if let Some(count) = lifetime_track_count {
        app.insert_resource(lifetime_track::LifetimeTrackDriver::new(count))
            .add_systems(
                Update,
                lifetime_track::drive
                    .in_set(gameplay::ObserveWorld)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
    }
    if let Some(seconds) = seconds {
        app.insert_resource(walk::Walk::new(seconds)).add_systems(
            Update,
            walk::drive
                .in_set(gameplay::ObserveWorld)
                .before(record)
                .run_if(|observer: Res<Observation>| observer.render_ready()),
        );
    }
    if let Some(act) = routine_act {
        let dur = seconds.unwrap_or(14);
        app.insert_resource(daily_showcase::RoutineShowcase::new(act, dur));
        if seconds.is_some() {
            app.add_systems(
                Update,
                daily_showcase::drive
                    .in_set(gameplay::ObserveWorld)
                    .after(walk::drive)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
        } else {
            app.add_systems(
                Update,
                daily_showcase::drive
                    .in_set(gameplay::ObserveWorld)
                    .before(record)
                    .run_if(|observer: Res<Observation>| observer.render_ready()),
            );
        }
    }
    app.init_resource::<telemetry::ShowcaseTelemetry>()
        .init_resource::<ExplorerMotionOverride>()
        .insert_resource(Observation {
            started: SystemTime::now(),
            render_ready: false,
            probe_pending: false,
            start_tick: None,
            arrival: None,
            pending_pose_shot: None,
            draining: None,
            route_profile: profile_route.then(RouteProfile::default),
        })
        .add_systems(Update, record.in_set(gameplay::ObserveWorld))
        .add_systems(
            Update,
            telemetry::sample_system
                .in_set(SimSet::Hud)
                .after(crate::hud::update_hud)
                .run_if(resource_exists::<Expedition>),
        );
    if !profile_route {
        app.add_systems(
            PostUpdate,
            patient_poses::record
                .after(assembly_view::inhabited::sync)
                .after(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

fn sample(world: &Sandbox, storey: Option<StoreySceneKey>) -> Value {
    let bins:Vec<_> = world.active_stock().into_iter().map(|b| {
        json!({"position":b.at, "room":format!("{:?}",b.room), "fixture":format!("{:?}",b.role), "stacks":b.stacks})
    }).collect();
    let building = world.active_building_plan().map(|b| {
        let works = world.industrial_site_at(b.id).filter(|s| s.factory.is_some());
        json!({
            "id": b.id, "kind": format!("{:?}", b.kind),
            "design": assembly_view::design_school(world, b.id).label(),
            "sector": works.and_then(|s| s.factory).map(|s| s.slug()),
            "department": works.filter(|_| world.player_level() == 0).and_then(|s| s.department_at(world.player())).map(|d| format!("{d:?}")),
            "machinery": works.into_iter().flat_map(|s| s.machines()).map(|m| json!({"type":format!("{:?}",m.kind),"control":m.anchor,"operator":m.operator})).collect::<Vec<_>>(),
        })
    });
    let mut observation = json!({"player":world.player(), "floor":world.player_level(), "tick":world.inhabitant_tick(),
           "outdoors":if world.active_building_plan().is_none() {Some(surroundings(world))} else {None},
           "building":building, "exposed_fixtures":assembly_view::inhabited::exposed_fixtures(world,storey),
           "inventory":world.inventory(), "meals":world.meals_eaten(), "fixtures": bins, "people":world.inhabitants()});
    if world.player_level() == 0
        && let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && let Some(operation) = region.frontage_operation_at(world.player())
    {
        observation["frontage_operation"] = json!({
            "kind": format!("{:?}", operation.kind),
            "yard": operation.yard.entrance,
            "operator": operation.yard.operator,
            "fixture": operation.fixture,
            "approach": operation.approach,
            "facing": operation.facing,
            "auxiliary": operation.auxiliary,
            "apron": operation.apron,
        });
    }
    if let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && region.version() >= worldgen::regional::DOMESTIC_ACCENT_REGION_GENERATOR_VERSION
        && let Some(plan) = world.active_building_plan()
        && let Some(floor) = world
            .active_interior()
            .and_then(|storeys| storeys.floor(world.player_level()))
    {
        let accents = worldgen::furnishing::domestic::bedroom_accents(region, plan, floor);
        if !accents.is_empty() {
            observation["bedroom_accents"] = json!(
                accents
                    .into_iter()
                    .map(|accent| json!({
                        "position": accent.point,
                        "facing": accent.facing,
                        "role": format!("{:?}", accent.role),
                        "use": format!("{:?}", accent.use_kind),
                        "school": accent.school.label(),
                        "form": accent.form,
                        "tone": accent.tone,
                        "contact": accent.contact,
                        "scene": accent.scene_index(),
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if region.version() >= worldgen::regional::LIVING_COMPOSITION_REGION_GENERATOR_VERSION {
            let compositions = living_compositions(region, plan, floor);
            if !compositions.is_empty() {
                observation["living_compositions"] = json!(compositions);
            }
        }
    }
    if let Some(surface) = world.works_step_surface() {
        let carts: Vec<_>=world.works_freight_carts().into_iter().filter(|c| {
            (c.position[0]-world.player().x as f32).abs()+(c.position[1]-world.player().y as f32).abs()<32.
        }).map(|c| json!({"origin":c.origin,"destination":c.receiver,"porter":c.porter_name,"porter_id":c.porter_id,"position":c.position,"quantity":c.quantity,"walking":c.walking})).collect();
        observation["works"] =
            json!({"surface":surface,"inside":world.works_inside_fraction(),"carts":carts});
    }
    if let Some(site) = world.active_mill_gallery_site() {
        let racks: Vec<_> = world
            .stock_on_floor(0)
            .into_iter()
            .filter(|b| b.role == worldgen::PropRole::Shelf)
            .map(|b| json!({"position":b.at, "stacks":b.stacks}))
            .collect();
        observation["mill_floor"] = json!({"personnel_entry": site.id, "loading_door": site.loading_door,
            "workers":world.mill_floor_workers(), "racks":racks, "production":world.production_totals(),
            "harvest_received":world.produce_received(), "freight":world.freight_in_transit(), "delivered":world.freight_delivered(),
            "surface":world.mill_step_surface(), "inside_fraction":world.mill_inside_fraction()});
    }
    observation
}

fn living_compositions(
    region: &worldgen::regional::RegionalWorld,
    plan: &worldgen::BuildingPlan,
    floor: &worldgen::storeys::FloorPlan,
) -> Vec<Value> {
    use worldgen::furnishing::living::{LivingDecorKind, LivingDecorMount};

    region
        .domestic_living(plan, floor)
        .into_iter()
        .flat_map(|room| {
            room.decorations.into_iter().filter_map(move |decor| {
                let LivingDecorKind::Composition(composition) = decor.kind else {
                    return None;
                };
                let LivingDecorMount::Surface { support, offset_mm } = decor.mount else {
                    return None;
                };
                let contact = room.contacts.iter().find(|c| c.fixture == support)?;
                Some(json!({
                    "room": room.anchor,
                    "layout": format!("{:?}", room.layout),
                    "tier": format!("{:?}", room.tier),
                    "position": support.point,
                    "facing": support.facing,
                    "contact": contact.stand,
                    "offset_mm": offset_mm,
                    "kind": format!("{:?}", composition.kind),
                    "school": composition.school.label(),
                    "tone": composition.tone,
                    "scene": composition.scene_index(),
                }))
            })
        })
        .collect()
}

fn surroundings(world: &Sandbox) -> Value {
    let p = world.player();
    let min = Point::new(p.x - 12, p.y - 12).chunk();
    let max = Point::new(p.x + 12, p.y + 12).chunk();
    let nearby = |q: Point| q.x.abs_diff(p.x).max(q.y.abs_diff(p.y)) <= 12;
    let mut cover = BTreeMap::new();
    let fitted =
        world.generation_version() >= worldgen::regional::HABITAT_COVER_REGION_GENERATOR_VERSION;
    let mut lower = BTreeMap::new();
    let mut animals = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let coord = ChunkCoord::new(x, y);
            let chunk = world.ecology_chunk(coord);
            for plant in chunk.vegetation.iter().filter(|v| nearby(v.at)) {
                *cover.entry(format!("{:?}", plant.kind)).or_insert(0u32) += 1;
            }
            if fitted {
                for patch in world
                    .habitat_cover_in_chunk(coord)
                    .patches
                    .into_iter()
                    .filter(|p| nearby(p.at))
                {
                    *lower.entry(format!("{:?}", patch.kind)).or_insert(0u32) += 1;
                }
            }
            for pose in chunk
                .animals(world.inhabitant_tick())
                .filter(|v| nearby(v.at))
            {
                animals.push(json!({"id":pose.id,"species":format!("{:?}",pose.species),"at":pose.at,"next":pose.next,"facing":pose.facing,"phase":pose.phase}));
            }
        }
    }
    let park=match world.worldgen(){
        sandbox_world::WorldSource::Region(region)=>region.neighborhood_park_at(p).map(|park|json!({"kind":format!("{:?}",park.kind),"center":park.center,"entrances":park.entrances,"frontages":park.frontages})),
        _=>None,
    };
    let fields: Vec<_> = world
        .nearby_plots(p, 12)
        .into_iter()
        .map(|plot| json!({"plot":plot,"remaining":world.plot_remaining(plot)}))
        .collect();
    let mut result = json!({"radius_tiles":12,"plant_patches":cover,"animals":animals,"park":park,"productive_plots":fields});
    if fitted {
        result["low_cover_patches"] = json!(lower);
    }
    result
}

fn record(
    mut obs: ResMut<Observation>,
    exp: Res<Expedition>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    walk: Option<Res<walk::Walk>>,
    itinerary: Option<Res<route::Itinerary>>,
    routine: Option<Res<daily_showcase::RoutineShowcase>>,
    lifetime: Option<Res<lifetime_track::LifetimeTrackDriver>>,
    telemetry: Option<Res<telemetry::ShowcaseTelemetry>>,
    view: ObservationView,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !obs.render_ready {
        let ready_timeout = if dx12_compat.as_deref().is_some_and(|c| c.0) {
            Duration::from_secs(180)
        } else {
            Duration::from_secs(90)
        };
        if obs.started.elapsed().unwrap_or_default() > ready_timeout {
            eprintln!("Timed out waiting for a rendered scene before starting the observation");
            exit.write(AppExit::error());
            return;
        }
        if let Some(profile) = &mut obs.route_profile {
            obs.render_ready = profile.warmup_ready(&exp, view.wall_time.elapsed());
            return;
        }
        // Wait for the player's chunk and resident streaming ring (bounded at 12 s) before
        // declaring the scene ready so captures do not fire over 1-2-chunk unloaded teal voids.
        let elapsed_wait = obs.started.elapsed().unwrap_or_default();
        let chunks_ready = exp.views.contains_key(&exp.world.player().chunk())
            && exp.views.len() >= exp.world.resident().len().max(1);
        if !chunks_ready && elapsed_wait < Duration::from_secs(12) {
            return;
        }
        if !obs.probe_pending {
            let target = exp
                .capture_image
                .as_ref()
                .map_or_else(Screenshot::primary_window, |image| {
                    Screenshot::image(image.clone())
                });
            commands.spawn(target).observe(
                |shot: On<bevy::render::view::screenshot::ScreenshotCaptured>,
                 mut observer: ResMut<Observation>| {
                    // The native targets are four-byte color. A clear-only cold frame
                    // can arrive before any world geometry or its shaders are drawn.
                    observer.render_ready = shot.image.data.as_deref().is_some_and(|bytes| {
                        bytes
                            .chunks_exact(4)
                            .step_by(23)
                            .any(|pixel| pixel != &bytes[..4])
                    });
                    observer.probe_pending = false;
                },
            );
            obs.probe_pending = true;
        }
        return;
    }
    if let Some(profile) = &mut obs.route_profile {
        let itinerary = itinerary.as_ref().expect("profile mode has an itinerary");
        if itinerary.finished() {
            match profile.finish(&exp, itinerary, &view) {
                Ok(()) => exit.write(AppExit::Success),
                Err(err) => {
                    eprintln!("Route profile failed: {err}");
                    exit.write(AppExit::error())
                }
            };
        } else {
            if let Some(store) = view.diagnostics.as_deref() {
                profile.sample_gpu_diagnostics(store);
            }
            let interval_us = view.wall_time.delta().as_micros() as u64;
            if interval_us > 0 {
                profile.frames.push(ProfileFrame {
                    interval_us,
                    at: StoreyPosition {
                        point: exp.world.player(),
                        level: exp.world.player_level(),
                    },
                    focused: view.windows.single().is_ok_and(|window| window.focused),
                });
            }
        }
        return;
    }
    if let Some(started) = obs.draining {
        if itinerary
            .as_ref()
            .is_none_or(|i| i.shots_ready(&exp.capture_dir, obs.started))
            && lifetime
                .as_ref()
                .is_none_or(|lt| lt.shots_ready(&exp.capture_dir, obs.started))
            && [ARRIVAL, LATER]
                .iter()
                .all(|s| finished_demo_capture(&exp.capture_dir.join(s), obs.started))
        {
            exit.write(AppExit::Success);
        } else if started.elapsed() > Duration::from_secs(45) {
            eprintln!("Timed out reading back site observation images");
            exit.write(AppExit::error());
        }
        return;
    }
    let world = &exp.world;
    let section = view.storeys.scene.map(|(key, _)| key);
    let tick = world.inhabitant_tick();
    let first = *obs.start_tick.get_or_insert(tick);
    let elapsed = tick.saturating_sub(first);
    // One readback per render target per update. The stop may need the exact
    // custody tick; the two overview photographs can wait one update.
    if itinerary
        .as_ref()
        .is_some_and(|route| route.shot_this_update)
    {
        return;
    }
    if elapsed >= 2 && obs.arrival.is_none() {
        capture_frame(&mut commands, &exp, ARRIVAL);
        obs.pending_pose_shot = Some(ARRIVAL);
        obs.arrival = Some(sample(world, section));
    } else if obs.arrival.is_some()
        && itinerary.as_ref().map_or_else(
            || {
                lifetime.as_ref().map_or_else(
                    || {
                        routine.as_ref().map_or_else(
                            || walk.as_ref().map_or(elapsed >= 14, |w| w.finished()),
                            |r| r.finished() || walk.as_ref().is_some_and(|w| w.finished()),
                        )
                    },
                    |lt| lt.finished(),
                )
            },
            |i| i.finished(),
        )
    {
        let after = sample(world, section);
        let result = (|| -> Result<(), String> {
            let saved = world.to_json().map_err(|e| e.to_string())?;
            let restored = world.restore_json(&saved).map_err(|e| e.to_string())?;
            if restored.to_json().map_err(|e| e.to_string())? != saved
                || sample(&restored, section) != after
            {
                return Err("Restoring the observation changed the world state".into());
            }
            let report = json!({"seed":world.seed(),"generator":world.generation_version(),"arrival":obs.arrival,"later":after,"save_round_trip":true,"shots":[ARRIVAL,LATER]});
            if let Some(walk) = &walk {
                walk.write_report(&exp.capture_dir)?;
            }
            if let Some(lt) = &lifetime {
                lt.write_report(&exp.capture_dir)?;
            }
            if let Some(telemetry) = &telemetry
                && !telemetry.samples.is_empty()
            {
                telemetry.write_report(&exp.capture_dir)?;
            }
            if let Some(itinerary) = &itinerary {
                itinerary.write_report(&exp.capture_dir)?;
                fs::write(exp.capture_dir.join("route-save.json"), &saved)
                    .map_err(|e| e.to_string())?;
            }
            let report = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
            fs::write(exp.capture_dir.join("world-observation.json"), report)
                .map_err(|e| e.to_string())
        })();
        if let Err(err) = result {
            eprintln!("Site observation failed: {err}");
            exit.write(AppExit::error());
            return;
        }
        capture_frame(&mut commands, &exp, LATER);
        obs.pending_pose_shot = Some(LATER);
        obs.draining = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_profile_uses_nearest_rank_wall_intervals() {
        let mut frames: Vec<_> = (1..=100).rev().collect();
        let report = interval_percentiles(&mut frames);
        assert_eq!(report, json!({"samples":100,"p50":50,"p95":95,"p99":99}));
        assert_eq!(
            interval_percentiles(&mut []),
            json!({"samples":0,"p50":null,"p95":null,"p99":null})
        );
    }

    #[test]
    fn route_profile_collects_gpu_pass_timings_from_diagnostics_store() {
        use bevy::diagnostic::{Diagnostic, DiagnosticPath};

        let mut store = DiagnosticsStore::default();
        let path = DiagnosticPath::const_new("render/main_opaque_pass_3d/elapsed_gpu");
        let mut diag = Diagnostic::new(path.clone());
        diag.add_measurement(bevy::diagnostic::DiagnosticMeasurement {
            time: Instant::now(),
            value: 2.5,
        });
        store.add(diag);

        let mut profile = RouteProfile::default();
        profile.sample_gpu_diagnostics(&store);
        let samples = profile.gpu_passes_us.get(path.as_str()).unwrap();
        assert_eq!(samples.as_slice(), &[2500]);
    }
}
