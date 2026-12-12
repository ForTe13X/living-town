//! Transit surfaces and the section through the occupied station.
use super::{
    Batch, ChunkGeometry, FLOOR, ImportedFixture, Lod, PAVEMENT_HEIGHT, Surface, ViewAssets, color,
    ground, surfaces::SurfaceBatches, unit, visual_sample,
};
use crate::{CAMERA_OFFSET, Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    Sandbox, WorldSource,
    subway_lift::{LiftAction, LiftPhase},
};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{SubwayFixture, SubwayFixtureKind, SubwayStation, SubwaySurface},
    storeys::{FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

#[derive(Default)]
pub(crate) struct View {
    sections: BTreeMap<Point, (Section, Entity)>,
    car: Option<(Point, CarView)>,
    hidden_surface: bool,
    sunlight: Option<f32>,
}

#[derive(Component)]
pub struct StreetSun;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Section {
    seed: u64,
    station: Point,
    level: i8,
    eye: [i32; 2],
    transfer_forecourt: bool,
}

const PLATFORM_HEIGHT: f32 = 0.82;
const ROOM_HEIGHT: f32 = 3.45;
const WALL: [f32; 3] = [0.77, 0.80, 0.76];
const ENAMEL: [f32; 3] = [0.22, 0.43, 0.41];
const JOINT: [f32; 3] = [0.56, 0.61, 0.58];
const GRAPHITE: [f32; 3] = [0.145, 0.186, 0.187];
const LOCAL_DIRECTIONS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

fn along([x, z]: [i32; 2]) -> Vec3 {
    Vec3::new(x as f32, 0., z as f32)
}

fn moved(p: Point, [x, z]: [i32; 2]) -> Point {
    Point::new(p.x + x, p.y + z)
}

fn rotation(heading: [i32; 2]) -> Quat {
    let [x, z] = heading;
    Quat::from_rotation_y((-(x as f32)).atan2(-(z as f32)))
}

pub(crate) fn elevation(world: &Sandbox) -> Option<f32> {
    if let Some(pose) = world.riding_train().and_then(|id| world.train_pose(id)) {
        return Some(pose.elevation_metres + FLOOR);
    }
    let station = world.active_subway_station()?;
    world
        .subway_lift_rider()
        .and_then(|id| world.subway_lift_status(id))
        .map(|lift| lift.elevation_metres + FLOOR)
        .or_else(|| station.elevation(world.player_level()).map(|y| y + FLOOR))
}

fn section_level(world: &Sandbox) -> Option<i8> {
    if world.vehicle_cutaway_target() == Some(sandbox_world::VehicleCutawayKind::Subway) {
        return Some(super::rail::view_line_level(world).unwrap_or(-2));
    }
    if world.riding_train().is_some() {
        return Some(world.player_level());
    }
    let station = world.active_subway_station()?;
    if let Some(status) = world
        .subway_lift_rider()
        .and_then(|id| world.subway_lift_status(id))
    {
        let y = status.elevation_metres;
        if y < -0.45 {
            return [-1, -2].into_iter().min_by(|&a, &b| {
                let distance = |level| (station.elevation(level).unwrap_or_default() - y).abs();
                distance(a).total_cmp(&distance(b))
            });
        }
        return None;
    }
    (world.player_level() < 0).then_some(world.player_level())
}

pub(crate) fn below_street(world: &Sandbox) -> bool {
    section_level(world).is_some()
}

pub(crate) fn nearby(world: &Sandbox) -> bool {
    world.nearby_subway_lift().is_some()
}

pub(crate) fn step_surface(world: &Sandbox) -> Option<&'static str> {
    let station = world.active_subway_station()?;
    let role = station.surface(StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    })?;
    Some(match role {
        SubwaySurface::Unpaid | SubwaySurface::Paid => "Ceramic",
        _ => "Concrete",
    })
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if let Some(status) = world
        .subway_lift_rider()
        .and_then(|id| world.subway_lift_status(id))
    {
        return Some(match status.destination {
            Some(level) => format!("Station lift   /   Travelling to {}", level_name(level)),
            None => format!(
                "{}   /   0 Street   1 Concourse   2 Platform   E exits",
                level_name(status.floor),
            ),
        });
    }
    if nearby(world) {
        return Some("Station lift   /   E calls or boards".into());
    }
    let station = world.active_subway_station()?;
    let level = world.player_level();
    let at = StoreyPosition {
        point: world.player(),
        level,
    };
    let stairs = station.building.resolved_storeys.as_ref()?.stairs.iter();
    for flight in stairs {
        if at == flight.upper {
            return Some(format!("{}   /   Page Down uses stairs", level_name(level)));
        }
        if at == flight.lower {
            return Some(format!("{}   /   Page Up uses stairs", level_name(level)));
        }
    }
    Some(level_name(level).into())
}

