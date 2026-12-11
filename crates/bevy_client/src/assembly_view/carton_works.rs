//! The retained warehouse shell, its sheet-fed line, and the linked packing bay.
use super::*;
use crate::{Expedition, ExplorerView, explorer_figure::Joint};
use std::collections::BTreeMap;
use worldgen::regional::{CorrugatedLink, GrainStation, RegionalWorld};

const LINE: &str = "kits/models/corrugated194-line.glb";
const PALLET: &str = "kits/models/construction193-pallet.glb";
const SHEETS: &str = "kits/models/corrugated194-raw-sheets.glb";
const CASES: &str = "kits/models/corrugated194-flat-cases.glb";
const TRIM: &str = "kits/models/corrugated194-trim-bin.glb";
const TRIMMINGS: &str = "kits/models/corrugated194-trim-fill.glb";
const BENCH: &str = "kits/models/corrugated194-pack-bench.glb";
const PACKING: &str = "kits/models/corrugated194-preserves-insert.glb";
const SEALED: &str = "kits/models/corrugated194-sealed-carton.glb";
const TRUCK: &str = "kits/models/grain158-truck.glb";

pub(super) fn link(world: &Sandbox, id: Point) -> Option<&CorrugatedLink> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.corrugated_link(id)
}

fn line_frame(link: &CorrugatedLink) -> (Vec3, Vec3, Quat) {
    let [x, z] = link.line_inward;
    let forward = Vec3::new(x as f32, 0., z as f32);
    let across = Vec3::Y.cross(forward);
    (
        forward,
        across,
        Quat::from_rotation_y(forward.x.atan2(forward.z)),
    )
}

pub(super) fn replaces(link: &CorrugatedLink, building: Point, p: Point) -> bool {
    if building == link.converter {
        let (forward, across, _) = line_frame(link);
        let delta = ground(p) - ground(link.line.point);
        [link.intake.point, link.dispatch.point, link.trim.point].contains(&p)
            || (across.dot(delta).abs() <= 1. && (-2. ..=3.).contains(&forward.dot(delta)))
    } else {
        building == link.factory && [link.receiver.point, link.packing.point].contains(&p)
    }
}

fn station_pose(work: GrainStation, coord: ChunkCoord) -> Transform {
    let toward = ground(work.point) - ground(work.stand);
    Transform::from_translation(ground(work.point) - ground(coord.origin()) + Vec3::Y * FLOOR)
        .with_rotation(Quat::from_rotation_y(toward.x.atan2(toward.z)))
}

fn line_pose(link: &CorrugatedLink, coord: ChunkCoord) -> Transform {
    let (forward, _, yaw) = line_frame(link);
    Transform::from_translation(
        ground(link.line.point) - ground(coord.origin()) + Vec3::Y * FLOOR + forward * 0.5,
    )
    .with_rotation(yaw)
}

