//! Vehicle, tunnel and boarding projections driven by the signed subway service.
use super::{Batch, FLOOR, Surface, ViewAssets, color, ground, surfaces::SurfaceBatches};
use crate::{CAMERA_OFFSET, Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{Sandbox, TrainAction, TrainPose, WORLD_TICK, WorldSource};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{RegionalWorld, SubwayRailLine, SubwayStation},
};

const CAR: &str = "kits/models/transit174-railcar.glb";
const ROOF: &str = "kits/models/transit174-railroof.glb";
const LEAF: &str = "kits/models/transit174-railleaf.glb";
const OPERATOR: &str = "kits/models/transit174-railoperator.glb";
const TRACK_SECTION: usize = 12;
const TRACK_VIEW: u32 = 48;
const TRACK_DEPTH: f32 = 0.82;
const RAIL_HEIGHT: f32 = 0.2105;
const TRACK_GAUGE: f32 = 1.435;
const RAIL_HEAD_WIDTH: f32 = 0.075;
const CAR_FLOOR: f32 = 0.62;

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    Some(region)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn heading([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

fn view_line(world: &Sandbox) -> Option<&SubwayRailLine> {
    let region = region(world)?;
    if let Some(id) = world.riding_train() {
        return region.subway_rail_line(id);
    }
    if world.inspect_vehicle_cutaway() == Some(sandbox_world::VehicleCutawayKind::Subway) {
        let player = world.player();
        return region.subway_rail_lines().min_by_key(|line| {
            let d = line
                .stops
                .iter()
                .map(|s| distance(player, s.station))
                .min()
                .unwrap_or(u32::MAX);
            (d, line.id)
        });
    }
    let station = world.active_subway_station()?;
    region.subway_rail_lines().find(|line| {
        world.player_level() == line.level() && line.stops.iter().any(|s| s.station == station.id)
    })
}

pub(super) fn view_line_level(world: &Sandbox) -> Option<i8> {
    view_line(world).map(|line| line.level())
}

pub(super) fn visible_platforms(world: &Sandbox) -> impl Iterator<Item = &SubwayStation> {
    region(world)
        .zip(view_line(world))
        .into_iter()
        .flat_map(|(region, line)| {
            line.stops
                .iter()
                .filter_map(move |s| region.subway_station(s.station))
        })
        .filter(|station| {
            station
                .track
                .iter()
                .any(|&p| distance(world.player(), p) <= TRACK_VIEW)
        })
}

fn platform_height(elevation: f32) -> f32 {
    elevation + FLOOR
}

fn body_pose(pose: &TrainPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    let y = platform_height(pose.elevation_metres) - TRACK_DEPTH + RAIL_HEIGHT;
    Transform::from_xyz(x - origin.x as f32, y, z - origin.y as f32)
        .with_rotation(heading(pose.forward))
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let line_id = world.riding_train().or_else(|| {
        (world.inspect_vehicle_cutaway() == Some(sandbox_world::VehicleCutawayKind::Subway))
            .then(|| view_line(world).map(|l| l.id))
            .flatten()
    })?;
    let pose = world.train_pose(line_id)?;
    // Seat the rider cleanly on a far-side longitudinal bench clear of the doorway aisle and near light strip.
    Some(body_pose(&pose, origin).transform_point(Vec3::new(0.84, CAR_FLOOR + 0.04, -2.46)))
}

pub(crate) fn rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let line_id = world.riding_train().or_else(|| {
        (world.inspect_vehicle_cutaway() == Some(sandbox_world::VehicleCutawayKind::Subway))
            .then(|| view_line(world).map(|l| l.id))
            .flatten()
    })?;
    Some(world.train_pose(line_id)?.forward)
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<TrainAction> {
    if expedition.stair_motion.is_some() || expedition.door_transfer.is_some() {
        return None;
    }
    let world = &mut expedition.world;
    let from = world.player();
    let initial = world.riding_train();
    let (id, action) = if let Some(id) = initial {
        (id, world.alight_train())
    } else {
        let (id, _) = world.nearby_train()?;
        (id, world.board_train(id))
    };
    expedition.status = match action {
        TrainAction::Boarded => "Boarded the subway shuttle.",
        TrainAction::Alighted => "Stepped onto the signed platform.",
        TrainAction::NotAtStop => "Stand at the train boarding marker.",
        TrainAction::DoorsClosed => "Wait for the train to berth and open its doors.",
        TrainAction::Full => "The train is full. Wait for the next trip.",
        TrainAction::PlatformOccupied => "Wait for the platform to clear.",
        TrainAction::AlreadyRiding => "Already aboard the train.",
        TrainAction::NotRiding => "Stand at the train boarding marker.",
    }
    .into();
    if matches!(action, TrainAction::Boarded | TrainAction::Alighted) {
        expedition.path.clear();
        expedition.camera_focus = None;
        if let Some(pose) = world.train_pose(id) {
            let boarding = if initial.is_some() {
                world.player()
            } else {
                from
            };
            let curb = ground(boarding) + Vec3::Y * platform_height(pose.elevation_metres);
            let aisle =
                body_pose(&pose, Point::new(0, 0)).transform_point(Vec3::new(0., CAR_FLOOR, 0.15));
            let (from, to) = if initial.is_some() {
                (aisle, curb)
            } else {
                (curb, aisle)
            };
            expedition.door_transfer = Some(super::transit::DoorTransfer::new(from, to));
        }
        sound(
            expedition,
            crate::footfall_audio::Surface::Metal.step(initial.is_none()),
        );
    }
    Some(action)
}

fn label(index: usize) -> &'static str {
    if index == 0 {
        "Prairie Junction"
    } else {
        "Market Street"
    }
}

fn eta(world: &Sandbox, ticks: u64) -> u64 {
    ((ticks as f32 - world.tick_fraction()).max(0.) * WORLD_TICK.as_secs_f32()).ceil() as u64
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let line = view_line(world)?;
    let pose = world.train_pose(line.id)?;
    if world.riding_train().is_some() {
        let name = label(pose.next_stop);
        return Some(if let Some(index) = world.train_exit_stop() {
            if world.can_alight_train() {
                format!("{}   /   E exits to platform", label(index))
            } else {
                format!("{}   /   Boarding area occupied", label(index))
            }
        } else {
            format!(
                "Subway shuttle   /   {name} in {} s",
                eta(world, pose.ticks_until_stop)
            )
        });
    }
    let index = line
        .stops
        .iter()
        .position(|stop| distance(stop.boarding.point, world.player()) <= 4)?;
    let ticks = world.train_arrival_ticks(line.id, index)?;
    let destination = label(1 - index);
    Some(if ticks > 0 {
        format!(
            "{} platform   /   {destination} in {} s",
            label(index),
            eta(world, ticks)
        )
    } else if pose.passengers >= pose.capacity {
        "Train full   /   Wait for the next trip".into()
    } else if line.stops[index].boarding.point == world.player() {
        format!("E boards toward {destination}")
    } else {
        format!(
            "{} platform   /   Step onto the boarding marker",
            label(index)
        )
    })
}

fn model(
    commands: &mut Commands,
    server: &AssetServer,
    root: Entity,
    path: &'static str,
) -> Entity {
    commands
        .spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(root),
        ))
        .id()
}

