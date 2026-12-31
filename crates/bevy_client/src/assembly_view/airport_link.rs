//! Curb markings, wayfinding and the moving landside shuttle.
#[path = "airport_link/gateway_edges.rs"]
mod gateway_edges;

use std::collections::BTreeMap;

use bevy::{gltf::GltfAssetLabel, prelude::*, world_serialization::WorldAssetRoot};
use sandbox_world::{
    BusAction, BusPose, Sandbox, WORLD_TICK, WorldSource,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::{
    ChunkCoord, Point,
    furnishing::InteriorUse,
    regional::{AirportLinkStop, AirportLinkSurface, RegionalWorld},
};

use super::{
    ChunkGeometry, Lod, PAVEMENT_HEIGHT, Surface, VehicleCutawayLight, VehicleCutawayOwner,
    VehicleCutawayRoof, VehicleCutawayTarget, color, compound_grocery::grocery_clerk, ground,
    terrain_y, transit::DoorTransfer,
};
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
    footfall_audio::Cue,
    sound,
};

const BODY: &str = "kits/models/airport176-shuttle.glb";
const COACH_BODY: &str = "kits/models/airport182-regional-coach.glb";
const COACH_ROOF: &str = "kits/models/airport182-regional-coach-roof.glb";
const COACH_DOOR: &str = "kits/models/airport182-regional-coach-door.glb";
const ROOF: &str = "kits/models/airport176-shuttle-roof.glb";
const DOOR: &str = "kits/models/airport176-shuttle-door.glb";
const SHELTER: &str = "kits/models/airport176-shelter.glb";
const BLUE: [f32; 3] = [0.10, 0.31, 0.47];
const AMBER: [f32; 3] = [0.91, 0.64, 0.23];
const VIEW_METRES: u32 = 77;

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn label(index: usize) -> &'static str {
    ["Town gateway", "Airport terminal"][index]
}

fn coach_label(index: usize) -> &'static str {
    ["Airport gateway", "Town interchange"][index]
}

