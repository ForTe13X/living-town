//! A moving tread band, its housing and the guarded concourse opening.

use super::{Batch, FLOOR, Surface, Tint, ViewAssets, color, ground};
use crate::Expedition;
use bevy::{light::NotShadowCaster, prelude::*};
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{BuildingKind, Point, hotel::HotelEscalator};

const RUN: f32 = 10.0;
const RISE: f32 = 3.85;
const LEVEL_END: f32 = 1.25;
const PITCH: f32 = 0.4;
const SECTIONS: [f32; 4] = [-0.18, LEVEL_END, RUN - LEVEL_END, RUN + 0.16];

fn rise_at(distance: f32) -> f32 {
    let incline = (distance - LEVEL_END) / (RUN - 2.0 * LEVEL_END);
    RISE * incline.clamp(0.0, 1.0)
}

fn machine_origin(layout: HotelEscalator, origin: Point) -> Vec3 {
    ground(layout.lower.point) - ground(origin) + ground(layout.other_lane) * 0.5 + Vec3::Y * FLOOR
}

pub(crate) fn rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    let ride = world.hotel_escalator_motion()?;
    Some(
        machine_origin(ride.layout, origin)
            + ground(ride.layout.inward) * ride.distance
            + Vec3::Y * rise_at(ride.distance),
    )
}

fn beam(batch: &mut Batch, a: Vec3, b: Vec3, width: f32, depth: f32, tint: Tint) {
    let delta = b - a;
    batch.surface_oriented_box(
        a.lerp(b, 0.5),
        Vec3::new(width, depth, delta.length() + 0.014),
        Quat::from_rotation_arc(Vec3::Z, delta.normalize()),
        tint,
        Surface::Concrete,
    );
}

fn machinery() -> (Batch, Batch) {
    let steel = color([0.42, 0.48, 0.50], 1.0);
    let dark = color([0.075, 0.087, 0.095], 1.0);
    let rubber = color([0.079, 0.090, 0.089], 1.0);
    let brass = color([0.87, 0.63, 0.24], 1.0);
    let mut housing = Batch::default();
    let mut glazing = Batch::default();
    for sign in [-1.0, 1.0] {
        let side = sign * 0.76;
        for pair in SECTIONS.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let along = |d, h| Vec3::new(side, rise_at(d) + h, d);
            beam(
                &mut housing,
                along(a, -0.24),
                along(b, -0.24),
                0.22,
                0.46,
                steel,
            );
            beam(
                &mut housing,
                along(a, -0.03),
                along(b, -0.03),
                0.24,
                0.09,
                dark,
            );
            beam(
                &mut housing,
                along(a, 0.97),
                along(b, 0.97),
                0.13,
                0.093,
                rubber,
            );
            beam(
                &mut housing,
                along(a, 0.92),
                along(b, 0.92),
                0.11,
                0.031,
                steel,
            );
            let pane = [
                along(a, 0.12),
                along(b, 0.12),
                along(b, 0.89),
                along(a, 0.89),
            ];
            glazing.face(pane, [1.0; 4]);
        }
        for d in SECTIONS {
            housing.surface_box(
                Vec3::new(side, rise_at(d) + 0.48, d),
                Vec3::new(0.09, 0.89, 0.075),
                steel,
                Surface::Sheet,
            );
        }
        for index in 0..7 {
            let d = 0.10 + index as f32 * 0.092;
            housing.surface_box(
                Vec3::new(sign * 0.875, -0.17, d),
                Vec3::new(0.012, 0.12, 0.027),
                dark,
                Surface::Concrete,
            );
        }
    }
    for (d, h) in [(0.0, 0.0), (RUN, RISE)] {
        housing.surface_box(
            Vec3::new(0.0, h + 0.011, d),
            Vec3::new(1.73, 0.032, 0.71),
            steel,
            Surface::Sheet,
        );
        for index in -10..=10 {
            housing.surface_box(
                Vec3::new(index as f32 * 0.061, h + 0.029, d),
                Vec3::new(0.016, 0.005, 0.50),
                dark,
                Surface::Concrete,
            );
        }
        housing.surface_box(
            Vec3::new(0.0, h + 0.030, d + if d == 0.0 { 0.31 } else { -0.31 }),
            Vec3::new(1.40, 0.009, 0.045),
            brass,
            Surface::Sheet,
        );
    }
    (housing, glazing)
}

