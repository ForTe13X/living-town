//! Walk the distinct public and residential approaches to a fitted shop.

use bevy::prelude::*;
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, RoomKind, Terrain,
    region::LandUse,
    regional::{RegionalWorld, SHOP_ACCESS_REGION_GENERATOR_VERSION, ShopAccess, ShopAccessKind},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

use super::{
    Expedition, HousingDemo, RetailVisit, Sandbox, Stage, Visit, at_ground, clear,
    explorer_elevation, ground, manhattan, route_between, visit_footprint, walk,
};

pub(super) const CAPTURES: [&str; 7] = [
    "01-shopfront-and-sidewalk.png",
    "02-shop-sales-floor.png",
    "03-shop-stockroom.png",
    "04-residential-approach.png",
    "05-private-stair.png",
    "06-restored-upstairs-dwelling.png",
    "07-returned-to-sidewalk.png",
];

#[derive(Clone, Copy, Debug)]
pub(super) enum View {
    Frontage,
    Sales,
    Stockroom,
    Approach,
    Stair,
    Dwelling,
    Return,
}

pub(super) struct ShopVisit {
    access: ShopAccess,
    sales_floor: Point,
    sales_doors: Vec<Point>,
    stock_approach_doors: Vec<Point>,
    kitchen: StoreyPosition,
    kitchen_doors: Vec<StoreyPosition>,
    living_doors: Vec<StoreyPosition>,
    nearby_shops: Vec<Point>,
    grade_walk: Vec<Point>,
    round_trip_save: bool,
}

pub(super) fn choose(world: &RegionalWorld, kind: ShopAccessKind) -> Option<(Visit, ShopVisit)> {
    if world.version() < SHOP_ACCESS_REGION_GENERATOR_VERSION {
        return None;
    }
    let center = world.spawn().chunk();
    let mut seen_chunks = BTreeSet::new();
    let mut seen_buildings = BTreeSet::new();
    let mut plans = Vec::new();
    type Rank = (bool, bool, bool, bool, u32, Point);
    let mut best: Option<(Rank, Visit, ShopVisit)> = None;
    for radius in [5, 13] {
        plans.extend(
            (-radius..=radius)
                .flat_map(|y| {
                    (-radius..=radius).map(move |x| ChunkCoord::new(center.x + x, center.y + y))
                })
                .filter(|&coord| seen_chunks.insert(coord))
                .flat_map(|coord| world.buildings_in_chunk(coord))
                .filter(|plan| {
                    (plan.kind == BuildingKind::Shop || plan.storefront.is_some())
                        && seen_buildings.insert(plan.id)
                }),
        );
        for plan in plans.iter().filter(|plan| plan.kind == BuildingKind::Shop) {
            let Some(access) = world
                .shop_access_at(plan.id)
                .filter(|access| access.kind == kind)
            else {
                continue;
            };
            let Some((visit, mut proof)) = select(world, plan, access) else {
                continue;
            };
            let approach = *proof.access.resident_approach.last()?;
            let resident = proof.access.resident_entrance;
            let face_camera = approach.x > resident.x || approach.y > resident.y;
            let front_camera = visit.start.y > proof.access.shop_entrance.y;
            proof.nearby_shops = plans
                .iter()
                .filter(|other| other.id != plan.id && manhattan(other.id, plan.id) <= 40)
                .map(|other| other.id)
                .collect();
            proof.nearby_shops.sort_unstable();
            let rank = (
                !face_camera,
                !front_camera,
                proof.nearby_shops.is_empty(),
                visit.footprint_chunks < 2,
                manhattan(visit.start, world.spawn()),
                visit.id,
            );
            if best.as_ref().is_none_or(|(previous, ..)| rank < *previous) {
                best = Some((rank, visit, proof));
            }
        }
        if best
            .as_ref()
            .is_some_and(|(rank, ..)| !rank.0 && !rank.1 && !rank.2 && !rank.3)
        {
            break;
        }
    }
    best.map(|(_, visit, proof)| (visit, proof))
}

