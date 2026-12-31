//! Surface passenger rail vehicle, showcase spur track, and cabin cutaway projection.
#![warn(clippy::unwrap_used)]

use super::{
    Batch, Lod, VehicleCutawayLight, VehicleCutawayOwner, VehicleCutawayRoof, VehicleCutawayTarget,
    ViewAssets, color, compound_grocery::grocery_clerk, ground_rel, terrain_y,
};
use crate::{
    Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
    sound,
};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    Sandbox, SurfaceRailAction, SurfaceRailPose, VehicleCutawayKind, WORLD_TICK, WorldSource,
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::{Point, furnishing::InteriorUse};

const CAR: &str = "kits/models/transit175-surface-railcar.glb";
const ROOF: &str = "kits/models/transit175-surface-railroof.glb";
const VIEW_METRES: u32 = 96;
const RAIL_HEIGHT: f32 = 0.21;
const SEAT_LOCAL: Vec3 = Vec3::new(-1.15, 1.04, -3.00);

/// Seated Siemens Venture cabin offsets (`transit_floor = 1.02 m`, `venture_seat` cushions `1.42 m`):
/// `[0]` = railcar operator seated cleanly at the forward cab MFD console (always visible),
/// `[1..4]` = passengers seated on distinct window/aisle/table cushions clear of player seat.
pub(crate) const SURFACE_RAIL_CABIN_SEATS: [Vec3; 4] = [
    Vec3::new(0.18, 1.04, -11.35),
    Vec3::new(-0.69, 1.04, -5.24),
    Vec3::new(1.15, 1.04, 0.85),
    Vec3::new(-1.15, 1.04, -7.00),
];

fn rotation([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

pub(super) fn active_line(world: &Sandbox) -> Option<Point> {
    if let Some(ride) = world.active_surface_rail() {
        return Some(ride.line);
    }
    let player = world.player();
    if let Some(line) = world.surface_train_near(player, VIEW_METRES) {
        return Some(line);
    }
    if let WorldSource::Region(region) = world.worldgen()
        && let Some(stop) = region
            .surface_rail_stops()
            .iter()
            .min_by_key(|s| s.id.x.abs_diff(player.x) + s.id.y.abs_diff(player.y))
        && (s_dist(stop.id, player) <= VIEW_METRES
            || world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail))
    {
        return world.next_surface_rail_at(stop.id).map(|(line, _)| line);
    }
    (world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail)).then_some(player)
}

fn s_dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

pub(super) fn body_pose(world: &Sandbox, pose: &SurfaceRailPose, origin: Point) -> Transform {
    if let (Some(bogies), WorldSource::Region(r)) = (pose.bogies, world.worldgen()) {
        let [rear, front] = bogies.map(|p| {
            Vec3::new(
                (p[0] - f64::from(origin.x)) as f32,
                r.rail_head_y(p)
                    .expect("fitted service runs on surveyed rails") as f32,
                (p[1] - f64::from(origin.y)) as f32,
            )
        });
        return Transform::from_translation((rear + front) * 0.5).looking_to(front - rear, Vec3::Y);
    }
    let [x, z] = pose.world_position;
    let dx = (x - f64::from(origin.x)) as f32;
    let dz = (z - f64::from(origin.y)) as f32;
    let ground_y = terrain_y(world, origin, dx, dz);
    Transform::from_xyz(dx, ground_y + RAIL_HEIGHT, dz).with_rotation(rotation(pose.forward))
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let riding = world.active_surface_rail().is_some();
    let inspecting = world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail);
    if !riding && !inspecting {
        return None;
    }
    let line = active_line(world)?;
    let pose = world.surface_rail_pose(line)?;
    Some(body_pose(world, &pose, origin).transform_point(SEAT_LOCAL))
}

pub(crate) fn rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let riding = world.active_surface_rail().is_some();
    let inspecting = world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail);
    if !riding && !inspecting {
        return None;
    }
    let line = active_line(world)?;
    let pose = world.surface_rail_pose(line)?;
    if let Some([a, b]) = pose.bogies {
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let len = dx.hypot(dz);
        return Some([(dx / len) as f32, (dz / len) as f32]);
    }
    Some(pose.forward)
}

fn eta_seconds(world: &Sandbox, ticks: u64) -> u64 {
    ((ticks as f32 - world.tick_fraction()).max(0.0) * WORLD_TICK.as_secs_f32()).ceil() as u64
}

