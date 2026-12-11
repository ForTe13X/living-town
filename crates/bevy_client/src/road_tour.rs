use bevy::{mesh::Indices, prelude::*, render::renderer::RenderAdapterInfo, time::Real};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::{Duration, Instant, SystemTime},
};
use worldgen::{
    ChunkCoord, Point, Terrain,
    region::LandUse,
    regional::{JourneyStop, RegionalJourney, RegionalWorld, SurveyRoute},
};

use super::{
    CAMERA_OFFSET, Expedition, ExplorerView, ForegroundCutaway, RegionalOccluder, STREAM_RADIUS,
    Sandbox, VIEW_HEIGHT, capture_frame, chunk_distance, finished_demo_capture, ground, load_world,
    save_world,
};

#[path = "road_tour/journey.rs"]
mod journey;
use journey::JourneyRun;

const TOWN_SPEED: f32 = 13.5;
const COUNTRY_SPEED: f32 = 27.0;
const ARTERIAL_AND_BRIDGE_SPEED: f32 = 19.0;
const LOOKAHEAD: usize = 48;
const MESH_PAYLOAD_INTERVAL: usize = 120;
pub(super) const SURVEY_RUNNER_HZ: f64 = 120.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TourKind {
    Town,
    Metro,
    Downtown,
    Journey,
    Approach(Approach),
}

