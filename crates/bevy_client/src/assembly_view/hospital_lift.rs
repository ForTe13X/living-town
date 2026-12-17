//! Project the signed lift mouth and the same car that moves its passenger.
use super::*;
use crate::Expedition;
use sandbox_world::hospital_lift::{LiftPhase, LiftStatus};
use worldgen::regional::HospitalLift;

const WELL_SECTION_HEIGHT: f32 = 3.2;

pub(super) fn layout(world: &Sandbox, hospital: Point) -> Option<&HospitalLift> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.hospital_lift(hospital)
}

pub(crate) fn near(world: &Sandbox) -> bool {
    world
        .active_building_plan()
        .and_then(|plan| layout(world, plan.id))
        .and_then(|lift| lift.landing(world.player_level()))
        .is_some_and(|landing| {
            let p = world.player();
            p.x.abs_diff(landing.landing.x) + p.y.abs_diff(landing.landing.y) <= 4
        })
}

pub(crate) fn car_elevation(status: &LiftStatus) -> f32 {
    let from = storey_elevation(BuildingKind::Hospital, status.floor);
    let to = status.destination.map_or(from, |level| {
        storey_elevation(BuildingKind::Hospital, level)
    });
    from + (to - from) * status.progress
}

fn model(
    commands: &mut Commands,
    server: &AssetServer,
    parent: Entity,
    asset: &str,
    scene: usize,
) -> Entity {
    commands
        .spawn((
            Transform::IDENTITY,
            WorldAssetRoot(
                server.load(
                    GltfAssetLabel::Scene(scene)
                        .from_asset(format!("kits/models/hospital131-lift-{asset}.glb")),
                ),
            ),
            ChildOf(parent),
        ))
        .id()
}

struct Leaf {
    entity: Entity,
    closed: f32,
    open: f32,
    depth: f32,
}

fn doors(commands: &mut Commands, server: &AssetServer, parent: Entity, offset: f32) -> Vec<Leaf> {
    let mut leaves = Vec::with_capacity(6);
    for (sign, asset) in [(-1., "left-leaf"), (1., "right-leaf")] {
        for (track, x) in [0.126, 0.372, 0.618].into_iter().enumerate() {
            leaves.push(Leaf {
                entity: model(commands, server, parent, asset, 0),
                closed: sign * x,
                open: sign * 0.870,
                depth: offset + 0.025 * track as f32,
            });
        }
    }
    leaves
}

fn project_doors(commands: &mut Commands, leaves: &[Leaf], open: f32) {
    for leaf in leaves {
        commands.entity(leaf.entity).insert(Transform::from_xyz(
            leaf.closed + open * (leaf.open - leaf.closed),
            0.,
            leaf.depth,
        ));
    }
}

type Key = (Point, Point, i8, u64);

pub(crate) struct LiftView {
    key: Key,
    root: Entity,
    car: Entity,
    well: Entity,
    land: Vec<Leaf>,
    cab: Vec<Leaf>,
    land_open: f32,
    cab_open: f32,
}

