//! Short sidewalk connections and planting derived from exterior portals.
//!
//! Each entry's chunk owns its frontage. The few tiles outside that chunk
//! are part of the same mesh, so they never need a second owner at a seam.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use worldgen::{
    StorefrontPlan, region::LandUse, regional::POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
    storeys::FloorCellKind,
};

use super::{
    Batch, BuildingKind, BuildingPlan, ChunkCoord, ChunkGeometry, FRAC_PI_2, Kit, Lod,
    ModelPlacement, PAVEMENT_HEIGHT, Point, Role, SIDES, Sandbox, Terrain, Tile, Tint, ground,
    mix_color, tree, unit, visual_sample,
};

#[path = "frontage/planting_fit.rs"]
mod planting_fit;
#[path = "frontage/planting_view.rs"]
pub(super) mod planting_view;

const MAX_APPROACH: i32 = 6;

pub(super) fn fitted_planting(world: &Sandbox, kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::House | BuildingKind::Apartment | BuildingKind::Shop
    ) && matches!(world.worldgen(), sandbox_world::WorldSource::Region(_))
        && world.generation_version() >= POSTAL_COLLECTION_REGION_GENERATOR_VERSION
}

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    plan: &BuildingPlan,
    world: &Sandbox,
    coord: ChunkCoord,
    kit: &Kit,
    lod: Lod,
) {
    if matches!(plan.kind, BuildingKind::Outpost(_)) {
        return;
    }
    let ng_origin = coord.origin();
    let ng_bits = super::chunk::non_grid_mask_bitset_padded(world, coord, 1.4, 0.75);
    let ng_blocked = |pt: Point| {
        ng_bits
            .as_ref()
            .is_some_and(|bits| super::chunk::chunk_bitset_contains(bits, ng_origin, pt))
    };
    let fitted = geom.habitat_trees && fitted_planting(world, plan.kind);
    if fitted && plan.door.chunk() == coord {
        let plants: Vec<_> = planting_fit::fit(plan, world)
            .into_iter()
            .filter(|p| !ng_blocked(p.point))
            .collect();
        planting_view::draw(
            geom,
            &plants,
            coord.origin(),
            super::design::school(world, plan.id),
            lod,
            world.seed(),
        );
    }
    let decor = &mut geom.decor;
    let doors = ground_doors(plan);
    if !doors.iter().any(|point| point.chunk() == coord)
        || !world
            .atlas()
            .and_then(|atlas| atlas.sample(plan.door))
            .is_some_and(|sample| {
                matches!(
                    sample.land_use,
                    LandUse::Urban | LandUse::Suburban | LandUse::Town
                )
            })
    {
        return;
    }
    let footprint = plan.tiles.iter().copied().collect();
    let storefront = plan.storefront.as_ref();
    let frontage = plan_frontage(
        plan.kind,
        world.seed(),
        &footprint,
        &doors,
        storefront,
        |point| world.tile(point),
    );
    for (point, element) in frontage {
        if element.face.door.chunk() != coord || ng_blocked(point) {
            continue;
        }
        if matches!(element.detail, Detail::Walk | Detail::Threshold)
            && matches!(world.worldgen(), sandbox_world::WorldSource::Region(region)
                if region.residential_front_walk_at(point).is_some())
        {
            continue;
        }
        let base = ground(point) - ground(coord.origin());
        let key = visual_sample(world.seed(), point);
        let kind = if storefront.is_some_and(|shop| element.face.door == shop.entrance) {
            BuildingKind::Shop
        } else {
            plan.kind
        };
        match element.detail {
            Detail::Walk => walk(decor, base, element.face, kind, kit, lod, key),
            Detail::Threshold => threshold(decor, base, element.face, kind, kit),
            Detail::Hedge | Detail::Planter | Detail::Tree | Detail::WindowBox if !fitted => {
                planting(decor, base, element, kit, lod, key);
            }
            _ => {}
        }
    }
}

