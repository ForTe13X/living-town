//! Waterway ferry, timber pier berth, and enclosed cabin cutaway projection.
#![warn(clippy::unwrap_used)]

use super::{
    Batch, Surface, VehicleCutawayLight, VehicleCutawayOwner, VehicleCutawayRoof,
    VehicleCutawayTarget, ViewAssets, color,
    compound_grocery::grocery_clerk::{Clerk, ClerkLoad, ClerkMotion},
    ground, terrain_y,
};
use crate::{Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{FerryAction, FerryPose, Sandbox, VehicleCutawayKind, WORLD_TICK, WorldSource};
use worldgen::Point;

const HULL: &str = "kits/models/vehicle-ferry.glb";
const ROOF: &str = "kits/models/vehicle-ferry-roof.glb";
const VIEW_METRES: u32 = 96;
const SEAT_LOCAL: Vec3 = Vec3::new(1.78, 1.48, -1.0);

fn rotation([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

fn dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

pub(super) fn active_route(world: &Sandbox) -> Option<Point> {
    if let Some(ride) = world.active_ferry() {
        return Some(ride.route);
    }
    let player = world.player();
    if let WorldSource::Region(region) = world.worldgen()
        && let Some(cand) = region
            .ferry_routes()
            .iter()
            .min_by_key(|r| dist(r.id, player))
        && (dist(cand.id, player) <= VIEW_METRES
            || world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::Ferry))
    {
        return Some(cand.id);
    }
    (world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::Ferry)).then_some(player)
}

fn body_pose(world: &Sandbox, pose: &FerryPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    let dx = x - origin.x as f32;
    let dz = z - origin.y as f32;
    let water_y = terrain_y(world, origin, dx, dz);
    Transform::from_xyz(dx, water_y + 0.04, dz).with_rotation(rotation(pose.forward))
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let riding = world.active_ferry().is_some();
    let inspecting = world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::Ferry);
    if !riding && !inspecting {
        return None;
    }
    let route = active_route(world)?;
    let pose = world.ferry_pose(route)?;
    Some(body_pose(world, &pose, origin).transform_point(SEAT_LOCAL))
}

pub(crate) fn rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    let riding = world.active_ferry().is_some();
    let inspecting = world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::Ferry);
    if !riding && !inspecting {
        return None;
    }
    let route = active_route(world)?;
    Some(world.ferry_pose(route)?.forward)
}

