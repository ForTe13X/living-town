//! Street-level transit controls and projection of the signed bus fleet.
use super::{
    Batch, ChunkGeometry, Lod, PAVEMENT_HEIGHT, Surface, VehicleCutawayLight, VehicleCutawayOwner,
    VehicleCutawayRoof, VehicleCutawayTarget, ViewAssets, color, compound_grocery::grocery_clerk,
    ground, terrain_y,
};
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
    footfall_audio::Cue,
    sound,
};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    BusAction, BusCommuterActivity, BusPose, Sandbox, WORLD_TICK, WorldSource,
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    furnishing::InteriorUse,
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
            let curb_y = terrain_y(
                &expedition.world,
                Point::new(0, 0),
                at.x as f32,
                at.y as f32,
            );
            let curb = ground(at) + Vec3::Y * (curb_y + PAVEMENT_HEIGHT);
            let body = vehicle_pose(&expedition.world, pose, Point::new(0, 0));
            // Real XD40 front doorway center at x = +1.18, y = 0.38, z = -5.17.
            let door = body.transform_point(Vec3::new(1.18, 0.38, -5.17));
            let (from, to) = if riding.is_some() {
                (door, curb)
            } else {
                (curb, door)
            };
            expedition.door_transfer = Some(DoorTransfer::new(from, to));
        }
        sound(
            expedition,
            crate::footfall_audio::Surface::Paved.step(riding.is_none()),
        );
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

fn vehicle_pose(world: &Sandbox, pose: BusPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    let dx = x - origin.x as f32;
    let dz = z - origin.y as f32;
    let y = terrain_y(world, origin, dx, dz);
    Transform::from_xyz(dx, y, dz).with_rotation(rotation(pose.forward))
}

