use super::{
    HousingScene, RetailVisit, Visit, clear, manhattan, route_between, select_visit,
    visit_footprint,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, PropRole, RoomKind, Terrain,
    region::{LandUse, SettlementKind},
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorPlan, StairFlight},
};

pub(super) const CAPTURES: [&str; 5] = [
    "01-stacked-retail-frontage.png",
    "02-stacked-retail-stockroom.png",
    "03-stacked-residential-lobby.png",
    "04-stacked-restored-dwelling.png",
    "05-stacked-returned-to-sidewalk.png",
];
const RETAIL_STACK_VERSION: u32 = 10;
const STOREFRONT_CONTEXT_METRES: u32 = 36;

pub(super) struct StackVisit {
    pub(super) sales_floor: Point,
    pub(super) stock_door: Point,
    pub(super) lobby_sidewalk: Point,
    pub(super) context: Value,
}

pub(super) fn choose(world: &RegionalWorld) -> Option<Visit> {
    if world.version() < RETAIL_STACK_VERSION {
        return None;
    }
    let center = world.spawn().chunk();
    let mut chunks = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut plans = Vec::new();
    let mut tried = BTreeSet::new();
    let mut fallback = None;
    for radius in [5, 13] {
        for y in center.y - radius..=center.y + radius {
            for x in center.x - radius..=center.x + radius {
                let coord = ChunkCoord::new(x, y);
                if chunks.insert(coord) {
                    plans.extend(world.buildings_in_chunk(coord).into_iter().filter(|plan| {
                        (plan.storefront.is_some() || plan.kind == BuildingKind::Shop)
                            && seen.insert(plan.id)
                    }));
                }
            }
        }
        let mut candidates: Vec<_> = plans
            .iter()
            .filter(|plan| plan.storefront.is_some() && !tried.contains(&plan.id))
            .map(|plan| {
                let adjacent = neighbors(plan, &plans);
                let front_toward_camera = !plan
                    .tiles
                    .contains(&Point::new(plan.door.x, plan.door.y + 1));
                let seam = plan
                    .tiles
                    .iter()
                    .any(|point| point.chunk() != plan.door.chunk());
                let rank = (
                    !seam,
                    !front_toward_camera,
                    adjacent.is_empty(),
                    manhattan(plan.door, world.spawn()),
                    plan.id,
                );
                (rank, plan, adjacent)
            })
            .collect();
        candidates.sort_unstable_by_key(|(rank, _, _)| *rank);
        for (mut rank, plan, _) in candidates {
            tried.insert(plan.id);
            let Some(mut visit) = select_visit(world, plan, HousingScene::RetailStack) else {
                continue;
            };
            let Some(verified) = verified_chunks(world, plan) else {
                continue;
            };
            let adjacent = storefront_context(world, plan);
            rank.2 = adjacent.is_empty();
            let start = visit.start;
            let stack = visit.retail.as_mut()?.stacked.as_mut()?;
            stack.context["verifiedFootprintChunks"] = json!(verified);
            stack.context["nearbyStorefrontCount"] = json!(adjacent.len());
            stack.context["nearbyStorefronts"] = json!(adjacent);
            stack.context["nearestRoadManhattanMetres"] = json!(nearest_road(world, start));
            if !rank.0 && !rank.1 && !rank.2 {
                return Some(visit);
            }
            if fallback.as_ref().is_none_or(|(earlier, _)| rank < *earlier) {
                fallback = Some((rank, visit));
            }
        }
    }
    fallback.map(|(_, visit)| visit)
}