pub(crate) fn format_eta(seconds: u64) -> String {
    if seconds < 90 {
        format!("{seconds} s")
    } else if seconds < 3_600 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else {
        format!("{}h {:02}m", seconds / 3_600, (seconds % 3_600) / 60)
    }
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<SurfaceRailAction> {
    if expedition.stair_motion.is_some() || expedition.door_transfer.is_some() {
        return None;
    }
    let riding = expedition.world.riding_surface_rail().is_some();
    let action = if riding {
        expedition.world.alight_surface_rail()
    } else {
        let (line, stop) = expedition.world.nearby_surface_rail_within(3)?;
        expedition.world.board_surface_rail_at(line, stop, false)
    };
    expedition.status = match action {
        SurfaceRailAction::Boarded => "Boarded the regional surface train.",
        SurfaceRailAction::Alighted => "Stepped onto the rail platform.",
        SurfaceRailAction::DoorsClosed => "Wait for the train doors to open at the platform.",
        SurfaceRailAction::Full => "This carriage is full. Wait for the next service.",
        SurfaceRailAction::PlatformOccupied => "Wait for the platform boarding area to clear.",
        SurfaceRailAction::NotAtStop => "Stand on the surface rail platform edge.",
        SurfaceRailAction::AlreadyRiding => "Already aboard the surface train.",
        SurfaceRailAction::NotRiding => "Stand by a surface rail platform.",
    }
    .into();
    if matches!(
        action,
        SurfaceRailAction::Boarded | SurfaceRailAction::Alighted
    ) {
        expedition.path.clear();
        expedition.camera_focus = None;
        sound(
            expedition,
            crate::footfall_audio::Surface::Paved.step(action == SurfaceRailAction::Boarded),
        );
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if let Some(line) = world.riding_surface_rail() {
        let pose = world.surface_rail_pose(line)?;
        return Some(if world.can_alight_surface_rail() {
            "Surface train   /   E steps onto the platform".into()
        } else if pose.berth.is_some() {
            "Surface train   /   Waiting for a clear platform".into()
        } else {
            format!(
                "Surface train   /   Next station in {}",
                format_eta(eta_seconds(world, pose.ticks_until_stop))
            )
        });
    }
    let (line, stop) = world.nearby_surface_rail_within(4)?;
    let pose = world.surface_rail_pose(line)?;
    let instruction = if world.nearby_surface_rail() != Some((line, stop)) {
        "Move to the boarding strip".into()
    } else if pose.berth == Some(stop) {
        if pose.passengers >= pose.capacity {
            "Carriage full".into()
        } else {
            "E boards the surface train".into()
        }
    } else {
        format!(
            "Arriving in {}",
            format_eta(eta_seconds(world, world.surface_rail_eta(line, stop)?))
        )
    };
    Some(format!("Rail platform   /   {instruction}"))
}

/// Transform rebasing a showcase spur track baked around `spur_origin` into `render_origin`
/// using exact signed `i32` subtraction before `f32` conversion (`ground_rel`).
pub(crate) fn spur_rebase_transform(spur_origin: Point, render_origin: Point) -> Transform {
    Transform::from_translation(ground_rel(spur_origin, render_origin))
}

/// Canonical `(posture, pose_hint)` for Siemens Venture railcar seats (`0` = cab operator, `1..4` = riders).
#[inline]
pub(crate) fn railcar_occupant_pose(slot: usize) -> (ActorPosture, Cc0PoseHint) {
    if slot == 0 {
        (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
    } else {
        (ActorPosture::SitTable, Cc0PoseHint::None)
    }
}

struct RailcarView {
    line: Point,
    root: Entity,
    roof: Entity,
    occupants: [Option<Entity>; 4],
    occupant_visible: [bool; 4],
    spur_track: Option<Entity>,
    spur_origin: Point,
}

impl RailcarView {
    fn spawn_occupants(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        line: Point,
        root_pose: Transform,
    ) -> [Option<Entity>; 4] {
        let Some(reg) = registry else {
            return [None; 4];
        };
        let cab = root_pose.rotation * Vec3::NEG_Z;
        let yaw = grocery_clerk::forward_yaw_rad([cab.x, cab.z]);
        std::array::from_fn(|idx| {
            let actor_id = 0x5241_494C_0000_0000_u64
                ^ (((line.x as i64 as u64) & 0xFFFF_FFFF) << 16)
                ^ ((line.y as i64 as u64) & 0xFFFF)
                ^ (idx as u64 + 1);
            let dna = if idx == 0 {
                grocery_clerk::role_dna(actor_id, "Train Operator", InteriorUse::Service)
            } else {
                let age = (23 + ((actor_id.wrapping_mul(37)) % 38)) as u8;
                ResidentDNA::from_stable_id(actor_id, age, Temperament::Steady)
            };
            let world_pos = root_pose.transform_point(SURFACE_RAIL_CABIN_SEATS[idx]);
            let (posture, pose_hint) = railcar_occupant_pose(idx);
            // Operator (`idx == 0`) stays visible at all times (ISO & ArchViz); passengers show during cutaway.
            let visibility = if idx == 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let ent = grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("RailcarOccupantCC0_{idx}_{actor_id}"),
                format!("railcar_occupant_{idx}_{actor_id}"),
                actor_id,
                dna,
                world_pos,
                yaw,
                posture,
                pose_hint,
                ActorHeldProp::None,
                idx == 0,
                idx as f32 * 0.41,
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
        if let Some(track) = self.spur_track {
            commands.entity(track).despawn();
        }
    }
}

#[derive(Default)]
pub(crate) struct Scene {
    car: Option<RailcarView>,
}

fn spawn_showcase_spur(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    world: &Sandbox,
    anchor: Point,
    forward: [f32; 2],
    origin: Point,
) -> Entity {
    let mut batch = Batch::default();
    let dir = Vec3::new(forward[0], 0.0, forward[1]).normalize_or(Vec3::X);
    let rot = rotation([dir.x, dir.z]);
    let right = rot * Vec3::X;
    let rel = ground_rel(anchor, origin);
    let base_y = terrain_y(world, origin, rel.x, rel.z);
    let base = rel + Vec3::Y * base_y;
    batch.oriented_box(
        base + dir * 24.0 + Vec3::Y * 0.035,
        Vec3::new(3.5, 0.07, 78.0),
        rot,
        color([0.42, 0.40, 0.37], 1.0),
    );
    for step in -17..=74 {
        let s = step as f32 * 0.85;
        batch.oriented_box(
            base + dir * s + Vec3::Y * 0.095,
            Vec3::new(2.5, 0.05, 0.22),
            rot,
            color([0.33, 0.24, 0.17], 1.0),
        );
    }
    for lat in [-0.7175_f32, 0.7175_f32] {
        batch.oriented_box(
            base + dir * 24.0 + right * lat + Vec3::Y * 0.16,
            Vec3::new(0.09, 0.10, 78.0),
            rot,
            color([0.52, 0.54, 0.57], 1.0),
        );
    }
    let _ = Lod::Near;
    commands
        .spawn((
            Mesh3d(meshes.add(batch.into_mesh())),
            MeshMaterial3d(assets.material.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
        ))
        .id()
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
    mut scene: Local<Scene>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let Some(line) = active_line(world) else {
        if let Some(old) = scene.car.take() {
            old.despawn(&mut commands);
        }
        return;
    };
    let Some(pose) = world.surface_rail_pose(line) else {
        return;
    };
    if s_dist(pose.anchor, world.player()) > VIEW_METRES
        && world.vehicle_cutaway_target() != Some(VehicleCutawayKind::SurfaceRail)
    {
        if let Some(old) = scene.car.take() {
            old.despawn(&mut commands);
        }
        return;
    }

    let root_pose = body_pose(world, &pose, origin);
    let rebuild = scene.car.as_ref().is_none_or(|v| v.line != line);
    if rebuild {
        if let Some(old) = scene.car.take() {
            old.despawn(&mut commands);
        }
        let root = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(CAR))),
                root_pose,
                Visibility::Inherited,
            ))
            .id();
        let owner = VehicleCutawayOwner(VehicleCutawayTarget::SurfaceRail(line));
        let roof = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(ROOF))),
                VehicleCutawayRoof(VehicleCutawayKind::SurfaceRail),
                owner,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        for z in [-6.5_f32, 0.0, 6.5] {
            commands.spawn((
                VehicleCutawayLight(VehicleCutawayKind::SurfaceRail),
                owner,
                PointLight {
                    color: Color::srgb(1.0, 0.96, 0.88),
                    intensity: 0.0,
                    range: 10.5,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 3.15, z),
                ChildOf(root),
            ));
        }
        let occupants =
            RailcarView::spawn_occupants(&mut commands, registry.as_deref(), line, root_pose);
        let needs_spur = !matches!(
            world.worldgen(),
            WorldSource::Region(r) if r.features().pcg_v2
        );
        let spur_track = needs_spur.then(|| {
            spawn_showcase_spur(
                &mut commands,
                &mut meshes,
                &assets,
                world,
                line,
                pose.forward,
                origin,
            )
        });
        scene.car = Some(RailcarView {
            line,
            root,
            roof,
            occupants,
            occupant_visible: [true, false, false, false],
            spur_track,
            spur_origin: origin,
        });
    }

    if let Some(view) = scene.car.as_mut() {
        if view.occupants[0].is_none() && registry.is_some() {
            view.occupants = RailcarView::spawn_occupants(
                &mut commands,
                registry.as_deref(),
                view.line,
                root_pose,
            );
            view.occupant_visible = [true, false, false, false];
        }
        if let Ok(mut t) = transforms.get_mut(view.root) {
            *t = root_pose;
        } else {
            commands.entity(view.root).insert(root_pose);
        }
        if let Some(track) = view.spur_track {
            let track_tf = spur_rebase_transform(view.spur_origin, origin);
            if let Ok(mut t) = transforms.get_mut(track) {
                *t = track_tf;
            } else {
                commands.entity(track).insert(track_tf);
            }
        }
        let cutaway = super::active_vehicle_cutaway_target(world)
            == Some(VehicleCutawayTarget::SurfaceRail(view.line));
        commands.entity(view.roof).insert(if cutaway {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let cab = root_pose.rotation * Vec3::NEG_Z;
        let yaw = grocery_clerk::forward_yaw_rad([cab.x, cab.z]);
        for (idx, seat) in SURFACE_RAIL_CABIN_SEATS.iter().copied().enumerate() {
            let Some(ent) = view.occupants[idx] else {
                continue;
            };
            let visible = idx == 0 || cutaway;
            if view.occupant_visible[idx] != visible {
                view.occupant_visible[idx] = visible;
                commands.entity(ent).insert(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if visible && let Ok((mut actor, mut tf)) = sim_actors.get_mut(ent) {
                let world_pos = root_pose.transform_point(seat);
                let (posture, pose_hint) = railcar_occupant_pose(idx);
                grocery_clerk::update_transit_cc0_actor(
                    &mut actor,
                    &mut tf,
                    world_pos,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_rail_spur_rebases_cleanly_on_origin_shift_and_interact_hint_work() {
        let initial_origin = Point::new(-32, 48);
        let shifted_origin = Point::new(16, 16);
        let tf = spur_rebase_transform(initial_origin, shifted_origin);
        assert!((tf.translation.x - (-48.0)).abs() < 1e-4);
        assert!((tf.translation.z - 32.0).abs() < 1e-4);
        assert_eq!(
            spur_rebase_transform(initial_origin, initial_origin).translation,
            Vec3::ZERO
        );
        // Verify exact i32-first spur rebasing at 250 km regional coordinates (0 ULP error).
        let far_spur = Point::new(-251_309, 254_812);
        let far_origin = Point::new(-251_300, 254_800);
        assert_eq!(
            spur_rebase_transform(far_spur, far_origin).translation,
            Vec3::new(-9.0, 0.0, 12.0)
        );
        assert_eq!(
            railcar_occupant_pose(0),
            (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
        );
        assert_eq!(
            railcar_occupant_pose(1),
            (ActorPosture::SitTable, Cc0PoseHint::None)
        );

        let mut world = Sandbox::new(42);
        let line = world.player();
        assert_eq!(
            world.board_surface_rail_at(line, 0, true),
            SurfaceRailAction::Boarded
        );
        let ride_hint = hint(&world).expect("riding surface rail produces a live hint");
        assert!(ride_hint.contains("Surface train"));
        let mut expedition = Expedition::test_instance(world);
        let action = interact(&mut expedition);
        assert_eq!(action, Some(SurfaceRailAction::Alighted));
        assert!(expedition.world.riding_surface_rail().is_none());
    }

    #[test]
    fn live_train_keeps_both_wheelsets_and_seats_aligned_during_the_round_trip() {
        use worldgen::regional::PassengerService;
        let span = PassengerService::HALF_WHEELBASE_M as f32;
        for seed in [42, 573114, 99173] {
            let mut w = crate::StartSite::VehicleCutaway(VehicleCutawayKind::SurfaceRail)
                .start_with_options(seed, true, true, true)
                .expect("boarding");
            let line = active_line(&w).expect("service");
            let half = w.surface_rail_eta(line, 1).expect("return stop");
            let mut previous = 0;
            let mut samples = 0;
            let mut worst = 0.0_f32;
            let mut terminal = None;
            let mut peak_pitch = 0.0_f32;
            for t in [
                0,
                10,
                20,
                half / 4,
                half / 2,
                3 * half / 4,
                half - 20,
                half - 2,
                half,
                half + 6,
                half + 12,
                half + half / 2,
                2 * half,
            ] {
                while previous < t {
                    let n = (t - previous).min(2048);
                    w.advance_time(WORLD_TICK * n as u32);
                    previous += n;
                }
                assert_eq!(w.inhabitant_tick(), t);
                assert_eq!(active_line(&w), Some(line));
                let pose = w.surface_rail_pose(line).expect("scheduled train");
                let origin = pose.anchor.chunk().origin();
                let tf = body_pose(&w, &pose, origin);
                let WorldSource::Region(r) = w.worldgen() else {
                    panic!("region")
                };
                for (p, z) in pose.bogies.expect("survey").into_iter().zip([span, -span]) {
                    let wheel = tf.transform_point(Vec3::Z * z);
                    let survey = Vec3::new(
                        (p[0] - f64::from(origin.x)) as f32,
                        r.rail_head_y(p).expect("survey") as f32,
                        (p[1] - f64::from(origin.y)) as f32,
                    );
                    let error = wheel.distance(survey);
                    assert!(error < 0.028, "{seed} {t} wheel deviation {error}");
                    worst = worst.max(error);
                    samples += 1;
                }
                let axis = tf.rotation * Vec3::NEG_Z;
                peak_pitch = peak_pitch.max(axis.y.abs());
                assert!(axis.y.abs() < 0.09);
                let seat = rider_position(&w, origin).expect("riding");
                assert!(seat.distance(tf.transform_point(SEAT_LOCAL)) < 0.001);
                let shift = Point::new(origin.x + 72, origin.y - 24);
                let rebased = rider_position(&w, shift).expect("riding") + Vec3::new(72., 0., -24.);
                assert!(seat.distance(rebased) < 0.001);
                if t == half - 2 {
                    terminal = Some(axis);
                }
                if t == half || t == half + 6 {
                    assert!(
                        terminal.expect("arrival").dot(axis) > 0.9999,
                        "train flipped in berth"
                    );
                    assert!(w.can_alight_surface_rail());
                }
            }
            eprintln!(
                "seed {seed} {samples} bogie contacts, max error {worst:.4}m, vertical component {peak_pitch:.4}"
            );
            assert_eq!(w.alight_surface_rail(), SurfaceRailAction::Alighted);
        }
    }

    #[test]
    fn surface_rail_body_aligns_parallel_to_station_platform_tangent_and_formats_eta() {
        let world = crate::StartSite::VehicleCutaway(VehicleCutawayKind::SurfaceRail)
            .start_with_options(573_114, true, true, true)
            .expect("fitted surface rail cutaway sandbox");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let line = active_line(&world).expect("active surface rail line");
        let pose = world.surface_rail_pose(line).expect("surface rail pose");
        let [tx, tz] = super::super::chunk::surface_rail_station_tangent(region, line);
        let car_tf = body_pose(&world, &pose, line);
        // Local `-Z` of the Siemens Venture car points forward along the rails.
        let car_forward = car_tf.rotation * Vec3::NEG_Z;
        let dot = (car_forward.x as f64 * tx + car_forward.z as f64 * tz).abs();
        assert!(
            dot > 0.999,
            "railcar axis ({:.4}, {:.4}) must align parallel to station tangent ({:.4}, {:.4}), dot={:.5}",
            car_forward.x,
            car_forward.z,
            tx,
            tz,
            dot
        );
        assert_eq!(format_eta(42), "42 s");
        assert_eq!(format_eta(125), "2m 05s");
        assert_eq!(format_eta(8_187), "2h 16m");
    }
}