#[derive(Default)]
pub(crate) struct Scene {
    train: Option<Vehicle>,
    tunnel: BTreeMap<usize, Entity>,
    layout: Option<(u64, Point, [i32; 2])>,
}

struct Vehicle {
    root: Entity,
    roof: Entity,
    operator: Entity,
    doors: [[Entity; 2]; 2],
    door_stop: Option<usize>,
    berth: Option<usize>,
    last_roll: Option<u64>,
}

impl Vehicle {
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        pose: &TrainPose,
        origin: Point,
    ) -> Self {
        let root = commands
            .spawn((body_pose(pose, origin), Visibility::Inherited))
            .id();
        model(commands, server, root, CAR);
        let roof = model(commands, server, root, ROOF);
        commands.entity(roof).insert(super::VehicleCutawayRoof(
            sandbox_world::VehicleCutawayKind::Subway,
        ));
        let operator = model(commands, server, root, OPERATOR);
        let doors = [(); 2].map(|_| [(); 2].map(|_| model(commands, server, root, LEAF)));
        for z in [-4.25, 0., 4.25] {
            commands.spawn((
                super::VehicleCutawayLight(sandbox_world::VehicleCutawayKind::Subway),
                PointLight {
                    color: Color::srgb(0.90, 0.95, 1.),
                    intensity: 3600.,
                    range: 7.5,
                    ..default()
                },
                Transform::from_xyz(0., 2.19, z),
                ChildOf(root),
            ));
        }
        Self {
            root,
            roof,
            operator,
            doors,
            berth: pose.berth,
            door_stop: pose.door_stop,
            last_roll: None,
        }
    }

    fn project(
        &mut self,
        commands: &mut Commands,
        (line, pose): (&SubwayRailLine, &TrainPose),
        origin: Point,
        rider: bool,
        listen: bool,
        tick: u64,
    ) -> [Option<Cue>; 2] {
        commands.entity(self.root).insert(body_pose(pose, origin));
        commands.entity(self.roof).insert(if rider {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        commands
            .entity(self.operator)
            .insert(if pose.next_stop == 0 {
                Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI))
            } else {
                Transform::IDENTITY
            });
        let [fx, fz] = line.forward;
        let right = [-fz, fx];
        for (side, leaves) in [-1., 1.].into_iter().zip(self.doors) {
            let active = pose.door_stop.is_some_and(|index| {
                line.stops[index].side == right.map(|axis| axis * side as i32)
            });
            let fraction = if active { pose.door_fraction } else { 0. };
            for (end, door) in [-1., 1.].into_iter().zip(leaves) {
                commands.entity(door).insert(Transform::from_xyz(
                    side * 1.251,
                    0.,
                    end * (0.342 + 0.68 * fraction),
                ));
            }
        }
        let last_stop = std::mem::replace(&mut self.door_stop, pose.door_stop);
        let last_berth = std::mem::replace(&mut self.berth, pose.berth);
        let door = if !listen {
            None
        } else if last_stop.is_none() && pose.door_stop.is_some() {
            Some(Cue::RailDoor { opening: true })
        } else if last_berth.is_some() && pose.berth.is_none() && pose.door_stop.is_some() {
            Some(Cue::RailDoor { opening: false })
        } else {
            None
        };
        let interval = tick / 2;
        let roll = if listen && pose.motion_sign != 0 && self.last_roll != Some(interval) {
            self.last_roll = Some(interval);
            Some(Cue::RailRoll)
        } else {
            None
        };
        [door, roll]
    }
}