pub(crate) fn level_name(level: i8) -> &'static str {
    match level {
        0 => "Street entrance",
        -1 => "Mezzanine",
        -2 => "Subway platform",
        _ => "Subway station",
    }
}

pub(crate) fn interact(expedition: &mut Expedition) -> bool {
    let Some(station) = expedition.world.nearby_subway_lift() else {
        return false;
    };
    let ready = expedition
        .world
        .subway_lift_status(station)
        .is_some_and(|status| {
            status.floor == expedition.world.player_level() && status.phase == LiftPhase::Open
        });
    operate(
        expedition,
        if ready {
            LiftAction::Board
        } else {
            LiftAction::Call
        },
    );
    true
}

pub(crate) fn operate(expedition: &mut Expedition, action: LiftAction) -> bool {
    if expedition.stair_motion.is_some() || !expedition.world.operate_subway_lift(action) {
        expedition.status = match action {
            LiftAction::Call => "Stand at the lift call button.",
            LiftAction::Board => "Wait for the lift to open.",
            LiftAction::Select(_) => "Choose a served floor while the car is docked.",
            LiftAction::Exit => "Wait for the lift to open onto a clear landing.",
        }
        .into();
        return false;
    }
    expedition.path.clear();
    expedition.camera_focus = None;
    expedition.status = match action {
        LiftAction::Call => "Lift called.".into(),
        LiftAction::Board => "Boarded the station lift.".into(),
        LiftAction::Select(level) => format!("Lift moving to {}.", level_name(level)),
        LiftAction::Exit => "Left the station lift.".into(),
    };
    if matches!(action, LiftAction::Board | LiftAction::Exit) {
        sound(expedition, Cue::Metal(matches!(action, LiftAction::Board)));
    }
    true
}

fn fixture_path(kind: SubwayFixtureKind, level: i8) -> &'static str {
    match kind {
        SubwayFixtureKind::Entrance | SubwayFixtureKind::Exit => {
            "kits/models/transit173-headhouse.glb"
        }
        SubwayFixtureKind::StreetSign => "kits/models/transit173-marker.glb",
        SubwayFixtureKind::TicketMachine => "kits/models/transit173-ticket-bank.glb",
        SubwayFixtureKind::Validator => "kits/models/transit173-validator.glb",
        SubwayFixtureKind::Bench => "kits/models/transit173-bench.glb",
        SubwayFixtureKind::PlatformSign if level == -1 => {
            "kits/models/transit173-concourse-sign.glb"
        }
        SubwayFixtureKind::PlatformSign => "kits/models/transit173-platform-sign.glb",
    }
}

fn fixture_pose(fixture: &SubwayFixture, origin: Point, y: f32) -> Transform {
    Transform::from_translation(ground(fixture.at.point) - ground(origin) + Vec3::Y * y)
        .with_rotation(rotation(fixture.facing))
}

fn grade_fixture_pose(
    fixture: &SubwayFixture,
    station: &SubwayStation,
    origin: Point,
) -> Transform {
    let mut pose = fixture_pose(fixture, origin, PAVEMENT_HEIGHT);
    if fixture.kind == SubwayFixtureKind::Entrance && fixture.at.point == station.id {
        let [x, z] = station.platform_axis;
        let [in_x, in_z] = station.inward;
        let outer_guard = StoreyPosition {
            point: Point::new(station.id.x - x + 2 * in_x, station.id.y - z + 2 * in_z),
            level: 0,
        };
        if station.surface(outer_guard).is_none() {
            // Keep the glazed wall and handrail inside the two retained cells.
            // The canopy's outer edge clears the adjacent public sidewalk.
            pose.translation += along(station.platform_axis) * 0.5;
            pose.scale.x = 0.66;
        }
    }
    pose
}

