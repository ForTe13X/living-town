//! Fitted landside waiting bays, queue floor finishes, and the live shuttle board.
use bevy::{light::NotShadowCaster, prelude::*};
use sandbox_world::{Sandbox, WORLD_TICK, WorldSource};
use worldgen::{
    Point,
    regional::{
        AirportHallFixture, AirportHallFixtureKind, AirportHallZone, AirportPassengerHall,
        RegionalWorld,
    },
};

use super::{
    Batch, FLOOR, ImportedFixture, Surface, airport, color, ground,
    subway_transfer::departure_digits,
};
use crate::Expedition;

const BOARD_FACE: Vec3 = Vec3::new(0., 1.535, -0.234);
const ENAMEL: [f32; 3] = [0.16, 0.36, 0.48];
const BRONZE: [f32; 3] = [0.73, 0.52, 0.23];
const OLIVE: [f32; 3] = [0.63, 0.70, 0.64];
const EDGES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

fn direction([x, z]: [i32; 2]) -> Vec3 {
    Vec3::new(x as f32, 0., z as f32)
}

fn rotation([x, z]: [i32; 2]) -> Quat {
    Quat::from_rotation_y((-(x as f32)).atan2(-(z as f32)))
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

pub(crate) fn start(region: &RegionalWorld) -> Option<Point> {
    let origin = region.spawn();
    region
        .airport_passenger_halls()
        .filter_map(|hall| hall.shuttle_board.map(|board| board.stand))
        .min_by_key(|&stand| (distance(origin, stand), stand))
}

pub(super) fn finish(zone: AirportHallZone) -> (Surface, [f32; 3]) {
    match zone {
        AirportHallZone::GroundTransfers => (Surface::BankAggregate, [0.79, 0.85, 0.79]),
        AirportHallZone::CheckInQueue => (Surface::Terrazzo, [0.89, 0.83, 0.71]),
    }
}

pub(super) fn edge_trim(
    hall: &AirportPassengerHall,
    point: Point,
    zone: AirportHallZone,
    at: Vec3,
    trim: &mut Batch,
) {
    let as_queue = zone == AirportHallZone::CheckInQueue;
    for facing in EDGES {
        let next = Point::new(point.x + facing[0], point.y + facing[1]);
        if hall.zone(next) == Some(zone) {
            continue;
        }
        let d = direction(facing);
        let shape = |width| {
            if facing[0] == 0 {
                Vec2::new(1., width)
            } else {
                Vec2::new(width, 1.)
            }
        };
        let inlay = if as_queue { BRONZE } else { ENAMEL };
        trim.horizontal(
            at + Vec3::Y * 0.009 + d * 0.421,
            shape(0.052),
            color(inlay, 1.),
        );
        if !as_queue {
            trim.horizontal(
                at + Vec3::Y * 0.008 + d * 0.332,
                shape(0.025),
                color(OLIVE, 0.82),
            );
        }
    }
}

fn fixture_pose(fixture: &AirportHallFixture, origin: Point) -> Transform {
    let center = fixture
        .footprint
        .iter()
        .map(|&p| ground(p) - ground(origin))
        .sum::<Vec3>()
        / fixture.footprint.len() as f32;
    Transform::from_translation(center + Vec3::Y * FLOOR).with_rotation(rotation(fixture.facing))
}

pub(super) fn fixture_imports(
    hall: &AirportPassengerHall,
) -> impl Iterator<Item = ImportedFixture> + '_ {
    hall.fixtures.iter().map(|fixture| ImportedFixture {
        path: match fixture.kind {
            AirportHallFixtureKind::Information => "kits/models/airport178-information.glb",
            AirportHallFixtureKind::LoungeSeat => "kits/models/airport178-lounge-seat.glb",
            AirportHallFixtureKind::CartBay => "kits/models/airport178-cart-bay.glb",
        },
        pose: fixture_pose(fixture, hall.terminal),
    })
}

fn current(world: &Sandbox) -> Option<&AirportPassengerHall> {
    let site = airport::active(world)?;
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    region.airport_passenger_hall(site.id)
}

fn eta(world: &Sandbox, hall: &AirportPassengerHall) -> Option<u16> {
    let ticks = world.airport_link_arrival_ticks(hall.terminal, 1)?;
    Some(
        ((ticks as f32 - world.tick_fraction()).max(0.) * WORLD_TICK.as_secs_f32())
            .ceil()
            .min(9999.) as u16,
    )
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let hall = current(world)?;
    let board = hall.shuttle_board?;
    if distance(world.player(), board.stand) > 1 {
        return None;
    }
    Some(match eta(world, hall) {
        Some(0) => "Ground transport   /   Town shuttle boarding at the curb".into(),
        Some(time) => format!(
            "Ground transport   /   Town shuttle in {}:{:02}",
            time / 60,
            time % 60
        ),
        None => "Ground transport   /   Read the curb and pickup map".into(),
    })
}

pub(crate) fn view_offset(world: &Sandbox, turns: u8) -> Option<Vec3> {
    let hall = current(world)?;
    let board = hall.shuttle_board?;
    if distance(world.player(), board.stand) > 2 {
        return None;
    }
    let forward = direction([[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(board.facing)]);
    let side = forward.cross(Vec3::Y);
    let (front, along) =
        [(47., 19.), (-32., 28.), (-32., -28.), (47., -19.)][usize::from(turns % 4)];
    Some(forward * front + side * along + Vec3::Y * 38.)
}

#[derive(Default)]
pub(crate) struct Display {
    current: Option<(Entity, Point, Option<u16>)>,
    material: Option<Handle<StandardMaterial>>,
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut display: Local<Display>,
) {
    let world = &expedition.world;
    let active = current(world).and_then(|hall| {
        let contact = hall.shuttle_board?;
        let fixture = hall.fixtures.iter().find(|fixture| {
            fixture.anchor == contact.point && fixture.kind == AirportHallFixtureKind::Information
        })?;
        Some((hall, fixture))
    });
    let Some((hall, fixture)) = active else {
        if let Some((entity, _, _)) = display.current.take() {
            commands.entity(entity).despawn();
        }
        return;
    };
    let remaining = eta(world, hall);
    let pose = fixture_pose(fixture, expedition.render_origin);
    if let Some((entity, terminal, seconds)) = display.current {
        if terminal == hall.terminal && seconds == remaining {
            commands.entity(entity).insert(pose);
            return;
        }
        commands.entity(entity).despawn();
    }
    let mut mesh = Batch::default();
    departure_digits(&mut mesh, BOARD_FACE, remaining);
    let material = display.material.get_or_insert_with(|| {
        materials.add(StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        })
    });
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(mesh.into_mesh())),
            MeshMaterial3d(material.clone()),
            pose,
            Visibility::Inherited,
            NotShadowCaster,
        ))
        .id();
    display.current = Some((entity, hall.terminal, remaining));
}
