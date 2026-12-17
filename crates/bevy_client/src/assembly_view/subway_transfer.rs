//! Street-level transfer paving, fitted furnishings, and native departure displays.
use std::collections::BTreeMap;

use bevy::{light::NotShadowCaster, prelude::*};
use sandbox_world::{Sandbox, WORLD_TICK, WorldSource, subway_transfer::SubwayTransferDeparture};
use worldgen::{
    ChunkCoord, Point,
    regional::{
        COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION, RegionalWorld,
        SURFACE_EDGE_REGION_GENERATOR_VERSION, SubwayTransferCourt, SubwayTransferFixture,
        SubwayTransferFixtureKind, SubwayTransferSurface,
    },
};

use super::{
    Batch, ChunkGeometry, ImportedFixture, Lod, PAVEMENT_HEIGHT, Surface, color, ground, unit,
    visual_sample,
};
use crate::Expedition;

const INLAY: [f32; 3] = [0.17, 0.40, 0.38];
pub(super) const BENCH_ASSET: &str = "kits/models/transit177-bench.glb";
const BOARD_FACE: f32 = -0.216;
const BOARD_Y: f32 = 1.592;
const BOARD_SLOTS: [f32; 2] = [-0.207, 0.207];
const VIEW_METRES: u32 = 29;

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn direction([x, z]: [i32; 2]) -> Vec3 {
    Vec3::new(x as f32, 0., z as f32)
}

fn rotation([x, z]: [i32; 2]) -> Quat {
    Quat::from_rotation_y((-(x as f32)).atan2(-(z as f32)))
}

fn path(kind: SubwayTransferFixtureKind, version: u32) -> &'static str {
    use SubwayTransferFixtureKind::*;
    match kind {
        Information if version >= COACH_SUBWAY_INTERCHANGE_REGION_GENERATOR_VERSION => {
            "kits/models/transit183-information.glb"
        }
        Information => "kits/models/transit177-information.glb",
        Bench => BENCH_ASSET,
        Planter => "kits/models/transit177-planter.glb",
        BicycleRack => "kits/models/transit177-bicycle-rack.glb",
    }
}

fn fixture_pose(fixture: &SubwayTransferFixture, origin: Point) -> Transform {
    let offset = ground(origin);
    let center: Vec3 = fixture
        .footprint
        .iter()
        .map(|&p| ground(p) - offset)
        .sum::<Vec3>()
        / fixture.footprint.len() as f32;
    Transform::from_translation(center + Vec3::Y * PAVEMENT_HEIGHT)
        .with_rotation(rotation(fixture.facing))
}

pub(super) fn draw_fixtures(
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    geom: &mut ChunkGeometry,
) {
    let Some(region) = region(world) else { return };
    if lod == Lod::Far {
        return;
    }
    for fixture in region
        .subway_transfer_courts()
        .flat_map(|court| &court.fixtures)
        .filter(|fixture| fixture.anchor.chunk() == coord)
    {
        geom.outdoor_imports.push(ImportedFixture {
            path: path(fixture.kind, region.version()),
            pose: fixture_pose(fixture, coord.origin()),
        });
    }
}

/// Return true for the newly paved land. Guidance on an inherited sidewalk is an overlay.
pub(super) fn draw_tile(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    role: SubwayTransferSurface,
    point: Point,
    origin: Point,
    lod: Lod,
) -> bool {
    use SubwayTransferSurface::*;
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    match role {
        Walk { toward_station } => {
            if lod != Lod::Far {
                let at = at + Vec3::Y * 0.014;
                let continuous = region.version() >= SURFACE_EDGE_REGION_GENERATOR_VERSION;
                if continuous && let Some(incoming) = inlay_turn(region, point, toward_station) {
                    draw_inlay_turn(&mut geom.decor, at, incoming, toward_station);
                } else {
                    draw_inlay(&mut geom.decor, at, toward_station, point, continuous);
                }
            }
            false
        }
        Crossing { .. } => false,
        Apron | FixtureBay => {
            let (material, tint) = if role == FixtureBay {
                (Surface::BankAggregate, [0.57, 0.63, 0.58])
            } else {
                (Surface::FrontageBroomConcrete, [0.71, 0.71, 0.64])
            };
            let basis = if geom.habitat_trees {
                geom.ground_surfaces.with(material)
            } else {
                &mut geom.ground
            };
            let tone = 0.96 + unit(visual_sample(0x177, point)) * 0.08;
            basis.horizontal(at, Vec2::ONE, color(tint, tone));
            if lod != Lod::Far {
                let grout = color(tint, 0.68);
                geom.decor.horizontal(
                    at + Vec3::new(0.491, 0.005, 0.),
                    Vec2::new(0.018, 1.),
                    grout,
                );
                geom.decor.horizontal(
                    at + Vec3::new(0., 0.005, 0.491),
                    Vec2::new(1., 0.018),
                    grout,
                );
            }
            true
        }
    }
}

