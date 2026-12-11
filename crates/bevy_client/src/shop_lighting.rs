//! Local room lighting for occupied mixed-use shop floors.

use bevy::prelude::*;
use worldgen::{
    BuildingKind, Point, PropRole, RoomKind,
    regional::SHOP_ACCESS_REGION_GENERATOR_VERSION,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCellKind, FloorEdgeKind, FloorPlan, RoomNodeKind,
    },
};

use super::{ActiveTourOrIndustry, Expedition, assembly_view::storey_elevation, ground};

const MAX_LIGHTS: usize = 4;
const MIN_RANGE: f32 = 2.2;

#[derive(Clone, Copy, Eq, PartialEq)]
struct FloorKey {
    seed: u64,
    version: u32,
    building: Point,
    level: i8,
    section: Option<Point>,
}

#[derive(Clone, Copy)]
struct LightAnchor {
    point: Point,
    height: f32,
    range: f32,
    intensity: f32,
}

impl LightAnchor {
    fn transform(self, origin: Point) -> Transform {
        Transform::from_translation(ground(self.point) - ground(origin) + Vec3::Y * self.height)
    }
}

#[derive(Default)]
pub(super) struct ShopLighting {
    key: Option<FloorKey>,
    origin: Option<Point>,
    lights: Vec<(Entity, LightAnchor)>,
    probe: Option<Entity>,
}

impl ShopLighting {
    fn clear(&mut self, commands: &mut Commands) {
        for (entity, _) in self.lights.drain(..) {
            commands.entity(entity).despawn();
        }
        if let Some(probe) = self.probe.take() {
            commands.entity(probe).despawn();
        }
        self.key = None;
    }
}

pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    tour_or_industry: Option<Res<ActiveTourOrIndustry>>,
    quality: Option<Res<super::assembly_view::quality::QualityTier>>,
    mut images: ResMut<Assets<Image>>,
    mut lighting: Local<ShopLighting>,
) {
    let world = &expedition.world;
    let version = world.generation_version();
    let level = world.player_level();
    let building = world.active_building_plan().filter(|plan| {
        plan.kind == BuildingKind::Shop
            && version >= SHOP_ACCESS_REGION_GENERATOR_VERSION
            && tour_or_industry.is_none()
    });
    let Some((building, interior)) =
        building.and_then(|p| Some((p, p.resolved_storeys.as_deref()?)))
    else {
        lighting.clear(&mut commands);
        return;
    };
    let triple = level == 1 && building.dwellings.len() == 3;
    let private = triple
        .then(|| {
            building.dwellings.iter().find(|u| {
                u.entrance.point == world.player() || u.cells.binary_search(&world.player()).is_ok()
            })
        })
        .flatten();
    let in_hall = triple
        && private.is_none()
        && interior.floor(1).is_some_and(|f| {
            matches!(
                f.cell(world.player()),
                Some(FloorCellKind::Room(RoomKind::Circulation) | FloorCellKind::Door)
            ) && world.active_shop_access().is_some_and(|a| {
                a.is_gallery_hall_cell(world.player(), 1)
                    || a.gallery_hall_door
                        .is_some_and(|d| d.point == world.player())
            })
        });
    let origin = expedition.render_origin;
    let key = FloorKey {
        seed: world.seed(),
        version,
        building: interior.id,
        level,
        section: private
            .map(|unit| unit.entrance.point)
            .or(in_hall.then_some(building.id)),
    };
    if lighting.key != Some(key) {
        lighting.clear(&mut commands);
        let tier = quality.as_deref().copied().unwrap_or_default();
        let shadow_budget = tier.max_shadowed_interior_lamps();
        let anchors = if triple {
            interior
                .floor(1)
                .map(|floor| gallery_anchors(floor, private, in_hall))
                .unwrap_or_default()
        } else {
            anchors(interior, level)
        };
        let eye = world.player();
        let mut ranked: Vec<(u32, usize)> = anchors
            .iter()
            .enumerate()
            .map(|(i, a)| (a.point.x.abs_diff(eye.x) + a.point.y.abs_diff(eye.y), i))
            .collect();
        ranked.sort_unstable();
        let mut cast_shadow = vec![false; anchors.len()];
        for &(_, idx) in ranked.iter().take(shadow_budget) {
            cast_shadow[idx] = true;
        }
        for (idx, anchor) in anchors.into_iter().enumerate() {
            let color = if in_hall {
                Color::srgb(0.87, 0.94, 1.)
            } else {
                Color::srgb(1.0, 0.96, 0.89)
            };
            let entity = commands
                .spawn((
                    PointLight {
                        color,
                        intensity: anchor.intensity,
                        range: anchor.range,
                        radius: 0.24,
                        shadow_maps_enabled: cast_shadow[idx],
                        contact_shadows_enabled: true,
                        ..default()
                    },
                    anchor.transform(origin),
                ))
                .with_children(|children| {
                    children.spawn((
                        bevy::light::RectLight {
                            color,
                            intensity: anchor.intensity * 0.40,
                            range: anchor.range,
                            width: 0.90,
                            height: 0.20,
                        },
                        Transform::IDENTITY.looking_at(Vec3::NEG_Y, Vec3::Z),
                    ));
                })
                .id();
            lighting.lights.push((entity, anchor));
        }
        if let Some(floor) = interior.floor(level)
            && let Some(first) = floor.cells.first()
        {
            let (lo, hi) = floor
                .cells
                .iter()
                .fold((first.point, first.point), |(lo, hi), cell| {
                    (
                        Point::new(lo.x.min(cell.point.x), lo.y.min(cell.point.y)),
                        Point::new(hi.x.max(cell.point.x), hi.y.max(cell.point.y)),
                    )
                });
            let cx = ((lo.x + hi.x) as f32 * 0.5) - origin.x as f32;
            let cz = ((lo.y + hi.y) as f32 * 0.5) - origin.y as f32;
            let sx = ((hi.x - lo.x + 1) as f32).max(4.0);
            let sz = ((hi.y - lo.y + 1) as f32).max(4.0);
            let elevation = storey_elevation(BuildingKind::Shop, level);
            let probe_map = bevy::light::EnvironmentMapLight::hemispherical_gradient(
                &mut images,
                Color::srgb(0.88, 0.85, 0.79),
                Color::srgb(0.64, 0.60, 0.54),
                Color::srgb(0.32, 0.29, 0.25),
            );
            let probe = commands
                .spawn((
                    bevy::light::LightProbe::default(),
                    bevy::camera::primitives::Aabb {
                        center: bevy::math::Vec3A::ZERO,
                        half_extents: bevy::math::Vec3A::splat(0.5),
                    },
                    bevy::light::ParallaxCorrection::Auto,
                    bevy::light::EnvironmentMapLight {
                        intensity: 380.0,
                        ..probe_map
                    },
                    Transform::from_xyz(cx, elevation + 1.6, cz).with_scale(Vec3::new(sx, 3.0, sz)),
                ))
                .id();
            lighting.probe = Some(probe);
        }
        lighting.key = Some(key);
    } else if lighting.origin != Some(origin) {
        for &(entity, anchor) in &lighting.lights {
            commands.entity(entity).insert(anchor.transform(origin));
        }
    }
    lighting.origin = Some(origin);
}