pub(super) fn draw_grade(
    geom: &mut ChunkGeometry,
    station: &SubwayStation,
    role: SubwaySurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    if !matches!(role, SubwaySurface::Shaft | SubwaySurface::StairOpening) {
        let pavement = if geom.habitat_trees {
            geom.ground_surfaces.with(Surface::FrontageBroomConcrete)
        } else {
            &mut geom.ground
        };
        pavement.horizontal(at, Vec2::ONE, color([0.72, 0.75, 0.70], 1.));
    }
    if lod != Lod::Far {
        if let Some(storeys) = station.building.resolved_storeys.as_ref() {
            for &flight in storeys
                .stairs
                .iter()
                .filter(|flight| flight.upper.level == 0 && flight.upper.point == point)
            {
                stairs(&mut geom.decor, station, flight, origin);
            }
        }
        if let Some(stop) = station.lift.stop(0).filter(|stop| stop.cab.point == point) {
            lift_frame(&mut geom.decor, at, stop);
        }
        for fixture in station
            .fixtures
            .iter()
            .filter(|f| f.at.point == point && f.at.level == 0)
        {
            geom.outdoor_imports.push(ImportedFixture {
                path: fixture_path(fixture.kind, 0),
                pose: grade_fixture_pose(fixture, station, origin),
            });
        }
    }
}

fn spawn_model(
    commands: &mut Commands,
    server: &AssetServer,
    parent: Entity,
    path: &'static str,
    pose: Transform,
) {
    commands.spawn((
        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
        pose,
        ChildOf(parent),
    ));
}

fn root(commands: &mut Commands, at: Vec3) -> Entity {
    commands
        .spawn((Transform::from_translation(at), Visibility::Inherited))
        .id()
}

fn spawn_batch(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    batch: Batch,
) {
    if !batch.indices.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(batch.into_mesh())),
            MeshMaterial3d(assets.material.clone()),
            ChildOf(parent),
        ));
    }
}

fn floor_finish(
    at: Vec3,
    role: SubwaySurface,
    point: Point,
    materials: &mut SurfaceBatches,
    trim: &mut Batch,
) {
    let (material, rgb) = match role {
        SubwaySurface::Platform | SubwaySurface::Tactile => {
            (Surface::FarmConcrete, [0.67, 0.69, 0.65])
        }
        SubwaySurface::Paid => (Surface::BankAggregate, [0.78, 0.78, 0.71]),
        _ => (Surface::Terrazzo, [0.76, 0.73, 0.64]),
    };
    let tone = 0.93 + unit(visual_sample(4351, point)) * 0.12;
    materials
        .with(material)
        .horizontal(at, Vec2::ONE, color(rgb, tone));
    for (offset, size) in [
        (Vec3::X * 0.485, Vec2::new(0.018, 1.)),
        (Vec3::Z * 0.485, Vec2::new(1., 0.018)),
    ] {
        trim.horizontal(at + offset + Vec3::Y * 0.004, size, color(rgb, 0.70));
    }
}

fn transfer_floor_trim(
    station: &SubwayStation,
    address: StoreyPosition,
    role: SubwaySurface,
    at: Vec3,
    trim: &mut Batch,
) {
    use SubwaySurface::{Guard, Paid, Platform, Unpaid};
    let (adjacent, tint) = match role {
        Paid => (Unpaid, [0.61, 0.51, 0.29]),
        Platform => (Guard, [0.18, 0.35, 0.33]),
        _ => return,
    };
    for facing in LOCAL_DIRECTIONS {
        if station.surface(StoreyPosition {
            point: moved(address.point, facing),
            ..address
        }) != Some(adjacent)
        {
            continue;
        }
        let across = along(facing);
        let size = if facing[0] == 0 {
            Vec2::new(0.96, 0.065)
        } else {
            Vec2::new(0.065, 0.96)
        };
        trim.horizontal(at + across * 0.39 + Vec3::Y * 0.008, size, color(tint, 1.));
    }
}