pub(super) fn dress(
    geometry: &mut BuildingGeometry,
    region: &RegionalWorld,
    plan: &BuildingPlan,
    coord: ChunkCoord,
    lod: Lod,
) {
    let Some(link) = region.corrugated_link(plan.id) else {
        return;
    };
    let floor_trim = color([0.74, 0.59, 0.34], 1.);
    let origin = ground(coord.origin());
    if plan.id == link.converter {
        if plan.door.chunk() == coord
            && let Some(site) = region.industrial_site_at(plan.door)
        {
            let [dx, dz] = site.forward;
            let face = FacadeFace {
                base: ground(plan.door) - origin + Vec3::Y * FLOOR,
                rotation: Quat::from_rotation_y((dx as f32).atan2(dz as f32)),
            };
            sign(
                &mut geometry.exterior.ground,
                &face,
                "CARTON WORKS",
                2.75,
                0.23,
                -0.554,
            );
        }
        if lod != Lod::Far {
            let (forward, across, yaw) = line_frame(link);
            let anchor = ground(link.line.point);
            for z in -2..=3 {
                for x in -1i32..=1 {
                    let delta = forward * z as f32 + across * x as f32;
                    let p = Point::new(
                        link.line.point.x + delta.x as i32,
                        link.line.point.y + delta.z as i32,
                    );
                    if p.chunk() != coord {
                        continue;
                    }
                    let surface = anchor + delta - origin + Vec3::Y * (FLOOR + 0.006);
                    if x.abs() == 1 {
                        geometry.interior.oriented_box(
                            surface + across * (x as f32 * 0.461),
                            Vec3::new(0.065, 0.004, 1.),
                            yaw,
                            floor_trim,
                        );
                    }
                    if z == -2 || z == 3 {
                        let from = if z == -2 { -0.46 } else { 0.46 };
                        geometry.interior.oriented_box(
                            surface + forward * from,
                            Vec3::new(1., 0.004, 0.065),
                            yaw,
                            floor_trim,
                        );
                    }
                }
            }
        }
        for (fixture, path) in [
            (link.intake, PALLET),
            (link.dispatch, PALLET),
            (link.trim, TRIM),
        ] {
            if fixture.point.chunk() == coord {
                geometry.interior_imports.push(ImportedFixture {
                    path,
                    pose: station_pose(fixture, coord),
                });
            }
        }
        if link.line.point.chunk() == coord {
            geometry.interior_imports.push(ImportedFixture {
                path: LINE,
                pose: line_pose(link, coord),
            });
        }
    } else {
        for (fixture, path) in [(link.receiver, PALLET), (link.packing, BENCH)] {
            if fixture.point.chunk() == coord {
                geometry.interior_imports.push(ImportedFixture {
                    path,
                    pose: station_pose(fixture, coord),
                });
            }
        }
    }
    if lod != Lod::Far {
        let stations = if plan.id == link.converter {
            [(link.intake, "SHEETS"), (link.dispatch, "CASES")]
        } else {
            [(link.receiver, "CARTONS"), (link.packing, "PACK")]
        };
        for (station, label) in stations {
            if station.point.chunk() != coord {
                continue;
            }
            let pose = station_pose(station, coord);
            let face = FacadeFace {
                base: pose.translation,
                rotation: pose.rotation,
            };
            let y = if station.point == link.packing.point {
                0.74
            } else {
                0.16
            };
            sign(&mut geometry.interior, &face, label, y, 0.084, -0.472);
        }
    }
}

fn sign(mesh: &mut Batch, face: &FacadeFace, text: &str, y: f32, height: f32, face_z: f32) {
    let width = height * (text.len() as f32 * (5.75 / 7.) + 0.55);
    mesh.oriented_box(
        face.base + face.rotation * Vec3::new(0., y, face_z),
        Vec3::new(width, height * 1.46, 0.039),
        face.rotation,
        color([0.16, 0.31, 0.31], 1.),
    );
    work_block::lettering::letters(
        mesh,
        face,
        text,
        Vec3::new(0., y, face_z - 0.022),
        height,
        [0.91, 0.86, 0.69],
    );
}

#[derive(Clone, Copy)]
enum Visual {
    Sheets,
    Flat,
    Trim,
    Received,
    Insert,
    Sealed,
    Moving(Transform),
}

#[derive(Component)]
pub(crate) struct CartonStock {
    id: Point,
    visual: Visual,
    capacity: u16,
}

#[derive(Component)]
pub(crate) struct CartonLight(Point);

#[derive(Component)]
pub(crate) struct CartonTruck(Point);