fn eta_seconds(world: &Sandbox, ticks: u64) -> u64 {
    ((ticks as f32 - world.tick_fraction()).max(0.0) * WORLD_TICK.as_secs_f32()).ceil() as u64
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<FerryAction> {
    if expedition.stair_motion.is_some() || expedition.door_transfer.is_some() {
        return None;
    }
    let riding = expedition.world.riding_ferry().is_some();
    let action = if riding {
        expedition.world.alight_ferry()
    } else {
        let (route, stop) = expedition.world.nearby_ferry(3)?;
        expedition.world.board_ferry_at(route, stop, false)
    };
    expedition.status = match action {
        FerryAction::Boarded => "Boarded the waterway ferry.",
        FerryAction::Alighted => "Stepped onto the timber pier.",
        FerryAction::DoorsClosed => "Wait for the ferry to berth at the pier.",
        FerryAction::Full => "The ferry cabin is full. Wait for the next crossing.",
        FerryAction::NotAtPier => "Step onto the ferry pier edge.",
        FerryAction::AlreadyRiding => "Already aboard the ferry.",
        FerryAction::NotRiding => "Stand by a ferry pier.",
    }
    .into();
    if matches!(action, FerryAction::Boarded | FerryAction::Alighted) {
        expedition.path.clear();
        expedition.camera_focus = None;
        sound(expedition, Cue::Wood(action == FerryAction::Boarded));
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if let Some(route) = world.riding_ferry() {
        let pose = world.ferry_pose(route)?;
        return Some(if world.can_alight_ferry() {
            "Waterway ferry   /   E steps onto the pier".into()
        } else if pose.berth.is_some() {
            "Waterway ferry   /   Preparing to cast off".into()
        } else {
            format!(
                "Waterway ferry   /   Next pier in {} s",
                eta_seconds(world, pose.ticks_until_stop)
            )
        });
    }
    let (route, stop) = world.nearby_ferry(4)?;
    let pose = world.ferry_pose(route)?;
    let instruction = if pose.berth == Some(stop) {
        if pose.passengers >= pose.capacity {
            "Ferry full".into()
        } else {
            "E boards the ferry".into()
        }
    } else {
        format!(
            "Arriving in {} s",
            eta_seconds(world, pose.ticks_until_stop)
        )
    };
    Some(format!("Ferry pier   /   {instruction}"))
}

/// Transform rebasing a pier baked around `pier_origin` into the current `render_origin`.
pub(crate) fn pier_rebase_transform(pier_origin: Point, render_origin: Point) -> Transform {
    Transform::from_translation(ground(pier_origin) - ground(render_origin))
}

struct FerryView {
    route: Point,
    root: Entity,
    roof: Entity,
    passengers: [(Entity, Clerk, bool); 3],
    pier: Entity,
    pier_origin: Point,
}

#[derive(Default)]
pub(crate) struct Scene {
    ferry: Option<FerryView>,
}

fn spawn_pier(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    world: &Sandbox,
    route: Point,
    forward: [f32; 2],
    origin: Point,
) -> Entity {
    let mut batch = Batch::default();
    let route_info = match world.worldgen() {
        WorldSource::Region(region) => region.ferry_routes().iter().find(|r| r.id == route),
        _ => None,
    };
    let base_fwd = route_info.map_or(forward, |r| [r.forward[0] as f32, r.forward[1] as f32]);
    let rot = rotation(base_fwd);
    let right = rot * Vec3::X;
    let fwd = rot * Vec3::NEG_Z;
    let deck_tint = color([0.46, 0.34, 0.22], 1.0);
    let post_tint = color([0.28, 0.21, 0.14], 1.0);
    let mut add_berth = |channel_pt: Point, pier_pt: Point| {
        let dx = (channel_pt.x - origin.x) as f32;
        let dz = (channel_pt.y - origin.y) as f32;
        let water_y = terrain_y(world, origin, dx, dz);
        let base = ground(channel_pt) - ground(origin) + Vec3::Y * water_y;
        let to_bank = Vec3::new(
            (pier_pt.x - channel_pt.x) as f32,
            0.0,
            (pier_pt.y - channel_pt.y) as f32,
        );
        let side_sign = if to_bank.dot(right) > 0.05 { 1.0 } else { -1.0 };
        // Keep pier inner edge >= 4.00 m from channel centerline so it clears the 7.90 m catamaran beam.
        let deck_center = base + right * (side_sign * 5.20);
        batch.surface_oriented_box(
            deck_center + Vec3::Y * 0.56,
            Vec3::new(2.4, 0.16, 12.4),
            rot,
            deck_tint,
            Surface::Oak,
        );
        for side in [-1.0_f32, 1.0] {
            for along in [-5.4_f32, -1.8, 1.8, 5.4] {
                batch.surface_oriented_box(
                    deck_center + right * side + fwd * along + Vec3::Y * 0.16,
                    Vec3::new(0.24, 1.65, 0.24),
                    rot,
                    post_tint,
                    Surface::Oak,
                );
            }
        }
    };
    if let Some(info) = route_info {
        add_berth(info.channel_start, info.pier_a);
        if info.channel_end != info.channel_start {
            add_berth(info.channel_end, info.pier_b);
        }
    } else {
        add_berth(route, route);
    }
    commands
        .spawn((
            Mesh3d(meshes.add(batch.into_mesh())),
            MeshMaterial3d(assets.material.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
        ))
        .id()
}

pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<super::inhabited::CharacterAssetPool>,
    mut transforms: Query<&mut Transform>,
    expedition: Res<Expedition>,
    mut scene: Local<Scene>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let Some(route) = active_route(world) else {
        if let Some(old) = scene.ferry.take() {
            commands.entity(old.root).despawn();
            commands.entity(old.pier).despawn();
        }
        return;
    };
    let Some(pose) = world.ferry_pose(route) else {
        return;
    };
    if dist(pose.anchor, world.player()) > VIEW_METRES
        && world.vehicle_cutaway_target() != Some(VehicleCutawayKind::Ferry)
    {
        if let Some(old) = scene.ferry.take() {
            commands.entity(old.root).despawn();
            commands.entity(old.pier).despawn();
        }
        return;
    }

    let rebuild = scene.ferry.as_ref().is_none_or(|v| v.route != route);
    if rebuild {
        if let Some(old) = scene.ferry.take() {
            commands.entity(old.root).despawn();
            commands.entity(old.pier).despawn();
        }
        let root = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(HULL))),
                body_pose(world, &pose, origin),
                Visibility::Inherited,
            ))
            .id();
        let owner = VehicleCutawayOwner(VehicleCutawayTarget::Ferry(route));
        let roof = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(ROOF))),
                VehicleCutawayRoof(VehicleCutawayKind::Ferry),
                owner,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        for z in [-3.2_f32, 3.2] {
            commands.spawn((
                VehicleCutawayLight(VehicleCutawayKind::Ferry),
                owner,
                PointLight {
                    color: Color::srgb(1.0, 0.94, 0.82),
                    intensity: 0.0,
                    range: 12.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 3.25, z),
                ChildOf(root),
            ));
        }
        let seat_offsets = [
            (Vec3::new(-1.78, 1.48, -2.55), true),
            (Vec3::new(1.78, 1.48, 2.10), true),
            // Standing ferry captain behind the forward 26 m catamaran helm console.
            (Vec3::new(0.0, 1.48, -5.35), false),
        ];
        let passengers = [0usize, 1, 2].map(|idx| {
            let (offset, seated) = seat_offsets[idx];
            let p_root = commands
                .spawn((
                    Transform::from_translation(offset),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id();
            let seed_id = ((route.x as i64 as u64) << 32)
                ^ (route.y as i64 as u64)
                ^ (0x4645_5252 + (idx as u64) * 31);
            let role_use = if seated {
                worldgen::furnishing::InteriorUse::Domestic
            } else {
                worldgen::furnishing::InteriorUse::Service
            };
            let person = Clerk::attach_for_pooled(
                &mut commands,
                &mut meshes,
                &assets,
                &mut pool,
                p_root,
                seed_id,
                role_use,
            );
            (p_root, person, seated)
        });
        let pier = spawn_pier(
            &mut commands,
            &mut meshes,
            &assets,
            world,
            route,
            pose.forward,
            origin,
        );
        scene.ferry = Some(FerryView {
            route,
            root,
            roof,
            passengers,
            pier,
            pier_origin: origin,
        });
    }

    if let Some(view) = scene.ferry.as_ref() {
        let tf = body_pose(world, &pose, origin);
        if let Ok(mut t) = transforms.get_mut(view.root) {
            *t = tf;
        } else {
            commands.entity(view.root).insert(tf);
        }
        let pier_tf = pier_rebase_transform(view.pier_origin, origin);
        if let Ok(mut t) = transforms.get_mut(view.pier) {
            *t = pier_tf;
        } else {
            commands.entity(view.pier).insert(pier_tf);
        }
        let cutaway = super::active_vehicle_cutaway_target(world)
            == Some(VehicleCutawayTarget::Ferry(view.route));
        commands.entity(view.roof).insert(if cutaway {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let motion = ClerkMotion {
            walk_metres: 0.0,
            stride: 0.0,
            load: ClerkLoad::Empty,
        };
        for (p_root, person, seated) in &view.passengers {
            commands.entity(*p_root).insert(if cutaway {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if cutaway {
                person.apply_traveler_poses(
                    motion,
                    Vec3::ZERO,
                    *seated,
                    &mut commands,
                    &mut transforms,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ferry_pier_rebases_cleanly_on_origin_shift_and_interact_hint_work() {
        let initial_origin = Point::new(16, 32);
        let shifted_origin = Point::new(64, 16);
        let tf = pier_rebase_transform(initial_origin, shifted_origin);
        assert!((tf.translation.x - (-48.0)).abs() < 1e-4);
        assert!((tf.translation.z - 16.0).abs() < 1e-4);
        assert_eq!(
            pier_rebase_transform(initial_origin, initial_origin).translation,
            Vec3::ZERO
        );

        let mut world = Sandbox::new(42);
        let route = world.player();
        assert_eq!(world.board_ferry_at(route, 0, true), FerryAction::Boarded);
        let ride_hint = hint(&world).expect("riding ferry produces a live hint");
        assert!(ride_hint.contains("Waterway ferry"));
        let mut expedition = Expedition::test_instance(world);
        let action = interact(&mut expedition);
        assert_eq!(action, Some(FerryAction::Alighted));
        assert!(expedition.world.riding_ferry().is_none());
    }
}