fn inlay_turn(region: &RegionalWorld, point: Point, outgoing: [i32; 2]) -> Option<[i32; 2]> {
    let mut approaches = [[1, 0], [0, 1], [-1, 0], [0, -1]]
        .into_iter()
        .filter(|&[x, y]| {
            region.subway_transfer_surface_at(Point::new(point.x - x, point.y - y))
                == Some(SubwayTransferSurface::Walk {
                    toward_station: [x, y],
                })
        });
    let incoming = approaches.next()?;
    (approaches.next().is_none() && direction(incoming).dot(direction(outgoing)) == 0.)
        .then_some(incoming)
}

fn draw_inlay_turn(batch: &mut Batch, at: Vec3, incoming: [i32; 2], outgoing: [i32; 2]) {
    let entering = direction(incoming);
    let leaving = direction(outgoing);
    let center = at + 0.5 * (leaving - entering);
    for lateral in [-0.29, 0.29] {
        let from = at - 0.5 * entering + lateral * entering.cross(Vec3::Y) - center;
        let to = at + 0.5 * leaving + lateral * leaving.cross(Vec3::Y) - center;
        let arc = |step: usize| {
            let angle = std::f32::consts::FRAC_PI_2 * step as f32 / 8.;
            let offset = from * angle.cos() + to * angle.sin();
            let board = offset.normalize() * 0.0215;
            [center + offset - board, center + offset + board]
        };
        for step in 0..8 {
            let [a, b] = arc(step);
            let [c, d] = arc(step + 1);
            let mut patch = [a, b, d, c];
            if (b - a).cross(d - a).y < 0. {
                patch.reverse();
            }
            batch.face(patch, color(INLAY, 1.));
        }
    }
}

fn draw_inlay(batch: &mut Batch, at: Vec3, heading: [i32; 2], point: Point, continuous: bool) {
    let forward = direction(heading);
    let side = forward.cross(Vec3::Y);
    let dark = color(INLAY, 1.);
    let length = if continuous { 1. } else { 0.98 };
    let cross = if heading[0] == 0 {
        Vec2::new(0.043, length)
    } else {
        Vec2::new(length, 0.043)
    };
    for spacing in [-0.29, 0.29] {
        batch.horizontal(at + side * spacing, cross, dark);
    }
    if (point.x * heading[0] + point.y * heading[1]).rem_euclid(4) == 0 {
        batch.surface_oriented_box(
            at - forward * 0.07,
            Vec3::new(0.035, 0.009, 0.29),
            rotation(heading),
            dark,
            Surface::Concrete,
        );
        for sign in [-1., 1.] {
            batch.surface_oriented_box(
                at + forward * 0.065 + side * (sign * 0.072),
                Vec3::new(0.036, 0.009, 0.225),
                rotation(heading) * Quat::from_rotation_y(sign * 0.68),
                dark,
                Surface::Concrete,
            );
        }
    }
}

fn information(court: &SubwayTransferCourt) -> Option<&SubwayTransferFixture> {
    court
        .fixtures
        .iter()
        .find(|fixture| fixture.kind == SubwayTransferFixtureKind::Information)
}

fn reading_stand(fixture: &SubwayTransferFixture) -> Point {
    Point::new(
        fixture.anchor.x + fixture.facing[0],
        fixture.anchor.y + fixture.facing[1],
    )
}

pub(crate) fn start(region: &RegionalWorld) -> Option<Point> {
    let origin = region.spawn();
    region
        .subway_transfer_courts()
        .filter_map(|court| Some(reading_stand(information(court)?)))
        .min_by_key(|&point| (distance(point, origin), point))
}

fn nearby(world: &Sandbox, radius: u32) -> Option<(&SubwayTransferCourt, &SubwayTransferFixture)> {
    if world.player_level() != 0
        || world.riding_bus().is_some()
        || world.riding_airport_link().is_some()
        || world.subway_lift_rider().is_some()
        || super::subway::below_street(world)
    {
        return None;
    }
    let player = world.player();
    region(world)?
        .subway_transfer_courts()
        .filter_map(|court| Some((court, information(court)?)))
        .filter(|(_, fixture)| distance(player, reading_stand(fixture)) <= radius)
        .min_by_key(|(court, fixture)| (distance(player, reading_stand(fixture)), court.station))
}

pub(super) fn seconds(world: &Sandbox, departure: SubwayTransferDeparture) -> u16 {
    if departure.open {
        return 0;
    }
    ((departure.ticks_until_boarding as f32 - world.tick_fraction()).max(0.)
        * WORLD_TICK.as_secs_f32())
    .ceil()
    .clamp(0., 999.) as u16
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let (court, _) = nearby(world, 1)?;
    let service = world.subway_transfer_service(court.station)?;
    let bus = departure_label(world, service.bus);
    let rail = service
        .rail
        .map(|departure| departure_label(world, departure))?;
    Some(format!(
        "Transfer departures   /   Bus {bus}   /   Rail {rail}"
    ))
}