pub(super) fn select(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    stair: StairFlight,
) -> Option<(Point, Point, Option<RetailVisit>)> {
    let storefront = plan.storefront.as_ref()?;
    let sample = world.atlas().sample(plan.door)?;
    let settlement = sample.settlement?;
    let retail_entrance = storefront.entrance;
    let stock_door = storefront.stockroom_door;
    if plan.kind != BuildingKind::Apartment
        || sample.land_use != LandUse::Urban
        || settlement.kind != SettlementKind::Metro
        || sample.water
        || retail_entrance == plan.door
        || retail_entrance.y != plan.door.y
        || [retail_entrance, plan.door, stock_door]
            .into_iter()
            .any(|point| floor.cell(point) != Some(FloorCellKind::Door))
    {
        return None;
    }
    let start = sidewalk(world, retail_entrance)?;
    let lobby_sidewalk = sidewalk(world, plan.door)?;
    if start.y != lobby_sidewalk.y
        || !(start.x.min(lobby_sidewalk.x)..=start.x.max(lobby_sidewalk.x))
            .all(|x| world.tile(Point::new(x, start.y)).terrain == Terrain::Pavement)
    {
        return None;
    }
    route_between(plan.door, stair.lower.point, false, |point| {
        clear(floor, point, &[])
    })?;
    let sales_floor = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Room(RoomKind::Retail) && clear(floor, cell.point, &[])
        })
        .map(|cell| cell.point)
        .filter(|&point| {
            route_between(retail_entrance, point, false, |p| clear(floor, p, &[])).is_some()
                && route_between(point, stock_door, true, |p| clear(floor, p, &[])).is_some()
        })
        .min_by_key(|&point| (manhattan(point, stock_door), point))?;
    let stockroom = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Room(RoomKind::Storage) && clear(floor, cell.point, &[])
        })
        .map(|cell| cell.point)
        .filter(|&target| {
            route_between(sales_floor, target, false, |point| clear(floor, point, &[])).is_none()
                && route_between(sales_floor, target, false, |point| {
                    clear(floor, point, &[stock_door])
                })
                .is_some_and(|path| path.contains(&stock_door))
                && separated_interior(floor, target, stair.lower.point)
        })
        .min_by_key(|&target| {
            let shelf = floor
                .props
                .iter()
                .filter(|prop| {
                    prop.role == PropRole::Shelf
                        && floor.cell(prop.point) == Some(FloorCellKind::Room(RoomKind::Storage))
                })
                .map(|prop| manhattan(prop.point, target))
                .min()
                .unwrap_or(u32::MAX);
            (shelf, manhattan(stock_door, target), target)
        })?;
    let context = json!({
        "settlement": settlement.id,
        "landUse": "Urban",
        "commercialEntrance": retail_entrance,
        "residentialEntrance": plan.door,
        "commercialSidewalk": start,
        "residentialSidewalk": lobby_sidewalk,
        "sidewalkDistanceMetres": manhattan(start, lobby_sidewalk),
        "stockroomDoor": stock_door,
        "frontageMinX": storefront.frontage_min_x,
        "frontageMaxX": storefront.frontage_max_x,
        "retailRoomTiles": floor.cells.iter().filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Retail)).count(),
        "storageRoomTiles": floor.cells.iter().filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Storage)).count(),
        "nearbyStorefrontRadiusManhattanMetres": STOREFRONT_CONTEXT_METRES,
    });
    Some((
        start,
        plan.door,
        Some(RetailVisit {
            entrance: retail_entrance,
            stockroom,
            stock_doors: vec![stock_door],
            interior: floor.cells.iter().map(|cell| cell.point).collect(),
            stacked: Some(StackVisit {
                sales_floor,
                stock_door,
                lobby_sidewalk,
                context,
            }),
        }),
    ))
}

fn separated_interior(floor: &FloorPlan, shop: Point, lobby: Point) -> bool {
    route_between(shop, lobby, false, |point| {
        floor.cell(point).is_some_and(FloorCellKind::walkable)
    })
    .is_none()
}

