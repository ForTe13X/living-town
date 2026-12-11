//! Surface passenger rail vehicle, showcase spur track, and cabin cutaway projection.
#![warn(clippy::unwrap_used)]

use super::{
    Batch, Lod, VehicleCutawayLight, VehicleCutawayRoof, ViewAssets, color,
    compound_grocery::grocery_clerk::{Clerk, ClerkLoad, ClerkMotion},
    ground, terrain_y,
};
use crate::Expedition;
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{Sandbox, SurfaceRailPose, VehicleCutawayKind, WorldSource};
use worldgen::Point;

const CAR: &str = "kits/models/transit175-surface-railcar.glb";
const ROOF: &str = "kits/models/transit175-surface-railroof.glb";
const VIEW_METRES: u32 = 96;
const RAIL_HEIGHT: f32 = 0.21;
const SEAT_LOCAL: Vec3 = Vec3::new(-1.16, 1.06, -3.00);

fn rotation([x, z]: [f32; 2]) -> Quat {
    Quat::from_rotation_y((-x).atan2(-z))
}

fn active_line(world: &Sandbox) -> Option<Point> {
    if let Some(ride) = world.active_surface_rail() {
        return Some(ride.line);
    }
    let player = world.player();
    if let WorldSource::Region(region) = world.worldgen()
        && let Some(stop) = region
            .surface_rail_stops()
            .iter()
            .min_by_key(|s| s.id.x.abs_diff(player.x) + s.id.y.abs_diff(player.y))
        && (s_dist(stop.id, player) <= VIEW_METRES
            || world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail))
    {
        return Some(stop.id);
    }
    (world.inspect_vehicle_cutaway() == Some(VehicleCutawayKind::SurfaceRail)).then_some(player)
}

fn s_dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn body_pose(world: &Sandbox, pose: &SurfaceRailPose, origin: Point) -> Transform {
    let [x, z] = pose.position;
    let dx = x - origin.x as f32;
    let dz = z - origin.y as f32;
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
    Some(world.surface_rail_pose(line)?.forward)
}

struct RailcarView {
    line: Point,
    root: Entity,
    roof: Entity,
    passengers: [(Entity, Clerk); 4],
    spur_track: Option<Entity>,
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
    let base_y = terrain_y(
        world,
        origin,
        (anchor.x - origin.x) as f32,
        (anchor.y - origin.y) as f32,
    );
    let base = ground(anchor) - ground(origin) + Vec3::Y * base_y;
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
    let Some(line) = active_line(world) else {
        if let Some(old) = scene.car.take() {
            commands.entity(old.root).despawn();
            if let Some(track) = old.spur_track {
                commands.entity(track).despawn();
            }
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
            commands.entity(old.root).despawn();
            if let Some(track) = old.spur_track {
                commands.entity(track).despawn();
            }
        }
        return;
    }

    let rebuild = scene.car.as_ref().is_none_or(|v| v.line != line);
    if rebuild {
        if let Some(old) = scene.car.take() {
            commands.entity(old.root).despawn();
            if let Some(track) = old.spur_track {
                commands.entity(track).despawn();
            }
        }
        let root = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(CAR))),
                body_pose(world, &pose, origin),
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(ROOF))),
                VehicleCutawayRoof(VehicleCutawayKind::SurfaceRail),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        for z in [-6.5_f32, 0.0, 6.5] {
            commands.spawn((
                VehicleCutawayLight(VehicleCutawayKind::SurfaceRail),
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
        let seat_offsets = [
            Vec3::new(-0.68, 1.04, -5.24),
            Vec3::new(1.16, 1.04, 0.85),
            Vec3::new(-1.16, 1.04, -7.48),
            // Railcar operator seated inside the forward Siemens Venture cab console.
            Vec3::new(0.36, 1.06, -11.35),
        ];
        let passengers = [0usize, 1, 2, 3].map(|idx| {
            let p_root = commands
                .spawn((
                    Transform::from_translation(seat_offsets[idx]),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id();
            let seed_id = ((line.x as i64 as u64) << 32)
                ^ (line.y as i64 as u64)
                ^ (0x5241_494C + (idx as u64) * 29);
            let role_use = if idx == 3 {
                worldgen::furnishing::InteriorUse::Service
            } else {
                worldgen::furnishing::InteriorUse::Domestic
            };
            let person = Clerk::attach_for_pooled(
                commands_ref(&mut commands),
                &mut meshes,
                &assets,
                &mut pool,
                p_root,
                seed_id,
                role_use,
            );
            (p_root, person)
        });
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
            passengers,
            spur_track,
        });
    }

    if let Some(view) = scene.car.as_ref() {
        let tf = body_pose(world, &pose, origin);
        if let Ok(mut t) = transforms.get_mut(view.root) {
            *t = tf;
        } else {
            commands.entity(view.root).insert(tf);
        }
        let cutaway = world.vehicle_cutaway_target() == Some(VehicleCutawayKind::SurfaceRail);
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
        for (p_root, person) in &view.passengers {
            commands.entity(*p_root).insert(if cutaway {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if cutaway {
                person.apply_traveler_poses(
                    motion,
                    Vec3::ZERO,
                    true,
                    &mut commands,
                    &mut transforms,
                );
            }
        }
    }
}

#[inline]
fn commands_ref<'w, 's, 'a>(c: &'a mut Commands<'w, 's>) -> &'a mut Commands<'w, 's> {
    c
}
