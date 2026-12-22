//! Fitted cloth, window casing and window-side daylight on the occupied floor.
use super::*;
#[path = "curtains/lining.rs"]
mod lining;
use worldgen::windows::CurtainBay;

struct Window {
    bay: CurtainBay,
    gathered: Entity,
    drawn: Entity,
    caster: Entity,
    bounce: Entity,
    presentation: Option<(bool, bool)>,
}
#[derive(Default)]
pub(crate) struct Curtains {
    site: Option<(u64, u32, Point, Point)>,
    root: Option<Entity>,
    windows: Vec<Window>,
    walls: Vec<(Vec3, Entity, bool)>,
}

fn cloth(batch: &mut Batch, gathered: bool, tones: [f32; 3]) {
    batch.box_at(
        Vec3::new(0., 2.251, 0.085),
        Vec3::new(1., 0.036, 0.036),
        color([0.31, 0.25, 0.17], 1.),
    );
    let mut panel = |x, y, w, h, fold: f32| {
        batch.box_at(
            Vec3::new(x, y, 0.047 + fold * 0.025),
            Vec3::new(w, h, 0.035),
            color(tones, 0.76 + 0.24 * fold),
        );
    };
    for direction in [-1., 1.] {
        for index in 0..6 {
            let fraction = (index as f32 + 0.5) / 6.;
            let w = if gathered { 0.022 } else { 0.075 };
            let x = direction * (0.452 - fraction * w * 6.);
            let wave = if index % 2 == 0 { 1. } else { 0.28 };
            panel(x, 1.608, w + 0.002, 1.196 + 0.035 * wave, wave);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<ViewAssets>,
    cameras: Query<(&Transform, Option<&Camera>), With<Camera3d>>,
    mut curtains: Local<Curtains>,
    mut lights: Query<&mut PointLight>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let site = world
        .active_building_plan()
        .filter(|b| b.kind == BuildingKind::House && world.player_level() == 0);
    let key = site.map(|b| (world.seed(), world.generation_version(), b.id, origin));
    if curtains.site != key {
        if let Some(root) = curtains.root.take() {
            commands.entity(root).despawn();
        }
        *curtains = Curtains {
            site: key,
            ..default()
        };
        if let Some(b) = site
            && let Some(f) = world.active_interior().and_then(|s| s.floor(0))
        {
            let root = commands
                .spawn((Transform::default(), Visibility::Inherited))
                .id();
            curtains.root = Some(root);
            let fabric = [
                [0.49, 0.32, 0.22],
                [0.36, 0.45, 0.40],
                [0.32, 0.39, 0.48],
                [0.60, 0.52, 0.38],
            ][(visual_sample(world.seed(), b.id) % 4) as usize];
            let bays = f
                .cells
                .iter()
                .filter_map(|c| b.curtain_bay(world.seed(), f, c.point))
                .collect::<Vec<_>>();
            if !bays.is_empty() {
                let height = storey_elevation(b.kind, 1);
                for (dx, dy) in SIDES {
                    let outward = Vec3::new(dx as f32, 0., dy as f32);
                    let mut wall = Batch::default();
                    for cell in &f.cells {
                        let p = cell.point;
                        if cell.kind != FloorCellKind::Wall
                            || f.cell(Point::new(p.x + dx, p.y + dy)).is_some()
                        {
                            continue;
                        }
                        let base = ground(p) - ground(origin) + Vec3::Y * FLOOR - outward * 0.34;
                        let window = b.domestic_window_side(world.seed(), f, p) == Some((dx, dy));
                        lining::wall(
                            &mut wall,
                            base,
                            -outward,
                            window,
                            height,
                            visual_sample(world.seed(), b.id),
                        );
                    }
                    if let Some(e) = wall.spawn(&mut commands, &mut meshes, &assets, root) {
                        commands
                            .entity(e)
                            .insert((Visibility::Hidden, bevy::light::NotShadowCaster));
                        curtains.walls.push((outward, e, false));
                    }
                }
            }
            for bay in bays {
                let (dx, dy) = bay.outward;
                let inward = Vec3::new(-dx as f32, 0., -dy as f32);
                let pos = ground(bay.wall.point) - ground(origin) + Vec3::Y * FLOOR + inward * 0.34;
                let turn = Quat::from_rotation_y(inward.x.atan2(inward.z));
                let frame = commands
                    .spawn((
                        Transform::from_translation(pos).with_rotation(turn),
                        Visibility::Inherited,
                        ChildOf(root),
                    ))
                    .id();
                let mut fabric_mesh = |gathered| {
                    let mut batch = Batch::default();
                    cloth(&mut batch, gathered, fabric);
                    let entity = batch.spawn(&mut commands, &mut meshes, &assets, frame)?;
                    commands.entity(entity).insert(bevy::light::NotShadowCaster);
                    Some(entity)
                };
                let Some(gathered) = fabric_mesh(true) else {
                    continue;
                };
                let Some(drawn) = fabric_mesh(false) else {
                    continue;
                };
                let mut shade = Batch::default();
                shade.box_at(Vec3::new(0., 1.59, 0.), Vec3::new(1., 1.30, 0.05), [1.; 4]);
                let Some(caster) = shade.spawn(&mut commands, &mut meshes, &assets, frame) else {
                    continue;
                };
                commands
                    .entity(caster)
                    .insert(interior_light::caster_layer());
                let bounce = commands
                    .spawn((
                        PointLight {
                            color: Color::srgb(0.94, 0.96, 1.),
                            intensity: 13_000.,
                            range: 4.2,
                            radius: 0.32,
                            ..default()
                        },
                        Transform::from_xyz(0., 1.60, 0.55),
                        ChildOf(frame),
                    ))
                    .id();
                curtains.windows.push(Window {
                    bay,
                    gathered,
                    drawn,
                    caster,
                    bounce,
                    presentation: None,
                });
            }
        }
    }
    let Some((camera, _)) = cameras
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| cameras.iter().next())
    else {
        return;
    };
    for (outward, entity, was) in &mut curtains.walls {
        let show = outward.dot(camera.forward().as_vec3()) > 0.09;
        if show != *was {
            commands.entity(*entity).insert(if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            *was = show;
        }
    }
    for window in &mut curtains.windows {
        let (dx, dy) = window.bay.outward;
        let outward = Vec3::new(dx as f32, 0., dy as f32);
        let show = outward.dot(camera.forward().as_vec3()) > 0.09;
        let closed = world.curtain_closed(window.bay.wall);
        if window.presentation == Some((closed, show)) {
            continue;
        }
        for (entity, display) in [
            (window.gathered, show && !closed),
            (window.drawn, show && closed),
            (window.caster, closed),
        ] {
            commands.entity(entity).insert(if display {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        if let Ok(mut lamp) = lights.get_mut(window.bounce) {
            lamp.intensity = if closed { 1_300. } else { 13_000. };
            window.presentation = Some((closed, show));
        }
    }
}