impl TourKind {
    fn survey_name(self) -> &'static str {
        match self {
            Self::Town => "town-to-countryside",
            Self::Metro => "metro-to-suburb",
            Self::Downtown => "downtown-to-mid-rise",
            Self::Journey => "regional-journey",
            Self::Approach(_) => "urban-approach",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Approach {
    district: Point,
    tap: usize,
    outbound: bool,
}

impl Approach {
    pub(super) fn parse(args: &mut impl Iterator<Item = String>) -> Result<Self, String> {
        let mut coordinate = || args.next().and_then(|arg| arg.parse::<i32>().ok());
        let district = coordinate()
            .zip(coordinate())
            .map(|(x, y)| Point::new(x, y))
            .filter(|p| p.in_bounds());
        let tap = args.next().and_then(|arg| arg.parse::<usize>().ok());
        let outbound = match args.next().as_deref() {
            Some("in") => Some(false),
            Some("out") => Some(true),
            _ => None,
        };
        match (district, tap, outbound) {
            (Some(district), Some(tap @ 0..=1), Some(outbound)) => Ok(Self {
                district,
                tap,
                outbound,
            }),
            _ => Err("--approach-tour expects X Y TAP in|out with tap 0 or 1".into()),
        }
    }

    pub(super) fn route(self, region: &RegionalWorld) -> Option<SurveyRoute> {
        let site = region.urban_district_at(self.district)?;
        if site.id != self.district {
            return None;
        }
        let mut points = site.road_connection(self.tap)?;
        points.insert(0, site.accesses[self.tap]);
        if self.outbound {
            points.reverse();
        }
        Some(SurveyRoute {
            start: points[0],
            end: *points.last()?,
            edge: points[points.len() / 2],
            points,
            label: format!("Urban approach at {}, {}", self.district.x, self.district.y),
            settlement: site.settlement,
            bridge: None,
        })
    }
}

#[derive(Resource)]
pub(super) struct RoadTour {
    route: SurveyRoute,
    kind: TourKind,
    journey: Option<JourneyRun>,
    cursor: usize,
    edge: usize,
    markers: BTreeMap<usize, &'static str>,
    captures: Vec<Value>,
    speed: f32,
    peak_speed: f32,
    travel_credit: f32,
    warmup: f32,
    movement_started: Option<Instant>,
    waiting: Option<Instant>,
    created: SystemTime,
    frame_us: Vec<u64>,
    chunk_us: Vec<u64>,
    coverage_checks: usize,
    uncovered_frames: usize,
    peak_resident: usize,
    peak_exterior_layers: usize,
    peak_exterior_payload_bytes: u64,
    mesh_payload_samples: usize,
    peak_mesh_backlog: usize,
    bridge_steps: usize,
}

impl RoadTour {
    pub(super) fn build_approach(
        seed: u64,
        site: Approach,
        checkpoint: Option<&Path>,
    ) -> Result<(Sandbox, Self), String> {
        let no_route = || format!("No urban approach at {:?}, tap {}", site.district, site.tap);
        let (world, route) = if let Some(path) = checkpoint {
            let world = load_world(path)?;
            let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
                return Err("An approach tour requires a regional checkpoint".into());
            };
            let route = site.route(region).ok_or_else(no_route)?;
            if world.player_level() != 0 || world.player() != route.start {
                return Err(format!(
                    "The checkpoint must start at {:?} on grade",
                    route.start
                ));
            }
            (world, route)
        } else {
            let region = RegionalWorld::new(seed).ok_or("Cannot generate the region")?;
            let route = site.route(&region).ok_or_else(no_route)?;
            let world = Sandbox::from_region_at(region, route.start)
                .ok_or("The gate road tile cannot be used as a start")?;
            (world, route)
        };
        let tour = Self::new(&world, route, TourKind::Approach(site));
        Ok((world, tour))
    }

    pub(super) fn new(world: &Sandbox, route: SurveyRoute, kind: TourKind) -> Self {
        let last = route.points.len() - 1;
        let edge = route
            .points
            .iter()
            .position(|&point| point == route.edge)
            .unwrap_or(last / 2);
        let bridge = route
            .bridge
            .and_then(|bridge| route.points.iter().position(|&point| point == bridge));
        let [first_shot, edge_shot, last_shot] = match kind {
            TourKind::Town => ["01-town-center.png", "02-town-edge.png", "05-arrival.png"],
            TourKind::Metro => [
                "01-metro-core.png",
                "02-metro-boundary.png",
                "05-suburban-arrival.png",
            ],
            TourKind::Downtown => [
                "01-downtown-skyline.png",
                "03-downtown-edge.png",
                "05-mid-rise-arrival.png",
            ],
            TourKind::Journey => unreachable!("use RoadTour::journey for the regional journey"),
            TourKind::Approach(_) => ["01-road-entry.png", "02-bend.png", "03-road-exit.png"],
        };
        let mut markers = BTreeMap::from([(0, first_shot), (last, last_shot)]);
        if edge > 0 && edge < last {
            markers.insert(edge, edge_shot);
        }
        if let Some(bridge) = bridge.filter(|&index| index < last && index != edge) {
            markers.insert(bridge, "04-river-crossing.png");
        }
        if kind == TourKind::Downtown {
            markers
                .entry(edge / 2)
                .or_insert("02-downtown-arterial.png");
        } else if kind == TourKind::Metro {
            let outer = (edge + last) / 2;
            markers.entry(outer).or_insert("03-suburban-street.png");
        } else if kind == TourKind::Town
            && let Some(atlas) = world.atlas()
        {
            let field_index = (edge.saturating_add(36)..last).find(|&index| {
                let point = route.points[index];
                !markers.contains_key(&index)
                    && [(12, 0), (-12, 0), (0, 12), (0, -12)]
                        .into_iter()
                        .any(|(x, y)| {
                            atlas
                                .sample(Point::new(point.x + x, point.y + y))
                                .is_some_and(|sample| sample.land_use == LandUse::Cropland)
                        })
            });
            if let Some(index) = field_index {
                markers.insert(index, "03-rural-fields.png");
            }
        }
        Self::with_markers(route, kind, edge, markers)
    }

    pub(super) fn journey(world: &Sandbox, journey: RegionalJourney, rate: f32) -> Self {
        let (route, run, markers) = JourneyRun::from_plan(journey, rate);
        debug_assert_eq!(world.player(), route.start);
        let edge = route
            .points
            .iter()
            .position(|&point| point == route.edge)
            .unwrap_or(0);
        let mut tour = Self::with_markers(route, TourKind::Journey, edge, markers);
        tour.journey = Some(run);
        tour
    }

    fn with_markers(
        route: SurveyRoute,
        kind: TourKind,
        edge: usize,
        markers: BTreeMap<usize, &'static str>,
    ) -> Self {
        Self {
            route,
            kind,
            journey: None,
            cursor: 0,
            edge,
            markers,
            captures: Vec::new(),
            speed: 0.0,
            peak_speed: 0.0,
            travel_credit: 0.0,
            warmup: 2.2,
            movement_started: None,
            waiting: None,
            created: SystemTime::now(),
            frame_us: Vec::new(),
            chunk_us: Vec::new(),
            coverage_checks: 0,
            uncovered_frames: 0,
            peak_resident: 0,
            peak_exterior_layers: 0,
            peak_exterior_payload_bytes: 0,
            mesh_payload_samples: 0,
            peak_mesh_backlog: 0,
            bridge_steps: 0,
        }
    }

    pub(super) fn label(&self) -> &str {
        &self.route.label
    }

    pub(super) fn approach_camera(&self) -> Option<Vec3> {
        let TourKind::Approach(site) = self.kind else {
            return None;
        };
        let a = self.route.start;
        let b = self.route.end;
        let forward = Vec3::new((b.x - a.x) as f32, 0., (b.y - a.y) as f32).normalize_or_zero()
            * if site.outbound { -1. } else { 1. };
        let across = Vec3::new(-forward.z, 0., forward.x);
        Some(forward * 3. + across * 14. + Vec3::Y * 68.)
    }

    pub(super) fn details(&self, chunks: usize) -> String {
        let paused = self.journey.is_some() && self.markers.contains_key(&self.cursor);
        let speed = if paused { 0.0 } else { self.speed };
        let mut details = format!(
            "{:.2} / {:.2} km    {:>3.0} km/h\n{} streamed chunks",
            self.cursor as f32 / 1000.0,
            (self.route.points.len() - 1) as f32 / 1000.0,
            speed * 3.6,
            chunks,
        );
        if let Some(journey) = &self.journey {
            details.push_str(&format!("\n{}x journey playback", journey.rate));
        }
        details
    }

    pub(super) fn lookahead(&self) -> Option<Point> {
        (self.waiting.is_none())
            .then(|| self.route.points[(self.cursor + LOOKAHEAD).min(self.route.points.len() - 1)])
    }

    pub(super) fn rotation(&self) -> Quat {
        let ahead = if self
            .journey
            .as_ref()
            .is_some_and(|run| run.stop(self.cursor) == Some(JourneyStop::Apron))
        {
            self.route.points[self.cursor]
        } else {
            self.route.points[(self.cursor + 5).min(self.route.points.len() - 1)]
        };
        let behind = self.route.points[self.cursor.saturating_sub(3)];
        let dx = (ahead.x - behind.x) as f32;
        let dy = (ahead.y - behind.y) as f32;
        Quat::from_rotation_y(dx.atan2(dy))
    }

    pub(super) fn record_chunk_work(&mut self, elapsed: Duration) {
        if self.movement_started.is_some() && self.waiting.is_none() {
            self.chunk_us.push(elapsed.as_micros() as u64);
        }
    }

    fn frame_downtown(&self, expedition: &mut Expedition) {
        if self.kind == TourKind::Downtown {
            let skyline = (1.0 - self.cursor as f32 / self.edge.max(1) as f32).clamp(0.0, 1.0);
            expedition.camera_focus =
                Some(ground(expedition.world.player()) + Vec3::Y * (18.0 * skyline));
        }
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time<Real>>,
    tour: Option<ResMut<RoadTour>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    foreground: Res<ForegroundCutaway>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut tour) = tour else { return };
    if let Some(waiting) = tour.waiting {
        if tour
            .markers
            .values()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), tour.created))
        {
            exit.write(
                if tour.uncovered_frames == 0
                    && !tour.frame_us.is_empty()
                    && (tour.route.bridge.is_none() || tour.bridge_steps > 0)
                {
                    AppExit::Success
                } else {
                    eprintln!(
                        "Road survey coverage failure: {} missing frames, {} bridge steps",
                        tour.uncovered_frames, tour.bridge_steps
                    );
                    AppExit::error()
                },
            );
        } else if waiting.elapsed() > Duration::from_secs(10) {
            eprintln!("Road survey screenshots could not be verified");
            exit.write(AppExit::error());
        }
        return;
    }
    if tour.warmup > 0.0 {
        tour.frame_downtown(&mut expedition);
        tour.warmup -= time.delta_secs();
        if tour.warmup <= 0.0 {
            if let Some(status) = tour
                .journey
                .as_ref()
                .and_then(|journey| journey.stop_status(0))
            {
                expedition.status = status.into();
            }
            let start = tour.markers[&0];
            record_capture(&mut commands, &expedition, &mut tour, start);
            expedition.status = match tour.kind {
                TourKind::Town => "Following the town street to the regional road.",
                TourKind::Metro => "Following the arterial through the apartment district.",
                TourKind::Downtown => {
                    "Following the arterial from the towers to the mid-rise blocks."
                }
                TourKind::Journey => "Leaving the first town on the regional road.",
                TourKind::Approach(_) => "Driving the fitted urban approach.",
            }
            .into();
            tour.movement_started = Some(Instant::now());
            if tour.journey.is_some() {
                super::journey_metrics::begin();
            }
        }
        return;
    }

    if let Some(hold) = tour
        .journey
        .as_mut()
        .and_then(|journey| journey.hold.take())
    {
        let remaining = hold - time.delta_secs();
        if remaining > 0.0 {
            tour.journey.as_mut().expect("active journey").hold = Some(remaining);
            return;
        }
        let arrived = tour.cursor + 1 == tour.route.points.len();
        if arrived {
            let elapsed = tour
                .movement_started
                .map(|start| start.elapsed().as_secs_f32());
            let journey = tour.journey.as_mut().expect("active journey");
            journey.elapsed = elapsed;
            journey.allocations = Some(super::journey_metrics::finish());
        }
        let name = tour.markers[&tour.cursor];
        record_capture(&mut commands, &expedition, &mut tour, name);
        if arrived {
            finish_tour(
                &expedition,
                &mut tour,
                adapter.as_deref(),
                &foreground,
                &mut exit,
            );
        }
        return;
    }

    let step =
        time.delta_secs().min(0.12) * tour.journey.as_ref().map_or(1.0, |journey| journey.rate);
    let road = expedition.world.tile(expedition.world.player()).terrain;
    let speed_limit = if let Some(journey) = &tour.journey {
        journey.speed_limit(&expedition.world, tour.cursor, road)
    } else if matches!(tour.kind, TourKind::Approach(_)) {
        9.0
    } else if tour.cursor <= tour.edge {
        TOWN_SPEED
    } else if road == Terrain::Bridge || tour.kind != TourKind::Town {
        ARTERIAL_AND_BRIDGE_SPEED
    } else {
        COUNTRY_SPEED
    };
    let delta_speed = if tour.speed < speed_limit {
        4.5 * step
    } else {
        -8.0 * step
    };
    tour.speed = if delta_speed >= 0.0 {
        (tour.speed + delta_speed).min(speed_limit)
    } else {
        (tour.speed + delta_speed).max(speed_limit)
    };
    tour.peak_speed = tour.peak_speed.max(tour.speed);
    let uncapped_credit = tour.travel_credit + tour.speed * step;
    tour.travel_credit = uncapped_credit.min(4.0);
    if let Some(journey) = &mut tour.journey {
        journey.clamped_metres += (uncapped_credit - 4.0).max(0.0);
    }
    let update_start = tour.cursor;
    while tour.travel_credit >= 1.0 {
        let next = tour.route.points[tour.cursor + 1];
        if !expedition.world.drive_step(next) {
            if tour.journey.is_some() {
                let _ = super::journey_metrics::finish();
            }
            eprintln!(
                "Road survey stalled before tile {next:?} at step {}",
                tour.cursor
            );
            exit.write(AppExit::error());
            return;
        }
        tour.cursor += 1;
        tour.travel_credit -= 1.0;
        tour.frame_downtown(&mut expedition);
        expedition.visited.insert(next.chunk());
        if expedition.world.tile(next).terrain == Terrain::Bridge {
            tour.bridge_steps += 1;
        }
        if tour.cursor == tour.edge {
            expedition.status = match tour.kind {
                TourKind::Town => "The road leaves town and follows open farmland.",
                TourKind::Metro => "The arterial enters the suburban ring.",
                TourKind::Downtown => "The arterial leaves the downtown height district.",
                TourKind::Journey => "Turning off the arterial toward the industrial yard.",
                TourKind::Approach(_) => "Passing the center of the approach.",
            }
            .into();
        }
        let arrived = next == tour.route.end && tour.cursor + 1 == tour.route.points.len();
        if arrived {
            expedition.status = if tour.journey.is_some() {
                "Regional journey complete."
            } else {
                "Road survey complete."
            }
            .into();
            tour.speed = 0.0;
        }
        if let Some(&name) = tour.markers.get(&tour.cursor) {
            let cursor = tour.cursor;
            if let Some(journey) = &mut tour.journey {
                if let Some(status) = journey.stop_status(cursor) {
                    expedition.status = status.into();
                }
                journey.hold = Some(0.32);
                break;
            }
            record_capture(&mut commands, &expedition, &mut tour, name);
            if arrived {
                finish_tour(
                    &expedition,
                    &mut tour,
                    adapter.as_deref(),
                    &foreground,
                    &mut exit,
                );
            }
            break;
        }
    }
    let steps = tour.cursor - update_start;
    if let Some(journey) = &mut tour.journey {
        journey.peak_steps_per_update = journey.peak_steps_per_update.max(steps);
    }
}