fn tread() -> Batch {
    let mut batch = Batch::default();
    let rubber = color([0.14, 0.155, 0.16], 1.0);
    let ribs = color([0.28, 0.31, 0.31], 1.0);
    let brass = color([0.89, 0.64, 0.24], 1.0);
    batch.surface_box(
        Vec3::new(0.0, -0.10, 0.0),
        Vec3::new(1.22, 0.20, 0.398),
        rubber,
        Surface::Concrete,
    );
    for index in -8..=8 {
        batch.horizontal(
            Vec3::new(index as f32 * 0.063, 0.001, 0.0),
            Vec2::new(0.024, 0.376),
            ribs,
        );
    }
    for x in [-0.582, 0.582] {
        batch.horizontal(Vec3::new(x, 0.003, 0.), Vec2::new(0.023, 0.387), brass);
    }
    batch
}

fn concourse_guard() -> Batch {
    let mut guard = Batch::default();
    let steel = color([0.43, 0.49, 0.50], 1.0);
    let side = 1.06;
    let rear = 0.43;
    let nose = 9.46;
    let slab = RISE + 0.018;
    for x in [-side, side] {
        for z in [rear, 2.75, 5.0, 7.25, nose] {
            guard.surface_box(
                Vec3::new(x, slab + 0.009, z),
                Vec3::new(0.12, 0.018, 0.12),
                steel,
                Surface::Sheet,
            );
            guard.surface_box(
                Vec3::new(x, slab + 0.53, z),
                Vec3::new(0.067, 1.04, 0.067),
                steel,
                Surface::Sheet,
            );
        }
        for y in [0.31, 0.66, 1.04] {
            beam(
                &mut guard,
                Vec3::new(x, slab + y, rear),
                Vec3::new(x, slab + y, nose),
                0.066,
                0.053,
                steel,
            );
        }
    }
    for y in [0.31, 0.66, 1.04] {
        beam(
            &mut guard,
            Vec3::new(-side, slab + y, rear),
            Vec3::new(side, slab + y, rear),
            0.066,
            0.053,
            steel,
        );
    }
    guard
}

#[derive(Component)]
pub(crate) struct MovingTread(u8);

#[derive(Default)]
pub(crate) struct Scene {
    placed: Option<(HotelEscalator, Point, bool, Entity)>,
    tread: Handle<Mesh>,
    glass: Handle<StandardMaterial>,
}

fn tread_pose(index: u8, phase: f32) -> Transform {
    let distance = f32::from(index) * PITCH + phase;
    Transform::from_xyz(0.0, rise_at(distance), distance)
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut scene: Local<Scene>,
    mut steps: Query<(&MovingTread, &mut Transform)>,
) {
    let world = &expedition.world;
    let fitted = world
        .active_building_plan()
        .filter(|plan| plan.kind == BuildingKind::Hotel && world.player_level() <= 1)
        .and_then(|plan| match world.worldgen() {
            WorldSource::Region(region) => region.hotel_building_at(plan.id)?.escalator(),
            _ => None,
        });
    let Some(layout) = fitted else {
        if let Some((_, _, _, root)) = scene.placed.take() {
            commands.entity(root).despawn();
        }
        return;
    };
    let phase = world.hotel_escalator_phase();
    let upper = world.player_level() == 1;
    let render_origin = expedition.render_origin;
    if scene.placed.is_some_and(|(old, origin, guard, _)| {
        (old, origin, guard) == (layout, render_origin, upper)
    }) {
        for (step, mut transform) in &mut steps {
            *transform = tread_pose(step.0, phase);
        }
        return;
    }
    if let Some((_, _, _, root)) = scene.placed.take() {
        commands.entity(root).despawn();
    }
    if scene.tread == Handle::default() {
        scene.tread = meshes.add(tread().into_mesh());
        scene.glass = materials.add(StandardMaterial {
            base_color: Color::srgba(0.26, 0.50, 0.55, 0.34),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            perceptual_roughness: 0.24,
            metallic: 0.08,
            ..default()
        });
    }
    let center = machine_origin(layout, render_origin);
    let bearing = (layout.inward.x as f32).atan2(layout.inward.y as f32);
    let root = commands
        .spawn((
            Transform::from_translation(center).with_rotation(Quat::from_rotation_y(bearing)),
            Visibility::Inherited,
        ))
        .id();
    let (housing, glazing) = machinery();
    housing.spawn(&mut commands, &mut meshes, &assets, root);
    commands.spawn((
        Mesh3d(meshes.add(glazing.into_mesh())),
        MeshMaterial3d(scene.glass.clone()),
        Transform::IDENTITY,
        NotShadowCaster,
        ChildOf(root),
    ));
    if upper {
        concourse_guard().spawn(&mut commands, &mut meshes, &assets, root);
    }
    for index in 0..25 {
        commands.spawn((
            MovingTread(index),
            Mesh3d(scene.tread.clone()),
            MeshMaterial3d(assets.material.clone()),
            tread_pose(index, phase),
            ChildOf(root),
        ));
    }
    scene.placed = Some((layout, render_origin, upper, root));
}