fn seconds(world: &Sandbox, ticks: u64) -> u64 {
    ((ticks as f32 - world.tick_fraction()).max(0.) * WORLD_TICK.as_secs_f32()).ceil() as u64
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if let Some(id) = world.riding_airport_coach() {
        let pose = world.airport_coach_pose(id)?;
        let status = if world.can_alight_airport_coach() {
            format!("{}   /   E exits to the curb", coach_label(pose.berth?))
        } else if pose.yielding {
            "Prairie Transfer   /   Holding at the shared roadway".into()
        } else {
            format!(
                "Prairie Transfer   /   {} in {} s",
                coach_label(pose.next_stop),
                seconds(world, pose.ticks_until_stop)
            )
        };
        return Some(format!(
            "{status}   /   {} of {} seats in use",
            pose.passengers, pose.capacity
        ));
    }
    if let Some(line) = world.riding_airport_link() {
        let pose = world.airport_link_pose(line)?;
        let status = if world.can_alight_airport_link() {
            format!("{}   /   E exits to the curb", label(pose.berth?))
        } else if pose.yielding {
            "Airport Link   /   Yielding to someone on the road".into()
        } else if let Some(stop) = pose.berth {
            format!("Airport Link   /   At {}", label(stop))
        } else {
            format!(
                "Airport Link   /   {} in {} s",
                label(pose.next_stop),
                seconds(world, pose.ticks_until_stop)
            )
        };
        return Some(if world.airport_link_traveler(line).is_some() {
            format!(
                "{status}   /   {} of {} seats in use",
                pose.passengers, pose.capacity
            )
        } else {
            status
        });
    }
    if world.player_level() != 0 {
        return None;
    }
    let player = world.player();
    if let Some((coach, index)) = region(world)?
        .airport_coach_circuits()
        .flat_map(|coach| [0, 1].map(|index| (coach, index)))
        .filter(|(coach, index)| distance(player, coach.stops[*index].boarding) <= 5)
        .min_by_key(|(coach, index)| distance(player, coach.stops[*index].boarding))
    {
        let eta = world.airport_coach_arrival_ticks(coach.airport, index)?;
        if eta == 0 && player == coach.stops[index].boarding {
            return Some(format!(
                "Prairie Transfer   /   E boards toward {}",
                coach_label(1 - index)
            ));
        }
        if index == 1 {
            return Some(format!(
                "Prairie Transfer   /   Airport gateway coach in {} s",
                seconds(world, eta)
            ));
        }
        let shuttle = world.airport_link_arrival_ticks(coach.airport, 0)?;
        return Some(if shuttle == 0 && player == coach.stops[0].boarding {
            "Airport Link   /   E boards toward Airport terminal".into()
        } else {
            format!(
                "Airport terminal shuttle in {} s   /   Town coach in {} s",
                seconds(world, shuttle),
                seconds(world, eta)
            )
        });
    }
    let (line, index, stop) = region(world)?
        .airport_links()
        .flat_map(|line| {
            line.stops
                .iter()
                .enumerate()
                .map(move |(index, stop)| (line, index, stop))
        })
        .filter(|(_, _, stop)| distance(stop.boarding, player) <= 5)
        .min_by_key(|(_, _, stop)| distance(stop.boarding, player))?;
    let eta = world.airport_link_arrival_ticks(line.id, index)?;
    Some(if eta != 0 {
        format!(
            "Airport Link   /   {} in {} s",
            label(1 - index),
            seconds(world, eta)
        )
    } else if player == stop.boarding {
        format!("Airport Link   /   E boards toward {}", label(1 - index))
    } else {
        "Airport Link   /   Stand on the tactile boarding pad".into()
    })
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<BusAction> {
    if expedition.stair_motion.is_some() || expedition.door_transfer.is_some() {
        return None;
    }
    let original = expedition.world.player();
    let world = &mut expedition.world;
    let (coach, line, action) = if let Some(line) = world.riding_airport_coach() {
        (true, line, world.alight_airport_coach())
    } else if let Some(line) = world.riding_airport_link() {
        (false, line, world.alight_airport_link())
    } else {
        let shuttle = world.nearby_airport_link();
        if let Some((line, stop)) = world.nearby_airport_coach()
            && (shuttle.is_none() || world.airport_coach_arrival_ticks(line, stop) == Some(0))
        {
            (true, line, world.board_airport_coach(line))
        } else {
            let (line, _) = shuttle?;
            (false, line, world.board_airport_link(line))
        }
    };
    expedition.status = match action {
        BusAction::Boarded if coach => "Boarded the Prairie Transfer coach.",
        BusAction::Boarded => "Boarded Airport Link.",
        BusAction::Alighted => "Stepped off at the curb.",
        BusAction::DoorsClosed => "Wait for the shuttle doors to open.",
        BusAction::PlatformOccupied => "Someone is in the boarding area.",
        BusAction::Full => "Airport Link has reached capacity.",
        BusAction::NotAtStop => "Stand on the tactile boarding pad.",
        BusAction::AlreadyRiding => "Already aboard Airport Link.",
        BusAction::NotRiding => "Stand at an Airport Link stop.",
    }
    .into();
    if matches!(action, BusAction::Boarded | BusAction::Alighted) {
        expedition.path.clear();
        expedition.camera_focus = None;
        let pose = if coach {
            expedition.world.airport_coach_pose(line)
        } else {
            expedition.world.airport_link_pose(line)
        };
        if let Some(pose) = pose {
            let cabin = cabin_position(&expedition.world, pose, Point::new(0, 0));
            let boarding = action == BusAction::Boarded;
            let curb_pt = if boarding {
                original
            } else {
                expedition.world.player()
            };
            let curb_y = terrain_y(
                &expedition.world,
                Point::new(0, 0),
                curb_pt.x as f32,
                curb_pt.y as f32,
            );
            let curb = ground(curb_pt) + Vec3::Y * (curb_y + PAVEMENT_HEIGHT);
            let (from, to) = if boarding {
                (curb, cabin)
            } else {
                (cabin, curb)
            };
            let sill = grounded_vehicle_pose(&expedition.world, pose, Point::new(0, 0))
                .transform_point(Vec3::new(1.12, 0.35, -1.40));
            expedition.door_transfer = Some(DoorTransfer::new(from, to).via(sill));
            sound(
                expedition,
                crate::footfall_audio::Surface::Paved.step(!boarding),
            );
        }
    }
    Some(action)
}

fn rotation([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

pub(super) fn grounded_vehicle_pose(world: &Sandbox, pose: BusPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    let dx = x - origin.x as f32;
    let dz = z - origin.y as f32;
    let y = terrain_y(world, origin, dx, dz);
    Transform::from_xyz(dx, y, dz).with_rotation(rotation(pose.forward))
}

fn cabin_position(world: &Sandbox, pose: BusPose, origin: Point) -> Vec3 {
    grounded_vehicle_pose(world, pose, origin).transform_point(Vec3::new(0.25, 0.35, -1.40))
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let pose = if let Some(line) = world.riding_airport_coach() {
        world.airport_coach_pose(line)?
    } else {
        world.airport_link_pose(world.riding_airport_link()?)?
    };
    Some(cabin_position(world, pose, origin))
}

pub(crate) fn rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let pose = if let Some(line) = world.riding_airport_coach() {
        world.airport_coach_pose(line)?
    } else {
        world.airport_link_pose(world.riding_airport_link()?)?
    };
    Some(pose.forward)
}

pub(crate) fn view_offset(world: &Sandbox, turns: u8) -> Option<Vec3> {
    if world.player_level() != 0 {
        return None;
    }
    let player = world.player();
    let stop = region(world)?
        .airport_links()
        .flat_map(|line| &line.stops)
        .filter(|stop| distance(stop.boarding, player) <= 9)
        .min_by_key(|stop| distance(stop.boarding, player))?;
    let [x, z] = stop.forward.map(|axis| axis as f32);
    let right = Vec3::new(-z, 0., x);
    let front = Vec3::new(x, 0., z);
    let (side, along) =
        [(30., 24.), (-30., 24.), (-30., -24.), (30., -24.)][usize::from(turns % 4)];
    Some(right * side + front * along + Vec3::Y * 56.)
}

pub(super) fn draw_tile(
    geom: &mut ChunkGeometry,
    role: AirportLinkSurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    use AirportLinkSurface::*;
    let road = matches!(role, Turnout | Crossing);
    let at = ground(point) - ground(origin) + Vec3::Y * if road { 0.026 } else { PAVEMENT_HEIGHT };
    let (material, tone) = if road {
        (Surface::Asphalt, [0.38, 0.41, 0.41])
    } else {
        (Surface::FrontageBroomConcrete, [0.68, 0.68, 0.63])
    };
    let paving = if geom.habitat_trees {
        geom.ground_surfaces.with(material)
    } else {
        &mut geom.ground
    };
    paving.horizontal(at, Vec2::ONE, color(tone, 1.));
    if lod == Lod::Far {
        return;
    }
    if role == Crossing {
        geom.decor.horizontal(
            at + Vec3::Y * 0.009,
            Vec2::splat(0.74),
            color([0.88, 0.87, 0.75], 1.),
        );
    } else if matches!(role, Boarding | Walk | Shelter) {
        geom.decor.horizontal(
            at + Vec3::new(0.492, 0.005, 0.),
            Vec2::new(0.016, 1.),
            color([0.50, 0.52, 0.48], 1.),
        );
        geom.decor.horizontal(
            at + Vec3::new(0., 0.005, 0.492),
            Vec2::new(1., 0.016),
            color([0.50, 0.52, 0.48], 1.),
        );
    }
}

fn draw_stop(geom: &mut ChunkGeometry, stop: &AirportLinkStop, origin: Point, coord: ChunkCoord) {
    let position = |p| ground(p) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let forward = stop.forward.map(|axis| axis as f32);
    let right = Vec3::new(-forward[1], 0., forward[0]);
    let along = Vec3::new(forward[0], 0., forward[1]);
    if stop.boarding.chunk() == coord {
        let strip = position(stop.boarding) - right * 0.25 + Vec3::Y * 0.012;
        let size = if stop.forward[0] == 0 {
            Vec2::new(0.48, 0.96)
        } else {
            Vec2::new(0.96, 0.48)
        };
        geom.decor.horizontal(strip, size, color(AMBER, 1.));
        for row in [-0.15, 0., 0.15] {
            for column in -4..=4 {
                let stud = strip + right * row + along * (column as f32 * 0.10) + Vec3::Y * 0.010;
                geom.decor.surface_box(
                    stud,
                    Vec3::new(0.040, 0.019, 0.040),
                    color([0.96, 0.78, 0.31], 1.),
                    Surface::Concrete,
                );
            }
        }
    }
    if stop.marker.chunk() == coord {
        let at = position(stop.marker);
        let length = if stop.forward[0] == 0 {
            Vec3::new(0.10, 0.40, 0.63)
        } else {
            Vec3::new(0.63, 0.40, 0.10)
        };
        geom.decor.surface_box(
            at + Vec3::Y * 1.02,
            Vec3::new(0.08, 2.04, 0.08),
            color([0.29, 0.33, 0.34], 1.),
            Surface::Concrete,
        );
        geom.decor
            .box_at(at + Vec3::Y * 1.91, length, color(BLUE, 1.));
        geom.decor.surface_box(
            at + Vec3::Y * 1.76,
            Vec3::new(length.x + 0.004, 0.055, length.z + 0.004),
            color(AMBER, 1.),
            Surface::Concrete,
        );
    }
    if let Some(shelter) = stop
        .shelter
        .filter(|shelter| shelter.anchor.chunk() == coord)
    {
        let facing = shelter.facing.map(|axis| axis as f32);
        let approach = Vec3::new(facing[0], 0., facing[1]);
        geom.outdoor_imports.push(super::ImportedFixture {
            path: SHELTER,
            pose: Transform::from_translation(position(shelter.anchor) + approach * 0.5)
                .with_rotation(rotation(facing)),
        });
    }
}

pub(super) fn draw_stops(world: &Sandbox, coord: ChunkCoord, lod: Lod, geom: &mut ChunkGeometry) {
    let Some(region) = region(world) else { return };
    if lod == Lod::Far {
        return;
    }
    for stop in region.airport_links().flat_map(|line| &line.stops) {
        draw_stop(geom, stop, coord.origin(), coord);
    }
}

/// Draw the fitted gateway surface and return the cells that need backing
/// soil, including the one-metre halo used by the natural substrate.
pub(super) fn draw_gateway_turnouts(
    world: &Sandbox,
    coord: ChunkCoord,
    geom: &mut ChunkGeometry,
) -> BTreeMap<Point, worldgen::Terrain> {
    let Some(region) = region(world).filter(|region| region.version() >= 183) else {
        return BTreeMap::new();
    };
    gateway_edges::draw(
        geom,
        region,
        coord,
        region.version() >= worldgen::regional::SURFACE_EDGE_REGION_GENERATOR_VERSION,
    )
}

#[derive(Default)]
pub(crate) struct Scene(BTreeMap<(bool, Point), Shuttle>);

struct Shuttle {
    id: Point,
    coach: bool,
    root: Entity,
    roof: Entity,
    door: Entity,
    driver: Option<Entity>,
    berth: Option<usize>,
    door_stop: Option<usize>,
    last_roll: Option<u64>,
}

impl Shuttle {
    fn driver_seat_local(coach: bool) -> Vec3 {
        if coach {
            Vec3::new(-0.74, 0.42, -5.85)
        } else {
            Vec3::new(-0.52, 0.36, -2.05)
        }
    }

    fn spawn_driver(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        id: Point,
        coach: bool,
        initial: Transform,
        pose: BusPose,
    ) -> Option<Entity> {
        let reg = registry?;
        let actor_id = (if coach {
            0xC0AC_0000_0000_0000_u64
        } else {
            0xA1B0_0000_0000_0000_u64
        }) ^ (((id.x as i64 as u64) & 0xFFFF_FFFF) << 24)
            ^ ((id.y as i64 as u64) & 0x00FF_FFFF);
        let occupation = if coach {
            "Coach Driver"
        } else {
            "Shuttle Driver"
        };
        let dna = grocery_clerk::role_dna(actor_id, occupation, InteriorUse::Service);
        let seat_world = initial.transform_point(Self::driver_seat_local(coach));
        let yaw = grocery_clerk::forward_yaw_rad(pose.forward);
        Some(grocery_clerk::spawn_transit_cc0_actor(
            commands,
            reg,
            format!("AirportLinkDriverCC0_{actor_id}"),
            format!("airport_link_driver_{actor_id}"),
            actor_id,
            dna,
            seat_world,
            yaw,
            ActorPosture::SitTable,
            Cc0PoseHint::DriveVehicle,
            ActorHeldProp::None,
            true,
            0.19,
            0.0,
            Visibility::Inherited,
        ))
    }

    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        registry: Option<&CharacterAssetRegistry>,
        id: Point,
        initial: Transform,
        pose: BusPose,
        coach: bool,
    ) -> Self {
        let art = |path: &'static str| {
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path)))
        };
        let owner = VehicleCutawayOwner(if coach {
            VehicleCutawayTarget::AirportCoach(id)
        } else {
            VehicleCutawayTarget::AirportLink(id)
        });
        let root = commands
            .spawn((
                art(if coach { COACH_BODY } else { BODY }),
                initial,
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                art(if coach { COACH_ROOF } else { ROOF }),
                VehicleCutawayRoof(sandbox_world::VehicleCutawayKind::Bus),
                owner,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        commands.spawn((
            VehicleCutawayLight(sandbox_world::VehicleCutawayKind::Bus),
            owner,
            PointLight {
                color: Color::srgb(1.0, 0.95, 0.86),
                intensity: 0.0,
                range: 7.5,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, 2.05, -0.6),
            ChildOf(root),
        ));
        let door = commands
            .spawn((
                art(if coach { COACH_DOOR } else { DOOR }),
                Transform::IDENTITY,
                ChildOf(root),
            ))
            .id();
        let driver = Self::spawn_driver(commands, registry, id, coach, initial, pose);
        Self {
            id,
            coach,
            root,
            roof,
            door,
            driver,
            berth: pose.berth,
            door_stop: pose.door_stop,
            last_roll: None,
        }
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        if let Some(driver) = self.driver {
            commands.entity(driver).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    expedition: Res<Expedition>,
    mut sound_cues: MessageWriter<crate::SoundCueMessage>,
    mut scene: Local<Scene>,
) {
    let mut old = std::mem::take(&mut scene.0);
    let world = &expedition.world;
    let player = world.player();
    let origin = expedition.render_origin;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let active_cutaway = super::active_vehicle_cutaway_target(world);
    let mut cues = Vec::new();
    if world.player_level() == 0
        && let Some(region) = region(world)
    {
        let links = region.airport_links().map(|link| (false, link.id));
        let coaches = region
            .airport_coach_circuits()
            .map(|coach| (true, coach.airport));
        for (coach, id) in links.chain(coaches) {
            let pose = if coach {
                world.airport_coach_pose(id)
            } else {
                world.airport_link_pose(id)
            };
            let owner_target = if coach {
                VehicleCutawayTarget::AirportCoach(id)
            } else {
                VehicleCutawayTarget::AirportLink(id)
            };
            let is_cutaway_vehicle = active_cutaway == Some(owner_target);
            let Some(pose) = pose
                .filter(|pose| is_cutaway_vehicle || distance(player, pose.anchor) <= VIEW_METRES)
            else {
                continue;
            };
            let transform = grounded_vehicle_pose(world, pose, origin);
            let mut visual = old.remove(&(coach, id)).unwrap_or_else(|| {
                Shuttle::spawn(
                    &mut commands,
                    &server,
                    registry.as_deref(),
                    id,
                    transform,
                    pose,
                    coach,
                )
            });
            commands.entity(visual.root).insert(transform);
            commands.entity(visual.roof).insert(
                if is_cutaway_vehicle && expedition.door_transfer.is_none() {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
            );
            if visual.driver.is_none() && registry.is_some() {
                visual.driver = Shuttle::spawn_driver(
                    &mut commands,
                    registry.as_deref(),
                    visual.id,
                    visual.coach,
                    transform,
                    pose,
                );
            }
            if let Some(driver) = visual.driver
                && let Ok((mut actor, mut tf)) = sim_actors.get_mut(driver)
            {
                let seat_world = transform.transform_point(Shuttle::driver_seat_local(coach));
                let yaw = grocery_clerk::forward_yaw_rad(pose.forward);
                grocery_clerk::update_transit_cc0_actor(
                    &mut actor,
                    &mut tf,
                    seat_world,
                    yaw,
                    ActorPosture::SitTable,
                    Cc0PoseHint::DriveVehicle,
                    0.0,
                    ActorHeldProp::None,
                    dt,
                    elapsed_s,
                );
            }
            let door = if pose.door_stop.is_some() {
                pose.door_fraction.clamp(0., 1.)
            } else {
                0.0
            };
            commands.entity(visual.door).insert(Transform::from_xyz(
                1.066 + (door * 5.).min(1.) * 0.025,
                0.,
                -1.40 + door,
            ));
            if distance(player, pose.anchor) <= 14 {
                if visual.door_stop.is_none() && pose.door_stop.is_some() {
                    cues.push(Cue::ShuttleDoor { opening: true });
                } else if visual.berth.is_some() && pose.berth.is_none() {
                    cues.push(Cue::ShuttleDoor { opening: false });
                }
                let roll_interval = world.inhabitant_tick() / 2;
                if pose.door_stop.is_none()
                    && !pose.yielding
                    && visual.last_roll != Some(roll_interval)
                {
                    visual.last_roll = Some(roll_interval);
                    cues.push(Cue::AirportShuttleRoll);
                }
            }
            visual.berth = pose.berth;
            visual.door_stop = pose.door_stop;
            scene.0.insert((coach, id), visual);
        }
    }
    for shuttle in old.into_values() {
        shuttle.despawn(&mut commands);
    }
    for cue in cues {
        sound_cues.write(crate::SoundCueMessage(cue));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airport_link_driver_seat_and_forward_yaw_align_with_vehicle_nose() {
        assert!(Shuttle::driver_seat_local(false).z < -1.5);
        assert!(Shuttle::driver_seat_local(true).z < -5.0);
        for fwd in [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]] {
            let vehicle_tf = Transform::from_rotation(rotation(fwd));
            let yaw = grocery_clerk::forward_yaw_rad(fwd);
            let vehicle_fwd = vehicle_tf.rotation * Vec3::NEG_Z;
            let driver_fwd = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!(vehicle_fwd.distance(driver_fwd) < 1e-5);
        }
    }
}
