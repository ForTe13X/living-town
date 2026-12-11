//! Town transfer paving, fitted shelter and live neighborhood bus information.
#[path = "airport_coach/road_mesh.rs"]
mod road_mesh;

use bevy::{light::NotShadowCaster, prelude::*};
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    ChunkCoord, Point, Terrain,
    regional::{CoachBay, CoachBaySurface, CoachSubwayAccess, RegionalWorld},
};

use super::{
    Batch, ChunkGeometry, ImportedFixture, Kit, Lod, PAVEMENT_HEIGHT, Surface, color, ground,
    subway_transfer::{departure_digits, departure_label, seconds},
    unit, visual_sample,
};
use crate::Expedition;

const PYLON: &str = "kits/models/airport179-pylon.glb";
const DISPLAY_FACE: Vec3 = Vec3::new(0., 1.62, -0.228);
const SMOOTH_BAY_VERSION: u32 = 180;
const NATIVE_BAY_SOIL_VERSION: u32 = 181;

/// The retained land under the bay's swept surface, for rendering only.
pub(super) fn backing_terrain(region: &RegionalWorld, point: Point) -> Option<Terrain> {
    if region.version() < NATIVE_BAY_SOIL_VERSION {
        return None;
    }
    region.airport_coach_soil_at(point)
}

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn rotation([x, z]: [i32; 2]) -> Quat {
    Quat::from_rotation_y((-(x as f32)).atan2(-(z as f32)))
}

fn marker_pose(bay: &CoachBay, origin: Point) -> Transform {
    Transform::from_translation(ground(bay.marker) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT)
        .with_rotation(rotation(bay.marker_facing))
}

pub(super) fn draw_fixtures(
    world: &Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    geom: &mut ChunkGeometry,
    kit: &Kit,
) {
    let Some(region) = region(world) else { return };
    let origin = coord.origin();
    for bay in region.airport_coach_bays() {
        if region.version() >= SMOOTH_BAY_VERSION {
            road_mesh::draw(geom, region, bay, coord, lod, kit);
        }
        if lod == Lod::Far {
            continue;
        }
        if bay.marker.chunk() == coord {
            geom.outdoor_imports.push(ImportedFixture {
                path: PYLON,
                pose: marker_pose(bay, origin),
            });
        }
        if let Some(shelter) = bay
            .shelter
            .filter(|shelter| shelter.anchor.chunk() == coord)
        {
            let [x, z] = shelter.center_mm;
            let pose = Transform::from_xyz(
                (x - origin.x * 1000) as f32 / 1000.,
                PAVEMENT_HEIGHT,
                (z - origin.y * 1000) as f32 / 1000.,
            )
            .with_rotation(rotation(shelter.forward));
            geom.outdoor_imports.push(ImportedFixture {
                path: if shelter.width >= 8 {
                    "kits/models/airport179-shelter-full.glb"
                } else {
                    "kits/models/airport179-shelter-compact.glb"
                },
                pose,
            });
        }
    }
}

pub(super) fn draw_tile(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    role: CoachBaySurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    use CoachBaySurface::*;
    if role == Drive && region.version() >= SMOOTH_BAY_VERSION {
        return;
    }
    let (material, tint, grade) = match role {
        Drive => (Surface::Asphalt, [0.36, 0.38, 0.38], 0.026),
        Crossing => {
            let grade = if region.tile(point).terrain == Terrain::Pavement {
                PAVEMENT_HEIGHT
            } else {
                0.03
            };
            (Surface::FrontageBroomConcrete, [0.61, 0.58, 0.52], grade)
        }
        Landing => (
            Surface::FrontageBroomConcrete,
            [0.75, 0.75, 0.69],
            PAVEMENT_HEIGHT,
        ),
        Walk => (
            Surface::FrontageBroomConcrete,
            [0.68, 0.69, 0.64],
            PAVEMENT_HEIGHT,
        ),
        Shelter | Marker => (Surface::BankAggregate, [0.60, 0.66, 0.65], PAVEMENT_HEIGHT),
    };
    let at = ground(point) - ground(origin) + Vec3::Y * grade;
    let floor = if geom.habitat_trees {
        geom.ground_surfaces.with(material)
    } else {
        &mut geom.ground
    };
    let variation = 0.94 + 0.12 * unit(visual_sample(0x179, point));
    floor.horizontal(at, Vec2::ONE, color(tint, variation));
    if lod == Lod::Far || role == Drive {
        return;
    }
    if role == Shelter {
        geom.outdoor_imports.push(ImportedFixture {
            path: "kits/models/airport179-platform.glb",
            pose: Transform::from_translation(at + Vec3::Y * 0.004),
        });
        return;
    }
    let seam = color(tint, 0.66);
    for (offset, dimensions) in [
        (Vec3::new(0.492, 0.004, 0.), Vec2::new(0.016, 1.)),
        (Vec3::new(0., 0.004, 0.492), Vec2::new(1., 0.016)),
    ] {
        geom.decor.horizontal(at + offset, dimensions, seam);
    }
    if role == Landing {
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let neighbor = Point::new(point.x + dx, point.y + dz);
            if region.airport_coach_surface_at(neighbor) != Some(Drive) {
                continue;
            }
            geom.outdoor_imports.push(ImportedFixture {
                path: "kits/models/airport179-tactile-edge.glb",
                pose: Transform::from_translation(at + Vec3::Y * 0.007)
                    .with_rotation(rotation([dx, dz])),
            });
        }
    }
}

