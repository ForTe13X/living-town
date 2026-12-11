//! In the occupied patient or examination room, the two far wall faces rise
//! behind the furniture. The building's existing envelope owns its shadows.
use super::*;
use bevy::light::NotShadowCaster;
use std::collections::BTreeSet;
use surfaces::SurfaceBatches;
use worldgen::storeys::StoreyPosition;

#[derive(Default)]
pub(crate) struct Walls {
    site: Option<(u64, u32, Point, i8, Point)>,
    room: BTreeSet<Point>,
    root: Option<Entity>,
    leaves: Vec<(Point, Entity, bool)>,
}

struct Face {
    base: Vec3,
    rotation: Quat,
}

#[derive(Clone, Copy)]
struct Finish {
    surface: Surface,
    field: [f32; 3],
    dado: [f32; 3],
    skirt: [f32; 3],
    sill: [f32; 3],
}

impl Finish {
    fn for_room(version: u32, cell: Option<FloorCellKind>, beds: usize, kit: &Kit) -> Self {
        if version >= worldgen::regional::MEDICAL_CAMPUS_REGION_GENERATOR_VERSION
            && cell == Some(FloorCellKind::Room(RoomKind::Ward))
            && beds >= 3
            && kit.washable_ward_walls()
        {
            Self {
                surface: Surface::WashableWardPaint,
                field: [0.78, 0.81, 0.84],
                dado: [0.73, 0.76, 0.79],
                skirt: [0.30, 0.35, 0.37],
                sill: [0.57, 0.61, 0.62],
            }
        } else {
            Self {
                surface: Surface::ClinicalPlaster,
                field: [0.92, 0.88, 0.79],
                dado: [0.80, 0.78, 0.71],
                skirt: [0.53, 0.56, 0.50],
                sill: [0.77, 0.75, 0.65],
            }
        }
    }
}

impl Face {
    fn point(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.base + self.rotation * Vec3::new(x, y, z)
    }
    fn block(&self, mesh: &mut Batch, p: [f32; 3], dims: [f32; 3], rgb: [f32; 3]) {
        mesh.oriented_box(
            self.point(p[0], p[1], p[2]),
            Vec3::from_array(dims),
            self.rotation,
            color(rgb, 1.),
        );
    }
    fn paint(&self, mesh: &mut Batch, x0: f32, x1: f32, y0: f32, y1: f32, rgb: [f32; 3]) {
        mesh.face(
            [
                self.point(x0, y0, 0.),
                self.point(x1, y0, 0.),
                self.point(x1, y1, 0.),
                self.point(x0, y1, 0.),
            ],
            color(rgb, 1.),
        );
    }
}

fn finished_wall(
    face: &Face,
    paint: &mut Batch,
    fittings: &mut Batch,
    window: Option<interior_light::clinical_sight::Window>,
    height: f32,
    finish: Finish,
) {
    // Wipeable paint above a coved skirting and a lower band subject to traffic.
    let field = finish.field;
    let dado = finish.dado;
    let joinery = finish.skirt;
    face.paint(paint, -0.5, 0.5, 0., 0.74, dado);
    face.block(fittings, [0., 0.080, 0.015], [1., 0.16, 0.035], joinery);
    if let Some(window) = window {
        let (low, high) = (window.sill, window.head);
        let middle = height * 0.62;
        face.paint(paint, -0.5, 0.5, 0.74, low, field);
        face.paint(paint, -0.5, 0.5, high, height, field);
        for (a, b) in [(-0.5, -window.half_width), (window.half_width, 0.5)] {
            face.paint(paint, a, b, low, high, field);
        }
        for x in [-0.39, 0.39] {
            face.block(fittings, [x, middle, 0.012], [0.048, 1.22, 0.067], joinery);
        }
        for y in [low, middle, high] {
            face.block(fittings, [0., y, 0.012], [0.79, 0.045, 0.067], joinery);
        }
        face.block(
            fittings,
            [0., low - 0.025, 0.053],
            [0.90, 0.05, 0.15],
            finish.sill,
        );
    } else {
        face.paint(paint, -0.5, 0.5, 0.74, height, field);
    }
}