impl LiftView {
    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        key: Key,
        lift: &HospitalLift,
        status: &LiftStatus,
        (meshes, assets): (&mut Assets<Mesh>, &ViewAssets),
    ) -> Self {
        let (_, origin, level, _) = key;
        let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(lift.facing));
        let mouth = (ground(lift.mouth[0]) + ground(lift.mouth[1])) * 0.5;
        let base = mouth - ground(origin) + rotation * Vec3::NEG_Z * 0.5 + Vec3::Y * FLOOR;
        let root = commands
            .spawn((
                Transform::from_translation(base).with_rotation(rotation),
                Visibility::Inherited,
            ))
            .id();
        let y = storey_elevation(BuildingKind::Hospital, level);
        let gate = commands
            .spawn((
                Transform::from_xyz(0., y, 0.),
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        model(commands, server, gate, "landing", 0);
        let land = doors(commands, server, gate, 0.025);
        let car = commands
            .spawn((
                Transform::from_xyz(0., car_elevation(status), 0.),
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        model(commands, server, car, "cab", 0);
        for (index, inward) in [(1, Vec3::X), (2, Vec3::NEG_X), (3, Vec3::NEG_Z)] {
            let wall = model(commands, server, car, "cab", index);
            commands
                .entity(wall)
                .insert(ExteriorDetailFacing(rotation * inward));
        }
        let car_front = commands
            .spawn((
                Transform::IDENTITY,
                ExteriorDetailFacing(rotation * Vec3::NEG_Z),
                ChildOf(car),
            ))
            .id();
        let cab = doors(commands, server, car_front, 0.102);
        commands.spawn((
            PointLight {
                color: Color::srgb(0.92, 0.96, 1.),
                intensity: 7_500.,
                range: 3.0,
                radius: 0.25,
                ..default()
            },
            Transform::from_xyz(0., 2.22, 1.46),
            ChildOf(car),
        ));

        // In a section, the near well walls cut away to expose the car and its guides.
        let well = commands
            .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
            .id();
        for (x, z, width, depth, inward) in [
            (-1.02, 1.5, 0.075, 3.0, Vec3::X),
            (1.02, 1.5, 0.075, 3.0, Vec3::NEG_X),
            (0., 3.02, 2.11, 0.074, Vec3::NEG_Z),
        ] {
            let side = commands
                .spawn((
                    Transform::IDENTITY,
                    ExteriorDetailFacing(rotation * inward),
                    ChildOf(well),
                ))
                .id();
            let mut wall = Batch::default();
            wall.surface_box(
                Vec3::new(x, 0., z),
                Vec3::new(width, WELL_SECTION_HEIGHT, depth),
                color([0.25, 0.30, 0.31], 1.),
                Surface::Concrete,
            );
            if inward.x != 0. {
                let rail = x + inward.x * 0.06;
                wall.surface_box(
                    Vec3::new(rail, 0., 1.61),
                    Vec3::new(0.055, WELL_SECTION_HEIGHT, 0.18),
                    color([0.32, 0.37, 0.40], 1.),
                    Surface::Concrete,
                );
                wall.surface_box(
                    Vec3::new(rail + inward.x * 0.038, 0., 1.61),
                    Vec3::new(0.036, WELL_SECTION_HEIGHT, 0.058),
                    color([0.52, 0.56, 0.58], 1.),
                    Surface::Concrete,
                );
            }
            wall.spawn(commands, meshes, assets, side);
        }
        let mut pit = Batch::default();
        pit.surface_box(
            Vec3::new(0., -0.27, 1.5),
            Vec3::new(2., 0.12, 3.),
            color([0.17, 0.20, 0.21], 1.),
            Surface::Concrete,
        );
        pit.spawn(commands, meshes, assets, root);

        let car_open = if status.phase == LiftPhase::Open {
            1.
        } else {
            0.
        };
        let land_open = if status.phase == LiftPhase::Open && status.floor == level {
            1.
        } else {
            0.
        };
        Self {
            key,
            root,
            car,
            well,
            land,
            cab,
            land_open,
            cab_open: car_open,
        }
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    time: Res<Time>,
    mut scene: Local<Option<LiftView>>,
) {
    let world = &expedition.world;
    let fitted = world
        .active_building_plan()
        .and_then(|plan| layout(world, plan.id));
    let Some((lift, status)) =
        fitted.and_then(|lift| Some((lift, world.hospital_lift_status(lift.hospital)?)))
    else {
        if let Some(old) = scene.take() {
            commands.entity(old.root).despawn();
        }
        return;
    };
    let level = world.player_level();
    let key = (
        lift.hospital,
        expedition.render_origin,
        level,
        expedition.view_restore_epoch,
    );
    if scene.as_ref().is_none_or(|old| old.key != key) {
        if let Some(old) = scene.take() {
            commands.entity(old.root).despawn();
        }
        *scene = Some(LiftView::spawn(
            &mut commands,
            &server,
            key,
            lift,
            &status,
            (&mut meshes, &assets),
        ));
    }
    let view = scene.as_mut().unwrap();
    let door_speed = time.delta_secs() * 7.;
    let shift = |old: f32, open| {
        if open {
            (old + door_speed).min(1.)
        } else {
            (old - door_speed).max(0.)
        }
    };
    if status.phase == LiftPhase::Moving {
        view.land_open = 0.;
        view.cab_open = 0.;
    } else {
        view.land_open = shift(
            view.land_open,
            status.phase == LiftPhase::Open && status.floor == level,
        );
        view.cab_open = shift(view.cab_open, status.phase == LiftPhase::Open);
    }
    project_doors(&mut commands, &view.land, view.land_open);
    project_doors(&mut commands, &view.cab, view.cab_open);
    let elevation = car_elevation(&status);
    let landing_y = storey_elevation(BuildingKind::Hospital, level);
    let (bottom, top) = if status.riding && status.phase == LiftPhase::Moving {
        (
            landing_y.min(elevation) - 2.87,
            landing_y.max(elevation) + 1.15,
        )
    } else {
        (landing_y - 2.87, landing_y + 0.33)
    };
    commands.entity(view.well).insert(
        Transform::from_xyz(0., (bottom + top) * 0.5, 0.).with_scale(Vec3::new(
            1.,
            (top - bottom) / WELL_SECTION_HEIGHT,
            1.,
        )),
    );
    let visible = status.riding || (landing_y - 3.3..=landing_y + 0.12).contains(&elevation);
    commands.entity(view.car).insert((
        Transform::from_xyz(0., elevation, 0.),
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
    ));
}