fn finish_tour(
    expedition: &Expedition,
    tour: &mut RoadTour,
    adapter: Option<&RenderAdapterInfo>,
    foreground: &ForegroundCutaway,
    exit: &mut MessageWriter<AppExit>,
) {
    if let Err(error) = finish(expedition, tour, adapter, foreground) {
        eprintln!("Road survey verification failed: {error}");
        exit.write(AppExit::error());
    }
    tour.waiting = Some(Instant::now());
}

fn record_capture(
    commands: &mut Commands,
    expedition: &Expedition,
    tour: &mut RoadTour,
    name: &str,
) {
    let allocation_traffic = tour
        .journey
        .as_ref()
        .filter(|_| tour.cursor != 0)
        .map(|journey| {
            journey
                .allocations
                .unwrap_or_else(super::journey_metrics::snapshot)
        });
    capture_frame(commands, expedition, name);
    let mut report = json!({
        "image": name, "position": expedition.world.player(), "routeMetres": tour.cursor,
    });
    if tour.kind == TourKind::Downtown {
        let center = expedition.world.player().chunk();
        let mut towers = BTreeSet::new();
        let mut tallest = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                for plan in expedition
                    .world
                    .buildings_in_chunk(ChunkCoord::new(center.x + dx, center.y + dy))
                {
                    tallest = tallest.max(plan.storeys);
                    if plan.storeys >= 7 {
                        towers.insert(plan.id);
                    }
                }
            }
        }
        report["nearbyTowers"] = json!(towers.len());
        report["tallestNearbyStoreys"] = json!(tallest);
    }
    if let Some(journey) = &tour.journey {
        journey.annotate_capture(
            &expedition.world,
            tour.cursor,
            allocation_traffic,
            &mut report,
        );
    }
    tour.captures.push(report);
}

