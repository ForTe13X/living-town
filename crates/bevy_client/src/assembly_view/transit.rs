//! Street-level transit controls and projection of the signed bus fleet.
use super::{
    Batch, ChunkGeometry, Lod, PAVEMENT_HEIGHT, Surface, ViewAssets, color,
    compound_grocery::grocery_clerk::{Clerk, ClerkLoad, ClerkMotion},
    ground,
};
use crate::{Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    BusAction, BusCommuter, BusCommuterActivity, BusPose, Sandbox, WORLD_TICK, WorldSource,
};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{BusLoop, BusStop, BusStopKind, RegionalWorld},
};

const SHUTTLE_INTERIOR: &str = "kits/models/transit172-shuttle-interior.glb";
const SHUTTLE_ROOF: &str = "kits/models/transit172-shuttle-roof.glb";
const DOOR: &str = "kits/models/transit172-shuttle-door.glb";
const SHELTER: &str = "kits/models/transit172-shelter.glb";
const STOP_POLE: &str = "kits/models/transit172-stop-pole.glb";
const VIEW_METRES: u32 = 54;
const HEAR_METRES: u32 = 15;

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        _ => None,
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn nearby(world: &Sandbox, reach: u32) -> Option<(&BusLoop, usize)> {
    if world.player_level() != 0 {
        return None;
    }
    let player = world.player();
    region(world)?
        .bus_loops()
        .flat_map(|line| (0..line.stops.len()).map(move |index| (line, index)))
        .filter(|(line, index)| distance(line.stops[*index].boarding, player) <= reach)
        .min_by_key(|(line, index)| distance(line.stops[*index].boarding, player))
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<BusAction> {
    if expedition.stair_motion.is_some() || expedition.door_transfer.is_some() {
        return None;
    }
    let from = expedition.world.player();
    let riding = expedition.world.riding_bus();
    let (line, action) = if let Some(line) = riding {
        (line, expedition.world.alight_bus())
    } else {
        let line = nearby(&expedition.world, 0)?.0.id;
        (line, expedition.world.board_bus(line))
    };
    expedition.status = match action {
        BusAction::Boarded => "Boarded the local shuttle.",
        BusAction::Alighted => "Stepped off at the next stop.",
        BusAction::DoorsClosed => "Wait for the bus doors to open at the next stop.",
        BusAction::Full => "The shuttle is full. Wait for its next trip.",
        BusAction::PlatformOccupied => "Wait for the boarding area to clear.",
        BusAction::NotAtStop => "Step onto the marked boarding edge.",
        BusAction::AlreadyRiding => "Already aboard the shuttle.",
        BusAction::NotRiding => "Stand at a marked bus stop.",
    }
    .into();
    if matches!(action, BusAction::Boarded | BusAction::Alighted) {
        expedition.path.clear();
        expedition.camera_focus = None;
        if let Some(pose) = expedition.world.bus_pose(line) {
            let at = if riding.is_some() {
                expedition.world.player()
            } else {
                from
            };
            let curb = ground(at) + Vec3::Y * PAVEMENT_HEIGHT;
            let body = vehicle_pose(pose, Point::new(0, 0));
            let door = body.transform_point(Vec3::new(1.04, 0.34, -2.45));
            let (from, to) = if riding.is_some() {
                (door, curb)
            } else {
                (curb, door)
            };
            expedition.door_transfer = Some(DoorTransfer::new(from, to));
        }
        sound(expedition, Cue::Paved(riding.is_none()));
    }
    Some(action)
}

pub(super) fn label(line: &BusLoop, index: usize) -> &'static str {
    match line.stops[index].kind {
        BusStopKind::Homes => "Neighborhood",
        BusStopKind::Fieldhouse => "Park Fieldhouse",
        BusStopKind::CommunityServices => "Community Services",
    }
}