fn select(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    access: ShopAccess,
) -> Option<(Visit, ShopVisit)> {
    if world.atlas().sample(plan.id)?.land_use != LandUse::Urban || plan.id != access.shop_entrance
    {
        return None;
    }
    let structure = plan.resolved_storeys.as_deref()?;
    let stairs = *structure
        .stairs
        .iter()
        .find(|stairs| stairs.lower.level == 0)?;
    let grade = structure.floor(0)?;
    let upper = structure.floor(stairs.upper.level)?;
    let shop = access.shop_entrance;
    let stock = access.stockroom_door;
    let resident = access.resident_entrance;
    let exit = *access.resident_approach.first()?;
    let before_resident = *access.resident_approach.last()?;
    let start = [1, -1].into_iter().find_map(|direction| {
        (1..=8)
            .map(|distance| Point::new(shop.x, shop.y + distance * direction))
            .take_while(|&point| grade.cell(point).is_none() && world.tile(point).walkable())
            .find(|&point| world.tile(point).terrain == Terrain::Pavement)
    })?;
    if ![shop, stock, resident]
        .into_iter()
        .all(|door| grade.cell(door) == Some(FloorCellKind::Door))
        || world.tile(exit).terrain != Terrain::Pavement
        || manhattan(before_resident, resident) != 1
        || !access
            .resident_approach
            .windows(2)
            .all(|pair| manhattan(pair[0], pair[1]) == 1)
        || !access.resident_approach.iter().all(|&point| {
            grade.cell(point).is_none()
                && matches!(
                    world.tile(point).terrain,
                    Terrain::Pavement | Terrain::Grass
                )
                && world.tile(point).walkable()
        })
        || (access.kind == ShopAccessKind::SidePassage
            && (access.resident_approach.len() < 3 || resident.y == shop.y))
    {
        return None;
    }
    route_between(resident, stairs.lower.point, false, |point| {
        clear(grade, point, &[resident])
    })?;
    let mut commercial: Vec<_> = grade
        .cells
        .iter()
        .filter_map(|cell| {
            (cell.kind == FloorCellKind::Door && cell.point != resident && cell.point != stock)
                .then_some(cell.point)
        })
        .collect();
    let sales_floor = room_target(grade, RoomKind::Retail, shop, &commercial, Some(stock))?;
    let sales_path = route_between(shop, sales_floor, false, |point| {
        clear(grade, point, &commercial)
    })?;
    let stock_approach = route_between(sales_floor, stock, true, |point| {
        clear(grade, point, &commercial)
    })?;
    let mut used_commercial = BTreeSet::from([shop]);
    let mut opened_along = |path: VecDeque<Point>| {
        path.into_iter()
            .filter(|point| commercial.contains(point) && used_commercial.insert(*point))
            .collect()
    };
    let sales_doors = opened_along(sales_path);
    let stock_approach_doors = opened_along(stock_approach);
    commercial.push(stock);
    let stockroom = room_target(grade, RoomKind::Storage, sales_floor, &commercial, None)?;
    if route_between(sales_floor, stockroom, false, |point| {
        point != stock && clear(grade, point, &commercial)
    })
    .is_some()
        || route_between(stockroom, stairs.lower.point, false, |point| {
            point == resident || clear(grade, point, &commercial)
        })
        .is_some()
    {
        return None;
    }
    let dwelling = plan
        .dwellings
        .iter()
        .find(|unit| unit.entrance == access.dwelling_door)?;
    if dwelling.entrance.level != stairs.upper.level {
        return None;
    }
    route_between(stairs.upper.point, dwelling.entrance.point, true, |point| {
        clear(upper, point, &[])
    })?;
    let all_upper_doors: Vec<_> = upper
        .cells
        .iter()
        .filter_map(|cell| (cell.kind == FloorCellKind::Door).then_some(cell.point))
        .collect();
    let kitchen = room_target(
        upper,
        RoomKind::Kitchen,
        dwelling.entrance.point,
        &all_upper_doors,
        None,
    )?;
    let furnished_room = room_target(upper, RoomKind::Living, kitchen, &all_upper_doors, None)?;
    if ![kitchen, furnished_room]
        .into_iter()
        .all(|point| dwelling.cells.contains(&point))
    {
        return None;
    }
    let route = |from, to| {
        route_between(from, to, false, |point| {
            clear(upper, point, &all_upper_doors)
        })
    };
    let mut used_doors = BTreeSet::from([dwelling.entrance.point]);
    let mut doors_on_route = |from, to| {
        Some(
            route(from, to)?
                .into_iter()
                .filter_map(|point| {
                    (all_upper_doors.contains(&point) && used_doors.insert(point)).then_some(
                        StoreyPosition {
                            point,
                            level: upper.level,
                        },
                    )
                })
                .collect(),
        )
    };
    let kitchen_doors = doors_on_route(dwelling.entrance.point, kitchen)?;
    let living_doors = doors_on_route(kitchen, furnished_room)?;
    let (center, chunks) = visit_footprint(plan);
    let visit = Visit {
        id: plan.id,
        center,
        start,
        entry: resident,
        exit,
        stairs,
        unit: dwelling.entrance,
        furnished_room,
        neighbors: Vec::new(),
        footprint_chunks: chunks.len(),
        floor_count: structure.above_ground_floors(),
        dwellings: plan.dwellings.len(),
        private_cells: dwelling.cells.len(),
        retail: Some(RetailVisit {
            entrance: shop,
            stockroom,
            stock_doors: vec![stock],
            interior: grade.cells.iter().map(|cell| cell.point).collect(),
            stacked: None,
        }),
        infill: None,
        detached: None,
    };
    let proof = ShopVisit {
        access,
        sales_floor,
        sales_doors,
        stock_approach_doors,
        kitchen: StoreyPosition {
            point: kitchen,
            level: upper.level,
        },
        kitchen_doors,
        living_doors,
        nearby_shops: Vec::new(),
        grade_walk: Vec::new(),
        round_trip_save: false,
    };
    Some((visit, proof))
}