pub(super) fn measure(
    time: Res<Time<Real>>,
    expedition: Res<Expedition>,
    tour: Option<ResMut<RoadTour>>,
    exteriors: Query<&Mesh3d, With<RegionalOccluder>>,
    meshes: Res<Assets<Mesh>>,
) {
    let Some(mut tour) = tour else { return };
    if tour.movement_started.is_none() || tour.waiting.is_some() {
        return;
    }
    tour.frame_us.push(time.delta().as_micros() as u64);
    tour.peak_resident = tour.peak_resident.max(expedition.world.resident().len());
    tour.peak_exterior_layers = tour.peak_exterior_layers.max(exteriors.iter().len());
    if tour.coverage_checks.is_multiple_of(MESH_PAYLOAD_INTERVAL) {
        let bytes = exteriors
            .iter()
            .filter_map(|handle| meshes.get(&handle.0))
            .map(mesh_payload_bytes)
            .sum::<u64>();
        tour.peak_exterior_payload_bytes = tour.peak_exterior_payload_bytes.max(bytes);
        tour.mesh_payload_samples += 1;
    }
    tour.peak_mesh_backlog = tour.peak_mesh_backlog.max(
        expedition
            .world
            .resident()
            .len()
            .saturating_sub(expedition.views.len()),
    );
    let player = expedition.world.player();
    let center = player.chunk();
    let pitch = tour
        .approach_camera()
        .unwrap_or(CAMERA_OFFSET)
        .normalize()
        .y;
    let aspect: f32 = 1.6;
    let radius = VIEW_HEIGHT
        * expedition.camera_scale
        * 0.5
        * (aspect.powi(2) + pitch.recip().powi(2)).sqrt();
    tour.coverage_checks += 1;
    let missing = (-STREAM_RADIUS..=STREAM_RADIUS).any(|dy| {
        (-STREAM_RADIUS..=STREAM_RADIUS).any(|dx| {
            let coord = ChunkCoord::new(center.x + dx, center.y + dy);
            chunk_distance(coord, ground(player)) < radius && !expedition.views.contains_key(&coord)
        })
    });
    tour.uncovered_frames += usize::from(missing);
}