fn gallery_anchors(
    floor: &FloorPlan,
    private: Option<&DwellingPlan>,
    in_hall: bool,
) -> Vec<LightAnchor> {
    let elevation = storey_elevation(BuildingKind::Shop, 1);
    if in_hall {
        let mut lights = Vec::new();
        for e in &floor.edges {
            if e.kind != FloorEdgeKind::Window {
                continue;
            }
            let point = if floor.cell(e.a).is_some() { e.a } else { e.b };
            if lights.iter().any(|a: &LightAnchor| {
                a.point.x.abs_diff(point.x) + a.point.y.abs_diff(point.y) < 3
            }) {
                continue;
            }
            lights.push(LightAnchor {
                point,
                height: elevation + 1.83,
                intensity: 24_000.,
                range: 4.5,
            });
            if lights.len() == MAX_LIGHTS {
                break;
            }
        }
        return lights;
    }
    let Some(unit) = private else {
        return Vec::new();
    };
    // A room's centroid may be several metres from its only worktop, artwork or
    // basin. Bounce from above the working side of each actual fitted position.
    const FACING: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    let mut lights = Vec::new();
    for slot in floor
        .props
        .iter()
        .filter(|p| unit.cells.binary_search(&p.point).is_ok())
    {
        let Some(FloorCellKind::Room(room)) = floor.cell(slot.point) else {
            continue;
        };
        let (range, intensity) = match (room, slot.role) {
            (RoomKind::Living, PropRole::Table) => (5.4, 65_000.),
            (RoomKind::Kitchen, PropRole::Counter) => (4.8, 76_000.),
            (RoomKind::Rest, PropRole::Cot) => (4.8, 58_000.),
            (RoomKind::Bath, PropRole::Counter) => (3.7, 39_000.),
            _ => continue,
        };
        let point = (0..4)
            .filter_map(|i| {
                let (dx, dy) = FACING[(usize::from(slot.facing) + i) % 4];
                let p = Point::new(slot.point.x + dx, slot.point.y + dy);
                (floor.cell(p) == Some(FloorCellKind::Room(room))
                    && unit.cells.binary_search(&p).is_ok())
                .then_some(p)
            })
            .next()
            .unwrap_or(slot.point);
        if lights.iter().any(|a: &LightAnchor| a.point == point) {
            continue;
        }
        lights.push(LightAnchor {
            point,
            height: elevation + 2.14,
            range,
            intensity,
        });
    }
    lights
}