fn tiled_wall(
    at: Vec3,
    direction: [i32; 2],
    height: f32,
    material: &mut SurfaceBatches,
    trim: &mut Batch,
) {
    let side = along(direction);
    let turn = rotation(direction);
    let front = at + side * 0.044;
    material.with(Surface::WashableWardPaint).oriented_box(
        at + Vec3::Y * height * 0.5,
        Vec3::new(1.002, height, 0.087),
        turn,
        color(WALL, 1.),
    );
    trim.surface_oriented_box(
        front + Vec3::Y * 0.095,
        Vec3::new(1.002, 0.19, 0.028),
        turn,
        color(GRAPHITE, 1.),
     Surface::Terrazzo,);
    if height > 1. {
        let across = along([-direction[1], direction[0]]);
        let mut y = 0.34;
        while y < height - 0.20 {
            trim.surface_oriented_box(
                front + Vec3::Y * y,
                Vec3::new(1.002, 0.010, 0.011),
                turn,
                color(JOINT, 1.),
             Surface::Terrazzo,);
            for offset in [-0.25, 0.25] {
                let seam = front + Vec3::Y * (y + 0.13) + across * offset;
                trim.surface_oriented_box(seam, Vec3::new(0.009, 0.26, 0.012), turn, color(JOINT, 1.), Surface::Terrazzo);
            }
            y += 0.26;
        }
        trim.surface_oriented_box(
            front + Vec3::Y * 1.36,
            Vec3::new(1.002, 0.19, 0.028),
            turn,
            color(ENAMEL, 1.),
         Surface::Terrazzo,);
    }
    trim.surface_oriented_box(
        front + Vec3::Y * height,
        Vec3::new(1.002, 0.04, 0.11),
        turn,
        color(GRAPHITE, 1.),
     Surface::Terrazzo,);
}

fn stairs(batch: &mut Batch, station: &SubwayStation, flight: StairFlight, origin: Point) {
    let start = ground(flight.lower.point) - ground(origin);
    let end = ground(flight.upper.point) - ground(origin);
    let low = station.elevation(flight.lower.level).unwrap_or_default() + FLOOR;
    let high = station.elevation(flight.upper.level).unwrap_or_default() + FLOOR;
    let run = end - start;
    let heading = run.normalize_or_zero();
    let right = Vec3::new(heading.z, 0., -heading.x);
    let length = run.length();
    if length < 0.9 {
        return;
    }
    let count = ((high - low) / 0.22).ceil() as usize;
    let tread = length / count as f32;
    let rise = (high - low) / count as f32;
    let face = Quat::from_rotation_y(heading.x.atan2(heading.z));
    for i in 0..count {
        let at = start + heading * (i as f32 + 0.5) * tread;
        let y = low + (i + 1) as f32 * rise;
        batch.surface_oriented_box(
            at + Vec3::Y * (y - rise * 0.5),
            Vec3::new(0.94, rise, tread + 0.009),
            face,
            color(WALL, 0.95),
         Surface::UpperLimewash,);
        batch.surface_oriented_box(
            at + Vec3::Y * (y + 0.006) - heading * (tread * 0.33),
            Vec3::new(0.93, 0.013, tread * 0.25),
            face,
            color(ENAMEL, 0.73),
         Surface::Terrazzo,);
        for side in [-1., 1.] {
            if i % 2 == 0 || i == count - 1 {
                batch.surface_box(
                    at + right * 0.45 * side + Vec3::Y * (y + 0.41),
                    Vec3::new(0.036, 0.84, 0.036),
                    color(GRAPHITE, 1.),
                 Surface::Terrazzo,);
            }
        }
    }
    let pitch = run + Vec3::Y * (high - low);
    let pitch_dir = pitch.normalize();
    let slope_angle = -(high - low).atan2(length);
    let frame = face * Quat::from_rotation_x(slope_angle);
    let diag_len = pitch.length() + 0.16;
    let mid_xz = start.lerp(end, 0.5);
    let mid_y = (low + high) * 0.5;
    // Solid underside soffit slab so steps read as an anchored concrete flight rather than floating blocks.
    batch.surface_oriented_box(
        mid_xz + Vec3::Y * (mid_y - rise * 0.65),
        Vec3::new(0.96, 0.16, diag_len),
        frame,
        color(WALL, 0.72),
     Surface::UpperLimewash,);
    let _ = pitch_dir;
    for side in [-1., 1.] {
        let edge = mid_xz + right * side * 0.46;
        // Closed side carriage stringer beam.
        batch.surface_oriented_box(
            edge + Vec3::Y * (mid_y - 0.02),
            Vec3::new(0.075, 0.34, diag_len),
            frame,
            color(GRAPHITE, 0.92),
         Surface::Terrazzo,);
        // Intermediate guard rail.
        batch.surface_oriented_box(
            edge + Vec3::Y * (mid_y + 0.45),
            Vec3::new(0.028, 0.028, diag_len),
            frame,
            color(GRAPHITE, 1.),
         Surface::Terrazzo,);
        // Top enamel handrail.
        batch.surface_oriented_box(
            edge + Vec3::Y * (mid_y + 0.84),
            Vec3::new(0.056, 0.056, diag_len),
            frame,
            color(ENAMEL, 1.),
         Surface::Terrazzo,);
    }
}

