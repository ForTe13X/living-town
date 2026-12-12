//! Choose visible indoor and shop-approach samples for the foreground cutaway.

use std::{cmp::Reverse, collections::BTreeSet};

use bevy::{camera::Projection, prelude::*};
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    BuildingKind, ChunkCoord, Feature, Point, Terrain,
    regional::{
        HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION, SHOP_ACCESS_REGION_GENERATOR_VERSION,
        ShopAccess, ShopAccessKind, ShopWindow,
    },
    storeys::{FloorCellKind, FloorPlan, StairFlight},
};

use super::{
    ActiveTourOrIndustry, Expedition, assembly_view::ForegroundCutaway, explorer_elevation, ground,
};

const MAX_PROBES: usize = 6;
const ROOM_RADIUS: u32 = 10;
const SHOP_RADIUS: i32 = 8;
const ROOM_SAMPLE_HEIGHT: f32 = 0.22;
const APARTMENT_OVERVIEW_SCALE: f32 = 1.25;
const NEIGHBORS: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];

#[derive(Clone, Copy, Eq, PartialEq)]
struct RoomKey {
    seed: u64,
    version: u32,
    building: Point,
    level: i8,
    player: Point,
    overview: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct ShopKey {
    seed: u64,
    version: u32,
    player: Point,
    chunks: [bool; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ShopProbe {
    building: Point,
    door: Point,
    outside: Point,
}

#[derive(Default)]
pub(super) struct RoomProbes {
    key: Option<RoomKey>,
    samples: Vec<Point>,
    shop_key: Option<ShopKey>,
    shop: Option<ShopProbe>,
}

pub(crate) fn prepare(
    expedition: Res<Expedition>,
    view: Query<(&Transform, &Projection), With<Camera3d>>,
    tour_or_industry: Option<Res<ActiveTourOrIndustry>>,
    mut room: Local<RoomProbes>,
    mut foreground: ResMut<ForegroundCutaway>,
) {
    let world = &expedition.world;
    if !expedition.foreground_cutaways_enabled || expedition.force_exterior {
        foreground.replace_subject(None, &[]);
        return;
    }
    let Ok((camera, Projection::Orthographic(projection))) = view.single() else {
        foreground.replace_subject(None, &[]);
        return;
    };

    let origin = ground(expedition.render_origin);
    let level = world.player_level();
    let player = world.player();
    let mut samples = [Vec3::ZERO; MAX_PROBES];
    let (building, count) = if let Some((interior, floor)) = world
        .active_interior()
        .and_then(|plan| Some((plan, plan.floor(level)?)))
    {
        let key = RoomKey {
            seed: world.seed(),
            version: world.generation_version(),
            building: interior.id,
            level,
            player,
            overview: apartment_overview(world.active_building_kind(), level, projection.scale),
        };
        if room.key != Some(key) {
            room.key = Some(key);
            room.samples = if key.overview {
                select_overview(floor, player, &interior.stairs)
            } else {
                select(floor, player)
            };
        }
        let elevation = Vec3::Y * (explorer_elevation(world) + ROOM_SAMPLE_HEIGHT);
        for (position, &point) in samples.iter_mut().zip(&room.samples) {
            *position = ground(point) - origin + elevation;
        }
        (Some(interior.id), room.samples.len())
    } else if level == 0
        && tour_or_industry.is_none()
        && let Some(window) = highstreet_window(world, player)
        && expedition.views.contains_key(&window.wall.chunk())
        && camera.back().dot(Vec3::new(
            -window.inward[0] as f32,
            0.,
            -window.inward[1] as f32,
        )) > 0.
    {
        let outward = Vec3::new(-window.inward[0] as f32, 0., -window.inward[1] as f32);
        let across = Vec3::new(outward.z, 0., -outward.x);
        let pane = ground(window.wall) - origin + outward * 0.54;
        let door = ground(window.shop) - origin + outward * 0.54;
        samples.copy_from_slice(&[
            pane + Vec3::Y * 0.87 - across * 0.27,
            pane + Vec3::Y * 1.42 + across * 0.27,
            pane + Vec3::Y * 2.23,
            door + Vec3::Y * 0.85,
            door + Vec3::Y * 1.54,
            ground(player) - origin + Vec3::Y * 0.20,
        ]);
        (Some(window.shop), MAX_PROBES)
    } else if (expedition.ordinary_play
        || crate::vehicle_rider_position(world, expedition.render_origin).is_some())
        && level == 0
        && world.atlas().is_some()
    {
        // Tall foreground buildings also occlude nearby streets, parks, and boarded vehicles.
        let feet = crate::vehicle_rider_position(world, expedition.render_origin)
            .unwrap_or_else(|| ground(player) - origin);
        let right = camera.right().as_vec3() * 0.21;
        samples[..4].copy_from_slice(&[
            feet + Vec3::Y * 0.19,
            feet + Vec3::Y * 1.48,
            feet + Vec3::Y * 0.88 - right,
            feet + Vec3::Y * 0.88 + right,
        ]);
        (None, 4)
    } else if level == 0
        && world.generation_version() >= SHOP_ACCESS_REGION_GENERATOR_VERSION
        && tour_or_industry.is_none()
    {
        let rendered = |coord| expedition.views.contains_key(&coord);
        let key = ShopKey {
            seed: world.seed(),
            version: world.generation_version(),
            player,
            chunks: nearby_chunks(player).map(rendered),
        };
        if room.shop_key != Some(key) {
            room.shop_key = Some(key);
            room.shop = find_shop(world, player, rendered);
        }
        let Some(shop) = room.shop else {
            foreground.replace_subject(None, &[]);
            return;
        };
        samples = shop.samples(player, origin);
        (Some(shop.building), MAX_PROBES)
    } else {
        foreground.replace_subject(None, &[]);
        return;
    };

    let camera_from_world = camera.rotation.inverse();
    let mut visible = 0;
    for index in 0..count {
        let subject = samples[index];
        let view_position = camera_from_world * (subject - camera.translation);
        if projection.area.contains(view_position.truncate()) {
            samples[visible] = subject;
            visible += 1;
        }
    }
    foreground.replace_subject(building, &samples[..visible]);
}

fn nearby_chunks(player: Point) -> [ChunkCoord; 4] {
    // The search plus one neighbor fits in at most two chunks on either axis.
    let span = SHOP_RADIUS + 1;
    let min = Point::new(player.x - span, player.y - span).chunk();
    let max = Point::new(player.x + span, player.y + span).chunk();
    [
        min,
        ChunkCoord::new(min.x, max.y),
        ChunkCoord::new(max.x, min.y),
        max,
    ]
}

pub(super) fn near_highstreet(world: &Sandbox) -> bool {
    if world.player_level() != 0
        || world.generation_version() < HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION
    {
        return false;
    }
    if let WorldSource::Region(region) = world.worldgen()
        && let Some(plan) = world.active_building_plan()
    {
        return region
            .compound_for_building(plan.id)
            .is_some_and(|site| !site.shop_windows.is_empty());
    }
    near_highstreet_receiving(world) || highstreet_window(world, world.player()).is_some()
}

pub(super) fn near_highstreet_receiving(world: &Sandbox) -> bool {
    let WorldSource::Region(region) = world.worldgen() else {
        return false;
    };
    let point = world.player();
    world.player_level() == 0
        && region.compound_at(point).is_some_and(|site| {
            site.highstreet_frontage.is_some()
                && (site.receiving_apron.binary_search(&point).is_ok()
                    || site
                        .side_receiving
                        .as_ref()
                        .is_some_and(|side| side.paved(point)))
        })
}

pub(super) fn highstreet_window(world: &Sandbox, player: Point) -> Option<ShopWindow> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if world.generation_version() < HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION {
        return None;
    }
    nearby_chunks(player)
        .into_iter()
        .flat_map(|coord| region.compounds_in_chunk(coord))
        .flat_map(|site| site.shop_windows.iter().copied())
        .filter(|window| {
            let [dx, dy] = window.inward;
            let depth = (window.wall.x - player.x) * dx + (window.wall.y - player.y) * dy;
            (1..=6).contains(&depth) && distance(player, window.wall) <= SHOP_RADIUS as u32
        })
        .min_by_key(|window| (distance(player, window.wall), window.wall))
}

fn find_shop(
    world: &Sandbox,
    player: Point,
    rendered: impl Fn(ChunkCoord) -> bool,
) -> Option<ShopProbe> {
    let tile = |point: Point| {
        let coord = point.chunk();
        if !rendered(coord) {
            return None;
        }
        world.resident().get(&coord)?.tile(point)
    };
    let outdoor = |point| {
        tile(point).is_some_and(|tile| {
            tile.feature.is_none()
                && matches!(
                    tile.terrain,
                    Terrain::Pavement | Terrain::Grass | Terrain::Road
                )
        })
    };
    let mut candidates = Vec::new();
    for dy in -SHOP_RADIUS..=SHOP_RADIUS {
        let width = SHOP_RADIUS - dy.abs();
        for dx in -width..=width {
            let point = Point::new(player.x + dx, player.y + dy);
            if tile(point).is_some_and(|tile| tile.feature == Some(Feature::Door))
                && adjacent(point)
                    .any(|outside| outdoor(outside) && faces_player(point, outside, player))
            {
                candidates.push((distance(player, point), point));
            }
        }
    }
    candidates.sort_unstable();
    candidates.into_iter().find_map(|(_, door)| {
        let id = world.worldgen().building_id_at(door)?;
        let access = world.shop_access_at(id)?;
        let probe = ShopProbe::at(&access, door, player)?;
        outdoor(probe.outside).then_some(probe)
    })
}

fn faces_player(door: Point, outside: Point, player: Point) -> bool {
    (outside.x - door.x) * (player.x - door.x) + (outside.y - door.y) * (player.y - door.y) > 0
}

impl ShopProbe {
    fn at(access: &ShopAccess, door: Point, player: Point) -> Option<Self> {
        let outside = if door == access.resident_entrance {
            *access.resident_approach.last()?
        } else if door == access.shop_entrance {
            // The side passage starts at the public edge of the front facade.
            let dy = match access.kind {
                ShopAccessKind::FrontLobby => {
                    access.resident_approach.last()?.y - access.resident_entrance.y
                }
                ShopAccessKind::ExteriorStair
                | ShopAccessKind::ThroughSales
                | ShopAccessKind::SidePassage => {
                    (access.resident_approach.first()?.y - door.y).signum()
                }
            };
            if dy == 0 {
                return None;
            }
            Point::new(door.x, door.y + dy)
        } else {
            return None;
        };
        faces_player(door, outside, player).then_some(Self {
            building: access.shop_entrance,
            door,
            outside,
        })
    }

    fn samples(self, player: Point, origin: Vec3) -> [Vec3; MAX_PROBES] {
        let door = ground(self.door) - origin;
        let outside = ground(self.outside) - origin;
        let normal = outside - door;
        let across = Vec3::new(normal.z, 0.0, -normal.x);
        let face = door + normal * 0.52;
        [
            face + Vec3::Y * 0.35,
            face + Vec3::Y * 1.3,
            face + Vec3::Y * 0.85 + across * 0.32,
            face + Vec3::Y * 0.85 - across * 0.32,
            outside + Vec3::Y * ROOM_SAMPLE_HEIGHT,
            ground(player) - origin + Vec3::Y * ROOM_SAMPLE_HEIGHT,
        ]
    }
}

fn apartment_overview(kind: Option<BuildingKind>, level: i8, scale: f32) -> bool {
    kind == Some(BuildingKind::Apartment) && level > 0 && scale >= APARTMENT_OVERVIEW_SCALE
}

fn adjacent(point: Point) -> impl Iterator<Item = Point> {
    NEIGHBORS
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn select(floor: &FloorPlan, player: Point) -> Vec<Point> {
    let Some(start) = std::iter::once(player)
        .chain(adjacent(player))
        .find(|&point| matches!(floor.cell(point), Some(FloorCellKind::Room(_))))
    else {
        return vec![player];
    };
    let room = floor.room_region(start, |point| distance(player, point) <= ROOM_RADIUS);
    spread(vec![player], room)
}

fn select_overview(floor: &FloorPlan, player: Point, stairs: &[StairFlight]) -> Vec<Point> {
    let mut samples = vec![player];
    for landing in stairs
        .iter()
        .flat_map(|flight| [flight.upper, flight.lower])
        .filter(|landing| landing.level == floor.level)
        .take(2)
    {
        if !samples.contains(&landing.point) {
            samples.push(landing.point);
        }
    }
    let cells = floor
        .cells
        .iter()
        .filter(|cell| matches!(cell.kind, FloorCellKind::Room(_)))
        .map(|cell| cell.point)
        .collect();
    spread(samples, cells)
}

/// Choose a few separated samples while retaining the explorer and landings.
fn spread(mut samples: Vec<Point>, mut cells: BTreeSet<Point>) -> Vec<Point> {
    while samples.len() < MAX_PROBES {
        let farthest = cells
            .iter()
            .copied()
            .map(|point| {
                let nearest = samples
                    .iter()
                    .map(|&other| distance(point, other))
                    .min()
                    .unwrap_or(0);
                (nearest, Reverse(point))
            })
            .max();
        let Some((1.., Reverse(next))) = farthest else {
            break;
        };
        samples.push(next);
        cells.remove(&next);
    }
    samples
}

#[cfg(test)]
mod tests {
    use worldgen::{RoomKind, storeys::FloorCell};

    use super::*;

    #[test]
    fn streamed_shop_approaches_probe_the_actual_front_and_side_doors() {
        let front = Point::new(53_829, -206_335);
        let front_approach = Point::new(53_829, -206_334);
        let resident = Point::new(53_835, -206_338);
        let side_approach = Point::new(53_836, -206_338);
        let mut world = Sandbox::new_region_at_version(
            731,
            worldgen::regional::PUBLIC_VENUE_REGION_GENERATOR_VERSION,
            front_approach,
        )
        .unwrap();
        assert!(find_shop(&world, front_approach, |_| true).is_none());
        world.update_stream(sandbox_world::MAX_RESIDENT_CHUNKS);
        let find = |point| find_shop(&world, point, |coord| world.resident().contains_key(&coord));
        assert_eq!(
            find(front_approach),
            Some(ShopProbe {
                building: front,
                door: front,
                outside: front_approach,
            })
        );
        let side = find(side_approach).unwrap();
        assert_eq!(
            side,
            ShopProbe {
                building: front,
                door: resident,
                outside: side_approach
            }
        );
        let samples = side.samples(side_approach, ground(side_approach));
        assert!(
            samples[..4]
                .iter()
                .all(|point| point.x > -0.5 && point.x < 0.0)
        );
        assert!(samples[..4].iter().any(|point| point.y > 1.0));
        assert_eq!(samples[5], Vec3::Y * ROOM_SAMPLE_HEIGHT);
        let access = world.shop_access_at(front).unwrap();
        assert!(ShopProbe::at(&access, access.stockroom_door, front_approach).is_none());
        assert!(ShopProbe::at(&access, resident, Point::new(resident.x - 1, resident.y)).is_none());
        assert!(find_shop(&world, side_approach, |_| false).is_none());
        assert!(find(Point::new(front.x + 100, front.y)).is_none());
    }

    #[test]
    fn room_probes_stay_on_the_active_side_of_a_door() {
        let mut cells = Vec::new();
        for x in -16..=3 {
            for y in 0..=3 {
                let kind = if x == 0 {
                    if y == 1 {
                        FloorCellKind::Door
                    } else {
                        FloorCellKind::Wall
                    }
                } else {
                    // Use the same role on both sides to exercise the physical boundary.
                    FloorCellKind::Room(RoomKind::Living)
                };
                cells.push(FloorCell {
                    point: Point::new(x, y),
                    kind,
                });
            }
        }
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props: Vec::new(),
        };
        let player = Point::new(-2, 1);
        let samples = select(&floor, player);
        assert_eq!(samples.len(), MAX_PROBES);
        assert_eq!(samples[0], player);
        assert!(
            samples
                .iter()
                .all(|point| point.x < 0 && distance(player, *point) <= ROOM_RADIUS)
        );
        assert!(samples.iter().any(|point| point.x <= -9));
    }

    #[test]
    fn wide_apartment_view_samples_both_sides_and_keeps_the_landing() {
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 1,
            cells: (-8..=8)
                .map(|x| FloorCell {
                    point: Point::new(x, 0),
                    kind: if x == 0 {
                        FloorCellKind::Wall
                    } else {
                        FloorCellKind::Room(RoomKind::Living)
                    },
                })
                .collect(),
            props: Vec::new(),
        };
        let player = Point::new(-3, 0);
        let landing = Point::new(-2, 0);
        let flight = StairFlight {
            lower: worldgen::storeys::StoreyPosition {
                point: Point::new(-6, 0),
                level: 0,
            },
            upper: worldgen::storeys::StoreyPosition {
                point: landing,
                level: 1,
            },
            treads: [Point::new(-5, 0), Point::new(-4, 0), Point::new(-3, 0)],
        };
        assert!(!apartment_overview(Some(BuildingKind::Apartment), 1, 1.0));
        assert!(apartment_overview(Some(BuildingKind::Apartment), 1, 1.4));
        assert!(!apartment_overview(Some(BuildingKind::House), 1, 1.4));
        let samples = select_overview(&floor, player, &[flight]);
        assert_eq!(samples.len(), MAX_PROBES);
        assert_eq!(&samples[..2], &[player, landing]);
        assert!(samples.iter().any(|point| point.x > 0));
        assert!(!samples.iter().any(|point| point.x == 0));
    }
}