fn headwall(face: &Face, fittings: &mut Batch) {
    // Bedside reading light, outlet strip and call handset.
    face.block(
        fittings,
        [0., 1.64, 0.043],
        [0.48, 0.105, 0.085],
        [0.58, 0.59, 0.52],
    );
    face.block(
        fittings,
        [0., 1.625, 0.088],
        [0.42, 0.053, 0.033],
        [0.94, 0.92, 0.80],
    );
    face.block(
        fittings,
        [0., 1.13, 0.024],
        [0.41, 0.134, 0.044],
        [0.74, 0.73, 0.61],
    );
    for x in [-0.12, -0.055, 0.11] {
        face.block(
            fittings,
            [x, 1.13, 0.048],
            [0.041, 0.071, 0.011],
            [0.29, 0.33, 0.31],
        );
    }
    face.block(
        fittings,
        [0.11, 1.06, 0.068],
        [0.046, 0.15, 0.035],
        [0.31, 0.46, 0.49],
    );
}

pub(crate) fn update(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut walls: Local<Walls>,
) {
    let world = &expedition.world;
    let eye = world.player();
    let level = world.player_level();
    let origin = expedition.render_origin;
    let site = world
        .active_building_plan()
        .filter(|b| b.kind == BuildingKind::Hospital)
        .and_then(|b| Some((b, b.resolved_storeys.as_ref()?.floor(level)?)))
        .filter(|(b, f)| {
            matches!(
                f.cell(eye),
                Some(FloorCellKind::Room(RoomKind::Ward | RoomKind::Examination))
            ) || super::alcoves(world, b).iter().any(|r| {
                r.level == level && (r.work_cells.contains(&eye) || r.store_cells.contains(&eye))
            })
        });
    let key = site.map(|(b, _)| {
        (
            world.seed(),
            world.generation_version(),
            b.id,
            level,
            origin,
        )
    });
    if walls.site != key || (key.is_some() && !walls.room.contains(&eye)) {
        if let Some(entity) = walls.root.take() {
            commands.entity(entity).despawn();
        }
        *walls = Walls {
            site: key,
            ..default()
        };
        if let Some((b, f)) = site {
            walls.room = f.room_region(eye, |_| true);
            let root = commands
                .spawn((Transform::IDENTITY, Visibility::Inherited))
                .id();
            walls.root = Some(root);
            let floor_y = FLOOR + storey_elevation(b.kind, level);
            let height = storey_elevation(b.kind, 1) - 0.10;
            let cadence = worldgen::windows::window_cadence(world.seed(), b.id);
            let beds = f
                .props
                .iter()
                .filter(|slot| slot.role == PropRole::Cot && walls.room.contains(&slot.point))
                .count();
            let finish =
                Finish::for_room(world.generation_version(), f.cell(eye), beds, &assets.kit);
            let ward = super::ward::rooms(world, b)
                .iter()
                .find(|ward| ward.doorway.level == level && ward.zone_at(eye).is_some());
            let mut leaves = vec![];
            for (dx, dy) in SIDES {
                let inward = -Vec3::new(dx as f32, 0., dy as f32);
                let rot = Quat::from_rotation_y(inward.x.atan2(inward.z));
                let group = commands
                    .spawn((
                        ExteriorDetailFacing(inward),
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        ChildOf(root),
                    ))
                    .id();
                let mut paint = SurfaceBatches::default();
                let mut fittings = Batch::default();
                let mut imported = Vec::new();
                for &cell in &walls.room {
                    let p = Point::new(cell.x + dx, cell.y + dy);
                    let face = Face {
                        base: ground(cell) - ground(origin) - inward * 0.497 + Vec3::Y * floor_y,
                        rotation: rot,
                    };
                    match f.cell(p) {
                        Some(FloorCellKind::Wall) => {
                            let window = interior_light::clinical_sight::window(
                                f,
                                p,
                                (dx, dy),
                                b.door,
                                cadence,
                                height,
                            );
                            finished_wall(
                                &face,
                                paint.with(finish.surface),
                                &mut fittings,
                                window,
                                height,
                                finish,
                            );
                            if window.is_none() {
                                if let Some(ward) = ward {
                                    if let Some(backing) =
                                        ward.beds.iter().filter_map(|bed| bed.headwall).find(
                                            |backing| backing.bay == cell && backing.wall == p,
                                        )
                                    {
                                        let path = if ward.layout
                                            == worldgen::regional::WardObservationLayout::Open
                                        {
                                            "kits/models/clinical127-headwall-open.glb"
                                        } else {
                                            "kits/models/clinical127-headwall-private.glb"
                                        };
                                        imported.push(ImportedFixture {
                                            path,
                                            pose: Transform::from_translation(face.point(
                                                0.,
                                                f32::from(backing.height_mm) * 0.001,
                                                0.,
                                            ))
                                            .with_rotation(
                                                rot * Quat::from_rotation_y(std::f32::consts::PI),
                                            ),
                                        });
                                    }
                                } else if f
                                    .props
                                    .iter()
                                    .any(|s| s.point == cell && s.role == PropRole::Cot)
                                {
                                    headwall(&face, &mut fittings);
                                }
                            }
                        }
                        Some(FloorCellKind::Door) => {
                            let door = assets.kit.style(Role::Door);
                            for x in [-0.47, 0.47] {
                                face.block(
                                    &mut fittings,
                                    [x, 1.04, 0.01],
                                    [0.06, 2.08, 0.085],
                                    door.accent,
                                );
                            }
                            face.block(
                                &mut fittings,
                                [0., 2.07, 0.01],
                                [1., 0.07, 0.085],
                                door.accent,
                            );
                            face.paint(
                                paint.with(finish.surface),
                                -0.5,
                                0.5,
                                2.105,
                                height,
                                finish.field,
                            );
                            let mut leaf = Batch::default();
                            face.block(&mut leaf, [0., 1.01, 0.], [0.875, 2.02, 0.035], door.color);
                            face.block(
                                &mut leaf,
                                [-0.30, 0.95, 0.044],
                                [0.115, 0.033, 0.065],
                                [0.56, 0.56, 0.50],
                            );
                            if let Some(entity) =
                                leaf.spawn(&mut commands, &mut meshes, &assets, group)
                            {
                                commands.entity(entity).insert(NotShadowCaster);
                                leaves.push((p, entity, true));
                            }
                        }
                        _ => {}
                    }
                }
                paint.spawn(
                    &mut commands,
                    &mut meshes,
                    &assets,
                    group,
                    origin,
                    |cmd, e, _| {
                        cmd.entity(e).insert(NotShadowCaster);
                    },
                );
                if let Some(e) = fittings.spawn(&mut commands, &mut meshes, &assets, group) {
                    commands.entity(e).insert(NotShadowCaster);
                }
                attach_imports(&mut commands, group, imported);
            }
            walls.leaves = leaves;
        }
    }
    for (p, e, visible) in &mut walls.leaves {
        let show = !world.door_open_at(StoreyPosition { level, point: *p });
        if show != *visible {
            commands.entity(*e).insert(if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            *visible = show;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{
        MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, OPEN_WARD_REGION_GENERATOR_VERSION,
    };

    #[test]
    fn washable_ward_paint_uses_program_and_world_version() {
        let kit = Kit::default();
        let ward = Some(FloorCellKind::Room(RoomKind::Ward));
        let exam = Some(FloorCellKind::Room(RoomKind::Examination));
        let finish = |version, room, beds| Finish::for_room(version, room, beds, &kit).surface;
        for beds in [0, 1, 2, 3, 4] {
            assert_eq!(
                finish(OPEN_WARD_REGION_GENERATOR_VERSION, ward, beds),
                Surface::ClinicalPlaster
            );
            assert_eq!(
                finish(MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, exam, beds),
                Surface::ClinicalPlaster
            );
            let expected = if beds >= 3 {
                Surface::WashableWardPaint
            } else {
                Surface::ClinicalPlaster
            };
            assert_eq!(
                finish(MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, ward, beds),
                expected
            );
        }
    }

    #[test]
    fn washable_ward_paint_preserves_apertures_and_skirting_geometry() {
        let kit = Kit::default();
        let ward = Some(FloorCellKind::Room(RoomKind::Ward));
        let face = Face {
            base: Vec3::new(12.5, 6.4, -5.),
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        };
        for window in [
            None,
            Some(interior_light::clinical_sight::Window {
                sill: 1.12,
                head: 2.37,
                half_width: 0.36,
            }),
        ] {
            let build = |version| {
                let mut paint = Batch::default();
                let mut fittings = Batch::default();
                finished_wall(
                    &face,
                    &mut paint,
                    &mut fittings,
                    window,
                    3.10,
                    Finish::for_room(version, ward, 3, &kit),
                );
                (paint, fittings)
            };
            let (old_paint, old_trim) = build(OPEN_WARD_REGION_GENERATOR_VERSION);
            let (new_paint, new_trim) = build(MEDICAL_CAMPUS_REGION_GENERATOR_VERSION);
            for (old, new) in [(old_paint, new_paint), (old_trim, new_trim)] {
                assert_eq!(old.positions, new.positions);
                assert_eq!(old.indices, new.indices);
                assert_ne!(old.colors, new.colors);
            }
        }
    }
}
