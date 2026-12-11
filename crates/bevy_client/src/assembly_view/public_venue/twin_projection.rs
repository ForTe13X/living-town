//! The occupied hall or its upstairs booth selects a physical screen. The film
//! runs from that booth's saved clock and stock, so the two halls can differ.
use super::*;
use std::collections::BTreeSet;
use worldgen::regional::venue::twin::Auditorium;

const REELS: [&str; 2] = [
    "kits/models/wetland-reel.jpg",
    "kits/models/observatory-reel.jpg",
];

#[derive(Default)]
pub(crate) struct State {
    site: Option<(u64, Point, i8, Point)>,
    room: BTreeSet<Point>,
    screen: Option<(Point, u8)>,
    showing: Option<(Point, Point, i8, u8, Entity)>,
    mesh: Option<Handle<Mesh>>,
    light_mesh: Option<Handle<Mesh>>,
    light_material: Option<Handle<StandardMaterial>>,
    material: Option<Handle<StandardMaterial>>,
    frame: Option<u32>,
}

pub(super) fn operator_screen(
    halls: &[Auditorium],
    room: &BTreeSet<Point>,
    level: i8,
) -> Option<(Point, u8)> {
    let hall = halls.iter().find(|a| {
        [a.screen, a.projector]
            .into_iter()
            .any(|s| s.level == level && room.contains(&s.point))
    })?;
    let direction = hall.facing;
    let facing = SIDES
        .iter()
        .position(|(x, y)| (*x, *y) == (-direction[0], -direction[1]))? as u8;
    Some((hall.screen.point, facing))
}

pub(crate) fn project(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    images: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut state: Local<State>,
) {
    let world = &expedition.world;
    let level = world.player_level();
    let origin = expedition.render_origin;
    let halls = world.cinema_auditoriums();
    let key = halls
        .and_then(|halls| halls.first())
        .map(|hall| (world.seed(), hall.screen.point, level, origin));
    if key != state.site || (key.is_some() && !state.room.contains(&world.player())) {
        state.site = key;
        state.room.clear();
        state.screen = None;
        if let Some(halls) = halls
            && let Some(floor) = world.active_interior().and_then(|s| s.floor(level))
        {
            state.room = floor.room_region(world.player(), |_| true);
            // A threshold has no same-room component. Cache it for this position too.
            state.room.insert(world.player());
            state.screen = operator_screen(halls, &state.room, level);
        }
    }
    let playing = state.screen.and_then(|(screen, facing)| {
        let show = world.cinema_show(screen)?;
        show.playing
            .then_some((screen, facing, show.program, show.elapsed_ticks))
    });
    if state
        .showing
        .map(|(screen, origin, level, program, _)| (screen, origin, level, program))
        != playing.map(|(screen, _, program, _)| (screen, origin, level, program))
    {
        if let Some((_, _, _, _, entity)) = state.showing.take() {
            commands.entity(entity).despawn();
        }
        state.frame = None;
    }
    let Some((screen, facing, program, elapsed)) = playing else {
        return;
    };
    if state.showing.is_none() {
        let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
        if level == 1 {
            // The running lamp belongs on the seated side of the *selected* machine.
            // An auditorium-sized image on an upstairs booth wall would be misplaced.
            let hall = halls
                .unwrap()
                .iter()
                .find(|h| h.screen.point == screen)
                .unwrap();
            let machine = Quat::from_rotation_y(-FRAC_PI_2 * f32::from((facing + 2) % 4));
            let center = ground(hall.projector.point) - ground(origin)
                + Vec3::Y * (FLOOR + storey_elevation(BuildingKind::Civic, 1))
                + machine * Vec3::new(0.044, 1.197, -0.340);
            let mesh = state
                .light_mesh
                .get_or_insert_with(|| meshes.add(Cuboid::new(0.095, 0.077, 0.015)))
                .clone();
            let mat = state
                .light_material
                .get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgb(0.96, 0.90, 0.72),
                        emissive: LinearRgba::rgb(1.9, 1.63, 1.02),
                        ..default()
                    })
                })
                .clone();
            let id = commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_translation(center).with_rotation(machine),
                ))
                .id();
            state.showing = Some((screen, origin, level, program, id));
            return;
        }
        let center = ground(screen) - ground(origin)
            + Vec3::Y * (FLOOR + twin::CANVAS_CENTER)
            + rot * Vec3::new(0., 0., 0.182);
        let mat = state
            .material
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    unlit: true,
                    ..default()
                })
            })
            .clone();
        if let Some(mut m) = materials.get_mut(&mat) {
            m.base_color_texture = Some(images.load(REELS[usize::from(program)]));
        }
        let h = twin::CANVAS_HEIGHT - 0.08;
        let mesh = state
            .mesh
            .get_or_insert_with(|| meshes.add(Rectangle::new(h * 16. / 9., h)))
            .clone();
        let id = commands
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(center)
                    .with_rotation(rot * Quat::from_rotation_y(std::f32::consts::PI)),
            ))
            .id();
        state.showing = Some((screen, origin, level, program, id));
    }
    if level != 0 {
        return;
    }
    let frame = (elapsed.wrapping_mul(6) % 128) as u32;
    if state.frame != Some(frame)
        && let Some(mut m) = state.material.as_ref().and_then(|h| materials.get_mut(h))
    {
        let scale = Vec2::new(1. / 16., 1. / 8.);
        m.uv_transform = Affine2::from_scale_angle_translation(
            scale,
            0.,
            Vec2::new((frame % 16) as f32, (frame / 16) as f32) * scale,
        );
        state.frame = Some(frame);
    }
}