/// Bus doors MUST stay sealed closed (`0.0`) whenever the bus is moving (`door_stop.is_none()`)
/// and open ONLY while stopped/dwelling at a bus stop.
pub(crate) fn effective_bus_door_open(pose: BusPose) -> f32 {
    if pose.door_stop.is_some() {
        pose.door_fraction.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Local transforms for the 4 bi-parting leaves covering both XD40 right-side doorways:
/// front doorway (`z = [-5.68, -4.66]`, center `-5.17`) and mid doorway (`z = [0.12, 1.24]`, center `+0.68`).
pub(crate) fn bus_door_leaf_transforms(pose: BusPose) -> [Transform; 4] {
    let open = effective_bus_door_open(pose);
    let plug = (open * 5.0).min(1.0) * 0.05;
    let slide_frac = ((open - 0.16) / 0.84).max(0.0);
    let specs: [(f32, f32, f32, f32, f32); 4] = [
        // (z_center, half_leaf, z_scale, slide_dist, side)
        (-5.170, 0.255, 1.11, 0.46, -1.0),
        (-5.170, 0.255, 1.11, 0.46, 1.0),
        (0.680, 0.280, 1.22, 0.50, -1.0),
        (0.680, 0.280, 1.22, 0.50, 1.0),
    ];
    specs.map(|(z_center, half_leaf, z_scale, slide_dist, side)| {
        Transform::from_xyz(
            1.268 + plug,
            0.0,
            z_center + side * (half_leaf + slide_frac * slide_dist),
        )
        .with_scale(Vec3::new(1.0, 1.0, z_scale))
    })
}

/// Exact XD40 seated cabin offsets: `[0]` = driver behind front steering console (`-0.75, 0.38, -5.05`),
/// `[1..4]` = forward-facing passenger seats clear of backrests and distinct from player seat.
pub(crate) const XD40_CABIN_SEATS: [Vec3; 4] = [
    Vec3::new(-0.75, 0.38, -5.05),
    Vec3::new(-0.84, 0.38, -1.42),
    Vec3::new(-0.84, 0.38, -0.52),
    Vec3::new(0.84, 0.63, 1.85),
];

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
    let pose = vehicle_pose(world, world.bus_pose(bus_id)?, origin);
    // Seated cleanly forward on the XD40 Row 1 right window cushion, feet in footwell,
    // torso clear of the backrest at z = [-1.23, -1.12].
    Some(pose.translation + pose.rotation * Vec3::new(0.86, 0.56, -1.48))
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

/// Single-owner commuter partition: `transit.rs` renders ONLY seated `Aboard` bus riders
/// inside `BusView`; all non-`Aboard` (`Walking`/`Waiting`/`Visiting`) commuters are owned
/// exclusively by `crowd.rs` so commuters never double-spawn.
#[inline]
pub(crate) fn owns_bus_commuter_activity(activity: BusCommuterActivity) -> bool {
    activity == BusCommuterActivity::Aboard
}

/// Canonical `(posture, pose_hint)` for each XD40 bus seat slot (`0` = seated driver, `1..4` = riders).
#[inline]
pub(crate) fn bus_occupant_pose(slot: usize) -> (ActorPosture, Cc0PoseHint) {
    if slot == 0 {
        (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
    } else {
        (ActorPosture::SitTable, Cc0PoseHint::None)
    }
}

#[derive(Default)]
pub(crate) struct Scene {
    stops: BTreeMap<(Point, usize), Entity>,
    buses: BTreeMap<Point, BusView>,
    marker: Option<Handle<Mesh>>,
}

struct BusView {
    line_id: Point,
    root: Entity,
    roof: Entity,
    occupants: [Option<Entity>; 4],
    occupant_visible: [bool; 4],
    leaves: [Entity; 4],
    door_stop: Option<usize>,
    berth: Option<usize>,
}

impl BusView {
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        world: &Sandbox,
        registry: Option<&CharacterAssetRegistry>,
        line_id: Point,
        pose: BusPose,
        origin: Point,
    ) -> Self {
        let root_pose = vehicle_pose(world, pose, origin);
        let owner = VehicleCutawayOwner(VehicleCutawayTarget::LocalBus(line_id));
        let root = commands
            .spawn((
                asset(server, SHUTTLE_INTERIOR),
                root_pose,
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                asset(server, SHUTTLE_ROOF),
                VehicleCutawayRoof(sandbox_world::VehicleCutawayKind::Bus),
                owner,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        for z in [-1.4_f32, 2.6] {
            commands.spawn((
                VehicleCutawayLight(sandbox_world::VehicleCutawayKind::Bus),
                owner,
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
        let occupants = Self::spawn_occupants(commands, registry, line_id, root_pose, pose);
        let leaf_poses = bus_door_leaf_transforms(pose);
        let leaves = leaf_poses.map(|tf| {
            commands
                .spawn((
                    asset(server, DOOR),
                    tf,
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id()
        });
        Self {
            line_id,
            root,
            roof,
            occupants,
            occupant_visible: [true, false, false, false],
            leaves,
            door_stop: pose.door_stop,
            berth: pose.berth,
        }
    }

    fn spawn_occupants(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        line_id: Point,
        root_pose: Transform,
        pose: BusPose,
    ) -> [Option<Entity>; 4] {
        let Some(reg) = registry else {
            return [None; 4];
        };
        let yaw = grocery_clerk::forward_yaw_rad(pose.forward);
        std::array::from_fn(|idx| {
            let actor_id = 0xB050_0000_0000_0000_u64
                ^ (((line_id.x as i64 as u64) & 0xFFFF_FFFF) << 24)
                ^ (((line_id.y as i64 as u64) & 0xFFFF) << 8)
                ^ (idx as u64 + 1);
            let dna = if idx == 0 {
                grocery_clerk::role_dna(actor_id, "Bus Driver", InteriorUse::Service)
            } else {
                let age = (24 + ((actor_id.wrapping_mul(31)) % 36)) as u8;
                ResidentDNA::from_stable_id(actor_id, age, Temperament::Steady)
            };
            let world_pos = root_pose.transform_point(XD40_CABIN_SEATS[idx]);
            let (posture, pose_hint) = bus_occupant_pose(idx);
            // Driver (`idx == 0`) stays visible at all times in both ISO & ArchViz;
            // aboard passengers show whenever seated or during cabin cutaway.
            let visibility = if idx == 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let ent = grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("BusOccupantCC0_{idx}_{actor_id}"),
                format!("bus_occupant_{idx}_{actor_id}"),
                actor_id,
                dna,
                world_pos,
                yaw,
                posture,
                pose_hint,
                ActorHeldProp::None,
                idx == 0,
                idx as f32 * 0.37,
                0.0,
                visibility,
            );
            Some(ent)
        })
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        for ent in self.occupants.into_iter().flatten() {
            commands.entity(ent).despawn();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn project_body(
        &mut self,
        commands: &mut Commands,
        world: &Sandbox,
        transforms: &mut Query<&mut Transform, Without<SimCastActor>>,
        pose: BusPose,
        origin: Point,
        cutaway_active: bool,
    ) -> (Transform, Option<Cue>) {
        let root_pose = vehicle_pose(world, pose, origin);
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
        let leaf_poses = bus_door_leaf_transforms(pose);
        for (leaf, leaf_pose) in self.leaves.into_iter().zip(leaf_poses) {
            if let Ok(mut t) = transforms.get_mut(leaf) {
                *t = leaf_pose;
            } else {
                commands.entity(leaf).insert(leaf_pose);
            }
        }
        let was_open = std::mem::replace(&mut self.berth, pose.berth).is_some();
        let was_at_stop = std::mem::replace(&mut self.door_stop, pose.door_stop).is_some();
        let cue = if !was_at_stop && pose.door_stop.is_some() {
            Some(Cue::ShuttleDoor { opening: true })
        } else if was_open && pose.berth.is_none() && pose.door_stop.is_some() {
            Some(Cue::ShuttleDoor { opening: false })
        } else {
            None
        };
        (root_pose, cue)
    }

    #[allow(clippy::too_many_arguments)]
    fn project_occupants(
        &mut self,
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        sim_actors: &mut Query<(&mut SimCastActor, &mut Transform)>,
        root_pose: Transform,
        pose: BusPose,
        cutaway_active: bool,
        other_passengers: u8,
        dt: f32,
        elapsed_s: f32,
    ) {
        if self.occupants[0].is_none() && registry.is_some() {
            self.occupants =
                Self::spawn_occupants(commands, registry, self.line_id, root_pose, pose);
            self.occupant_visible = [true, false, false, false];
        }
        let visible_passengers = if cutaway_active {
            (other_passengers.max(1) as usize).min(3)
        } else {
            (other_passengers as usize).min(2)
        };
        let yaw = grocery_clerk::forward_yaw_rad(pose.forward);
        for (idx, maybe_ent) in self.occupants.iter().enumerate() {
            let Some(ent) = *maybe_ent else { continue };
            // Slot 0 = seated bus driver (ALWAYS visible, exterior & cutaway, ISO & ArchViz).
            let should_show = idx == 0 || (idx - 1) < visible_passengers;
            if self.occupant_visible[idx] != should_show {
                self.occupant_visible[idx] = should_show;
                commands.entity(ent).insert(if should_show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if should_show {
                let seat_world = root_pose.transform_point(XD40_CABIN_SEATS[idx]);
                let (posture, pose_hint) = bus_occupant_pose(idx);
                if let Ok((mut actor, mut tf)) = sim_actors.get_mut(ent) {
                    grocery_clerk::update_transit_cc0_actor(
                        &mut actor,
                        &mut tf,
                        seat_world,
                        yaw,
                        posture,
                        pose_hint,
                        0.0,
                        ActorHeldProp::None,
                        dt,
                        elapsed_s,
                    );
                }
            }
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
    world: &Sandbox,
    stop: &BusStop,
    origin: Point,
    marker: Handle<Mesh>,
    assets: &ViewAssets,
) -> Entity {
    let stop_y = terrain_y(
        world,
        origin,
        (stop.boarding.x - origin.x) as f32,
        (stop.boarding.y - origin.y) as f32,
    );
    let root = commands
        .spawn((
            Transform::from_translation(ground(stop.boarding) - ground(origin) + Vec3::Y * stop_y),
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    expedition: Res<Expedition>,
    mut sound_cues: MessageWriter<crate::SoundCueMessage>,
    mut scene: Local<Scene>,
) {
    let mut old_stops = std::mem::take(&mut scene.stops);
    let mut old_buses = std::mem::take(&mut scene.buses);
    let origin = expedition.render_origin;
    let world = &expedition.world;
    let player = world.player();
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let active_cutaway = super::active_vehicle_cutaway_target(world);
    let mut cues = Vec::new();
    if !super::subway::below_street(world)
        && let Some(region) = region(world)
    {
        for line in region.bus_loops() {
            for (index, stop) in line.stops.iter().enumerate() {
                if distance(player, stop.boarding) <= VIEW_METRES {
                    let id = (line.id, index);
                    let entity = if let Some(entity) = old_stops.remove(&id) {
                        let stop_y = terrain_y(
                            world,
                            origin,
                            (stop.boarding.x - origin.x) as f32,
                            (stop.boarding.y - origin.y) as f32,
                        );
                        let stop_pose = Transform::from_translation(
                            ground(stop.boarding) - ground(origin) + Vec3::Y * stop_y,
                        );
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
                            world,
                            stop,
                            origin,
                            marker.clone(),
                            &assets,
                        )
                    };
                    scene.stops.insert(id, entity);
                }
            }
            let is_cutaway_bus = active_cutaway == Some(VehicleCutawayTarget::LocalBus(line.id));
            if let Some(pose) = world
                .bus_pose(line.id)
                .filter(|pose| is_cutaway_bus || distance(player, pose.anchor) <= VIEW_METRES)
            {
                let cutaway_active = is_cutaway_bus && expedition.door_transfer.is_none();
                // Single-owner commuter boundary: `BusView` renders ONLY seated `Aboard` riders
                // (counted in `pose.passengers` + driver); walking/waiting non-`Aboard` commuters
                // are owned solely by `crowd.rs` so they never double-spawn.
                let aboard_commuter = world
                    .bus_commuter(line.id)
                    .is_some_and(|c| owns_bus_commuter_activity(c.activity));
                let other_passengers = pose
                    .passengers
                    .saturating_sub(u8::from(world.riding_bus() == Some(line.id)))
                    .max(u8::from(aboard_commuter));
                let mut view = old_buses.remove(&line.id).unwrap_or_else(|| {
                    BusView::spawn(
                        &mut commands,
                        &server,
                        world,
                        registry.as_deref(),
                        line.id,
                        pose,
                        origin,
                    )
                });
                let (root_pose, cue) = view.project_body(
                    &mut commands,
                    world,
                    &mut transforms,
                    pose,
                    origin,
                    cutaway_active,
                );
                if let Some(cue) = cue
                    && distance(player, pose.anchor) <= HEAR_METRES
                {
                    cues.push(cue);
                }
                view.project_occupants(
                    &mut commands,
                    registry.as_deref(),
                    &mut sim_actors,
                    root_pose,
                    pose,
                    cutaway_active,
                    other_passengers,
                    dt,
                    elapsed_s,
                );
                scene.buses.insert(line.id, view);
            }
        }
    }
    for entity in old_stops.into_values() {
        commands.entity(entity).despawn();
    }
    for view in old_buses.into_values() {
        view.despawn(&mut commands);
    }
    for cue in cues {
        sound_cues.write(crate::SoundCueMessage(cue));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bus_pose(door_stop: Option<usize>, door_fraction: f32) -> BusPose {
        BusPose {
            position: [12.0, 24.0],
            forward: [0.0, -1.0],
            anchor: Point::new(12, 24),
            berth: door_stop,
            door_stop,
            door_fraction,
            next_stop: 1,
            ticks_until_stop: 18,
            passengers: 2,
            capacity: 12,
            yielding: false,
        }
    }

    #[test]
    fn bus_doors_stay_closed_while_moving_and_open_only_when_dwelling_at_stop() {
        // Even if a moving pose carries residual non-zero door_fraction, both front & mid doors
        // must remain sealed flush at x = 1.268 with zero slide while `door_stop.is_none()`.
        let moving = sample_bus_pose(None, 0.85);
        assert_eq!(effective_bus_door_open(moving), 0.0);
        let closed_leaves = bus_door_leaf_transforms(moving);
        for tf in closed_leaves {
            assert!((tf.translation.x - 1.268).abs() < 1e-4);
        }
        // Front doorway leaves meet flush around z = -5.170; mid leaves around z = +0.680.
        assert!(
            ((closed_leaves[0].translation.z + closed_leaves[1].translation.z) * 0.5 + 5.170).abs()
                < 1e-3
        );
        assert!(
            ((closed_leaves[2].translation.z + closed_leaves[3].translation.z) * 0.5 - 0.680).abs()
                < 1e-3
        );

        // Stopped/dwelling at a stop opens both doorways cleanly outward & apart.
        let stopped = sample_bus_pose(Some(0), 1.0);
        assert_eq!(effective_bus_door_open(stopped), 1.0);
        let open_leaves = bus_door_leaf_transforms(stopped);
        for tf in open_leaves {
            assert!(tf.translation.x > 1.30);
        }
        assert!(open_leaves[0].translation.z < closed_leaves[0].translation.z - 0.35);
        assert!(open_leaves[1].translation.z > closed_leaves[1].translation.z + 0.35);
        assert!(open_leaves[2].translation.z < closed_leaves[2].translation.z - 0.35);
        assert!(open_leaves[3].translation.z > closed_leaves[3].translation.z + 0.35);

        // Driver seat sits inside the forward steering cockpit (slot 0) and is distinct from passengers.
        assert!(XD40_CABIN_SEATS[0].z < -4.5);
        assert!(XD40_CABIN_SEATS[1].z > -2.0);
    }

    #[test]
    fn transit_owns_only_aboard_bus_commuters_and_drives_canonical_driver_pose() {
        assert!(owns_bus_commuter_activity(BusCommuterActivity::Aboard));
        assert!(!owns_bus_commuter_activity(BusCommuterActivity::Walking));
        assert!(!owns_bus_commuter_activity(BusCommuterActivity::Waiting));
        assert!(!owns_bus_commuter_activity(BusCommuterActivity::Visiting));

        assert_eq!(
            bus_occupant_pose(0),
            (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
        );
        for slot in 1..4 {
            assert_eq!(
                bus_occupant_pose(slot),
                (ActorPosture::SitTable, Cc0PoseHint::None)
            );
        }

        // Verify bus cabin yaw matches vehicle forward direction `(sin(yaw), cos(yaw))`.
        let pose = sample_bus_pose(None, 0.0);
        let yaw = grocery_clerk::forward_yaw_rad(pose.forward);
        let dir = Quat::from_rotation_y(yaw) * Vec3::Z;
        assert!((dir.x - pose.forward[0]).abs() < 1e-5);
        assert!((dir.z - pose.forward[1]).abs() < 1e-5);
    }
}