fn ground_doors(plan: &BuildingPlan) -> Vec<Point> {
    let mut doors = vec![plan.door];
    if let Some(floor) = plan
        .resolved_storeys
        .as_deref()
        .and_then(|storeys| storeys.floor(0))
    {
        doors.extend(
            floor
                .cells
                .iter()
                .filter(|cell| {
                    cell.kind == FloorCellKind::Door
                        && cell.point != plan.door
                        && plan
                            .storefront
                            .as_ref()
                            .is_none_or(|shop| cell.point != shop.stockroom_door)
                })
                .map(|cell| cell.point),
        );
    }
    doors
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Face {
    door: Point,
    side: usize,
}

impl Face {
    fn at(self, across: i32, outward: i32) -> Point {
        let (x, y) = SIDES[self.side];
        Point::new(
            self.door.x + x * outward - y * across,
            self.door.y + y * outward + x * across,
        )
    }

    fn has_wall(self, footprint: &HashSet<Point>, across: i32) -> bool {
        footprint.contains(&self.at(across, 0)) && !footprint.contains(&self.at(across, 1))
    }

    fn rotation(self) -> Quat {
        Quat::from_rotation_y(-FRAC_PI_2 * self.side as f32)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Detail {
    Walk,
    Threshold,
    Hedge,
    Planter,
    Tree,
    WindowBox,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Element {
    face: Face,
    detail: Detail,
}

#[derive(Clone, Copy)]
struct Approach {
    face: Face,
    sidewalk: i32,
}

fn plan_frontage(
    kind: BuildingKind,
    seed: u64,
    footprint: &HashSet<Point>,
    doors: &[Point],
    storefront: Option<&StorefrontPlan>,
    tile_at: impl Fn(Point) -> Tile,
) -> BTreeMap<Point, Element> {
    let approaches: Vec<_> = doors
        .iter()
        .filter_map(|&door| {
            (0..SIDES.len())
                .map(|side| Face { door, side })
                .filter(|face| face.has_wall(footprint, 0))
                .filter_map(|face| {
                    sidewalk(face, 0, &tile_at).map(|sidewalk| Approach { face, sidewalk })
                })
                .min_by_key(|approach| (approach.sidewalk, approach.face.side))
        })
        .collect();
    let mut elements = BTreeMap::new();
    for Approach {
        face,
        sidewalk: end,
    } in approaches.iter().copied()
    {
        let mut insert = |point, detail| {
            elements.entry(point).or_insert(Element { face, detail });
        };
        if end == 1 {
            insert(face.at(0, 1), Detail::Threshold);
        } else {
            for depth in 1..end {
                insert(face.at(0, depth), Detail::Walk);
            }
            if matches!(kind, BuildingKind::Apartment | BuildingKind::Shop) {
                for across in [-1, 1] {
                    if face.has_wall(footprint, across)
                        && sidewalk(face, across, &tile_at) == Some(end)
                    {
                        for depth in 1..end {
                            insert(face.at(across, depth), Detail::Walk);
                        }
                    }
                }
            }
        }
    }

    for Approach {
        face,
        sidewalk: end,
    } in approaches
    {
        let key = visual_sample(seed, face.door);
        let options: &[i32] = match kind {
            BuildingKind::House => &[-4, -3, -2, 2, 3, 4],
            BuildingKind::Apartment => &[-5, -4, -3, -2, 2, 3, 4, 5],
            BuildingKind::Shop => &[-3, -2, 2, 3],
            _ => &[],
        };
        for &across in options {
            let wall = face.at(across, 0);
            let front = face.at(across, 1);
            if storefront.is_some_and(|shop| {
                wall.y == shop.entrance.y
                    && (shop.frontage_min_x..=shop.frontage_max_x).contains(&wall.x)
            }) || !face.has_wall(footprint, across)
                || doors.contains(&wall)
                || elements.contains_key(&front)
                || doors.iter().any(|door| manhattan(*door, front) <= 2)
            {
                continue;
            }
            let detail = match (kind, tile_at(front)) {
                (
                    BuildingKind::Shop,
                    Tile {
                        terrain: Terrain::Pavement,
                        feature: None,
                        ..
                    },
                ) => Detail::WindowBox,
                (BuildingKind::Shop, tile) if soft(tile) => Detail::Planter,
                (BuildingKind::Apartment, tile) if soft(tile) => {
                    if across.abs() == 2 {
                        Detail::Planter
                    } else {
                        Detail::Hedge
                    }
                }
                (BuildingKind::House, tile) if soft(tile) => Detail::Hedge,
                _ => continue,
            };
            elements.insert(front, Element { face, detail });
        }
        if kind == BuildingKind::House && end >= 3 && !key.is_multiple_of(3) {
            let across = if key & 8 == 0 { -3 } else { 3 };
            let point = face.at(across, 2);
            if face.has_wall(footprint, across)
                && soft(tile_at(point))
                && !elements.contains_key(&point)
                && doors.iter().all(|door| manhattan(*door, point) > 2)
            {
                elements.insert(
                    point,
                    Element {
                        face,
                        detail: Detail::Tree,
                    },
                );
            }
        }
    }
    elements
}

fn sidewalk(face: Face, across: i32, tile_at: &impl Fn(Point) -> Tile) -> Option<i32> {
    for depth in 1..=MAX_APPROACH {
        let tile = tile_at(face.at(across, depth));
        if tile.terrain == Terrain::Pavement && tile.feature.is_none() {
            return Some(depth);
        }
        if !soft(tile) {
            break;
        }
    }
    None
}

fn soft(tile: Tile) -> bool {
    tile.terrain == Terrain::Grass && tile.feature.is_none()
}

fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn paving(kind: BuildingKind, kit: &Kit) -> Tint {
    let finish = match kind {
        BuildingKind::House => [0.64, 0.60, 0.50],
        BuildingKind::Shop => [0.63, 0.51, 0.43],
        _ => [0.54, 0.56, 0.54],
    };
    mix_color(kit.style(Role::Road).accent, finish, 0.76)
}

fn walk(
    decor: &mut Batch,
    base: Vec3,
    face: Face,
    kind: BuildingKind,
    kit: &Kit,
    lod: Lod,
    key: u64,
) {
    let tint = paving(kind, kit);
    let center = base + Vec3::Y * PAVEMENT_HEIGHT;
    decor.horizontal(center, Vec2::ONE, tint);
    if lod == Lod::Near {
        let (x, z) = SIDES[face.side];
        let normal = Vec3::new(x as f32, 0.0, z as f32);
        let size = if face.side.is_multiple_of(2) {
            Vec2::new(1.0, 0.027)
        } else {
            Vec2::new(0.027, 1.0)
        };
        let grout = [tint[0] * 0.82, tint[1] * 0.82, tint[2] * 0.82, tint[3]];
        decor.horizontal(center + normal * 0.479 + Vec3::Y * 0.003, size, grout);
        if key & 3 == 0 && kind == BuildingKind::Shop {
            decor.horizontal(center + normal * 0.05 + Vec3::Y * 0.003, size, grout);
        }
    }
}

fn threshold(decor: &mut Batch, base: Vec3, face: Face, kind: BuildingKind, kit: &Kit) {
    let rotation = face.rotation();
    decor.oriented_box(
        base + rotation * Vec3::new(0.0, PAVEMENT_HEIGHT + 0.004, 0.33),
        Vec3::new(0.94, 0.008, 0.29),
        rotation,
        paving(kind, kit),
    );
}

fn planting(decor: &mut Batch, base: Vec3, element: Element, kit: &Kit, lod: Lod, key: u64) {
    let leaf = kit.style(Role::Tree);
    let earth = mix_color(kit.style(Role::Grass).accent, [0.33, 0.26, 0.18], 0.82);
    let planter = mix_color(kit.style(Role::Wall).accent, [0.47, 0.37, 0.29], 0.70);
    let green = mix_color(
        leaf.color,
        [0.24, 0.40, 0.23],
        0.26 + 0.17 * unit(key >> 18),
    );
    let rotation = element.face.rotation();
    match element.detail {
        Detail::Hedge => {
            let size = if element.face.side.is_multiple_of(2) {
                Vec2::new(0.98, 0.82)
            } else {
                Vec2::new(0.82, 0.98)
            };
            decor.horizontal(base + Vec3::Y * 0.012, size, earth);
            let height = 0.43 + 0.15 * unit(key >> 28);
            decor.tapered(
                base,
                Vec3::new(size.x * 0.95, height, size.y * 0.88),
                0.78,
                green,
            );
        }
        Detail::Planter => {
            decor.oriented_box(
                base + Vec3::Y * 0.16,
                Vec3::new(0.78, 0.32, 0.64),
                rotation,
                planter,
            );
            decor.tapered(
                base + Vec3::Y * 0.31,
                Vec3::new(0.62, 0.35, 0.56),
                0.62,
                green,
            );
        }
        Detail::WindowBox => {
            // The wall-mounted planter occupies only the sidewalk's outer
            // 20 cm against the facade, leaving the through-route clear.
            let mount = base + rotation * Vec3::new(0.0, 0.58, 0.40);
            decor.oriented_box(mount, Vec3::new(0.78, 0.21, 0.20), rotation, planter);
            decor.oriented_box(
                mount + Vec3::Y * 0.17,
                Vec3::new(0.73, 0.19, 0.18),
                rotation,
                green,
            );
        }
        Detail::Tree => {
            decor.horizontal(base + Vec3::Y * 0.012, Vec2::splat(0.76), earth);
            let scale = (0.96 / leaf.size[0].max(leaf.size[2])).min(2.7 / leaf.size[1]);
            tree(
                decor,
                ModelPlacement {
                    role: Role::Tree,
                    origin: base,
                    rotation,
                    scale,
                },
                leaf,
                lod,
            );
        }
        Detail::Walk | Detail::Threshold => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_each_outward_normal_until_the_first_sidewalk_tile() {
        for side in 0..SIDES.len() {
            let face = Face {
                door: Point::new(-25, -23),
                side,
            };
            let footprint = footprint(face);
            let tile_at = |point| {
                if footprint.contains(&point) {
                    tile(Terrain::Floor)
                } else if (-6..=6).any(|x| point == face.at(x, 4)) {
                    tile(Terrain::Pavement)
                } else if (-6..=6).any(|x| point == face.at(x, 5)) {
                    tile(Terrain::Road)
                } else {
                    tile(Terrain::Grass)
                }
            };
            let elements = plan_frontage(
                BuildingKind::House,
                42,
                &footprint,
                &[face.door],
                None,
                tile_at,
            );
            let walks = elements
                .iter()
                .filter_map(|(&point, element)| (element.detail == Detail::Walk).then_some(point))
                .collect::<HashSet<_>>();
            assert_eq!(walks, (1..4).map(|d| face.at(0, d)).collect());
            assert!(elements.values().all(|element| element.face == face));
            assert!(
                elements
                    .keys()
                    .all(|&point| tile_at(point).terrain == Terrain::Grass)
            );
            assert!(
                elements
                    .values()
                    .any(|element| element.detail == Detail::Hedge)
            );
            for obstruction in [Terrain::Road, Terrain::Water, Terrain::Floor] {
                let blocked = plan_frontage(
                    BuildingKind::House,
                    42,
                    &footprint,
                    &[face.door],
                    None,
                    |point| {
                        if point == face.at(0, 2) {
                            tile(obstruction)
                        } else {
                            tile_at(point)
                        }
                    },
                );
                assert!(blocked.is_empty());
            }
        }
    }

    #[test]
    fn overlapping_mixed_use_aprons_have_one_owner_at_signed_chunk_edges() {
        let face = Face {
            door: Point::new(-1, -24),
            side: 0,
        };
        let private_door = face.at(2, 0);
        let interior_door = face.at(0, -2);
        let footprint = footprint(face);
        let tile_at = |point| {
            if footprint.contains(&point) {
                tile(Terrain::Floor)
            } else if point.y == -28 {
                tile(Terrain::Pavement)
            } else {
                tile(Terrain::Grass)
            }
        };
        let doors = [face.door, private_door, interior_door];
        let elements = plan_frontage(BuildingKind::Shop, 731, &footprint, &doors, None, tile_at);
        assert_ne!(face.door.chunk(), private_door.chunk());
        for d in 1..4 {
            assert_eq!(elements[&face.at(0, d)].face.door, face.door);
            assert_eq!(elements[&face.at(1, d)].face.door, face.door);
            assert_eq!(elements[&face.at(2, d)].face.door, private_door);
            assert_ne!(face.at(0, d).chunk(), face.door.chunk());
        }
        assert!(elements.iter().all(|(&point, element)| {
            element.face.door != interior_door
                && sidewalk(element.face, 0, &tile_at) == Some(4)
                && manhattan(point, element.face.door) <= 6
                && tile_at(point).terrain == Terrain::Grass
        }));
    }

    #[test]
    fn direct_shop_entries_leave_the_sidewalk_open() {
        let face = Face {
            door: Point::new(-25, -26),
            side: 0,
        };
        let footprint = footprint(face);
        let elements = plan_frontage(
            BuildingKind::Shop,
            731,
            &footprint,
            &[face.door],
            None,
            |point| {
                if point.y == -27 {
                    tile(Terrain::Pavement)
                } else {
                    tile(Terrain::Floor)
                }
            },
        );
        assert_eq!(elements[&face.at(0, 1)].detail, Detail::Threshold);
        assert_eq!(
            elements
                .values()
                .filter(|element| element.detail == Detail::WindowBox)
                .count(),
            4
        );
        assert!(
            elements
                .values()
                .all(|element| matches!(element.detail, Detail::Threshold | Detail::WindowBox))
        );
    }

    #[test]
    fn stacked_shop_and_lobby_keep_separate_thresholds_and_clear_retail_bays() {
        let lobby = Face {
            door: Point::new(-3, -24),
            side: 0,
        };
        let shop = StorefrontPlan {
            entrance: Point::new(1, -24),
            stockroom_door: Point::new(0, -21),
            frontage_min_x: -1,
            frontage_max_x: 3,
        };
        let store = Face {
            door: shop.entrance,
            side: 0,
        };
        let footprint = footprint(lobby);
        let doors = [lobby.door, shop.entrance];
        let on_sidewalk = |point: Point| {
            if footprint.contains(&point) {
                tile(Terrain::Floor)
            } else if point.y == -25 {
                tile(Terrain::Pavement)
            } else {
                tile(Terrain::Grass)
            }
        };
        let entries = plan_frontage(
            BuildingKind::Apartment,
            42,
            &footprint,
            &doors,
            Some(&shop),
            on_sidewalk,
        );
        for face in [lobby, store] {
            assert_eq!(
                entries[&face.at(0, 1)],
                Element {
                    face,
                    detail: Detail::Threshold
                }
            );
        }
        assert!(
            entries
                .iter()
                .filter(|(point, _)| on_sidewalk(**point).terrain == Terrain::Pavement)
                .all(|(_, element)| element.detail == Detail::Threshold)
        );

        let setback = |point: Point| {
            if footprint.contains(&point) {
                tile(Terrain::Floor)
            } else if point.y == -26 {
                tile(Terrain::Pavement)
            } else {
                tile(Terrain::Grass)
            }
        };
        let paths = plan_frontage(
            BuildingKind::Apartment,
            42,
            &footprint,
            &doors,
            Some(&shop),
            setback,
        );
        assert!(paths.values().any(|element| element.detail == Detail::Planter || element.detail == Detail::Hedge));
        assert!(paths.iter().all(|(point, element)| {
            point.y != -25
                || !(shop.frontage_min_x..=shop.frontage_max_x).contains(&point.x)
                || element.detail == Detail::Walk
        }));
    }

    fn footprint(face: Face) -> HashSet<Point> {
        (-6..=6)
            .flat_map(|x| (-6..=0).map(move |d| face.at(x, d)))
            .collect()
    }

    fn tile(terrain: Terrain) -> Tile {
        Tile {
            terrain,
            feature: None,
            elevation: 0,
        }
    }
}