fn dress_section(
    (commands, server, meshes, assets): (
        &mut Commands,
        &AssetServer,
        &mut Assets<Mesh>,
        &ViewAssets,
    ),
    station: &SubwayStation,
    floor: &FloorPlan,
    section: Section,
    origin: Point,
) -> Entity {
    let parent = root(commands, ground(station.id) - ground(origin));
    let datum = station.elevation(floor.level).unwrap_or_default() + FLOOR;
    let axis = station.platform_axis;
    let mut finishes = SurfaceBatches::default();
    let mut trim = Batch::default();
    let mut lights = Vec::new();
    for cell in &floor.cells {
        let point = cell.point;
        let address = StoreyPosition {
            point,
            level: floor.level,
        };
        let Some(role) = station.surface(address) else {
            continue;
        };
        let at = ground(point) - ground(station.id) + Vec3::Y * datum;
        if !matches!(
            role,
            SubwaySurface::Guard | SubwaySurface::Shaft | SubwaySurface::StairOpening
        ) {
            for direction in LOCAL_DIRECTIONS {
                let parallel_track = role == SubwaySurface::Track
                    && (direction == axis || direction == axis.map(|component| -component));
                if parallel_track || floor.cell(moved(point, direction)).is_some() {
                    continue;
                }
                let [x, z] = direction;
                let toward_room = [-x, -z];
                let tall = x * section.eye[0] + z * section.eye[1] < 0;
                let trough = if role == SubwaySurface::Track {
                    PLATFORM_HEIGHT
                } else {
                    0.
                };
                let wall = at + along(direction) * 0.46 - Vec3::Y * trough;
                let height = (if tall { ROOM_HEIGHT } else { 0.40 }) + trough;
                tiled_wall(wall, toward_room, height, &mut finishes, &mut trim);
                if tall && (if x == 0 { point.x } else { point.y }).rem_euclid(6) == 0 {
                    lights.push((
                        wall + along(toward_room) * 0.11 + Vec3::Y * trough,
                        toward_room,
                    ));
                }
            }
        }
        match role {
            SubwaySurface::Shaft | SubwaySurface::StairOpening => continue,
            SubwaySurface::Track => {
                let bed = at - Vec3::Y * PLATFORM_HEIGHT;
                finishes.with(Surface::Gravel).horizontal(
                    bed - Vec3::Y * 0.006,
                    Vec2::ONE,
                    color([0.38, 0.39, 0.37], 0.8),
                );
                if station.track.contains(&point) {
                    spawn_model(
                        commands,
                        server,
                        parent,
                        "kits/models/transit173-track.glb",
                        Transform::from_translation(bed).with_rotation(rotation(axis)),
                    );
                }
            }
            SubwaySurface::Guard => {
                for direction in LOCAL_DIRECTIONS {
                    let other = moved(point, direction);
                    if !floor
                        .cell(other)
                        .is_some_and(|kind| kind != FloorCellKind::Wall)
                    {
                        continue;
                    }
                    let [x, z] = direction;
                    let tall = x * section.eye[0] + z * section.eye[1] > 0;
                    let wall = at + along(direction) * 0.463;
                    tiled_wall(
                        wall,
                        direction,
                        if tall { ROOM_HEIGHT } else { 0.48 },
                        &mut finishes,
                        &mut trim,
                    );
                    if tall && (if x == 0 { point.x } else { point.y }).rem_euclid(6) == 0 {
                        lights.push((wall + along(direction) * 0.11, direction));
                    }
                }
            }
            _ => {
                if cell.kind == FloorCellKind::Opening {
                    continue;
                }
                floor_finish(at, role, point, &mut finishes, &mut trim);
                if section.transfer_forecourt {
                    transfer_floor_trim(station, address, role, at, &mut trim);
                }
                if role == SubwaySurface::Tactile {
                    let lateral = LOCAL_DIRECTIONS
                        .into_iter()
                        .find(|&direction| {
                            station.surface(StoreyPosition {
                                point: moved(point, direction),
                                ..address
                            }) == Some(SubwaySurface::Track)
                        })
                        .map_or(Vec3::ZERO, |direction| along(direction) * 0.25);
                    spawn_model(
                        commands,
                        server,
                        parent,
                        "kits/models/transit173-tactile.glb",
                        Transform::from_translation(at + lateral + Vec3::Y * 0.01)
                            .with_rotation(rotation(axis)),
                    );
                }
            }
        }
    }
    if let Some(storeys) = station.building.resolved_storeys.as_ref() {
        for &flight in &storeys.stairs {
            if flight.lower.level == floor.level || flight.upper.level == floor.level {
                stairs(&mut trim, station, flight, station.id);
            }
        }
    }
    for fixture in station
        .fixtures
        .iter()
        .filter(|f| f.at.level == floor.level)
    {
        let mut pose = fixture_pose(fixture, station.id, datum);
        if fixture.kind == SubwayFixtureKind::PlatformSign {
            let facing = along(fixture.facing);
            if floor.level == -2 {
                pose.translation -= facing * 0.405;
            }
            let backing = pose.translation - facing * 0.025;
            let post = rotation(fixture.facing);
            trim.surface_oriented_box(
                backing + Vec3::Y * 1.78,
                Vec3::new(2.01, 0.41, 0.11),
                post,
                color(GRAPHITE, 1.),
             Surface::Terrazzo,);
            if floor.level == -1 {
                let right = along([fixture.facing[1], -fixture.facing[0]]);
                let ceiling_y = ROOM_HEIGHT + 0.10;
                let ceiling = backing + Vec3::Y * ceiling_y;
                trim.surface_oriented_box(
                    ceiling,
                    Vec3::new(2.24, 0.11, 0.28),
                    post,
                    color(WALL, 0.86),
                 Surface::UpperLimewash,);
                let rod_h = (ceiling_y - 1.985).max(0.2);
                for side in [-1., 1.] {
                    trim.surface_box(
                        ceiling + right * side * 0.77 - Vec3::Y * (rod_h * 0.5),
                        Vec3::new(0.04, rod_h, 0.04),
                        color(GRAPHITE, 1.),
                     Surface::Terrazzo,);
                }
            }
        }
        let path = if section.transfer_forecourt && fixture.kind == SubwayFixtureKind::Bench {
            pose.translation += along(station.platform_axis) * 0.5;
            super::subway_transfer::BENCH_ASSET
        } else {
            fixture_path(fixture.kind, floor.level)
        };
        spawn_model(commands, server, parent, path, pose);
    }
    if let Some(stop) = station.lift.stop(floor.level) {
        let at = ground(stop.cab.point) - ground(station.id) + Vec3::Y * datum;
        lift_frame(&mut trim, at, stop);
    }
    for (idx, (position, toward)) in lights.into_iter().enumerate() {
        let lamp = position + Vec3::Y * (ROOM_HEIGHT - 0.21);
        trim.surface_oriented_box(
            lamp,
            Vec3::new(0.82, 0.092, 0.09),
            rotation(toward),
            color([1., 0.94, 0.73], 1.),
         Surface::Terrazzo,);
        let light_pos = lamp + along(toward) * 0.38 - Vec3::Y * 0.25;
        commands.spawn((
            PointLight {
                color: Color::srgb(1., 0.94, 0.82),
                intensity: 34_000.,
                range: 6.2,
                shadow_maps_enabled: idx < 4,
                contact_shadows_enabled: true,
                ..default()
            },
            Transform::from_translation(light_pos),
            ChildOf(parent),
        ));
        commands.spawn((
            bevy::light::RectLight {
                color: Color::srgb(0.95, 0.97, 1.0),
                intensity: 52_000.,
                range: 6.8,
                width: 0.86,
                height: 0.16,
            },
            Transform::from_translation(lamp - Vec3::Y * 0.06).looking_at(lamp - Vec3::Y, Vec3::Z),
            ChildOf(parent),
        ));
    }
    finishes.spawn(commands, meshes, assets, parent, station.id, |_, _, _| {});
    spawn_batch(commands, meshes, assets, parent, trim);
    parent
}

