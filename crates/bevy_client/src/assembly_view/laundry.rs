use super::{FLOOR, ImportedFixture, Surface, color, ground, surfaces::SurfaceBatches};
use crate::{
    ActiveStoreyView, Expedition, ExplorerView, explorer_figure::Joint, footfall_audio::Cue, sound,
};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    Sandbox, WorldSource,
    laundry::{LaundryAction, LaundryLoadStage as LaundryStage, LaundryMachineStatus},
    stock::ItemKind,
};
use std::f32::consts::FRAC_PI_2;
use worldgen::{
    BuildingKind, Point,
    hall_hotel::{LaundryFixture, LaundryFixtureKind, LaundryPlan},
    storeys::StoreyPosition,
};

const DIRTY: &str = "kits/models/laundry187-soiled-bundle.glb";
const CLEAN: &str = "kits/models/laundry187-clean-linen.glb";
const DRUM_LOAD: &str = "kits/models/laundry187-drum-load.glb";

pub(super) fn fit(world: &Sandbox, site: Point, level: i8) -> Option<&LaundryPlan> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region
        .hall_hotel_building_on(site, 0)?
        .laundry()
        .filter(|plan| plan.entry.level == level)
}

pub(crate) fn active_plan(world: &Sandbox) -> Option<&LaundryPlan> {
    let plan = world
        .active_building_plan()
        .filter(|plan| plan.kind == BuildingKind::Hotel)?;
    let here = StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    };
    fit(world, plan.id, here.level).filter(|plan| plan.contains(here))
}

fn pose(fixture: &LaundryFixture, origin: Vec3, elevation: f32) -> Transform {
    Transform::from_translation(ground(fixture.at.point) - origin + Vec3::Y * elevation)
        .with_rotation(Quat::from_rotation_y(
            -FRAC_PI_2 * f32::from(fixture.facing),
        ))
}

pub(super) fn placement(fixture: &LaundryFixture, origin: Vec3, elevation: f32) -> ImportedFixture {
    use LaundryFixtureKind::*;
    let path = match fixture.kind {
        SoiledCart => "kits/models/laundry187-soiled-cart.glb",
        Washer => "kits/models/laundry187-washer.glb",
        Dryer => "kits/models/laundry187-dryer.glb",
        FoldTable => "kits/models/laundry187-folding-station.glb",
    };
    ImportedFixture {
        path,
        pose: pose(fixture, origin, elevation),
    }
}