fn emit(
    batch: Batch,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
) {
    if !batch.indices.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(batch.into_mesh())),
            MeshMaterial3d(assets.material.clone()),
            ChildOf(parent),
        ));
    }
}

fn tunnel_section(
    (commands, meshes, assets): (&mut Commands, &mut Assets<Mesh>, &ViewAssets),
    (region, line): (&RegionalWorld, &SubwayRailLine),
    section: &[Point],
    eye: [i32; 2],
    origin: Point,
) -> Entity {
    let start = section[0];
    let direction = line.forward;
    let turn = heading(direction.map(|axis| axis as f32));
    let right = turn * Vec3::X;
    let y = platform_height(line.elevation()) - TRACK_DEPTH;
    let parent = commands
        .spawn((
            Transform::from_translation(ground(start) - ground(origin)),
            Visibility::Inherited,
        ))
        .id();
    let mut stone = SurfaceBatches::default();
    let mut trim = Batch::default();
    for (segment, &tile) in section.iter().enumerate() {
        if region
            .subway_station_on(worldgen::storeys::StoreyPosition {
                point: tile,
                level: line.level(),
            })
            .is_some()
        {
            continue;
        }
        let at = ground(tile) - ground(start) + Vec3::Y * y;
        stone.with(Surface::Gravel).oriented_box(
            at - Vec3::Y * 0.045,
            Vec3::new(3., 0.085, 1.),
            turn,
            color([0.41, 0.43, 0.41], 0.78),
        );
        trim.surface_oriented_box(
            at + Vec3::Y * 0.065,
            Vec3::new(2.34, 0.13, 0.29),
            turn,
            color([0.45, 0.48, 0.47], 0.94),
            Surface::Concrete,
        );
        for side in [-1., 1.] {
            let rail = at + right * side * ((TRACK_GAUGE + RAIL_HEAD_WIDTH) * 0.5);
            trim.surface_oriented_box(
                rail + Vec3::Y * (RAIL_HEIGHT - 0.0135),
                Vec3::new(RAIL_HEAD_WIDTH, 0.027, 1.002),
                turn,
                color([0.58, 0.64, 0.63], 1.),
                Surface::Concrete,
            );
            trim.surface_oriented_box(
                rail + Vec3::Y * 0.152,
                Vec3::new(0.041, 0.068, 1.002),
                turn,
                color([0.32, 0.31, 0.30], 1.),
                Surface::Concrete,
            );
            let tall = (right.x * eye[0] as f32 + right.z * eye[1] as f32) * side < 0.;
            let height = if tall { 3.58 } else { 0.46 };
            let wall = at + right * side * 1.55;
            stone.with(Surface::ShopConcrete).oriented_box(
                wall + Vec3::Y * (height * 0.5),
                Vec3::new(0.14, height, 1.001),
                turn,
                color([0.56, 0.60, 0.56], 1.),
            );
            trim.surface_oriented_box(
                wall + Vec3::Y * (height - 0.015),
                Vec3::new(0.18, 0.036, 1.001),
                turn,
                color([0.19, 0.24, 0.23], 1.),
                Surface::Concrete,
            );
            if tall {
                trim.surface_oriented_box(
                    wall + Vec3::Y * 2.66 - right * side * 0.108,
                    Vec3::new(0.04, 0.064, 1.001),
                    turn,
                    color([0.26, 0.30, 0.29], 1.),
                    Surface::Concrete,
                );
            }
            if tall && segment % 6 == 3 {
                let lamp = wall + Vec3::Y * 2.44 - right * side * 0.145;
                trim.surface_oriented_box(
                    lamp,
                    Vec3::new(0.085, 0.11, 0.48),
                    turn,
                    color([0.96, 0.83, 0.63], 1.),
                    Surface::Concrete,
                );
                commands.spawn((
                    PointLight {
                        color: Color::srgb(1., 0.88, 0.71),
                        intensity: 5200.,
                        range: 4.4,
                        ..default()
                    },
                    Transform::from_translation(lamp - right * side * 0.30 - Vec3::Y * 0.22),
                    ChildOf(parent),
                ));
            }
        }
    }
    for stop in &line.stops {
        if section.contains(&line.lane[stop.lane_index]) {
            let at = ground(stop.boarding.point) - ground(start)
                + Vec3::Y * (platform_height(line.elevation()) + 0.022);
            let forward = turn * Vec3::NEG_Z;
            let [x, z] = stop.side;
            let outward = Vec3::new(x as f32, 0., z as f32);
            // Extend the lip at the door while leaving the fixed car envelope clear.
            trim.surface_oriented_box(
                at - outward * 0.558 - Vec3::Y * 0.045,
                Vec3::new(0.20, 0.045, 1.37),
                turn,
                color([0.87, 0.73, 0.26], 1.),
                Surface::Concrete,
            );
            for sign in [-1., 1.] {
                trim.surface_oriented_box(
                    at + forward * sign * 0.37,
                    Vec3::new(0.46, 0.005, 0.067),
                    turn,
                    color([0.94, 0.92, 0.76], 1.),
                    Surface::Concrete,
                );
            }
        }
    }
    stone.spawn(commands, meshes, assets, parent, start, |_, _, _| {});
    emit(trim, commands, meshes, assets, parent);
    parent
}

pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    expedition: Res<Expedition>,
    mut sound_cues: MessageWriter<crate::SoundCueMessage>,
    mut scene: Local<Scene>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let camera = expedition.view_offset().unwrap_or(CAMERA_OFFSET);
    let eye = [camera.x.signum() as i32, camera.z.signum() as i32];
    let line = view_line(world);
    let layout = line.map(|line| (world.seed(), line.id, eye));
    if scene.layout != layout {
        for node in std::mem::take(&mut scene.tunnel).into_values() {
            commands.entity(node).despawn();
        }
        if let Some(old) = scene.train.take() {
            commands.entity(old.root).despawn();
        }
        scene.layout = layout;
    }
    let Some((region, line)) = region(world).zip(line) else {
        return;
    };
    let subway_cutaway =
        world.vehicle_cutaway_target() == Some(sandbox_world::VehicleCutawayKind::Subway);
    let train_pose = world.train_pose(line.id);
    let focus_pt = if subway_cutaway {
        train_pose.as_ref().map_or(world.player(), |p| p.anchor)
    } else {
        world.player()
    };
    let mut previous = std::mem::take(&mut scene.tunnel);
    for (index, segment) in line.lane.chunks(TRACK_SECTION).enumerate() {
        if segment
            .iter()
            .map(|&p| distance(p, focus_pt))
            .min()
            .is_none_or(|d| d > TRACK_VIEW)
        {
            continue;
        }
        let entity = if let Some(entity) = previous.remove(&index) {
            commands.entity(entity).insert(Transform::from_translation(
                ground(segment[0]) - ground(origin),
            ));
            entity
        } else {
            tunnel_section(
                (&mut commands, &mut meshes, &assets),
                (region, line),
                segment,
                eye,
                origin,
            )
        };
        scene.tunnel.insert(index, entity);
    }
    for node in previous.into_values() {
        commands.entity(node).despawn();
    }
    let Some(pose) = train_pose
        .filter(|pose| subway_cutaway || distance(pose.anchor, world.player()) <= TRACK_VIEW)
    else {
        if let Some(old) = scene.train.take() {
            commands.entity(old.root).despawn();
        }
        return;
    };
    let vehicle = scene
        .train
        .get_or_insert_with(|| Vehicle::spawn(&mut commands, &server, &pose, origin));
    let cues = vehicle.project(
        &mut commands,
        (line, &pose),
        origin,
        world.vehicle_cutaway_target() == Some(sandbox_world::VehicleCutawayKind::Subway),
        distance(pose.anchor, world.player()) <= 19,
        world.inhabitant_tick(),
    );
    for cue in cues.into_iter().flatten() {
        sound_cues.write(crate::SoundCueMessage(cue));
    }
}