fn lift_frame(batch: &mut Batch, center: Vec3, stop: worldgen::regional::SubwayLiftStop) {
    let outward = [
        stop.landing.point.x - stop.cab.point.x,
        stop.landing.point.y - stop.cab.point.y,
    ];
    let across = [outward[1], -outward[0]];
    let face = rotation(outward);
    let front = center + along(outward) * 0.61;
    for side in [-1., 1.] {
        let jamb = front + along(across) * side * 0.57 + Vec3::Y * 1.06;
        batch.surface_oriented_box(jamb, Vec3::new(0.09, 2.12, 0.11), face, color(GRAPHITE, 1.), Surface::Terrazzo);
    }
    batch.surface_oriented_box(
        front + Vec3::Y * 2.12,
        Vec3::new(1.22, 0.14, 0.12),
        face,
        color(GRAPHITE, 1.),
     Surface::Terrazzo,);
    batch.surface_oriented_box(
        front + Vec3::Y * 2.12 + along(outward) * 0.065,
        Vec3::new(0.31, 0.065, 0.024),
        face,
        color([0.76, 0.89, 0.72], 1.),
     Surface::Terrazzo,);
    batch.surface_oriented_box(
        front + Vec3::Y * 0.008,
        Vec3::new(1.18, 0.016, 0.18),
        face,
        color([0.49, 0.55, 0.53], 1.),
     Surface::Terrazzo,);
    let control = front + along(across) * -0.63 + along(outward) * 0.075 + Vec3::Y;
    batch.surface_oriented_box(
        control,
        Vec3::new(0.14, 0.27, 0.057),
        face,
        color([0.55, 0.62, 0.61], 1.),
     Surface::Terrazzo,);
    batch.surface_oriented_box(
        control + along(outward) * 0.031,
        Vec3::new(0.046, 0.045, 0.012),
        face,
        color([0.84, 0.81, 0.68], 1.),
     Surface::Terrazzo,);
}

