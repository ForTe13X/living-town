//! Show the occupied room's far walls as the orthographic camera turns.
use super::*;
use worldgen::storeys::FloorCellKind;

#[derive(Default)]
pub(crate) struct Enclosure {
    anchor: Option<(Point, Point, Option<RoomKind>)>,
    faces: Vec<(Vec3, Entity, bool)>,
}

pub(crate) fn update(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    cameras: Query<(&Transform, Option<&Camera>), With<Camera3d>>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut enclosure: Local<Enclosure>,
) {
    let Some((camera, _)) = cameras
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| cameras.iter().next())
    else {
        return;
    };
    let world = &expedition.world;
    let building = world.active_building_plan().filter(|b| {
        world.player_level() == 0
            && matches!(
                Venue::for_building(b),
                Some(Venue::Bank | Venue::CompactCinema)
            )
    });
    let origin = expedition.render_origin;
    let bank = building.and_then(|b| super::super::dressing::bank_branch(world, b));
    let room = bank.and_then(|_| {
        super::super::dressing::bank_view_room(world.active_interior()?.floor(0)?, world.player())
    });
    let anchor = building.map(|b| (b.id, origin, room));
    let looking = camera.forward().as_vec3();
    if anchor != enclosure.anchor {
        for (_, entity, _) in enclosure.faces.drain(..) {
            commands.entity(entity).despawn();
        }
        enclosure.anchor = anchor;
        if let Some(b) = building
            && let Some(venue) = b.civic_venue()
            && let Some(floor) = b.resolved_storeys.as_ref().and_then(|s| s.floor(0))
        {
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let normal = Vec3::new(dx as f32, 0., dy as f32);
                let mut batch = Batch::default();
                for cell in &floor.cells {
                    let p = cell.point;
                    if cell.kind != FloorCellKind::Wall {
                        continue;
                    }
                    let far = floor.cell(Point::new(p.x + dx, p.y + dy));
                    let near = floor.cell(Point::new(p.x - dx, p.y - dy));
                    let panel_room = near.and_then(|c| {
                        if let FloorCellKind::Room(r) = c {
                            Some(r)
                        } else {
                            None
                        }
                    });
                    let partition = far.is_some();
                    let picture = bank.is_some_and(|b| {
                        b.wall_art
                            .iter()
                            .any(|a| a.wall == p && SIDES[a.facing as usize] == (-dx, -dy))
                    });
                    if partition
                        && (bank.is_none()
                            || panel_room.is_none()
                            || (panel_room != room
                                && !(super::super::dressing::public_bank_room(panel_room)
                                    && super::super::dressing::public_bank_room(room))))
                    {
                        continue;
                    }
                    let base = Vec3::new((p.x - origin.x) as f32, FLOOR, (p.y - origin.y) as f32)
                        + normal * if partition { -0.43 } else { 0.30 };
                    let turn = Quat::from_rotation_y((-normal.x).atan2(-normal.z));
                    let run = if dx == 0 { p.x } else { p.y };
                    let office = bank.is_some_and(|b| b.office.is_some())
                        && panel_room == Some(RoomKind::Staff);
                    panel(
                        &mut batch,
                        base,
                        turn,
                        run,
                        venue,
                        BankFinish {
                            office,
                            opaque: partition || picture,
                        },
                    );
                }
                if batch.positions.is_empty() {
                    continue;
                }
                let visible = normal.dot(looking) > 0.09;
                let visibility = if visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
                let entity = commands
                    .spawn((
                        Mesh3d(meshes.add(batch.into_mesh())),
                        MeshMaterial3d(assets.material.clone()),
                        visibility,
                    ))
                    .id();
                enclosure.faces.push((normal, entity, visible));
            }
        }
    }
    for (normal, entity, was_visible) in &mut enclosure.faces {
        let visible = normal.dot(looking) > 0.09;
        if visible != *was_visible {
            commands.entity(*entity).insert(if visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
            *was_visible = visible;
        }
    }
}

#[derive(Clone, Copy)]
struct BankFinish {
    office: bool,
    opaque: bool,
}

fn panel(
    mesh: &mut Batch,
    base: Vec3,
    turn: Quat,
    bay: i32,
    venue: CivicVenue,
    finish: BankFinish,
) {
    let mut block = |p: [f32; 3], dims: [f32; 3], tone: [u8; 3]| {
        let tint = Color::srgb_u8(tone[0], tone[1], tone[2])
            .to_linear()
            .to_f32_array();
        mesh.oriented_box(
            base + turn * Vec3::from_array(p),
            Vec3::from_array(dims),
            turn,
            tint,
        );
    };
    match venue {
        CivicVenue::Bank => {
            block(
                [0., 1.37, 0.],
                [1.0, 2.74, 0.14],
                if finish.office {
                    [171, 190, 173]
                } else {
                    [206, 200, 173]
                },
            );
            block([0., 0.47, 0.080], [1.0, 0.94, 0.036], [108, 75, 55]);
            block([0., 0.95, 0.11], [1.0, 0.08, 0.095], [122, 86, 59]);
            block([0., 0.47, 0.107], [0.034, 0.85, 0.038], [132, 98, 71]);
            if !finish.opaque && bank_window_bay(bay) {
                block([0., 2.06, 0.084], [0.98, 0.83, 0.030], [73, 78, 72]);
                block([0., 2.06, 0.104], [0.88, 0.72, 0.018], [153, 174, 164]);
                block([0., 2.00, 0.13], [0.90, 0.033, 0.035], [90, 92, 78]);
            }
        }
        CivicVenue::Cinema => {
            block([0., 1.42, 0.], [1.0, 2.84, 0.15], [65, 54, 58]);
            block([0., 0.48, 0.088], [1., 0.96, 0.043], [92, 49, 49]);
            block([0., 0.99, 0.112], [1., 0.037, 0.064], [159, 124, 76]);
            block([0., 1.87, 0.113], [0.86, 1.41, 0.075], [81, 71, 75]);
            block([-0.465, 1.91, 0.131], [0.035, 1.73, 0.046], [69, 57, 55]);
            if bay.rem_euclid(4) == 0 {
                block([0., 1.62, 0.19], [0.22, 0.32, 0.11], [169, 141, 90]);
                block([0., 1.63, 0.259], [0.15, 0.22, 0.04], [249, 221, 159]);
            }
        }
    }
}