#[derive(Component)]
pub(crate) struct CarriedCarton(&'static str);

pub(super) fn attach(
    link: &CorrugatedLink,
    building: Point,
    commands: &mut Commands,
    (root, coord): (Entity, ChunkCoord),
    active: Option<Point>,
) {
    let sender = building == link.converter;
    let points = if sender {
        [
            link.intake.point,
            link.dispatch.point,
            link.trim.point,
            link.line.point,
        ]
    } else {
        [
            link.receiver.point,
            link.packing.point,
            link.packing.point,
            link.packing.point,
        ]
    };
    if !points.into_iter().any(|p| p.chunk() == coord) {
        return;
    }
    let parent = commands.spawn((Transform::IDENTITY, ChildOf(root))).id();
    mark_cutaway(commands, parent, building, true, active);
    let place = |work: GrainStation, contact| {
        let base = station_pose(work, coord);
        Transform::from_translation(base.transform_point(contact)).with_rotation(base.rotation)
    };
    let stack = Vec3::new(0., 0.145, 0.);
    let bench = Vec3::new(0., 0.880, -0.035);
    let slots: &[(GrainStation, Visual, &str, Vec3)] = if sender {
        &[
            (link.intake, Visual::Sheets, SHEETS, stack),
            (link.dispatch, Visual::Flat, CASES, stack),
            (
                link.trim,
                Visual::Trim,
                TRIMMINGS,
                Vec3::new(0., 0.10, 0.012),
            ),
        ]
    } else {
        &[
            (link.receiver, Visual::Received, CASES, stack),
            (link.packing, Visual::Insert, PACKING, bench),
            (link.packing, Visual::Sealed, SEALED, bench),
        ]
    };
    for &(station, visual, path, contact) in slots {
        if station.point.chunk() == coord {
            spawn_stock(
                commands,
                parent,
                CartonStock {
                    id: link.converter,
                    visual,
                    capacity: station.capacity,
                },
                path,
                place(station, contact),
            );
        }
    }
    if sender && link.line.point.chunk() == coord {
        let line = line_pose(link, coord);
        commands.spawn((
            CartonLight(link.converter),
            PointLight {
                color: Color::srgb(0.50, 0.83, 0.48),
                intensity: 0.,
                range: 1.20,
                ..default()
            },
            Transform::from_translation(line.transform_point(Vec3::new(1.142, 1.25, -0.37))),
            ChildOf(parent),
        ));
        let feed = Transform::from_translation(line.transform_point(Vec3::new(0., 0.941, -2.34)))
            .with_rotation(line.rotation)
            .with_scale(Vec3::new(0.68, 0.08, 0.61));
        spawn_stock(
            commands,
            parent,
            CartonStock {
                id: link.converter,
                visual: Visual::Moving(feed),
                capacity: 1,
            },
            SHEETS,
            feed,
        );
    }
}

fn spawn_stock(
    commands: &mut Commands,
    parent: Entity,
    stock: CartonStock,
    path: &'static str,
    pose: Transform,
) {
    commands.queue(move |world: &mut World| {
        if let Some(server) = world.get_resource::<AssetServer>() {
            let model = server.load(GltfAssetLabel::Scene(0).from_asset(path));
            world.spawn((
                stock,
                WorldAssetRoot(model),
                pose,
                Visibility::Hidden,
                ChildOf(parent),
            ));
        }
    });
}

#[derive(Default)]
pub(crate) struct PackingDisplay {
    clock: Option<(u64, u32, u64)>,
    loads: BTreeMap<Point, (u16, f32)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    exp: Res<Expedition>,
    server: Res<AssetServer>,
    time: Res<Time>,
    mut packing: Local<PackingDisplay>,
    mut lamps: Query<(&CartonLight, &mut PointLight)>,
    mut stock: Query<(&CartonStock, &mut Visibility, &mut Transform)>,
    mut trucks: Query<(Entity, &CartonTruck, &mut Transform), Without<CartonStock>>,
) {
    let WorldSource::Region(region) = exp.world.worldgen() else {
        for (entity, _, _) in &trucks {
            commands.entity(entity).despawn();
        }
        *packing = PackingDisplay::default();
        return;
    };
    let now = exp.world.inhabitant_tick();
    let (seed, version) = (exp.world.seed(), exp.world.generation_version());
    if packing.clock.is_some_and(|(old_seed, old_version, tick)| {
        (old_seed, old_version) != (seed, version) || now < tick
    }) {
        packing.loads.clear();
    }
    packing.clock = Some((seed, version, now));
    let fraction = exp.world.tick_fraction();
    let mut poses = BTreeMap::new();
    let status: BTreeMap<_, _> = region
        .corrugated_links()
        .filter_map(|link| {
            let state = exp.world.corrugated_status(link.converter)?;
            let display = packing
                .loads
                .entry(link.converter)
                .or_insert((state.packed_cases, 0.));
            if display.0 != state.packed_cases {
                display.1 = if display.0 < state.packed_cases {
                    0.62
                } else {
                    0.
                };
                display.0 = state.packed_cases;
            } else {
                display.1 = (display.1 - time.delta_secs()).max(0.);
            }
            if let Some(point) = state.truck
                && ground(point).distance_squared(ground(exp.world.player())) < 100. * 100.
            {
                let (at, forward) = if state.returning {
                    construction_yard::sampled_lane(
                        link.truck_route.iter().rev().copied(),
                        point,
                        exp.render_origin,
                        fraction,
                    )
                } else {
                    let blend = if state
                        .shipment
                        .is_some_and(|s| now.saturating_sub(s.departed) >= 2)
                    {
                        fraction
                    } else {
                        0.
                    };
                    construction_yard::sampled_lane(
                        link.truck_route.iter().copied(),
                        point,
                        exp.render_origin,
                        blend,
                    )
                };
                poses.insert(
                    link.converter,
                    Transform::from_translation(at + Vec3::Y * PAVEMENT_HEIGHT)
                        .with_rotation(Quat::from_rotation_y(forward.x.atan2(forward.z))),
                );
            }
            Some((link.converter, state))
        })
        .collect();
    for (lamp, mut light) in &mut lamps {
        light.intensity = if status.get(&lamp.0).is_some_and(|s| s.cycle.is_some()) {
            8_800.
        } else {
            0.
        };
    }
    for (binding, mut visible, mut pose) in &mut stock {
        let Some(state) = status.get(&binding.id) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let open = packing
            .loads
            .get(&binding.id)
            .is_some_and(|display| display.1 > 0.);
        let show = match binding.visual {
            Visual::Sheets => stack_height(&mut pose, state.sheets, binding.capacity),
            Visual::Flat => stack_height(&mut pose, state.flat_cases, binding.capacity),
            Visual::Trim => stack_height(&mut pose, state.trim, binding.capacity),
            Visual::Received => stack_height(&mut pose, state.available_cases, binding.capacity),
            Visual::Insert => open,
            Visual::Sealed => {
                let on_pallet = exp
                    .world
                    .preserves_market_status(binding.id)
                    .map_or(state.packed_cases, |market| market.on_pallet);
                on_pallet > 0 && !open
            }
            Visual::Moving(feed) => {
                if let Some(cycle) = state.cycle {
                    let elapsed = now.saturating_sub(cycle.started) as f32 + fraction;
                    let progress = (elapsed / (cycle.due - cycle.started) as f32).clamp(0., 1.);
                    pose.translation =
                        feed.translation + (feed.rotation * Vec3::Z) * (4.68 * progress);
                    true
                } else {
                    false
                }
            }
        };
        *visible = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (entity, mark, mut transform) in &mut trucks {
        if let Some(pose) = poses.remove(&mark.0) {
            *transform = pose;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (id, pose) in poses {
        commands.spawn((
            CartonTruck(id),
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(TRUCK))),
            pose,
        ));
    }
}

/// The live skin can hide the rigid torso. Read its pose and parent the carton to the explorer.
pub(crate) fn carry_model(
    mut commands: Commands,
    exp: Res<Expedition>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    explorer: Query<Entity, With<ExplorerView>>,
    joints: Query<(&Joint, &Transform), Without<CarriedCarton>>,
    mut held: Query<(Entity, &CarriedCarton, &mut Transform)>,
) {
    use sandbox_world::preserves_market::PreservesMarketHeld::{JarTray, SealedCase};

    let load = exp
        .world
        .carried_preserves_market()
        .map(|(_, load)| match load {
            SealedCase => (
                preserves_market::CASE,
                Transform::from_xyz(0., 0.925, 0.368)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            ),
            JarTray => (
                preserves_market::TRAY,
                Transform::from_xyz(0., 0.940, 0.345)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            ),
        })
        .or_else(|| {
            exp.world.carried_corrugated_case().map(|_| {
                (
                    CASES,
                    Transform::from_xyz(0., 0.955, 0.368).with_scale(Vec3::new(0.79, 0.24, 0.73)),
                )
            })
        });
    let pose = load.and_then(|(path, grip)| {
        joints.iter().find_map(|(part, body)| {
            matches!(part, Joint::Body).then(|| (path, body.mul_transform(grip)))
        })
    });
    let mut present = false;
    for (entity, carton, mut transform) in &mut held {
        if let Some((path, pose)) = pose
            && carton.0 == path
        {
            *transform = pose;
            present = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if !present
        && let Some((path, pose)) = pose
        && let Ok(parent) = explorer.single()
    {
        let load = if path == preserves_market::TRAY {
            assets.preserves.tray.clone()
        } else {
            server.load(GltfAssetLabel::Scene(0).from_asset(path))
        };
        commands.spawn((
            CarriedCarton(path),
            WorldAssetRoot(load),
            pose,
            ChildOf(parent),
        ));
    }
}

fn stack_height(pose: &mut Transform, units: u16, capacity: u16) -> bool {
    pose.scale.y = 0.24 + 0.76 * (f32::from(units) / f32::from(capacity.max(1))).min(1.);
    units > 0
}