fn finish(
    expedition: &Expedition,
    tour: &mut RoadTour,
    adapter: Option<&RenderAdapterInfo>,
    foreground: &ForegroundCutaway,
) -> Result<(), String> {
    save_world(&expedition.world, &expedition.save_path)?;
    let restored = load_world(&expedition.save_path)?;
    if restored.player() != tour.route.end
        || restored.generation_version() != expedition.world.generation_version()
        || restored.tile(tour.route.end) != expedition.world.tile(tour.route.end)
    {
        return Err("restored road save differs from the recorded arrival".into());
    }
    let elapsed = if let Some(journey) = &tour.journey {
        journey.elapsed
    } else {
        tour.movement_started
            .map(|start| start.elapsed().as_secs_f32())
    };
    let mut report = json!({
        "seed": expedition.world.seed(), "generatorVersion": expedition.world.generation_version(),
        "surveyKind": tour.kind.survey_name(),
        "settlement": tour.route.settlement, "route": tour.route.label,
        "start": tour.route.start, "end": tour.route.end, "edge": tour.route.edge,
        "bridge": tour.route.bridge, "distanceMetres": tour.cursor, "bridgeTilesTraversed": tour.bridge_steps,
        "elapsedDrivingSeconds": elapsed,
        "peakPlannedSpeedMetresPerSecond": tour.peak_speed, "uniqueChunksTraversed": expedition.visited.len(),
        "originShifts": expedition.origin_shifts, "geometryEvictions": expedition.evictions,
        "peakResidentChunks": tour.peak_resident, "peakMeshBacklog": tour.peak_mesh_backlog,
        "peakRegionalExteriorLayers": tour.peak_exterior_layers,
        "regionalExteriorPayloadSamples": tour.mesh_payload_samples,
        "peakSampledRegionalExteriorPayloadBytes": tour.peak_exterior_payload_bytes,
        "coverageSampledFrames": tour.coverage_checks, "framesWithUncoveredView": tour.uncovered_frames,
        "runnerCadenceHz": SURVEY_RUNNER_HZ,
        "renderAdapter": adapter.map(|info| json!({
            "name": info.name, "backend": format!("{:?}", info.backend),
        })),
        "nativeFrameIntervalMicroseconds": timing(&mut tour.frame_us),
        "streamBuildCpuMicroseconds": timing(&mut tour.chunk_us),
        "foregroundCutaway": foreground.stats(),
        "saveRoundtrip": true, "captures": tour.captures,
    });
    if (tour.journey.is_some() || matches!(tour.kind, TourKind::Approach(_)))
        && expedition
            .world
            .to_json()
            .map_err(|error| error.to_string())?
            != restored.to_json().map_err(|error| error.to_string())?
    {
        return Err("the arrival save bytes changed after reload".into());
    }
    if matches!(tour.kind, TourKind::Approach(_)) {
        report["signedRoad"] = json!(&tour.route.points[..=tour.cursor]);
    }
    let file = if let Some(journey) = &tour.journey {
        report["journey"] = journey.report(
            &expedition.world,
            &tour.route,
            &tour.captures,
            tour.bridge_steps,
        )?;
        "journey-survey.json"
    } else {
        "road-survey.json"
    };
    fs::write(expedition.capture_dir.join(file), report.to_string()).map_err(|err| err.to_string())
}

