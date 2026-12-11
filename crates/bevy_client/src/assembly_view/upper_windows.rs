//! Registered upper-room openings share a sash, textile and latch position on both sides.
use super::*;
use std::collections::BTreeMap;
use worldgen::{
    furnishing::upper_home::{UpperProgram, UpperRoom},
    regional::{HighStreetFacade, HighStreetFacadeOpening},
    windows::CurtainBay,
};

pub(super) const SILL: f32 = 0.77;
pub(super) const HEAD: f32 = 1.87;
pub(super) const HALF_WIDTH: f32 = 0.445;

const FABRICS: [[f32; 3]; 8] = [
    [0.40, 0.17, 0.12],
    [0.34, 0.43, 0.33],
    [0.46, 0.23, 0.17],
    [0.60, 0.42, 0.24],
    [0.68, 0.61, 0.47],
    [0.49, 0.47, 0.39],
    [0.55, 0.57, 0.48],
    [0.61, 0.51, 0.43],
];
fn linen(seed: u64, room: &UpperRoom) -> usize {
    let base = match room.program {
        UpperProgram::ShopSitting | UpperProgram::ShopStudy => 0,
        UpperProgram::StairLanding => 4,
    };
    base + (visual_sample(seed, room.entrance.point) % 4) as usize
}
type FaceAddress = (i8, Point, usize);
type DressedBay = (CurtainBay, usize);

pub(super) struct Facades {
    faces: BTreeMap<FaceAddress, Option<DressedBay>>,
    architecture: bool,
}
impl Facades {
    pub(super) fn new(plan: &BuildingPlan, seed: u64) -> Self {
        let mut faces = BTreeMap::new();
        if let Some(stack) = plan.resolved_storeys.as_ref() {
            for (&level, rooms) in &stack.upper_home {
                let Some(floor) = stack.floor(level) else {
                    continue;
                };
                for room in rooms.iter().filter(|r| r.frontage.is_some()) {
                    let cloth = linen(seed, room);
                    for &p in &room.cells {
                        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                            let q = Point::new(p.x + dx, p.y + dy);
                            if let Some(bay) =
                                worldgen::windows::upper_window_face(plan, level, p, (dx, dy))
                            {
                                let point = if floor.edge_between(p, q).is_some() {
                                    p
                                } else {
                                    q
                                };
                                faces.insert((level, point, side), bay.map(|b| (b, cloth)));
                            }
                        }
                    }
                }
            }
        }
        Self {
            faces,
            architecture: false,
        }
    }

    pub(super) fn for_highstreet(
        plan: &BuildingPlan,
        seed: u64,
        elevation: &HighStreetFacade,
    ) -> Self {
        let mut faces = BTreeMap::new();
        if let Some(stack) = &plan.resolved_storeys {
            for bay in &elevation.bays {
                let HighStreetFacadeOpening::Curtain(window) = bay.opening else {
                    continue;
                };
                let Some(room) = stack.upper_home.get(&bay.wall.level).and_then(|rooms| {
                    rooms.iter().find(|room| {
                        room.frontage
                            .as_ref()
                            .is_some_and(|windows| windows.contains(&window))
                    })
                }) else {
                    continue;
                };
                let Some(side) = SIDES.iter().position(|&side| side == window.outward) else {
                    continue;
                };
                faces.insert(
                    (bay.wall.level, bay.wall.point, side),
                    Some((window, linen(seed, room))),
                );
            }
        }
        Self {
            faces,
            architecture: true,
        }
    }

    pub(super) fn draw(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        point: Point,
        (level, side, bottom): (i8, usize, f32),
        facade: &RegionalFacade,
        lod: Lod,
    ) -> bool {
        let Some(aperture) = self.faces.get(&(level, point, side)) else {
            return false;
        };
        let skin = color(
            facade.skin,
            if side == facade.street_face {
                1.04
            } else {
                0.96
            },
        );
        let top = bottom + facade.storey_height;
        if let Some(&(bay, fabric)) = aperture.as_ref() {
            let [width, sill, head] = facade
                .highstreet
                .as_ref()
                .and_then(|elevation| {
                    let (x, y) = SIDES[side];
                    elevation.bay(StoreyPosition { point, level }, [x, y])
                })
                .and_then(|bay| bay.curtain_dimensions_mm())
                .map_or([2. * HALF_WIDTH, SILL, HEAD], |dimensions| {
                    dimensions.map(|dimension| f32::from(dimension) / 1000.0)
                });
            let opening = Opening::new(
                Sash::Domestic,
                width,
                head - sill,
                bottom + (head + sill) * 0.5,
            );
            opening.wall(batch, face, bottom, top, skin, facade.finish);
            if self.architecture {
                opening.fit_architecture(
                    batch,
                    face,
                    (point, lod),
                    (facade.frame, facade.glazing),
                    highstreet_facade::Fitting::UpperSash,
                );
            } else {
                opening.fit(batch, face, point, lod, facade.frame, facade.glazing);
            }
            if lod != Lod::Far {
                face.outward_detail(batch).upper_drapes.push(StreetDrapes {
                    position: Transform::from_translation(
                        face.base + face.rotation * Vec3::new(0., bottom, -0.29),
                    )
                    .with_rotation(face.rotation),
                    bay,
                    fabric,
                });
            }
        } else {
            face.wall_finish(batch, bottom, top, skin, facade.finish);
        }
        true
    }
}

