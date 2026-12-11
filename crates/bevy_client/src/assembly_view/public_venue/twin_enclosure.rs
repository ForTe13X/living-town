//! Interior faces of the entered auditorium or projection booth use the authored
//! floor cells and its actual edge windows, including the projector porthole.
use super::*;
use bevy::light::NotShadowCaster;
use std::collections::BTreeSet;
use worldgen::storeys::{FloorCellKind, FloorEdgeKind};

#[derive(Default)]
pub(crate) struct Enclosure {
    site: Option<(u64, Point, i8, Point)>,
    cells: BTreeSet<Point>,
    root: Option<Entity>,
    sight: Option<twin_sight::Sight>,
    fabric: Option<Handle<StandardMaterial>>,
    picture_plane: Option<Handle<Mesh>>,
}

fn face(mesh: &mut Batch, at: Vec3, turn: Quat, window: bool, booth: bool, neighborhood: bool) {
    let mut block = |x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, rgb: [u8; 3]| {
        mesh.oriented_box(
            at + turn * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            turn,
            Color::srgb_u8(rgb[0], rgb[1], rgb[2])
                .to_linear()
                .to_f32_array(),
        );
    };
    let (field, base) = match (booth, neighborhood) {
        (true, true) => ([203, 197, 173], [145, 149, 128]),
        (true, false) => ([205, 193, 178], [171, 160, 147]),
        (false, true) => ([63, 86, 82], [49, 69, 64]),
        (false, false) => ([69, 66, 74], [61, 58, 65]),
    };
    let height = super::super::civic::WALL_HEIGHT - 0.07;
    block(0., 0.19, 0., 1., 0.38, 0.075, base);
    if window {
        // A projector's lens is 1.20 m above the booth floor.
        let (low, high) = (0.99, 1.79);
        block(0., (low + 0.38) * 0.5, 0., 1., low - 0.38, 0.075, field);
        block(
            0.,
            (height + high) * 0.5,
            0.,
            1.,
            height - high,
            0.075,
            field,
        );
        for x in [-0.422, 0.422] {
            block(x, (low + high) * 0.5, 0., 0.156, high - low, 0.075, field);
            block(
                x.signum() * 0.338,
                (low + high) * 0.5,
                0.031,
                0.032,
                high - low + 0.039,
                0.083,
                [71, 66, 61],
            );
        }
        for y in [low, high] {
            block(0., y, 0.030, 0.69, 0.037, 0.087, [71, 66, 61]);
        }
    } else {
        block(
            0.,
            (height + 0.38) * 0.5,
            0.,
            1.,
            height - 0.38,
            0.075,
            field,
        );
    }
    block(
        0.,
        0.064,
        0.039,
        1.,
        0.128,
        0.033,
        if booth { [127, 117, 105] } else { [50, 47, 51] },
    );
    if !booth && !window {
        if neighborhood {
            block(0., 0.426, 0.057, 1., 0.020, 0.027, [137, 111, 73]);
        }
        let p = |x, y| at + turn * Vec3::new(x, y, 0.039);
        mesh.surface_face(
            [p(-0.5, 0.38), p(0.5, 0.38), p(0.5, height), p(-0.5, height)],
            twin::shade(field),
            Surface::AuditoriumPlaster,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut shades: ResMut<Assets<twin_sight::CinemaShade>>,
    mut state: Local<Enclosure>,
) {
    let world = &expedition.world;
    let halls = world.cinema_auditoriums();
    let level = world.player_level();
    let origin = expedition.render_origin;
    let public_plan = match world.worldgen() {
        WorldSource::Region(region) if level == 0 && assets.live.is_some() => world
            .active_interior()
            .and_then(|building| region.cinema_public(building.id)),
        _ => None,
    };
    let key = halls
        .and_then(|halls| halls.first())
        .map(|hall| hall.screen.point)
        .or_else(|| public_plan.map(|plan| plan.building))
        .map(|point| (world.seed(), point, level, origin));
    let eye = world.player();
    let floor = world.active_interior().and_then(|s| s.floor(level));
    let open = |point| world.door_open_at(StoreyPosition { point, level });
    if state.site == key && (key.is_none() || state.cells.contains(&eye)) {
        let Enclosure { cells, sight, .. } = &mut *state;
        if let (Some(sight), Some(floor)) = (sight, floor) {
            sight.refresh(floor, cells, eye, origin, open, &mut images, &mut shades);
        }
        return;
    }
    state.sight = None;
    if let Some(root) = state.root.take() {
        commands.entity(root).despawn();
    }
    state.site = key;
    state.cells.clear();
    if key.is_none() {
        return;
    }
    let Some(floor) = floor else {
        return;
    };
    state.cells = floor.room_region(eye, |_| true);
    state.cells.insert(eye);
    let root = commands
        .spawn((Transform::IDENTITY, Visibility::Inherited))
        .id();
    state.root = Some(root);
    let Some(halls) = halls else {
        if let Some(plan) = public_plan {
            foyer::programs(&mut commands, &server, root, origin, &state.cells, plan);
        }
        return;
    };
    let neighborhood = halls.len() == 1;
    let entered = halls.iter().find(|h| {
        [h.screen, h.projector]
            .iter()
            .any(|a| a.level == level && state.cells.contains(&a.point))
    });
    let Some(grade) = world.active_interior().and_then(|s| s.floor(0)) else {
        return;
    };
    if assets.live.is_some() {
        let mut chairs = Batch::default();
        for h in halls
            .iter()
            .filter(|h| entered.is_none_or(|own| own.number == h.number))
        {
            let facing = SIDES.iter().position(|&(x, z)| [x, z] == h.facing).unwrap() as u8;
            for &p in &h.seats {
                twin::seats(
                    &mut chairs,
                    ground(p) - ground(origin) + Vec3::Y * FLOOR,
                    facing,
                    p,
                    neighborhood,
                );
            }
        }
        chairs.extract_surfaces().spawn(
            &mut commands,
            &mut meshes,
            &assets,
            root,
            origin,
            |_, _, _| {},
        );
        chairs.spawn(&mut commands, &mut meshes, &assets, root);
    }
    let Some(hall) = entered else {
        if let Some(plan) = public_plan {
            foyer::programs(&mut commands, &server, root, origin, &state.cells, plan);
        } else if neighborhood && level == 0 {
            let hall = &halls[0];
            let [dx, dy] = hall.facing;
            let program = [1, -1].into_iter().find_map(|shift| {
                let wall = Point::new(hall.door.x + shift * dy, hall.door.y - shift * dx);
                let stand = Point::new(wall.x - dx, wall.y - dy);
                (floor.cell(wall) == Some(FloorCellKind::Wall)
                    && floor.cell(stand) == Some(FloorCellKind::Room(RoomKind::Reading))
                    && state.cells.contains(&stand))
                .then_some(stand)
            });
            if let Some(stand) = program {
                let inward = Vec3::new(-dx as f32, 0., -dy as f32);
                let at = ground(stand) - ground(origin) + Vec3::Y * (FLOOR + 1.56) - inward * 0.473;
                let mut board = Batch::default();
                twin::lobby_program(&mut board, at, inward);
                if let Some(entity) = board.spawn(&mut commands, &mut meshes, &assets, root) {
                    commands
                        .entity(entity)
                        .insert((ExteriorDetailFacing(inward), NotShadowCaster));
                }
            }
        }
        return;
    };
    let y = FLOOR + storey_elevation(BuildingKind::Civic, level);
    state.sight = twin_sight::Sight::spawn(
        floor,
        grade,
        hall,
        &state.cells,
        eye,
        open,
        origin,
        y,
        root,
        &mut commands,
        &mut meshes,
        &mut images,
        &mut shades,
    );
    if level == hall.screen.level {
        let normal = Vec3::new(-hall.facing[0] as f32, 0., -hall.facing[1] as f32);
        let turn = Quat::from_rotation_y((-normal.x).atan2(-normal.z));
        let mut canvas = Batch::default();
        twin::canvas(
            &mut canvas,
            ground(hall.screen.point) - ground(origin) + Vec3::Y * y,
            turn,
            neighborhood,
        );
        // A matte cloth face carries the soft room wash even when the machine is idle.
        // Its rear is the dark frame. The lens image, when lit, lies forward of this face.
        let material = state
            .fabric
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    unlit: true,
                    base_color_texture: Some(server.load(weathering::prefer_ktx2(
                        "kits/surfaces/idle-cinema-canvas-Diffuse.ktx2",
                        "kits/surfaces/idle-cinema-canvas.png",
                    ))),
                    ..default()
                })
            })
            .clone();
        let plane = state
            .picture_plane
            .get_or_insert_with(|| {
                meshes.add(Rectangle::new(twin::CANVAS_WIDTH, twin::CANVAS_HEIGHT))
            })
            .clone();
        let width_scale = if neighborhood {
            twin::NEIGHBORHOOD_CANVAS_WIDTH / twin::CANVAS_WIDTH
        } else {
            1.0
        };
        commands.spawn((
            Mesh3d(plane),
            MeshMaterial3d(material),
            Transform::from_translation(
                ground(hall.screen.point) - ground(origin)
                    + Vec3::Y * y
                    + turn * Vec3::new(0., twin::CANVAS_CENTER, 0.187),
            )
            .with_rotation(turn * Quat::from_rotation_y(std::f32::consts::PI))
            .with_scale(Vec3::new(width_scale, 1., 1.)),
            ExteriorDetailFacing(normal),
            NotShadowCaster,
            Visibility::Hidden,
            ChildOf(root),
        ));
        if let Some(e) = canvas.spawn(&mut commands, &mut meshes, &assets, root) {
            commands.entity(e).insert((
                ExteriorDetailFacing(normal),
                NotShadowCaster,
                Visibility::Hidden,
            ));
        }
    }
    for (dx, dy) in SIDES {
        let inward = Vec3::new(-dx as f32, 0., -dy as f32);
        let rot = Quat::from_rotation_y(inward.x.atan2(inward.z));
        let mut mesh = Batch::default();
        for &p in &state.cells {
            let next = Point::new(p.x + dx, p.y + dy);
            let edge = floor.edge_between(p, next).map(|e| e.kind);
            if floor.cell(next) != Some(FloorCellKind::Wall)
                && !matches!(edge, Some(FloorEdgeKind::Window | FloorEdgeKind::Wall))
            {
                continue;
            }
            let at = ground(p) - ground(origin) - inward * 0.494 + Vec3::Y * y;
            face(
                &mut mesh,
                at,
                rot,
                edge == Some(FloorEdgeKind::Window),
                level > 0,
                neighborhood,
            );
        }
        if assets.live.is_some() {
            mesh.extract_surfaces().spawn(
                &mut commands,
                &mut meshes,
                &assets,
                root,
                origin,
                |commands, e, _| {
                    commands.entity(e).insert((
                        ExteriorDetailFacing(inward),
                        NotShadowCaster,
                        Visibility::Hidden,
                    ));
                },
            );
        }
        if let Some(e) = mesh.spawn(&mut commands, &mut meshes, &assets, root) {
            commands.entity(e).insert((
                ExteriorDetailFacing(inward),
                NotShadowCaster,
                Visibility::Hidden,
            ));
        }
    }
}