fn eta(world: &Sandbox, ticks: u64) -> u64 {
    ((ticks as f32 - world.tick_fraction()).max(0.) * WORLD_TICK.as_secs_f32()).ceil() as u64
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let region = region(world)?;
    if let Some(id) = world.riding_bus() {
        let line = region.bus_loop(id)?;
        let pose = world.bus_pose(id)?;
        return Some(if let Some(index) = pose.berth {
            if world.bus_boarded_stop() == Some(index) {
                format!("Local shuttle   /   Next stop {}", label(line, 1 - index))
            } else if world.can_alight_bus() {
                format!("{}   /   E exits", label(line, index))
            } else {
                format!("{}   /   Boarding area occupied", label(line, index))
            }
        } else {
            format!(
                "Local shuttle   /   {} in {} s",
                label(line, pose.next_stop),
                eta(world, pose.ticks_until_stop),
            )
        });
    }
    let (line, index) = nearby(world, 3)?;
    let place = label(line, index);
    let destination = label(line, 1 - index);
    let ticks = world.bus_arrival_ticks(line.id, index)?;
    let instruction = if ticks > 0 {
        format!("{} in {} s", destination, eta(world, ticks))
    } else if world
        .bus_pose(line.id)
        .is_some_and(|pose| pose.passengers >= pose.capacity)
    {
        "Shuttle full".into()
    } else if line.stops[index].boarding == world.player() {
        format!("E boards toward {destination}")
    } else {
        "Stand at the boarding marker".into()
    };
    Some(format!("{place}   /   {instruction}"))
}

fn rotation([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

fn vehicle_pose(pose: BusPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    Transform::from_xyz(x - origin.x as f32, 0.005, z - origin.y as f32)
        .with_rotation(rotation(pose.forward))
}

pub(crate) struct DoorTransfer {
    from: Vec3,
    step: Option<Vec3>,
    to: Vec3,
    progress: f32,
}

impl DoorTransfer {
    pub(crate) fn new(from: Vec3, to: Vec3) -> Self {
        Self {
            from,
            step: None,
            to,
            progress: 0.,
        }
    }

    pub(crate) fn via(self, step: Vec3) -> Self {
        Self {
            step: Some(step),
            ..self
        }
    }

    pub(crate) fn position(&self) -> Vec3 {
        let t = self.progress;
        let blend = t * t * (3. - t * 2.);
        match self.step {
            Some(step) if blend < 0.5 => self.from.lerp(step, blend * 2.),
            Some(step) => step.lerp(self.to, blend * 2. - 1.),
            None => self.from.lerp(self.to, blend),
        }
    }

    pub(crate) fn advance(&mut self, seconds: f32) -> bool {
        self.progress = (self.progress + seconds / 0.42).min(1.);
        self.progress >= 1.
    }
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let bus_id = world.riding_bus().or_else(|| {
        (world.inspect_vehicle_cutaway() == Some(sandbox_world::VehicleCutawayKind::Bus))
            .then(|| {
                let player = world.player();
                region(world)?
                    .bus_loops()
                    .min_by_key(|line| distance(line.id, player))
                    .map(|line| line.id)
            })
            .flatten()
    })?;
    let pose = vehicle_pose(world.bus_pose(bus_id)?, origin);
    // Seated inside the New Flyer Xcelsior XD40 low-floor passenger cabin facing forward.
    Some(pose.translation + pose.rotation * Vec3::new(0.82, 0.42, -1.35))
}

pub(crate) fn rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let bus_id = world.riding_bus().or_else(|| {
        (world.inspect_vehicle_cutaway() == Some(sandbox_world::VehicleCutawayKind::Bus))
            .then(|| {
                let player = world.player();
                region(world)?
                    .bus_loops()
                    .min_by_key(|line| distance(line.id, player))
                    .map(|line| line.id)
            })
            .flatten()
    })?;
    Some(world.bus_pose(bus_id)?.forward)
}

fn asset(server: &AssetServer, path: &'static str) -> WorldAssetRoot {
    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path)))
}

#[derive(Default)]
pub(crate) struct Scene {
    stops: BTreeMap<(Point, usize), Entity>,
    buses: BTreeMap<Point, BusView>,
    commuters: BTreeMap<u64, CommuterView>,
    marker: Option<Handle<Mesh>>,
}