pub(super) struct StreetDrapes {
    position: Transform,
    bay: CurtainBay,
    fabric: usize,
}
impl StreetDrapes {
    pub(super) fn spawn(
        self,
        cmd: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        parent: Entity,
    ) {
        let root = cmd
            .spawn((self.position, Visibility::Inherited, ChildOf(parent)))
            .id();
        curtains(cmd, meshes, assets, root, self.bay, self.fabric);
    }
}

/// Straight hanging panels gather along the rod. Their darker woven hems fall below the sill.
fn cloth(gathered: bool, tone: [f32; 3]) -> Batch {
    let mut mesh = Batch::default();
    // Height, open width, drawn width, offset from the rod towards the room.
    let profile = [
        (0.604, 0.199, 0.421, 0.066),
        (0.658, 0.198, 0.420, 0.069),
        (0.747, 0.197, 0.420, 0.064),
        (0.758, 0.197, 0.419, 0.065),
        (1.103, 0.188, 0.418, 0.072),
        (1.139, 0.188, 0.418, 0.072),
        (1.882, 0.194, 0.419, 0.083),
        (1.935, 0.190, 0.418, 0.079),
    ];
    for dir in [-1.0_f32, 1.] {
        for (band, rows) in profile.windows(2).enumerate() {
            for fold in 0..12 {
                let vertex = |(height, open, drawn, depth): (f32, f32, f32, f32), index: usize| {
                    let u = index as f32 / 12.;
                    let width = if gathered { open } else { drawn };
                    let peak = if index.is_multiple_of(2) {
                        0.026
                    } else {
                        -0.015
                    };
                    Vec3::new(
                        dir * (0.416 - u * width),
                        height + (1. - u) * 0.012,
                        depth + peak,
                    )
                };
                let points = [
                    vertex(rows[0], fold),
                    vertex(rows[0], fold + 1),
                    vertex(rows[1], fold + 1),
                    vertex(rows[1], fold),
                ];
                let shade = if fold.is_multiple_of(2) { 0.78 } else { 1.05 };
                let tone = if band <= 1 {
                    color(tone, shade * 0.62)
                } else {
                    color(tone, shade)
                };
                // Both the lined back facing the street and the dyed room side are visible.
                let mut front = points;
                if dir > 0. {
                    front.reverse();
                }
                mesh.face(front, tone);
                front.reverse();
                mesh.face(front, [tone[0] * 0.84, tone[1] * 0.88, tone[2] * 0.90, 1.]);
            }
        }
    }
    mesh
}