struct CarView {
    body: Entity,
    leaves: [Entity; 2],
    previous: Option<(i8, LiftPhase)>,
}

impl CarView {
    fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &ViewAssets) -> Self {
        let body = root(commands, Vec3::ZERO);
        let mut cab = Batch::default();
        cab.surface_box(
            Vec3::new(0., -0.065, 0.),
            Vec3::new(1.16, 0.13, 1.14),
            color(GRAPHITE, 1.),
         Surface::Terrazzo,);
        cab.surface_box(
            Vec3::new(0., 0.93, 0.56),
            Vec3::new(1.15, 1.86, 0.046),
            color(WALL, 1.),
         Surface::UpperLimewash,);
        cab.surface_box(
            Vec3::new(0., 0.92, 0.52),
            Vec3::new(1.03, 0.05, 0.062),
            color(ENAMEL, 1.),
         Surface::Terrazzo,);
        for side in [-1., 1.] {
            cab.surface_box(
                Vec3::new(side * 0.56, 0.52, 0.),
                Vec3::new(0.07, 1.04, 1.15),
                color(WALL, 1.),
             Surface::UpperLimewash,);
            cab.surface_box(
                Vec3::new(side * 0.56, 1.15, -0.55),
                Vec3::new(0.065, 2.3, 0.065),
                color(GRAPHITE, 1.),
             Surface::Terrazzo,);
        }
        spawn_batch(commands, meshes, assets, body, cab);
        let leaves = [-1., 1.].map(|side| {
            let entity = commands
                .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(body)))
                .id();
            let mut leaf = Batch::default();
            leaf.surface_box(
                Vec3::new(0., 0.65, 0.),
                Vec3::new(0.48, 1.30, 0.048),
                color([0.48, 0.55, 0.55], 1.),
             Surface::Terrazzo,);
            leaf.surface_box(
                Vec3::new(side * 0.22, 0.65, -0.025),
                Vec3::new(0.025, 1.30, 0.018),
                color(GRAPHITE, 1.),
             Surface::Terrazzo,);
            spawn_batch(commands, meshes, assets, entity, leaf);
            entity
        });
        Self {
            body,
            leaves,
            previous: None,
        }
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sunlight: Query<&mut DirectionalLight, With<StreetSun>>,
    expedition: Res<Expedition>,
    mut sound_cues: MessageWriter<crate::SoundCueMessage>,
    mut view: Local<View>,
) {
    let world = &expedition.world;
    let level = section_level(world);
    let hide = level.is_some();
    if view.hidden_surface != hide {
        view.hidden_surface = hide;
        if let Ok(mut sun) = sunlight.single_mut() {
            if hide {
                view.sunlight = Some(sun.illuminance);
                sun.illuminance = 270.;
            } else if let Some(value) = view.sunlight.take() {
                sun.illuminance = value;
            }
        }
        for chunk in expedition.views.values() {
            commands.entity(chunk.entity).insert(if hide {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
    let station = world
        .active_subway_station()
        .or_else(|| {
            super::rail::visible_platforms(world).min_by_key(|site| {
                world.player().x.abs_diff(site.id.x) + world.player().y.abs_diff(site.id.y)
            })
        })
        .or_else(|| {
            let WorldSource::Region(region) = world.worldgen() else {
                return None;
            };
            region.subway_stations().find(|station| {
                station.id.x.abs_diff(world.player().x) + station.id.y.abs_diff(world.player().y)
                    <= 17
            })
        });
    let origin = expedition.render_origin;
    let eye = expedition.view_offset().unwrap_or(CAMERA_OFFSET);
    let mut previous = std::mem::take(&mut view.sections);
    if let Some(level) = level {
        let other_platforms = super::rail::visible_platforms(world)
            .filter(|other| level == -2 && station.is_none_or(|main| other.id != main.id));
        for site in station.into_iter().chain(other_platforms) {
            let key = Section {
                seed: world.seed(),
                station: site.id,
                level,
                eye: [eye.x.signum() as i32, eye.z.signum() as i32],
                transfer_forecourt: matches!(world.worldgen(), WorldSource::Region(region) if region.subway_transfer_court(site.id).is_some()),
            };
            if let Some((same, entity)) = previous.remove(&site.id) {
                if same == key {
                    commands.entity(entity).insert(Transform::from_translation(
                        ground(site.id) - ground(origin),
                    ));
                    view.sections.insert(site.id, (key, entity));
                    continue;
                }
                commands.entity(entity).despawn();
            }
            if let Some(floor) = site
                .building
                .resolved_storeys
                .as_deref()
                .and_then(|s| s.floor(level))
            {
                let entity = dress_section(
                    (&mut commands, &server, &mut meshes, &assets),
                    site,
                    floor,
                    key,
                    origin,
                );
                view.sections.insert(site.id, (key, entity));
            }
        }
    }
    for (_, entity) in previous.into_values() {
        commands.entity(entity).despawn();
    }
    let visible_car = station.and_then(|station| {
        let status = world.subway_lift_status(station.id)?;
        let level = level.unwrap_or(0);
        (status.floor == level || status.riding || status.destination == Some(level))
            .then_some((station, status, level))
    });
    if let Some((_, car)) = view.car.take_if(|(id, _)| {
        visible_car
            .as_ref()
            .is_none_or(|(station, _, _)| station.id != *id)
    }) {
        commands.entity(car.body).despawn();
    }
    let mut cue = None;
    if let Some((station, status, level)) = visible_car
        && let Some(stop) = station.lift.stop(level)
    {
        let (_, car) = view.car.get_or_insert_with(|| {
            (
                station.id,
                CarView::spawn(&mut commands, &mut meshes, &assets),
            )
        });
        let outward = [
            stop.landing.point.x - stop.cab.point.x,
            stop.landing.point.y - stop.cab.point.y,
        ];
        let place =
            ground(stop.cab.point) - ground(origin) + Vec3::Y * (status.elevation_metres + FLOOR);
        commands
            .entity(car.body)
            .insert(Transform::from_translation(place).with_rotation(rotation(outward)));
        let open = status.phase == LiftPhase::Open;
        for (leaf, side) in car.leaves.into_iter().zip([-1., 1.]) {
            let x = side * if open { 0.71 } else { 0.24 };
            commands.entity(leaf).insert((
                Transform::from_xyz(x, 0., -0.556),
                if open {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
            ));
        }
        let prior = car.previous.replace((status.floor, status.phase));
        if prior.is_some_and(|(_, phase)| phase != status.phase)
            && (status.riding
                || world.player().x.abs_diff(stop.landing.point.x)
                    + world.player().y.abs_diff(stop.landing.point.y)
                    <= 6)
        {
            cue = match status.phase {
                LiftPhase::Open => Some(Cue::Open),
                LiftPhase::Moving => Some(Cue::Close),
                LiftPhase::Closed => None,
            };
        }
    }
    if let Some(cue) = cue {
        sound_cues.write(crate::SoundCueMessage(cue));
    }
}