fn sidewalk(world: &RegionalWorld, door: Point) -> Option<Point> {
    [-1, 1].into_iter().find_map(|dy| {
        (1..=8)
            .map(|distance| {
                let point = Point::new(door.x, door.y + distance * dy);
                (point, world.tile(point))
            })
            .take_while(|(_, tile)| tile.terrain != Terrain::Floor && tile.walkable())
            .find_map(|(point, tile)| (tile.terrain == Terrain::Pavement).then_some(point))
    })
}

fn neighbors(plan: &BuildingPlan, plans: &[BuildingPlan]) -> Vec<Value> {
    let mut neighbors: Vec<_> = plans
        .iter()
        .filter_map(|other| {
            if plan.id == other.id {
                return None;
            }
            let entrance = other
                .storefront
                .as_ref()
                .map_or(other.door, |store| store.entrance);
            let distance = manhattan(plan.door, entrance);
            (distance <= STOREFRONT_CONTEXT_METRES && plan.door.y.abs_diff(entrance.y) <= 14)
                .then_some((distance, other.id, entrance, other.storefront.is_some()))
        })
        .collect();
    neighbors.sort_unstable();
    neighbors.into_iter().map(|(distance, id, entrance, stacked)| {
        json!({"building": id, "entrance": entrance, "distanceManhattanMetres": distance, "stacked": stacked})
    }).collect()
}

fn storefront_context(world: &RegionalWorld, plan: &BuildingPlan) -> Vec<Value> {
    let radius = STOREFRONT_CONTEXT_METRES as i32;
    let min = Point::new(plan.door.x - radius, plan.door.y - 14).chunk();
    let max = Point::new(plan.door.x + radius, plan.door.y + 14).chunk();
    let mut seen = BTreeSet::new();
    let plans = (min.y..=max.y)
        .flat_map(|y| (min.x..=max.x).map(move |x| ChunkCoord::new(x, y)))
        .flat_map(|coord| world.buildings_in_chunk(coord))
        .filter(|neighbor| {
            (neighbor.storefront.is_some() || neighbor.kind == BuildingKind::Shop)
                && seen.insert(neighbor.id)
        })
        .collect::<Vec<_>>();
    neighbors(plan, &plans)
}

fn verified_chunks(world: &RegionalWorld, plan: &BuildingPlan) -> Option<BTreeSet<ChunkCoord>> {
    let (_, chunks) = visit_footprint(plan);
    chunks
        .iter()
        .all(|&coord| {
            let chunk = world.chunk(coord);
            world
                .buildings_in_chunk(coord)
                .iter()
                .any(|candidate| candidate == plan)
                && plan
                    .tiles
                    .iter()
                    .filter(|p| p.chunk() == coord)
                    .all(|&point| chunk.tile(point) == Some(world.tile(point)))
        })
        .then_some(chunks)
}

fn nearest_road(world: &RegionalWorld, sidewalk: Point) -> Option<u32> {
    (1_i32..=12)
        .find(|&distance| {
            (-distance..=distance).any(|dx| {
                let dy = distance - dx.abs();
                [-dy, dy].into_iter().any(|dy| {
                    world
                        .tile(Point::new(sidewalk.x + dx, sidewalk.y + dy))
                        .terrain
                        == Terrain::Road
                })
            })
        })
        .map(i32::unsigned_abs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    #[test]
    fn an_interior_portal_can_break_stacked_use_separation() {
        let at = |x| Point::new(x, -1);
        let mut floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells: (0..=6)
                .map(|x| FloorCell {
                    point: at(x),
                    kind: match x {
                        0 | 6 => FloorCellKind::Door,
                        1 | 2 => FloorCellKind::Room(RoomKind::Storage),
                        3 => FloorCellKind::Wall,
                        _ => FloorCellKind::Room(RoomKind::Circulation),
                    },
                })
                .collect(),
            props: Vec::new(),
        };
        assert!(separated_interior(&floor, at(1), at(5)));
        floor.cells[3].kind = FloorCellKind::Door;
        assert!(!separated_interior(&floor, at(1), at(5)));
    }
}