fn room_target(
    floor: &FloorPlan,
    room: RoomKind,
    from: Point,
    open: &[Point],
    next_door: Option<Point>,
) -> Option<Point> {
    let mut targets: Vec<_> = floor
        .cells
        .iter()
        .filter_map(|cell| {
            let point = cell.point;
            (cell.kind == FloorCellKind::Room(room) && clear(floor, point, open)).then_some(point)
        })
        .collect();
    targets.sort_unstable_by_key(|&point| {
        let furnishing = floor
            .props
            .iter()
            .filter(|prop| floor.cell(prop.point) == Some(FloorCellKind::Room(room)))
            .map(|prop| manhattan(prop.point, point))
            .min();
        (
            furnishing.unwrap_or(u32::MAX),
            manhattan(from, point),
            point,
        )
    });
    targets.into_iter().find(|&point| {
        route_between(from, point, false, |at| clear(floor, at, open)).is_some()
            && next_door.is_none_or(|door| {
                route_between(point, door, true, |at| clear(floor, at, open)).is_some()
            })
    })
}

impl ShopVisit {
    pub(super) fn script(&self, visit: &Visit) -> VecDeque<Stage> {
        use Stage::{
            CheckPrivacy, CheckRetail, CheckStackedLobby, CheckStackedStockDoor, ObserveRoom, Open,
            SaveReload, ShopFrame, Shot, Stair,
        };

        let retail = at_ground(self.access.shop_entrance);
        let sale = at_ground(self.sales_floor);
        let stock = at_ground(self.access.stockroom_door);
        let resident = at_ground(self.access.resident_entrance);
        let living = StoreyPosition {
            point: visit.furnished_room,
            level: visit.unit.level,
        };
        let stockroom = at_ground(
            visit
                .retail
                .as_ref()
                .expect("fitted shop has a stockroom")
                .stockroom,
        );
        let mut stages = VecDeque::from([
            ShopFrame(View::Frontage),
            Shot(CAPTURES[0]),
            walk(retail, true),
            Open(retail),
        ]);
        for &door in &self.sales_doors {
            stages.extend([walk(at_ground(door), true), Open(at_ground(door))]);
        }
        stages.extend([
            walk(sale, false),
            ObserveRoom {
                at: sale,
                kind: RoomKind::Retail,
            },
            ShopFrame(View::Sales),
            Shot(CAPTURES[1]),
        ]);
        for &door in &self.stock_approach_doors {
            stages.extend([walk(at_ground(door), true), Open(at_ground(door))]);
        }
        stages.extend([
            walk(stock, true),
            CheckStackedStockDoor,
            Open(stock),
            walk(stockroom, false),
            ObserveRoom {
                at: stockroom,
                kind: RoomKind::Storage,
            },
            CheckRetail,
            ShopFrame(View::Stockroom),
            Shot(CAPTURES[2]),
            walk(at_ground(visit.start), false),
        ]);
        stages.extend(
            self.access
                .resident_approach
                .iter()
                .map(|&point| walk(at_ground(point), false)),
        );
        stages.extend([
            ShopFrame(View::Approach),
            Shot(CAPTURES[3]),
            Open(resident),
            walk(visit.stairs.lower, false),
            CheckStackedLobby,
            ShopFrame(View::Stair),
            Shot(CAPTURES[4]),
            Stair(true),
            walk(visit.unit, true),
            CheckPrivacy,
            Open(visit.unit),
        ]);
        for (target, room, doors) in [
            (
                self.kitchen,
                RoomKind::Kitchen,
                self.kitchen_doors.as_slice(),
            ),
            (living, RoomKind::Living, self.living_doors.as_slice()),
        ] {
            for &door in doors {
                stages.extend([walk(door, true), Open(door)]);
            }
            stages.extend([
                walk(target, false),
                ObserveRoom {
                    at: target,
                    kind: room,
                },
            ]);
        }
        stages.extend([
            SaveReload,
            ShopFrame(View::Dwelling),
            Shot(CAPTURES[5]),
            walk(visit.stairs.upper, false),
            Stair(false),
            walk(resident, false),
        ]);
        stages.extend(
            self.access
                .resident_approach
                .iter()
                .rev()
                .map(|&point| walk(at_ground(point), false)),
        );
        stages.extend([ShopFrame(View::Return), Shot(CAPTURES[6])]);
        stages
    }