pub(super) fn finish_floor(faces: &mut SurfaceBatches, base: Vec3, point: Point) {
    let variation = if (point.x + point.y).rem_euclid(2) == 0 {
        1.0
    } else {
        0.95
    };
    faces.with(Surface::KitchenQuarry).horizontal(
        base + Vec3::Y * 0.004,
        Vec2::ONE,
        color([0.66, 0.72, 0.74], variation),
    );
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<LaundryAction> {
    let (site, station) = expedition.world.nearby_laundry_fixture()?;
    let result = expedition.world.operate_laundry(site, station.at);
    use LaundryAction::*;
    let (message, audio) = match result {
        SoiledCollected => (
            "Soiled load collected. Take it to the washer.",
            Some(Cue::BagRustle),
        ),
        WashStarted => (
            "Wash cycle started.",
            Some(Cue::LaundryDrive { dry: false }),
        ),
        WetCollected => (
            "Damp load collected. Take it to the dryer.",
            Some(Cue::BagRustle),
        ),
        DryStarted => (
            "Dryer cycle started.",
            Some(Cue::LaundryDrive { dry: true }),
        ),
        DryCollected => (
            "Dry load collected. Take it to the folding station.",
            Some(Cue::BagRustle),
        ),
        Folded => (
            "Folded linen is available on the worktop.",
            Some(Cue::ShelfHandling),
        ),
        WashPending { ready_in_ticks } | DryPending { ready_in_ticks } => {
            expedition.status = format!("Cycle running / {ready_in_ticks} ticks");
            return Some(result);
        }
        NotAtFixture => ("Stand at the front of the laundry fixture.", None),
        WrongSite => ("Return the load to its hotel workroom.", None),
        CarryFull => ("Set down the load you're carrying first.", None),
        SoiledEmpty => ("The soiled cart is empty.", None),
        MachineOccupied => ("This machine is handling another load.", None),
        NoLoad => ("Collect a load from the previous station.", None),
        WrongStage { expected } => {
            let stage = match expected {
                LaundryStage::Soiled => "soiled",
                LaundryStage::Wet => "damp",
                LaundryStage::Dry => "dry",
            };
            expedition.status = format!("This station takes {stage} linen.");
            return Some(result);
        }
        FoldTableFull => ("Clear space on the folding station.", None),
    };
    expedition.status = message.into();
    if let Some(cue) = audio {
        sound(expedition, cue);
    }
    Some(result)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (site, fixture) = world.nearby_laundry_fixture()?;
    let status = world.laundry_status(site)?;
    use LaundryFixtureKind::*;
    Some(match fixture.kind {
        SoiledCart if status.soiled == 0 => "Soiled cart / empty".into(),
        SoiledCart => format!("E  Collect soiled linen / {} loads", status.soiled),
        Washer => machine_hint(status.washer, "Washing", "collect damp linen", "start wash"),
        Dryer => machine_hint(status.dryer, "Drying", "collect dry linen", "start dryer"),
        FoldTable
            if status
                .carried
                .is_some_and(|load| load.stage == LaundryStage::Dry) =>
        {
            "E  Fold dry linen".into()
        }
        FoldTable => "Folding station / I opens stock".into(),
    })
}

fn machine_hint(
    machine: Option<LaundryMachineStatus>,
    running: &str,
    unload: &str,
    load: &str,
) -> String {
    match machine {
        Some(m) if m.ready_in_ticks > 0 => {
            format!("{running} load {} / {} ticks", m.serial, m.ready_in_ticks)
        }
        Some(_) => format!("E  {unload}"),
        None => format!("E  {load}"),
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Motor {
    Empty,
    Running,
    Ready,
}

impl From<Option<LaundryMachineStatus>> for Motor {
    fn from(status: Option<LaundryMachineStatus>) -> Self {
        match status {
            None => Self::Empty,
            Some(machine) if machine.ready_in_ticks == 0 => Self::Ready,
            Some(_) => Self::Running,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Contents {
    site: Point,
    origin: Point,
    soiled: bool,
    washer: Motor,
    dryer: Motor,
    clean: u16,
}

#[derive(Component)]
pub(crate) struct LaundryDrum(f32);

struct Indicators {
    lamp: Handle<Mesh>,
    running: Handle<StandardMaterial>,
    ready: Handle<StandardMaterial>,
}

#[derive(Default)]
pub(crate) struct RoomLoadModels {
    contents: Option<Contents>,
    entities: Vec<Entity>,
    stock_count: Option<(Point, u64, u64, u16)>,
    indicators: Option<Indicators>,
}

fn scene(server: &AssetServer, path: &'static str) -> WorldAssetRoot {
    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path)))
}

fn fixture_load(
    commands: &mut Commands,
    server: &AssetServer,
    base: Transform,
    offset: Vec3,
    path: &'static str,
) -> Entity {
    commands
        .spawn((
            scene(server, path),
            Transform::from_translation(base.transform_point(offset)).with_rotation(base.rotation),
        ))
        .id()
}

pub(crate) fn sync_room(
    mut commands: Commands,
    expedition: Res<Expedition>,
    view: Res<ActiveStoreyView>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut models: Local<RoomLoadModels>,
) {
    let world = &expedition.world;
    let plan = view.scene.and_then(|(key, _)| {
        let (site, cutaway) = key.hotel?;
        let plan = fit(world, key.building, key.level)?;
        let washer = plan.fixture(LaundryFixtureKind::Washer)?;
        cutaway
            .observed(site, world.seed(), washer.at)
            .then_some(plan)
    });
    let desired = plan.and_then(|plan| {
        let state = world.laundry_status(plan.site)?;
        let fold = plan.fixture(LaundryFixtureKind::FoldTable)?;
        let revision = world.stock_revision();
        let epoch = expedition.view_restore_epoch;
        let clean = match models.stock_count {
            Some((site, known, loaded, count))
                if site == plan.site && known == revision && loaded == epoch =>
            {
                count
            }
            _ => {
                let count = world
                    .stock_on_floor(fold.at.level)
                    .into_iter()
                    .find(|bin| bin.at == fold.at)
                    .and_then(|bin| {
                        bin.stacks
                            .into_iter()
                            .find(|stack| stack.item == ItemKind::Cloth)
                    })
                    .map_or(0, |stack| stack.quantity);
                models.stock_count = Some((plan.site, revision, epoch, count));
                count
            }
        };
        Some(Contents {
            site: plan.site,
            origin: expedition.render_origin,
            soiled: state.soiled > 0,
            washer: state.washer.into(),
            dryer: state.dryer.into(),
            clean,
        })
    });
    if models.contents == desired {
        return;
    }
    for entity in models.entities.drain(..) {
        commands.entity(entity).despawn();
    }
    models.contents = desired;
    let Some((plan, state)) = plan.zip(desired) else {
        return;
    };
    let elevation = FLOOR + super::storey_elevation(BuildingKind::Hotel, plan.entry.level) + 0.018;
    let origin = ground(state.origin);
    let lights = models.indicators.get_or_insert_with(|| {
        let light = |color: LinearRgba| StandardMaterial {
            base_color: color.into(),
            emissive: color * 3.0,
            unlit: true,
            ..default()
        };
        Indicators {
            lamp: meshes.add(Sphere::new(0.032)),
            running: materials.add(light(LinearRgba::rgb(1.0, 0.56, 0.13))),
            ready: materials.add(light(LinearRgba::rgb(0.25, 0.85, 0.50))),
        }
    });
    let mut entities = Vec::new();
    use LaundryFixtureKind::*;
    for fixture in &plan.fixtures {
        let base = pose(fixture, origin, elevation);
        match fixture.kind {
            SoiledCart if state.soiled => entities.push(fixture_load(
                &mut commands,
                &server,
                base,
                Vec3::Y * 0.55,
                DIRTY,
            )),
            FoldTable if state.clean > 0 => {
                entities.push(fixture_load(
                    &mut commands,
                    &server,
                    base,
                    Vec3::Y * 0.94,
                    CLEAN,
                ));
                if state.clean > 1 {
                    entities.push(fixture_load(
                        &mut commands,
                        &server,
                        base,
                        Vec3::new(0., 0.292, 0.031),
                        CLEAN,
                    ));
                }
            }
            Washer | Dryer => {
                let dry = fixture.kind == Dryer;
                let motor = if dry { state.dryer } else { state.washer };
                if motor == Motor::Empty {
                    continue;
                }
                let height = if dry { 0.69 } else { 0.62 };
                let drum = fixture_load(
                    &mut commands,
                    &server,
                    base,
                    Vec3::new(0., height, -0.355),
                    DRUM_LOAD,
                );
                entities.push(drum);
                if motor == Motor::Running {
                    commands
                        .entity(drum)
                        .insert(LaundryDrum(if dry { 7.5 } else { 5.8 }));
                }
                let light = if motor == Motor::Running {
                    lights.running.clone()
                } else {
                    lights.ready.clone()
                };
                entities.push(
                    commands
                        .spawn((
                            Mesh3d(lights.lamp.clone()),
                            MeshMaterial3d(light),
                            Transform::from_translation(
                                base.transform_point(Vec3::new(0.22, 1.14, -0.424)),
                            ),
                        ))
                        .id(),
                );
            }
            _ => {}
        }
    }
    models.entities = entities;
}

pub(crate) fn animate(time: Res<Time>, mut drums: Query<(&LaundryDrum, &mut Transform)>) {
    for (motor, mut transform) in &mut drums {
        transform.rotate_local_z(motor.0 * time.delta_secs());
    }
}

#[derive(Component)]
pub(crate) struct HandLinen(LaundryStage);

pub(crate) fn carry_model(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    explorer: Query<Entity, With<ExplorerView>>,
    body: Query<(&Joint, &Transform), Without<HandLinen>>,
    mut current: Query<(Entity, &HandLinen, &mut Transform)>,
) {
    let load = expedition.world.carried_laundry_load();
    let mut present = false;
    let pose = load.map(|_| {
        let facing = body
            .iter()
            .find_map(|(part, pose)| matches!(part, Joint::Body).then(|| pose.rotation * Vec3::Z))
            .unwrap_or(Vec3::Z);
        Transform::from_translation(Vec3::Y * 0.80 + facing * 0.36)
            .with_rotation(Quat::from_rotation_y(facing.x.atan2(facing.z)))
            .with_scale(Vec3::splat(0.76))
    });
    for (entity, old, mut transform) in &mut current {
        if let Some((load, pose)) = load.zip(pose)
            && old.0 == load.stage
        {
            *transform = pose;
            present = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if !present
        && let Some((load, pose)) = load.zip(pose)
        && let Ok(parent) = explorer.single()
    {
        let path = if load.stage == LaundryStage::Dry {
            CLEAN
        } else {
            DIRTY
        };
        commands.spawn((
            HandLinen(load.stage),
            scene(&server, path),
            pose,
            ChildOf(parent),
        ));
    }
}