#[derive(Component)]
pub(crate) struct Drape {
    at: StoreyPosition,
    closed: bool,
}
#[derive(Component)]
pub(crate) struct WindowLight {
    at: StoreyPosition,
    open_power: f32,
}

fn curtains(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    bay: CurtainBay,
    fabric: usize,
) {
    let Some(live) = &assets.live else { return };
    let shapes = live.upper_drapes.get_or_init(|| {
        FABRICS.map(|tone| {
            [false, true].map(|closed| meshes.add(inhabited::linen_mesh(cloth(!closed, tone))))
        })
    });
    for closed in [false, true] {
        cmd.spawn((
            Mesh3d(shapes[fabric][usize::from(closed)].clone()),
            MeshMaterial3d(live.linen.clone()),
            Drape {
                at: bay.wall,
                closed,
            },
            NotShadowCaster,
            Visibility::Hidden,
            ChildOf(parent),
        ));
    }
}

pub(crate) fn update(
    exp: Res<crate::Expedition>,
    mut drapes: Query<(&Drape, &mut Visibility)>,
    mut lights: Query<(&WindowLight, &mut PointLight)>,
) {
    for (drape, mut visible) in &mut drapes {
        visible.set_if_neq(if exp.world.curtain_closed(drape.at) == drape.closed {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (lamp, mut light) in &mut lights {
        let intensity = lamp.open_power
            * if exp.world.curtain_closed(lamp.at) {
                0.10
            } else {
                1.
            };
        if light.intensity != intensity {
            light.intensity = intensity;
        }
    }
}

pub(super) fn spawn_room_windows(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    parent: Entity,
    view: &storeys::StoreyView<'_>,
    world: &Sandbox,
) {
    let Some(rooms) = view.storeys.upper_home.get(&view.level) else {
        return;
    };
    if !rooms
        .iter()
        .any(|r| r.frontage.as_ref().is_some_and(|b| !b.is_empty()))
    {
        return;
    }
    let Some(floor) = view.storeys.floor(view.level) else {
        return;
    };
    let seen = interior_light::lit_cells(floor, view.room_focus, |point| {
        view.opened.contains(&StoreyPosition {
            point,
            level: view.level,
        })
    });
    for room in rooms {
        let Some(bays) = room.frontage.as_ref() else {
            continue;
        };
        if view.shop_access.is_some_and(|s| s.has_shared_gallery())
            && view.gallery_unit != Some(room.entrance.point)
        {
            continue;
        }
        let admitted = |bay: &CurtainBay| world.admits_upper_curtain(view.building.id, *bay);
        let opening_count = bays.iter().filter(|&bay| admitted(bay)).count();
        let fabric = linen(view.seed, room);
        for &bay in bays
            .iter()
            .filter(|b| seen.contains(&b.inside) && admitted(b))
        {
            let (dx, dy) = bay.outward;
            let inward = Vec3::new(-dx as f32, 0., -dy as f32);
            let turn = Quat::from_rotation_y(inward.x.atan2(inward.z));
            let pos = ground(bay.inside) - ground(view.building.id) - inward * 0.475
                + Vec3::Y * (FLOOR + storey_elevation(view.building.kind, view.level));
            let root = cmd
                .spawn((
                    Transform::from_translation(pos).with_rotation(turn),
                    Visibility::Inherited,
                    ChildOf(parent),
                ))
                .id();
            let mount = cmd
                .spawn((
                    Transform::IDENTITY,
                    ExteriorDetailFacing(inward),
                    ChildOf(root),
                ))
                .id();
            let mut joinery = Batch::default();
            sash(&mut joinery);
            joinery.spawn(cmd, meshes, assets, mount);
            let mut panes = surfaces::SurfaceBatches::default();
            panes.with(Surface::Glass).face(
                [
                    Vec3::new(-HALF_WIDTH, SILL, -0.052),
                    Vec3::new(HALF_WIDTH, SILL, -0.052),
                    Vec3::new(HALF_WIDTH, HEAD, -0.052),
                    Vec3::new(-HALF_WIDTH, HEAD, -0.052),
                ],
                color([0.93, 1., 0.95], 1.),
            );
            panes.spawn(cmd, meshes, assets, mount, view.building.id, |cmd, e, _| {
                cmd.entity(e).insert(NotShadowCaster);
            });
            curtains(cmd, meshes, assets, mount, bay, fabric);
            let mut shade = Batch::default();
            shade.box_at(
                Vec3::new(0., (HEAD + SILL) * 0.5, 0.),
                Vec3::new(2. * HALF_WIDTH, HEAD - SILL, 0.04),
                [1.; 4],
            );
            if let Some(e) = shade.spawn(cmd, meshes, assets, root) {
                cmd.entity(e).insert((
                    Drape {
                        at: bay.wall,
                        closed: true,
                    },
                    interior_light::caster_layer(),
                    Visibility::Hidden,
                ));
            }
            cmd.spawn((
                WindowLight {
                    at: bay.wall,
                    open_power: 95_000. / (opening_count as f32).sqrt(),
                },
                PointLight {
                    color: Color::srgb(1., 0.95, 0.84),
                    range: 7.4,
                    radius: 0.68,
                    ..default()
                },
                Transform::from_xyz(0., 1.82, 0.75),
                ChildOf(root),
            ));
        }
    }
}

fn sash(batch: &mut Batch) {
    let mut trim = |x, y, z, w, h, d, tone, k| {
        batch.box_at(Vec3::new(x, y, z), Vec3::new(w, h, d), color(tone, k))
    };
    let oak = [0.35, 0.22, 0.14];
    let walnut = [0.23, 0.15, 0.098];
    for d in [-1., 1.] {
        trim(d * 0.431, 1.32, 0.001, 0.055, 1.155, 0.105, oak, 1.);
        trim(d * 0.456, 1.32, 0.044, 0.021, 1.16, 0.038, oak, 1.21);
        trim(d * 0.394, 1.32, -0.012, 0.022, 1.05, 0.041, walnut, 1.02);
        trim(d * 0.435, 1.97, 0.045, 0.031, 0.06, 0.13, walnut, 0.98);
    }
    trim(0., HEAD + 0.008, 0.016, 0.94, 0.075, 0.118, oak, 1.);
    trim(0., HEAD + 0.05, 0.046, 0.972, 0.024, 0.084, oak, 1.12);
    trim(0., 1.313, -0.004, 0.807, 0.044, 0.062, walnut, 1.);
    trim(0., 1.326, 0.023, 0.811, 0.012, 0.026, oak, 1.13);

    trim(0., SILL - 0.012, 0.044, 0.95, 0.056, 0.20, oak, 1.16);
    trim(0., SILL - 0.067, 0.008, 0.86, 0.062, 0.093, walnut, 0.98);
    let brass = [0.61, 0.44, 0.24];
    trim(0.016, 1.351, 0.024, 0.064, 0.024, 0.050, brass, 1.02);
    trim(0., 1.974, 0.095, 0.99, 0.026, 0.032, brass, 1.07);
    for end in [-0.489, 0.489] {
        trim(end, 1.974, 0.095, 0.023, 0.048, 0.045, brass, 1.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_curtains_meet_at_the_latch_and_gather_off_the_glass() {
        let gathered = cloth(true, FABRICS[0]);
        let drawn = cloth(false, FABRICS[0]);
        assert!(gathered.positions.iter().all(|p| p[0].abs() > 0.21));
        assert!(drawn.positions.iter().any(|p| p[0].abs() < 0.008));
        for shape in [gathered, drawn] {
            assert!(shape.positions.iter().any(|p| p[1] < SILL));
            assert!(shape.positions.iter().any(|p| p[1] > HEAD));
            assert!(shape.positions.iter().all(|p| p[0].abs() < 0.5));
        }
    }
}