    pub(super) fn frame(&self, expedition: &mut Expedition, visit: &Visit, view: View) {
        let side = self.access.kind == ShopAccessKind::SidePassage;
        let walk_point = ground(expedition.world.player());
        let (focus, zoom, caption) = match view {
            View::Frontage => (
                visit.center.lerp(ground(visit.start), 0.53),
                1.46,
                "Enter the shop from the public sidewalk.",
            ),
            View::Sales => (
                walk_point.lerp(ground(self.access.shop_entrance), 0.31),
                0.91,
                "The sales floor faces the street. The stockroom is still closed.",
            ),
            View::Stockroom => (
                visit.center.lerp(walk_point, 0.10),
                1.04,
                "An independent door secures the stockroom behind the sales floor.",
            ),
            View::Approach => (
                ground(self.access.resident_entrance).lerp(ground(visit.exit), 0.38),
                0.90,
                if side {
                    "The side passage reaches the private stair door."
                } else {
                    "A separate front door leads directly to the private stair."
                },
            ),
            View::Stair => (
                ground(visit.stairs.lower.point).lerp(visit.center, 0.45),
                0.96,
                "The stair is separate from both the shop and its stockroom.",
            ),
            View::Dwelling => (
                visit.center.lerp(walk_point, 0.09),
                1.07,
                "The save restored the upstairs dwelling and the doors opened on the way.",
            ),
            View::Return => (
                visit.center.lerp(ground(visit.exit), 0.67),
                1.39,
                if side {
                    "Back on the public sidewalk by the same side passage."
                } else {
                    "Back on the public sidewalk by the front stair entrance."
                },
            ),
        };
        expedition.zoom = zoom;
        expedition.camera_focus = Some(focus + Vec3::Y * explorer_elevation(&expedition.world));
        expedition.status = caption.into();
    }