struct BusView {
    root: Entity,
    roof: Entity,
    cabin_passengers: [(Entity, Clerk); 3],
    leaves: [Entity; 2],
    door_stop: Option<usize>,
    berth: Option<usize>,
}

impl BusView {
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut super::inhabited::CharacterAssetPool,
        line_id: Point,
        pose: BusPose,
        origin: Point,
    ) -> Self {
        let root = commands
            .spawn((
                asset(server, SHUTTLE_INTERIOR),
                vehicle_pose(pose, origin),
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                asset(server, SHUTTLE_ROOF),
                super::VehicleCutawayRoof(sandbox_world::VehicleCutawayKind::Bus),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        for z in [-1.4_f32, 2.6] {
            commands.spawn((
                super::VehicleCutawayLight(sandbox_world::VehicleCutawayKind::Bus),
                PointLight {
                    color: Color::srgb(1.0, 0.95, 0.86),
                    intensity: 0.0,
                    range: 9.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 2.45, z),
                ChildOf(root),
            ));
        }
        let seat_offsets = [
            Vec3::new(-0.82, 0.44, -0.45),
            Vec3::new(0.82, 0.70, 1.92),
            // Seated New Flyer XD40 operator behind the forward steering dash.
            Vec3::new(-0.76, 0.44, -5.18),
        ];
        let cabin_passengers = [0usize, 1, 2].map(|idx| {
            let p_root = commands
                .spawn((
                    Transform::from_translation(seat_offsets[idx]),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id();
            let seed_id = ((line_id.x as i64 as u64) << 32)
                ^ (line_id.y as i64 as u64)
                ^ ((idx as u64) * 41 + 17);
            let role_use = if idx == 2 {
                worldgen::furnishing::InteriorUse::Service
            } else {
                worldgen::furnishing::InteriorUse::Domestic
            };
            let person =
                Clerk::attach_for_pooled(commands, meshes, assets, pool, p_root, seed_id, role_use);
            (p_root, person)
        });
        let leaves = [0, 1].map(|_| {
            commands
                .spawn((asset(server, DOOR), Transform::IDENTITY, ChildOf(root)))
                .id()
        });
        Self {
            root,
            roof,
            cabin_passengers,
            leaves,
            door_stop: pose.door_stop,
            berth: pose.berth,
        }
    }

    fn project(
        &mut self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        pose: BusPose,
        origin: Point,
        cutaway_active: bool,
        other_passengers: u8,
    ) -> Option<Cue> {
        let root_pose = vehicle_pose(pose, origin);
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        commands.entity(self.roof).insert(if cutaway_active {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let show_count = if cutaway_active {
            other_passengers.max(1) as usize
        } else {
            0
        };
        let motion = ClerkMotion {
            walk_metres: 0.0,
            stride: 0.0,
            load: ClerkLoad::Empty,
        };
        for (idx, (p_root, person)) in self.cabin_passengers.iter().enumerate() {
            let vis = if idx < show_count {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            commands.entity(*p_root).insert(vis);
            if idx < show_count {
                person.apply_traveler_poses(motion, Vec3::ZERO, true, commands, transforms);
            }
        }
        let plug = (pose.door_fraction * 5.).min(1.) * 0.05;
        let slide = ((pose.door_fraction - 0.16) / 0.84).max(0.) * 0.48;
        for (leaf, side) in self.leaves.into_iter().zip([-1., 1.]) {
            let leaf_pose = Transform::from_xyz(1.152 + plug, 0., -2.45 + side * (0.235 + slide));
            if let Ok(mut t) = transforms.get_mut(leaf) {
                *t = leaf_pose;
            } else {
                commands.entity(leaf).insert(leaf_pose);
            }
        }
        let was_open = std::mem::replace(&mut self.berth, pose.berth).is_some();
        let was_at_stop = std::mem::replace(&mut self.door_stop, pose.door_stop).is_some();
        if !was_at_stop && pose.door_stop.is_some() {
            Some(Cue::ShuttleDoor { opening: true })
        } else if was_open && pose.berth.is_none() && pose.door_stop.is_some() {
            Some(Cue::ShuttleDoor { opening: false })
        } else {
            None
        }
    }
}

pub(super) fn draw_stop_pad(geom: &mut ChunkGeometry, point: Point, origin: Point, lod: Lod) {
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let paving = if geom.habitat_trees {
        geom.ground_surfaces.with(Surface::FrontageBroomConcrete)
    } else {
        &mut geom.ground
    };
    paving.horizontal(at, Vec2::ONE, color([0.64, 0.67, 0.64], 1.0));
    if lod != Lod::Far {
        for (offset, size) in [
            (Vec3::X * 0.492, Vec2::new(0.016, 1.)),
            (Vec3::Z * 0.492, Vec2::new(1., 0.016)),
        ] {
            geom.decor.horizontal(
                at + offset + Vec3::Y * 0.003,
                size,
                color([0.50, 0.54, 0.51], 1.),
            );
        }
    }
}

fn boarding_marker() -> Mesh {
    let mut marker = Batch::default();
    let at = Vec3::new(-0.235, PAVEMENT_HEIGHT + 0.005, 0.);
    marker.horizontal(at, Vec2::new(0.45, 0.94), color([0.74, 0.49, 0.16], 1.));
    for x in [-0.15, -0.05, 0.05, 0.15] {
        for sign in [-1., 1.] {
            for z in [0.049, 0.15, 0.25, 0.35] {
                marker.surface_box(
                    at + Vec3::new(x, 0.007, sign * z),
                    Vec3::new(0.038, 0.014, 0.038),
                    color([0.85, 0.61, 0.25], 1.),
                    Surface::Concrete,
                );
            }
        }
    }
    marker.into_mesh()
}

fn stop_scene(
    commands: &mut Commands,
    server: &AssetServer,
    stop: &BusStop,
    origin: Point,
    marker: Handle<Mesh>,
    assets: &ViewAssets,
) -> Entity {
    let root = commands
        .spawn((
            Transform::from_translation(ground(stop.boarding) - ground(origin)),
            Visibility::Inherited,
        ))
        .id();
    let relative = |at| ground(at) - ground(stop.boarding) + Vec3::Y * PAVEMENT_HEIGHT;
    let [x, z] = stop.forward.map(|axis| axis as f32);
    commands.spawn((
        asset(server, STOP_POLE),
        Transform::from_translation(ground(stop.pole) - ground(stop.boarding))
            .with_rotation(rotation([z, -x])),
        ChildOf(root),
    ));
    if let Some(shelter) = stop.shelter {
        let [x, z] = shelter.forward.map(|axis| axis as f32);
        let center = relative(shelter.center) - Vec3::new(x, 0., z) * 0.5;
        commands.spawn((
            asset(server, SHELTER),
            Transform::from_translation(center).with_rotation(rotation([x, z])),
            ChildOf(root),
        ));
    }
    commands.spawn((
        Mesh3d(marker),
        MeshMaterial3d(assets.material.clone()),
        Transform::from_rotation(rotation([x, z])),
        ChildOf(root),
    ));
    root
}

struct CommuterView {
    root: Entity,
    person: Clerk,
}

impl CommuterView {
    fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut super::inhabited::CharacterAssetPool,
        id: u64,
    ) -> Self {
        let root = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited))
            .id();
        let person = Clerk::attach_for_pooled(
            commands,
            meshes,
            assets,
            pool,
            root,
            id,
            worldgen::furnishing::InteriorUse::Domestic,
        );
        Self { root, person }
    }

    fn project(
        &self,
        commands: &mut Commands,
        transforms: &mut Query<&mut Transform>,
        pose: BusCommuter,
        origin: Point,
        base: f32,
    ) {
        let [x, z] = pose.position;
        let root_pose = Transform::from_xyz(x - origin.x as f32, base, z - origin.y as f32)
            .with_rotation(rotation(pose.forward));
        if let Ok(mut t) = transforms.get_mut(self.root) {
            *t = root_pose;
        } else {
            commands.entity(self.root).insert(root_pose);
        }
        let motion = ClerkMotion {
            walk_metres: pose.walked_metres,
            stride: if pose.activity == BusCommuterActivity::Walking {
                1.
            } else {
                0.
            },
            load: ClerkLoad::Empty,
        };
        self.person.apply_poses(motion, commands, transforms);
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<super::inhabited::CharacterAssetPool>,
    mut transforms: Query<&mut Transform>,
    expedition: Res<Expedition>,
    mut sound_cues: MessageWriter<crate::SoundCueMessage>,
    mut scene: Local<Scene>,
) {
    let mut old_stops = std::mem::take(&mut scene.stops);
    let mut old_buses = std::mem::take(&mut scene.buses);
    let mut old_commuters = std::mem::take(&mut scene.commuters);
    let origin = expedition.render_origin;
    let world = &expedition.world;
    let player = world.player();
    let mut cues = Vec::new();
    if !super::subway::below_street(world)
        && let Some(region) = region(world)
    {
        for line in region.bus_loops() {
            for (index, stop) in line.stops.iter().enumerate() {
                if distance(player, stop.boarding) <= VIEW_METRES {
                    let id = (line.id, index);
                    let entity = if let Some(entity) = old_stops.remove(&id) {
                        let stop_pose =
                            Transform::from_translation(ground(stop.boarding) - ground(origin));
                        if let Ok(mut t) = transforms.get_mut(entity) {
                            *t = stop_pose;
                        } else {
                            commands.entity(entity).insert(stop_pose);
                        }
                        entity
                    } else {
                        let marker = scene
                            .marker
                            .get_or_insert_with(|| meshes.add(boarding_marker()));
                        stop_scene(
                            &mut commands,
                            &server,
                            stop,
                            origin,
                            marker.clone(),
                            &assets,
                        )
                    };
                    scene.stops.insert(id, entity);
                }
            }
            if let Some(pose) = world.bus_pose(line.id).filter(|pose| {
                world.vehicle_cutaway_target() == Some(sandbox_world::VehicleCutawayKind::Bus)
                    || distance(player, pose.anchor) <= VIEW_METRES
            }) {
                let cutaway_active = world.vehicle_cutaway_target()
                    == Some(sandbox_world::VehicleCutawayKind::Bus)
                    && expedition.door_transfer.is_none();
                let other_passengers = pose
                    .passengers
                    .saturating_sub(u8::from(world.riding_bus() == Some(line.id)));
                let mut view = old_buses.remove(&line.id).unwrap_or_else(|| {
                    BusView::spawn(
                        &mut commands,
                        &server,
                        &mut meshes,
                        &assets,
                        &mut pool,
                        line.id,
                        pose,
                        origin,
                    )
                });
                if let Some(cue) = view.project(
                    &mut commands,
                    &mut transforms,
                    pose,
                    origin,
                    cutaway_active,
                    other_passengers,
                ) && distance(player, pose.anchor) <= HEAR_METRES
                {
                    cues.push(cue);
                }
                scene.buses.insert(line.id, view);
            }
            if let Some(pose) = world.bus_commuter(line.id)
                && matches!(
                    pose.activity,
                    BusCommuterActivity::Walking | BusCommuterActivity::Waiting
                )
            {
                let [x, z] = pose.position.map(|n| n.round() as i32);
                let point = Point::new(x, z);
                if distance(player, point) <= VIEW_METRES {
                    let person = old_commuters.remove(&pose.id).unwrap_or_else(|| {
                        CommuterView::spawn(&mut commands, &mut meshes, &assets, &mut pool, pose.id)
                    });
                    let base = if world.tile(point).terrain == worldgen::Terrain::Pavement {
                        PAVEMENT_HEIGHT
                    } else {
                        0.
                    };
                    let id = pose.id;
                    person.project(&mut commands, &mut transforms, pose, origin, base);
                    scene.commuters.insert(id, person);
                }
            }
        }
    }
    for entity in old_stops.into_values() {
        commands.entity(entity).despawn();
    }
    for view in old_buses.into_values() {
        commands.entity(view.root).despawn();
    }
    for person in old_commuters.into_values() {
        commands.entity(person.root).despawn();
    }
    for cue in cues {
        sound_cues.write(crate::SoundCueMessage(cue));
    }
}
