//! Original furnishings and live indicators for the signed print-room fixtures.
use super::{
    BuildingGeometry, FLOOR, ImportedFixture, Kit, ModelPlacement, Surface, color, fixture_role,
    ground, work_block::office::Light,
};
use crate::{Expedition, footfall_audio::Cue, sound};
use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::{
    Sandbox, WorldSource,
    library_print::{LIBRARY_PRINT_TICKS, LibraryPrintAction},
};
use std::f32::consts::FRAC_PI_2;
use worldgen::{
    ChunkCoord, Point, RoomKind,
    design::DesignSchool,
    regional::{LibraryPrintLayout, LibraryPrintRoom, PrintAmenityKind, PrintFixtureKind},
    storeys::{FloorCellKind, FloorPlan},
};

const GUIDE: &str = "kits/models/print190-reading-guide.glb";

pub(super) fn room(world: &Sandbox, site: Point) -> Option<&LibraryPrintRoom> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.library_print_room(site)
}

pub(crate) fn active_room(world: &Sandbox) -> Option<&LibraryPrintRoom> {
    if world.player_level() != 0 {
        return None;
    }
    room(world, world.active_building_plan()?.id)
}

fn pose(at: Point, facing: u8, origin: Vec3) -> Transform {
    Transform::from_translation(ground(at) - origin + Vec3::Y * FLOOR)
        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing)))
}

pub(super) fn plaque(
    room: &LibraryPrintRoom,
    floor: &FloorPlan,
    coord: ChunkCoord,
    origin: Vec3,
    height: f32,
    school: Option<DesignSchool>,
) -> Option<ImportedFixture> {
    let [.., before, door] = room.approach_from_street.as_slice() else {
        return None;
    };
    let tangent = door.y - before.y;
    let anchor = [-3, 3, -4, 4, -5, 5].into_iter().find_map(|bay| {
        let at = Point::new(door.x + tangent * bay, door.y);
        (floor.cell(at) == Some(FloorCellKind::Wall)
            && !school.is_some_and(|style| super::design::street_bay_has_vertical_trim(style, bay)))
        .then_some(at)
    })?;
    if anchor.chunk() != coord {
        return None;
    }
    let outward = ground(*before) - ground(*door);
    Some(ImportedFixture {
        path: "kits/models/print190-plaque.glb",
        pose: Transform::from_translation(
            ground(anchor) - origin + outward * 0.556 + Vec3::Y * (FLOOR + height - 0.48),
        )
        .with_rotation(Quat::from_rotation_y((-outward.x).atan2(-outward.z))),
    })
}