    pub(super) fn record_walk(&mut self, current: StoreyPosition, path: &VecDeque<Point>) {
        if current.level == 0 {
            if self.grade_walk.last() != Some(&current.point) {
                self.grade_walk.push(current.point);
            }
            self.grade_walk.extend(path.iter().copied());
        }
    }

    pub(super) fn verify_reload(
        &mut self,
        world: &Sandbox,
        before: &str,
    ) -> Result<(), &'static str> {
        self.round_trip_save = world.to_json().is_ok_and(|after| after == before);
        if !self.round_trip_save {
            return Err("the shop checkpoint changed bytes after reload");
        }
        Ok(())
    }

    pub(super) fn report(
        &self,
        expedition: &Expedition,
        demo: &HousingDemo,
    ) -> Result<Value, &'static str> {
        let route = &self.access.resident_approach;
        let steps: Vec<_> = route
            .iter()
            .copied()
            .chain([self.access.resident_entrance])
            .collect();
        let reverse: Vec<_> = steps.iter().rev().copied().collect();
        let crossed = |path: &[Point]| self.grade_walk.windows(path.len()).any(|walk| walk == path);
        if !crossed(&steps)
            || !crossed(&reverse)
            || !self.round_trip_save
            || !demo.checked_stacked_stock
            || !demo.checked_stacked_lobby
            || demo.visited_rooms.len() != 4
            || expedition.world.active_interior().is_some()
            || expedition.world.tile(demo.visit.exit).terrain != Terrain::Pavement
        {
            return Err(
                "the fitted shop did not complete the sidewalk, stockroom, and dwelling round trip",
            );
        }
        Ok(json!({
            "variant": format!("{:?}", self.access.kind),
            "retailEntrance": self.access.shop_entrance,
            "residentEntrance": self.access.resident_entrance,
            "residentSidewalkApproach": route,
            "residentApproachMetres": route.len(),
            "sameApproachWalkedBothWays": true,
            "stockroomDoor": self.access.stockroom_door,
            "stockroomDoorBlockedBeforeOpening": demo.checked_stacked_stock,
            "groundUsesSeparateWithBothEntrancesOpen": demo.checked_stacked_lobby,
            "dwellingCheckpointByteStable": self.round_trip_save,
            "nearbyRetailBuildingsWithin40Metres": self.nearby_shops,
            "goods": format!("{:?}", super::super::assembly_view::ShopGoods::at(expedition.world.seed(), demo.visit.id)),
            "roomsVisited": demo.visited_rooms,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_playable_front_and_side_shop_approaches() {
        for seed in [42, 731] {
            let world = RegionalWorld::with_version(seed, SHOP_ACCESS_REGION_GENERATOR_VERSION)
                .expect("shop access region");
            for kind in [ShopAccessKind::FrontLobby, ShopAccessKind::SidePassage] {
                let (visit, tour) = choose(&world, kind)
                    .unwrap_or_else(|| panic!("missing {kind:?} shop tour on seed {seed}"));
                assert_ne!(visit.start, visit.entry);
                assert_eq!(tour.access.kind, kind);
                assert_eq!(world.tile(visit.exit).terrain, Terrain::Pavement);
                assert_eq!(tour.access.resident_approach.first(), Some(&visit.exit));
                assert_eq!(tour.kitchen.level, visit.unit.level);
                assert!(visit.retail.is_some());
            }
        }
    }
}