pub(super) fn departure_label(world: &Sandbox, departure: SubwayTransferDeparture) -> String {
    if departure.yielding {
        return "yielding".into();
    }
    if departure.open {
        return "boarding".into();
    }
    format!("in {} s", seconds(world, departure))
}

pub(crate) fn view_offset(world: &Sandbox, turns: u8) -> Option<Vec3> {
    let (_, fixture) = nearby(world, 3)?;
    let face = direction(fixture.facing);
    let side = face.cross(Vec3::Y);
    let (toward, across) =
        [(48., 21.), (-32., 28.), (-32., -28.), (48., -21.)][usize::from(turns % 4)];
    Some(face * toward + side * across + Vec3::Y * 38.)
}

const DIGITS: [u8; 11] = [
    0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
    0b1111111, 0b1101111, 0b1000000,
];

fn display_mesh(values: [Option<u16>; 2]) -> Mesh {
    let mut batch = Batch::default();
    for (slot, number) in BOARD_SLOTS.into_iter().zip(values) {
        departure_digits(&mut batch, Vec3::new(slot, BOARD_Y, BOARD_FACE), number);
    }
    batch.into_mesh()
}

pub(super) fn departure_digits(batch: &mut Batch, slot: Vec3, number: Option<u16>) {
    let lit = color([0.98, 0.65, 0.21], 1.);
    let (digits, count) = match number.map(usize::from) {
        None => ([10; 4], 3),
        Some(value) if value < 10 => ([value, 0, 0, 0], 1),
        Some(value) if value < 100 => ([value / 10, value % 10, 0, 0], 2),
        Some(value) if value < 1000 => ([value / 100, value / 10 % 10, value % 10, 0], 3),
        Some(value) => (
            [
                value / 1000 % 10,
                value / 100 % 10,
                value / 10 % 10,
                value % 10,
            ],
            4,
        ),
    };
    for (index, digit) in digits.into_iter().take(count).enumerate() {
        // Looking at the -Z face, local -X is the passenger's screen right.
        let column = (0.5 * (count - 1) as f32 - index as f32) * 0.074;
        for (segment, [x, y, w, h]) in [
            [0., 0.061, 0.044, 0.012],
            [0.026, 0.032, 0.012, 0.046],
            [0.026, -0.032, 0.012, 0.046],
            [0., -0.061, 0.044, 0.012],
            [-0.026, -0.032, 0.012, 0.046],
            [-0.026, 0.032, 0.012, 0.046],
            [0., 0., 0.044, 0.012],
        ]
        .into_iter()
        .enumerate()
        {
            if DIGITS[digit] & (1 << segment) != 0 {
                let center = Vec3::new(slot.x + column - x, slot.y + y, slot.z);
                batch.face(
                    [
                        center + Vec3::new(-w / 2., -h / 2., 0.),
                        center + Vec3::new(-w / 2., h / 2., 0.),
                        center + Vec3::new(w / 2., h / 2., 0.),
                        center + Vec3::new(w / 2., -h / 2., 0.),
                    ],
                    lit,
                );
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Displays {
    entities: BTreeMap<Point, Display>,
    material: Option<Handle<StandardMaterial>>,
}

struct Display {
    entity: Entity,
    previous: [Option<u16>; 2],
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut displays: Local<Displays>,
) {
    let world = &expedition.world;
    let mut old = std::mem::take(&mut displays.entities);
    if world.player_level() == 0
        && !super::subway::below_street(world)
        && let Some(region) = region(world)
    {
        let player = world.player();
        for (court, fixture) in region
            .subway_transfer_courts()
            .filter_map(|court| Some((court, information(court)?)))
            .filter(|(_, fixture)| distance(player, fixture.anchor) <= VIEW_METRES)
        {
            let Some(service) = world.subway_transfer_service(court.station) else {
                continue;
            };
            let values = [
                Some(seconds(world, service.bus)),
                service.rail.map(|rail| seconds(world, rail)),
            ];
            let pose = fixture_pose(fixture, expedition.render_origin);
            let display = if let Some(mut display) = old.remove(&court.station) {
                commands.entity(display.entity).insert(pose);
                if display.previous != values {
                    commands
                        .entity(display.entity)
                        .insert(Mesh3d(meshes.add(display_mesh(values))));
                    display.previous = values;
                }
                display
            } else {
                let material = displays.material.get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        unlit: true,
                        cull_mode: None,
                        ..default()
                    })
                });
                Display {
                    entity: commands
                        .spawn((
                            Mesh3d(meshes.add(display_mesh(values))),
                            MeshMaterial3d(material.clone()),
                            pose,
                            Visibility::Inherited,
                            NotShadowCaster,
                        ))
                        .id(),
                    previous: values,
                }
            };
            displays.entities.insert(court.station, display);
        }
    }
    for display in old.into_values() {
        commands.entity(display.entity).despawn();
    }
}