pub(super) fn furnish(
    output: &mut BuildingGeometry,
    room: &LibraryPrintRoom,
    floor: &FloorPlan,
    coord: ChunkCoord,
    origin: Vec3,
    kit: &Kit,
    school: Option<DesignSchool>,
) {
    for cell in floor
        .cells
        .iter()
        .filter(|cell| cell.point.chunk() == coord)
    {
        let (surface, tint) = match cell.kind {
            FloorCellKind::Room(RoomKind::Reception) => {
                let tint = match room.layout {
                    LibraryPrintLayout::Compact => [0.78, 0.79, 0.71],
                    LibraryPrintLayout::Wide => [0.85, 0.82, 0.73],
                };
                (Surface::Terrazzo, tint)
            }
            FloorCellKind::Room(RoomKind::Staff) => (Surface::ShopConcrete, [0.67, 0.70, 0.71]),
            FloorCellKind::Room(RoomKind::Bath) => (Surface::KitchenQuarry, [0.78, 0.81, 0.79]),
            _ => continue,
        };
        output.room_faces.with(surface).horizontal(
            ground(cell.point) - origin + Vec3::Y * (FLOOR + 0.005),
            Vec2::ONE,
            color(tint, 1.0),
        );
    }
    for fixture in &room.fixtures {
        use PrintFixtureKind::*;
        if fixture.at.chunk() == coord {
            let path = match fixture.kind {
                Intake => "kits/models/print190-copy-desk.glb",
                Press => "kits/models/print190-copier.glb",
                Output => "kits/models/print190-pickup.glb",
                Supply => "kits/models/print190-paper-rack.glb",
            };
            output.interior_imports.push(ImportedFixture {
                path,
                pose: pose(fixture.at, fixture.facing, origin),
            });
        }
        if fixture.approach.chunk() == coord && matches!(fixture.kind, Intake | Press) {
            output.interior_lights.push(Light {
                position: ground(fixture.approach) - origin + Vec3::Y * (FLOOR + 2.32),
                lumens: 19_000.,
                range: 5.1,
            });
        }
    }
    let deco = school == Some(DesignSchool::ArtDeco);
    for amenity in &room.amenities {
        use PrintAmenityKind::*;
        if amenity.at.chunk() != coord {
            continue;
        }
        let path = match (amenity.kind, deco) {
            (WaitingBench, false) => "kits/models/postal186-waiting-bench.glb",
            (WaitingBench, true) => "kits/models/postal186-waiting-bench-deco.glb",
            (WritingDesk, false) => "kits/models/postal186-writing-desk.glb",
            (WritingDesk, true) => "kits/models/postal186-writing-desk-deco.glb",
            (FormsRack, false) => "kits/models/postal186-staff-cabinet.glb",
            (FormsRack, true) => "kits/models/postal186-staff-cabinet-deco.glb",
            (Washbasin, _) => "kits/models/postal186-restroom-basin.glb",
            (Toilet, _) => "kits/models/postal186-restroom-toilet.glb",
        };
        output.interior_imports.push(ImportedFixture {
            path,
            pose: pose(amenity.at, amenity.facing, origin),
        });
    }
    for slot in &floor.props {
        if slot.point.chunk() != coord
            || room.fixtures.iter().any(|fixture| fixture.at == slot.point)
            || room
                .amenities
                .iter()
                .any(|amenity| amenity.at == slot.point)
        {
            continue;
        }
        let role = fixture_role(slot.role);
        let model = ModelPlacement {
            role,
            origin: ground(slot.point) - origin + Vec3::Y * FLOOR,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
            scale: 1.,
        };
        if kit.style(role).model.is_some() {
            output.models.push(model);
        } else {
            super::fixture(&mut output.interior, model, kit.style(role));
        }
    }
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<LibraryPrintAction> {
    let (site, station) = expedition.world.nearby_library_print_fixture()?;
    let result = expedition.world.operate_library_print(site, station.at);
    use LibraryPrintAction::*;
    let (message, cue) = match result {
        RequestQueued => (
            "Reading guide queued. Start the copier in the workroom.",
            Some(Cue::BankPaper),
        ),
        RequestAlreadyQueued => ("A print request is already waiting.", None),
        PressStarted => (
            "Copier running. Collect the guide at the pickup cabinet.",
            Some(Cue::LibraryPress),
        ),
        PrintPending { ready_in_ticks } => {
            expedition.status = format!("Printing / {ready_in_ticks} ticks");
            return Some(result);
        }
        PrintReady => (
            "Guide ready. Release it at the public pickup cabinet.",
            None,
        ),
        GuideDeposited => (
            "Reading guide is on the pickup deck. Press I to take it.",
            Some(Cue::BankPaper),
        ),
        Supplies { sheets } => {
            expedition.status = format!("Paper rack / {sheets} blank sheets");
            return Some(result);
        }
        NotAtFixture => ("Stand at the front of the print fixture.", None),
        WrongSite => ("Return to the print room that received the request.", None),
        NoRequest => ("Queue a reading guide at the copy desk first.", None),
        JobInProgress => ("Finish the current print job first.", None),
        NoJob => ("No guide is waiting for pickup.", None),
        OutOfPaper => ("The copier needs a sheet from the paper rack.", None),
        OutputFull => ("Clear a guide from the pickup cabinet first.", None),
    };
    expedition.status = message.into();
    if let Some(cue) = cue {
        sound(expedition, cue);
    }
    Some(result)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (site, fixture) = world.nearby_library_print_fixture()?;
    let state = world.library_print_status(site)?;
    use PrintFixtureKind::*;
    Some(match fixture.kind {
        Intake if state.queued => "Copy desk / request queued".into(),
        Intake => "E  Request a reading guide".into(),
        Press if state.press.is_some_and(|press| press.ready_in_ticks == 0) => {
            "Copier / guide ready for pickup".into()
        }
        Press if let Some(press) = state.press => {
            format!("Copying / {} ticks", press.ready_in_ticks)
        }
        Press => format!("E  Start the copier / {} sheets", state.supplies),
        Output if state.press.is_some_and(|press| press.ready_in_ticks == 0) => {
            "E  Release reading guide".into()
        }
        Output => format!("I  Pickup cabinet / {} guides", state.output),
        Supply => format!("Paper rack / {} blank sheets", state.supplies),
    })
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Press {
    Idle,
    Running,
    Ready,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct SceneState {
    site: Point,
    origin: Point,
    press: Press,
    guides: u16,
    version: u32,
    seed: u64,
}

struct Indicators {
    lens: Handle<Mesh>,
    rail: Handle<Mesh>,
    amber: Handle<StandardMaterial>,
    green: Handle<StandardMaterial>,
}

#[derive(Default)]
pub(crate) struct PrintModels {
    state: Option<SceneState>,
    entities: Vec<Entity>,
    effects: Option<Indicators>,
}

#[derive(Component)]
pub(crate) struct PrintScan(Pose);

#[derive(Clone, Copy)]
struct Pose {
    transform: Transform,
    site: Point,
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut models: Local<PrintModels>,
) {
    let world = &expedition.world;
    let desired = active_room(world).and_then(|room| {
        let status = world.library_print_status(room.entrance)?;
        let press = match status.press {
            None => Press::Idle,
            Some(press) if press.ready_in_ticks == 0 => Press::Ready,
            Some(_) => Press::Running,
        };
        Some(SceneState {
            site: room.entrance,
            origin: expedition.render_origin,
            press,
            guides: status.output,
            version: world.generation_version(),
            seed: world.seed(),
        })
    });
    if models.state == desired {
        return;
    }
    for entity in models.entities.drain(..) {
        commands.entity(entity).despawn();
    }
    models.state = desired;
    let Some(state) = desired else { return };
    let room = room(world, state.site).expect("active fitted print room");
    let origin = ground(state.origin);
    let output = room
        .fixture(PrintFixtureKind::Output)
        .expect("fitted pickup cabinet");
    let tray = pose(output.at, output.facing, origin);
    if state.guides > 0 {
        let scene = server.load(GltfAssetLabel::Scene(0).from_asset(GUIDE));
        for index in 0..state.guides {
            let x = if index.is_multiple_of(2) {
                -0.104
            } else {
                0.104
            };
            let offset = Vec3::new(x, 0.830 + 0.017 * f32::from(index / 2), -0.045);
            models.entities.push(
                commands
                    .spawn((
                        WorldAssetRoot(scene.clone()),
                        Transform::from_translation(tray.transform_point(offset))
                            .with_rotation(tray.rotation),
                    ))
                    .id(),
            );
        }
    }
    if state.press == Press::Idle {
        return;
    }
    let cabinet = room
        .fixture(PrintFixtureKind::Press)
        .expect("fitted copier");
    let base = pose(cabinet.at, cabinet.facing, origin);
    let effects = models.effects.get_or_insert_with(|| {
        let light = |color: Color| StandardMaterial {
            base_color: color,
            emissive: LinearRgba::from(color) * 2.8,
            unlit: true,
            ..default()
        };
        Indicators {
            lens: meshes.add(Cuboid::new(0.011, 0.003, 0.011)),
            rail: meshes.add(Cuboid::new(0.027, 0.003, 0.020)),
            amber: materials.add(light(Color::srgb(1., 0.56, 0.14))),
            green: materials.add(light(Color::srgb(0.34, 0.93, 0.46))),
        }
    });
    let lens = effects.lens.clone();
    let rail = effects.rail.clone();
    let amber = effects.amber.clone();
    let lamp = if state.press == Press::Running {
        amber.clone()
    } else {
        effects.green.clone()
    };
    let position = Vec3::new(0.238, 1.203, -0.308);
    models.entities.push(
        commands
            .spawn((
                Mesh3d(lens),
                MeshMaterial3d(lamp),
                Transform::from_translation(base.transform_point(position))
                    .with_rotation(base.rotation),
            ))
            .id(),
    );
    if state.press == Press::Running {
        let position = Vec3::new(-0.107, 1.216, -0.068);
        models.entities.push(
            commands
                .spawn((
                    Mesh3d(rail),
                    MeshMaterial3d(amber),
                    Transform::from_translation(base.transform_point(position))
                        .with_rotation(base.rotation),
                    PrintScan(Pose {
                        transform: base,
                        site: state.site,
                    }),
                ))
                .id(),
        );
    }
}

pub(crate) fn animate(expedition: Res<Expedition>, mut scans: Query<(&PrintScan, &mut Transform)>) {
    for (scan, mut transform) in &mut scans {
        let Some(press) = expedition
            .world
            .library_print_status(scan.0.site)
            .and_then(|status| status.press)
        else {
            continue;
        };
        let duration = LIBRARY_PRINT_TICKS as f32;
        let elapsed = duration - press.ready_in_ticks as f32 + expedition.world.tick_fraction();
        let progress = (elapsed / duration).clamp(0., 1.);
        let position = Vec3::new(-0.107 + 0.214 * progress, 1.216, -0.068);
        transform.translation = scan.0.transform.transform_point(position);
    }
}