fn anchors(interior: &BuildingStoreys, level: i8) -> Vec<LightAnchor> {
    let Some(floor) = interior.floor(level) else {
        return Vec::new();
    };
    let Some(first) = floor.cells.first() else {
        return Vec::new();
    };
    let (min, max) = floor
        .cells
        .iter()
        .fold((first.point, first.point), |(min, max), cell| {
            let p = cell.point;
            (
                Point::new(min.x.min(p.x), min.y.min(p.y)),
                Point::new(max.x.max(p.x), max.y.max(p.y)),
            )
        });
    // Fitted shop floors are rectangular, so a sphere inside these four faces
    // cannot cast light on another parcel. Leave a little clearance at the wall.
    let inset = |p: Point| {
        (p.x - min.x)
            .min(max.x - p.x)
            .min(p.y - min.y)
            .min(max.y - p.y) as f32
            + 0.28
    };
    let floor_y = storey_elevation(BuildingKind::Shop, level);
    let topology = interior.room_topology();
    topology
        .nodes()
        .iter()
        .filter(|room| room.anchor.level == level)
        .filter_map(|room| {
            let (limit, intensity) = match room.kind {
                RoomNodeKind::Room(RoomKind::Retail) => (4.7, 44_000.0),
                RoomNodeKind::Room(RoomKind::Living) => (4.7, 48_000.0),
                RoomNodeKind::Room(RoomKind::Kitchen) => (3.9, 30_000.0),
                RoomNodeKind::Room(RoomKind::Storage | RoomKind::Rest) => (3.2, 20_000.0),
                _ => return None,
            };
            let (sum_x, sum_y) = room.cells.iter().fold((0_i64, 0_i64), |(x, y), p| {
                (x + i64::from(p.x), y + i64::from(p.y))
            });
            let size = room.cells.len() as i64;
            let center = Point::new((sum_x / size) as i32, (sum_y / size) as i32);
            let point = room
                .cells
                .iter()
                .copied()
                .filter(|&p| inset(p) >= MIN_RANGE)
                .min_by_key(|&p| {
                    (
                        p.x.abs_diff(center.x).pow(2) + p.y.abs_diff(center.y).pow(2),
                        p,
                    )
                })?;
            let range = inset(point).min(limit);
            Some(LightAnchor {
                point,
                height: floor_y + (range * 0.57).clamp(1.65, 2.28),
                range,
                intensity,
            })
        })
        .take(MAX_LIGHTS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{regional::RegionalWorld, storeys::FloorCellKind};

    #[test]
    fn lit_shop_rooms_are_local_to_their_floor_and_rebase_with_the_world() {
        let world = RegionalWorld::with_version(
            731,
            worldgen::regional::PUBLIC_VENUE_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let id = Point::new(53_829, -206_335);
        let plan = world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|plan| plan.id == id)
            .unwrap();
        let plan = plan.resolved_storeys.unwrap();
        for (level, required) in [(0, RoomKind::Retail), (1, RoomKind::Living)] {
            let lights = anchors(&plan, level);
            let floor = plan.floor(level).unwrap();
            assert!(!lights.is_empty() && lights.len() <= MAX_LIGHTS);
            assert!(
                lights
                    .iter()
                    .any(|light| floor.cell(light.point) == Some(FloorCellKind::Room(required)))
            );
            for light in lights {
                let level_y = storey_elevation(BuildingKind::Shop, level);
                assert!(light.height > level_y && light.height < level_y + 2.88);
                assert!(light.range >= MIN_RANGE);
                for dx in -(light.range.ceil() as i32)..=(light.range.ceil() as i32) {
                    for dy in -(light.range.ceil() as i32)..=(light.range.ceil() as i32) {
                        if ((dx * dx + dy * dy) as f32).sqrt() < light.range {
                            assert!(
                                floor
                                    .cell(Point::new(light.point.x + dx, light.point.y + dy))
                                    .is_some()
                            );
                        }
                    }
                }
                let shifted = Point::new(id.x + 24, id.y - 24);
                let a = light.transform(id).translation;
                let b = light.transform(shifted).translation;
                assert_eq!(a - b, Vec3::new(24.0, 0.0, -24.0));
            }
        }
    }
}