fn mesh_payload_bytes(mesh: &Mesh) -> u64 {
    let vertices = mesh.count_vertices() as u64 * mesh.get_vertex_size();
    let indices = match mesh.indices() {
        Some(Indices::U16(values)) => values.len() as u64 * 2,
        Some(Indices::U32(values)) => values.len() as u64 * 4,
        None => 0,
    };
    vertices + indices
}

fn timing(samples: &mut [u64]) -> Value {
    samples.sort_unstable();
    let percentile =
        |percent: usize| samples.get((samples.len() * percent).div_ceil(100).saturating_sub(1));
    json!({
        "samples": samples.len(), "p50": percentile(50), "p95": percentile(95),
        "p99": percentile(99), "maximum": samples.last(),
    })
}

pub(super) fn spawn_vehicle(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    position: Vec3,
) -> Entity {
    let paint = materials.add(Color::srgb(0.92, 0.54, 0.25));
    let glass = materials.add(Color::srgb(0.24, 0.44, 0.47));
    let tyres = materials.add(Color::srgb(0.13, 0.14, 0.14));
    commands
        .spawn((
            ExplorerView,
            Transform::from_translation(position),
            Visibility::Inherited,
        ))
        .with_children(|vehicle| {
            let mut part = |size, at, material| {
                vehicle.spawn((
                    Mesh3d(meshes.add(Cuboid::from_size(size))),
                    MeshMaterial3d(material),
                    Transform::from_translation(at),
                ));
            };
            part(
                Vec3::new(1.64, 0.56, 3.28),
                Vec3::new(0.0, 0.52, 0.0),
                paint.clone(),
            );
            part(
                Vec3::new(1.46, 0.42, 1.62),
                Vec3::new(0.0, 0.97, 0.19),
                glass,
            );
            part(
                Vec3::new(1.49, 0.08, 1.61),
                Vec3::new(0.0, 1.22, 0.19),
                paint,
            );
            for x in [-0.77, 0.77] {
                for z in [-1.02, 1.02] {
                    part(
                        Vec3::new(0.25, 0.48, 0.52),
                        Vec3::new(x, 0.24, z),
                        tyres.clone(),
                    );
                }
            }
        })
        .id()
}