pub(crate) fn start(region: &RegionalWorld) -> Option<Point> {
    let spawn = region.spawn();
    region
        .airport_coach_bays()
        .map(|bay| bay.marker_stand)
        .min_by_key(|&point| (distance(point, spawn), point))
}

fn nearby(world: &Sandbox, radius: u32) -> Option<&CoachBay> {
    if world.player_level() != 0
        || world.riding_bus().is_some()
        || world.riding_airport_link().is_some()
        || world.subway_lift_rider().is_some()
    {
        return None;
    }
    let player = world.player();
    region(world)?
        .airport_coach_bays()
        .filter(|bay| distance(player, bay.marker_stand) <= radius)
        .min_by_key(|bay| (distance(player, bay.marker_stand), bay.bus))
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    let bay = nearby(world, 1)?;
    let departure = world.airport_coach_bus_departure(bay.bus)?;
    let local = departure_label(world, departure);
    let region = region(world)?;
    if let Some(interchange) = region
        .coach_subway_interchanges()
        .find(|site| site.bus == bay.bus)
    {
        let connection = match &interchange.access {
            CoachSubwayAccess::Walk { route } => {
                format!("Subway {} m walk", route.len().saturating_sub(1))
            }
            CoachSubwayAccess::Bus { to_stop, .. } => {
                let bus = region.bus_loop(bay.bus)?;
                format!("Subway via {}", super::transit::label(bus, *to_stop))
            }
        };
        return Some(format!(
            "Town interchange   /   Local bus {local}   /   {connection}"
        ));
    }
    Some(format!("Town interchange   /   Local bus {local}"))
}

pub(crate) fn view_offset(world: &Sandbox, turns: u8) -> Option<Vec3> {
    let bay = nearby(world, 4)?;
    let [x, z] = bay.marker_facing.map(|axis| axis as f32);
    let forward = Vec3::new(x, 0., z);
    let across = forward.cross(Vec3::Y);
    let (front, side) =
        [(43., 20.), (-32., 26.), (-32., -26.), (43., -20.)][usize::from(turns % 4)];
    Some(forward * front + across * side + Vec3::Y * 33.)
}

#[derive(Default)]
pub(crate) struct Display {
    current: Option<(Entity, Point, u16)>,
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
    let active =
        nearby(world, 36).and_then(|bay| Some((bay, world.airport_coach_bus_departure(bay.bus)?)));
    let Some((bay, arrival)) = active else {
        if let Some((entity, _, _)) = display.current.take() {
            commands.entity(entity).despawn();
        }
        return;
    };
    let remaining = seconds(world, arrival);
    let pose = marker_pose(bay, expedition.render_origin);
    if let Some((entity, bus, previous)) = display.current {
        if bus == bay.bus && remaining == previous {
            commands.entity(entity).insert(pose);
            return;
        }
        commands.entity(entity).despawn();
    }
    let mut batch = Batch::default();
    departure_digits(&mut batch, DISPLAY_FACE, Some(remaining));
    let material = display.material.get_or_insert_with(|| {
        materials.add(StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        })
    });
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(batch.into_mesh())),
            MeshMaterial3d(material.clone()),
            pose,
            Visibility::Inherited,
            NotShadowCaster,
        ))
        .id();
    display.current = Some((entity, bay.bus, remaining));
}
