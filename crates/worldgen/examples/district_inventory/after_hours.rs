//! Independently replay paired storefronts from road-backed pavement across realized floors.

use super::{Tier, geometry, shops, street_grid::StreetBlock};
use std::{
    collections::{HashMap, VecDeque},
    error::Error,
    io::{self, Write},
};
use worldgen::{
    BuildingPlan, Feature, Point, RoomKind, Terrain, Tile,
    regional::{
        AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, HALL_HOTEL_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{BuildingStoreys, FloorCellKind, RoomNodeKind, StoreyPosition},
};

const HEADER: &str = concat!(
    "row,seed,version,tier,window_x,window_y,door_x,door_y,units,access,candidate,facing,facade,depth,",
    "curbs,grade_sales_doors,bedrooms,bedroom_doors,open_beds,open_thresholds,closed_beds,closed_thresholds,",
    "removed_beds,removed_thresholds,no_grade_doors_beds,private_closed_beds,no_stairs_beds,flights,",
    "lower_walk,upper_gallery_area,upper_gallery_width,upper_gallery_depth,landing_to_unit_door,",
    "stair_vs_frontage,opening_treads,legal_run,stock_reached_after_its_door_closes,partition,portal_graph,",
    "grade_partition,upper_partition,upper_first_room,retail_cells,storage_cells,",
    "clear_upper_columns_above_foot_and_treads,strict_indoor_beds,strict_exterior_beds,",
    "curb_to_shop_door,exterior_shop_threshold_to_foot,exterior_curb_to_foot,foot_depth_from_front,",
    "road_to_foot_manhattan,road_to_foot_walk,road_to_shop_outside_walk"
);
const STREET_HEADER: &str = concat!(
    "block_open_beds,block_open_thresholds,block_closed_beds,block_closed_thresholds,block_removed_beds,",
    "block_removed_thresholds,block_strict_beds,block_strict_thresholds,block_private_closed_beds,",
    "block_no_stairs_beds,block_grade_closed_beds,block_stock_bypass,block_curb_no_road_open_beds,block_curb_no_road_strict_beds,",
    "resident_path_road_cells,resident_path_opposite_bank_crossings,block_road_direct,block_road_walk,block_road_sales,",
    "block_sales_walk,block_sales_road_free,block_front_walk,block_back_walk,block_left_walk,block_right_walk,",
    "block_interior_road_walk,block_nearest_sides,block_nearest_road_x,block_nearest_road_y,",
    "block_sales_x,block_sales_y,block_signed_depth,block_road_path_through_sales,block_sales_walk_on_road"
);
const UNREACHED: u16 = u16::MAX;
const SALES: u8 = 1;
const SALES_DOOR: u8 = 2;
const GRADE_DOOR: u8 = 4;
const FLAT_DOOR: u8 = 8;
const BED: u8 = 16;
const GRADE: u8 = 32;
const STOCK_DOOR: u8 = 64;
const STORAGE: u8 = 128;

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x - 1, p.y),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y - 1),
        Point::new(p.x, p.y + 1),
    ]
}

struct RegionCells<'a> {
    world: &'a RegionalWorld,
    tiles: HashMap<Point, Tile>,
    owners: HashMap<Point, Option<Point>>,
}

impl RegionCells<'_> {
    fn tile(&mut self, p: Point) -> Tile {
        *self.tiles.entry(p).or_insert_with(|| self.world.tile(p))
    }

    fn owner(&mut self, p: Point) -> Option<Point> {
        *self
            .owners
            .entry(p)
            .or_insert_with(|| self.world.building_id_at(p))
    }
}

#[derive(Default)]
struct Graph {
    index: HashMap<StoreyPosition, usize>,
    positions: Vec<StoreyPosition>,
    flags: Vec<u8>,
    paths: Vec<Vec<usize>>,
    climbs: Vec<Vec<usize>>,
    curbs: Vec<usize>,
}

impl Graph {
    fn add(&mut self, pos: StoreyPosition, flags: u8) -> usize {
        let i = self.positions.len();
        self.index.insert(pos, i);
        self.positions.push(pos);
        self.flags.push(flags);
        self.paths.push(Vec::new());
        self.climbs.push(Vec::new());
        i
    }

    fn walk(&self, origins: &[usize], excluded: u8, stairs: bool) -> Vec<u16> {
        let mut distance = vec![UNREACHED; self.flags.len()];
        let mut queue = VecDeque::new();
        for &i in origins {
            if self.flags[i] & excluded == 0 {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let climbs = if stairs {
                self.climbs[i].as_slice()
            } else {
                &[]
            };
            for &j in self.paths[i].iter().chain(climbs) {
                if distance[j] == UNREACHED && self.flags[j] & excluded == 0 {
                    distance[j] = distance[i] + 1;
                    queue.push_back(j);
                }
            }
        }
        distance
    }

    fn distance(&self, distances: &[u16], pos: StoreyPosition) -> Option<u16> {
        self.index
            .get(&pos)
            .map(|&i| distances[i])
            .filter(|&d| d != UNREACHED)
    }
}

fn bounds(plan: &BuildingPlan) -> (Point, Point) {
    let mut lo = plan.door;
    let mut hi = plan.door;
    for p in &plan.tiles {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
    }
    (lo, hi)
}

fn graph(
    map: &mut RegionCells<'_>,
    plan: &BuildingPlan,
    layout: &BuildingStoreys,
    stock_door: Point,
) -> Graph {
    let mut graph = Graph::default();
    let flat = plan.dwellings[0].entrance;
    for floor in &layout.floors {
        // These historical shop plans express partitions with whole cells.
        assert!(
            floor.edges.is_empty(),
            "edge-based shop needs an edge-aware survey"
        );
        for cell in &floor.cells {
            if !cell.kind.walkable() || floor.props.iter().any(|prop| prop.point == cell.point) {
                continue;
            }
            let pos = at(cell.point, floor.level);
            let mut flags = 0;
            if floor.level == 0 {
                let tile = map.tile(cell.point);
                assert_eq!(
                    tile.feature == Some(Feature::Door),
                    cell.kind == FloorCellKind::Door,
                    "streamed doorway differs from the realized floor at {pos:?}"
                );
                if !(tile.walkable() || tile.feature == Some(Feature::Door)) {
                    continue;
                }
                flags |= GRADE;
                if cell.kind == FloorCellKind::Room(RoomKind::Retail) {
                    flags |= SALES;
                }
                if cell.kind == FloorCellKind::Room(RoomKind::Storage) {
                    flags |= STORAGE;
                }
                if cell.kind == FloorCellKind::Door {
                    flags |= GRADE_DOOR;
                    if neighbors(cell.point)
                        .iter()
                        .any(|&p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail)))
                    {
                        flags |= SALES_DOOR;
                    }
                }
                if cell.point == stock_door {
                    flags |= STOCK_DOOR;
                }
            }
            if pos == flat {
                flags |= FLAT_DOOR;
            }
            if floor.level > 0 && cell.kind == FloorCellKind::Room(RoomKind::Rest) {
                flags |= BED;
            }
            graph.add(pos, flags);
        }
    }
    let floor = layout.floor(0).unwrap();
    let (lo, hi) = bounds(plan);
    let facing = if plan.door.y == lo.y { 1 } else { -1 };
    // The complete shop and a two-tile exterior ring, with 16 m in front
    // to look for the curb. Disallow every other owned building in this strip.
    for y in lo.y - if facing == 1 { 16 } else { 2 }..=hi.y + if facing == -1 { 16 } else { 2 } {
        for x in lo.x - 2..=hi.x + 2 {
            let p = Point::new(x, y);
            if floor.cell(p).is_some() {
                continue;
            }
            let tile = map.tile(p);
            if !tile.walkable() || map.owner(p).is_some() {
                continue;
            }
            let i = graph.add(at(p, 0), GRADE);
            if tile.terrain == Terrain::Pavement
                && neighbors(p).iter().any(|&q| {
                    let road = map.tile(q);
                    road.walkable() && matches!(road.terrain, Terrain::Road | Terrain::Bridge)
                })
            {
                graph.curbs.push(i);
            }
        }
    }
    for (i, pos) in graph.positions.iter().enumerate() {
        for q in neighbors(pos.point) {
            if let Some(&j) = graph.index.get(&at(q, pos.level)) {
                graph.paths[i].push(j);
            }
        }
    }
    for f in &layout.stairs {
        if let (Some(&a), Some(&b)) = (graph.index.get(&f.lower), graph.index.get(&f.upper)) {
            graph.climbs[a].push(b);
            graph.climbs[b].push(a);
        }
    }
    graph
}

struct BedroomTargets {
    rooms: Vec<Vec<usize>>,
    doors: Vec<usize>,
}

impl BedroomTargets {
    fn measure(&self, graph: &Graph, excluded: u8, stairs: bool) -> (usize, usize) {
        let open = graph.walk(&graph.curbs, excluded, stairs);
        let approach = graph.walk(&graph.curbs, excluded | BED, stairs);
        let bedrooms = self
            .rooms
            .iter()
            .filter(|room| room.iter().any(|&i| open[i] != UNREACHED))
            .count();
        let thresholds = self
            .doors
            .iter()
            .filter(|&&i| approach[i] != UNREACHED)
            .count();
        (bedrooms, thresholds)
    }
}

fn targets(graph: &Graph, layout: &BuildingStoreys) -> BedroomTargets {
    let upper = layout.floor(1).unwrap();
    let topology = layout.room_topology();
    let rooms = topology
        .nodes()
        .iter()
        .filter(|n| n.anchor.level == 1 && n.kind == RoomNodeKind::Room(RoomKind::Rest))
        .map(|n| {
            n.cells
                .iter()
                .filter_map(|&p| graph.index.get(&at(p, 1)).copied())
                .collect()
        })
        .collect();
    let doors = upper
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Door)
        .filter_map(|c| graph.index.get(&at(c.point, 1)).copied())
        .filter(|&i| graph.paths[i].iter().any(|&j| graph.flags[j] & BED != 0))
        .collect();
    BedroomTargets { rooms, doors }
}

fn canonical_hash(cells: &[(u32, u32, u8)]) -> u128 {
    cells
        .iter()
        .flat_map(|&(x, y, role)| {
            x.to_le_bytes()
                .into_iter()
                .chain(y.to_le_bytes())
                .chain([role])
        })
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, b| {
            (hash ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_013b)
        })
}

fn record(
    map: &mut RegionCells<'_>,
    plan: &BuildingPlan,
    block: Option<&StreetBlock>,
) -> Vec<String> {
    let (lo, hi) = bounds(plan);
    let facing = if plan.door.y == lo.y { 1 } else { -1 };
    let access = map.world.shop_access_at(plan.id);
    let candidate = map
        .world
        .shop_after_hours_candidate_at(plan.id)
        .map(|kind| format!("{kind:?}"))
        .unwrap_or_default();
    let name = access
        .as_ref()
        .map_or(String::from("Unfitted"), |a| format!("{:?}", a.kind));
    let mut row = vec![
        plan.door.x.to_string(),
        plan.door.y.to_string(),
        plan.dwellings.len().to_string(),
        name,
        candidate,
        facing.to_string(),
        (hi.x - lo.x + 1).to_string(),
        (hi.y - lo.y + 1).to_string(),
    ];
    let Some(access) = access.filter(|_| !plan.dwellings.is_empty()) else {
        return row;
    };
    let layout = plan
        .resolved_storeys
        .as_deref()
        .expect("fitted shop floor plan");
    let [unit] = plan.dwellings.as_slice() else {
        panic!("unexpected stacked unit count")
    };
    let graph = graph(map, plan, layout, access.stockroom_door);
    let beds = targets(&graph, layout);
    let (open, thresholds) = beds.measure(&graph, 0, true);
    let (closed, shut_thresholds) = beds.measure(&graph, SALES_DOOR, true);
    let (removed, removed_thresholds) = beds.measure(&graph, SALES, true);
    let (outdoor, _) = beds.measure(&graph, GRADE_DOOR, true);
    let (private, _) = beds.measure(&graph, FLAT_DOOR, true);
    let (no_stairs, _) = beds.measure(&graph, 0, false);
    let lower_walk = graph.walk(&graph.curbs, 0, false);
    let ground = layout.floor(0).unwrap();
    let upper = layout.floor(1).unwrap();
    let [flight] = layout.stairs.as_slice() else {
        panic!("survey expects one fitted stair")
    };
    let top = graph
        .index
        .get(&flight.upper)
        .copied()
        .into_iter()
        .collect::<Vec<_>>();
    let gallery = graph.walk(&top, GRADE | FLAT_DOOR, false);
    let upper_walk = graph.walk(&top, GRADE, false);
    let gallery_cells: Vec<_> = graph
        .positions
        .iter()
        .zip(gallery)
        .filter(|(_, d)| *d != UNREACHED)
        .map(|(pos, _)| pos.point)
        .collect();
    let size = |coord: fn(&Point) -> i32| {
        let dims = gallery_cells.iter().map(coord);
        dims.clone()
            .max()
            .zip(dims.min())
            .map_or(0, |(max, min)| max - min + 1)
    };
    let open_treads = flight
        .treads
        .iter()
        .filter(|&&p| upper.cell(p) == Some(FloorCellKind::Opening))
        .count();
    let dx = (flight.upper.point.x - flight.lower.point.x).signum();
    let dy = (flight.upper.point.y - flight.lower.point.y).signum();
    let run = flight
        .treads
        .iter()
        .copied()
        .chain([flight.upper.point])
        .enumerate()
        .all(|(n, p)| {
            let k = n as i32 + 1;
            p == Point::new(flight.lower.point.x + dx * k, flight.lower.point.y + dy * k)
        })
        && dx.abs() + dy.abs() == 1
        && open_treads == 3;
    let stock = graph.walk(&graph.curbs, STOCK_DOOR, true);
    let open_columns = flight
        .treads
        .into_iter()
        .chain([flight.lower.point])
        .filter(|&p| matches!(upper.cell(p), None | Some(FloorCellKind::Opening)))
        .count();
    let from_outside = graph.walk(&graph.curbs, GRADE_DOOR | SALES | STORAGE, false);
    let shop_front = at(Point::new(plan.door.x, plan.door.y - facing), 0);
    let shop_step = graph
        .index
        .get(&shop_front)
        .copied()
        .into_iter()
        .collect::<Vec<_>>();
    let outside_from_shop = graph.walk(&shop_step, GRADE_DOOR | SALES | STORAGE, false);
    let roads = graph
        .positions
        .iter()
        .enumerate()
        .filter_map(|(i, pos)| {
            (pos.level == 0
                && matches!(map.tile(pos.point).terrain, Terrain::Road | Terrain::Bridge))
            .then_some(i)
        })
        .collect::<Vec<_>>();
    let road_walk = graph.walk(&roads, GRADE_DOOR | SALES | STORAGE, false);
    let nearest_road = roads
        .iter()
        .map(|&i| {
            let road = graph.positions[i].point;
            road.x.abs_diff(flight.lower.point.x) + road.y.abs_diff(flight.lower.point.y)
        })
        .min();
    let exterior = open_columns == 4 && graph.distance(&from_outside, flight.lower).is_some();
    let (strict, _) = beds.measure(&graph, SALES_DOOR | SALES | STORAGE, true);
    let sig = geometry::signatures(layout, &shops::entrances(layout), true);
    let mut first_room: Vec<_> = neighbors(unit.entrance.point)
        .into_iter()
        .filter(|p| unit.cells.contains(p))
        .filter_map(|p| match upper.cell(p) {
            Some(FloorCellKind::Room(room)) => Some(format!("{room:?}")),
            _ => None,
        })
        .collect();
    first_room.sort();
    first_room.dedup();
    let room_area = |room| {
        ground
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(room))
            .count()
    };
    row.extend(
        [
            graph.curbs.len(),
            graph.flags.iter().filter(|&&f| f & SALES_DOOR != 0).count(),
            beds.rooms.len(),
            beds.doors.len(),
            open,
            thresholds,
            closed,
            shut_thresholds,
            removed,
            removed_thresholds,
            outdoor,
            private,
            no_stairs,
            layout.stairs.len(),
        ]
        .map(|n| n.to_string()),
    );
    row.extend([
        graph
            .distance(&lower_walk, flight.lower)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        gallery_cells.len().to_string(),
        size(|p| p.x).to_string(),
        size(|p| p.y).to_string(),
        graph
            .distance(&upper_walk, unit.entrance)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        if dy == 0 {
            "along"
        } else if dy == facing {
            "away"
        } else {
            "toward"
        }
        .to_owned(),
        open_treads.to_string(),
        u8::from(run).to_string(),
        u8::from(graph.distance(&stock, at(plan.supply, 0)).is_some()).to_string(),
        format!("{:032x}", sig.partition),
        format!("{:032x}", sig.portal_graph),
        format!("{:032x}", canonical_hash(&ground.canonical_cells(true))),
        format!("{:032x}", canonical_hash(&upper.canonical_cells(true))),
        first_room.join("|"),
        room_area(RoomKind::Retail).to_string(),
        room_area(RoomKind::Storage).to_string(),
        open_columns.to_string(),
        (if exterior { 0 } else { strict }).to_string(),
        (if exterior { strict } else { 0 }).to_string(),
        graph
            .distance(&lower_walk, at(plan.door, 0))
            .map(|n| n.to_string())
            .unwrap_or_default(),
        graph
            .distance(&outside_from_shop, flight.lower)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        graph
            .distance(&from_outside, flight.lower)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        ((flight.lower.point.y - plan.door.y) * facing).to_string(),
        nearest_road.map(|n| n.to_string()).unwrap_or_default(),
        graph
            .distance(&road_walk, flight.lower)
            .map(|n| n.to_string())
            .unwrap_or_default(),
        graph
            .distance(&road_walk, shop_front)
            .map(|n| n.to_string())
            .unwrap_or_default(),
    ]);
    if let Some(block) = block {
        row.extend(street_observations(
            map,
            plan,
            &access,
            block,
            graph,
            &beds,
            open_columns,
        ));
    }
    row
}

fn street_observations(
    map: &mut RegionCells<'_>,
    plan: &BuildingPlan,
    access: &worldgen::regional::ShopAccess,
    block: &StreetBlock,
    graph: Graph,
    beds: &BedroomTargets,
    open_columns: usize,
) -> Vec<String> {
    let layout = plan.resolved_storeys.as_deref().expect("fitted storeys");
    let ground = layout.floor(0).expect("grade shop");
    let flight = &layout.stairs[0];
    let mut row = Vec::new();
    let mut full_graph = graph;
    full_graph.curbs = full_graph
        .positions
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            (p.level == 0 && ground.cell(p.point).is_none() && block.is_street_connected(p.point))
                .then_some(i)
        })
        .collect();
    for (excluded, stairs) in [
        (0, true),
        (SALES_DOOR, true),
        (SALES, true),
        (SALES_DOOR | SALES | STORAGE, true),
    ] {
        let (rooms, doors) = beds.measure(&full_graph, excluded, stairs);
        row.extend([rooms.to_string(), doors.to_string()]);
    }
    for (excluded, stairs) in [(FLAT_DOOR, true), (0, false), (GRADE_DOOR, true)] {
        row.push(beds.measure(&full_graph, excluded, stairs).0.to_string());
    }
    let stock = full_graph.walk(&full_graph.curbs, STOCK_DOOR, true);
    row.push(u8::from(full_graph.distance(&stock, at(plan.supply, 0)).is_some()).to_string());
    // Close every road cell as well as interiors on the exterior approach.
    // This determines whether the resident can start on any public curb
    // without stepping into the carriageway anywhere on the block.
    let road_cells: Vec<_> = full_graph
        .positions
        .iter()
        .map(|p| {
            p.level == 0 && matches!(map.tile(p.point).terrain, Terrain::Road | Terrain::Bridge)
        })
        .collect();
    for paths in &mut full_graph.paths {
        paths.retain(|&i| !road_cells[i]);
    }
    full_graph
        .curbs
        .retain(|&i| block.is_curb_connected_without_road(full_graph.positions[i].point));
    for closed in [0, SALES_DOOR | SALES | STORAGE] {
        row.push(beds.measure(&full_graph, closed, true).0.to_string());
    }
    let pedestrian_route = access
        .resident_approach
        .iter()
        .copied()
        .chain([access.resident_entrance])
        .collect::<Vec<_>>();
    let road: Vec<_> = pedestrian_route
        .iter()
        .map(|&p| matches!(map.tile(p).terrain, Terrain::Road | Terrain::Bridge))
        .collect();
    row.push(road.iter().filter(|&&r| r).count().to_string());
    // Both a non-road entry and exit are required, with the same step
    // direction at both banks. A route merely touching asphalt does not qualify.
    let mut crossings = 0;
    let mut entry = None;
    for (i, segment) in pedestrian_route.windows(2).enumerate() {
        let direction = (segment[1].x - segment[0].x, segment[1].y - segment[0].y);
        match (road[i], road[i + 1]) {
            (false, true) => entry = Some(direction),
            (true, false) => {
                crossings += usize::from(entry.take() == Some(direction));
            }
            _ => {}
        }
    }
    row.push(crossings.to_string());
    if open_columns == 4
        && let Some(w) = block.measure(ground, flight.lower.point)
    {
        let cost = |n: u16| {
            if n == UNREACHED {
                String::new()
            } else {
                n.to_string()
            }
        };
        row.extend(
            [
                w.direct,
                w.road_to_foot,
                w.road_to_sales,
                w.sales_to_foot,
                w.sales_to_foot_road_free,
                w.front,
                w.back,
                w.left,
                w.right,
                w.internal,
            ]
            .map(cost),
        );
        row.extend([
            w.nearest_sides,
            w.nearest_road.x.to_string(),
            w.nearest_road.y.to_string(),
            w.sales_door.x.to_string(),
            w.sales_door.y.to_string(),
            w.signed_depth.map(|n| n.to_string()).unwrap_or_default(),
        ]);
        row.push(
            u8::from(
                w.road_path
                    .iter()
                    .any(|&p| ground.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail))),
            )
            .to_string(),
        );
        row.push(
            w.sales_path
                .iter()
                .filter(|&&p| matches!(map.tile(p).terrain, Terrain::Road | Terrain::Bridge))
                .count()
                .to_string(),
        );
    } else {
        row.extend(std::iter::repeat_n(String::new(), 18));
    }
    row
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Comparison {
    AfterHours,
    Street,
    Transverse,
}

pub(super) fn run(
    seeds: &[u64],
    tiers: &[Tier],
    comparison: Comparison,
) -> Result<(), Box<dyn Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let transverse = comparison == Comparison::Transverse;
    let whole_block = comparison != Comparison::AfterHours;
    let (old_version, new_version) = if transverse {
        (
            worldgen::regional::REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
            worldgen::regional::TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
        )
    } else if whole_block {
        (
            AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION,
            worldgen::regional::REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
        )
    } else {
        (
            HALL_HOTEL_REGION_GENERATOR_VERSION,
            AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION,
        )
    };
    let mut header = if whole_block {
        format!("{HEADER},{STREET_HEADER}")
    } else {
        HEADER.to_owned()
    };
    if transverse {
        header.push_str(
            ",supply_x,supply_y,storeys,transverse_court,front_setback_m,front_forecourt_public,released_front_cells,court_floor_clear_cells,court_fixture_working_sides",
        );
    }
    writeln!(out, "{header}")?;
    let fields = header.split(',').count();
    for &seed in seeds {
        let old = RegionalWorld::with_version(seed, old_version).ok_or("old region version")?;
        let new = RegionalWorld::with_version(seed, new_version).ok_or("new region version")?;
        for &tier in tiers {
            for window in tier.windows(old.atlas()) {
                let originals = shops::shops_in_window(&old, window, transverse);
                let revisions = shops::shops_in_window(&new, window, transverse);
                assert!(
                    originals.keys().eq(revisions.keys()),
                    "changed shop addresses"
                );
                for (id, a) in &originals {
                    let b = &revisions[id];
                    assert_eq!(
                        (a.supply, a.storeys, a.dwellings.len()),
                        (b.supply, b.storeys, b.dwellings.len())
                    );
                }
                for (world, plans) in [(&old, &originals), (&new, &revisions)] {
                    let prefix = format!(
                        "{seed},{},{},{},{}",
                        world.version(),
                        tier.name(),
                        window.min().x,
                        window.min().y
                    );
                    writeln!(out, "window,{prefix}{}", ",".repeat(fields - 6))?;
                    let mut map = RegionCells {
                        world,
                        tiles: HashMap::new(),
                        owners: HashMap::new(),
                    };
                    let mut blocks = HashMap::new();
                    let mut chunks = HashMap::new();
                    for plan in plans.values() {
                        let block =
                            if whole_block && !plan.dwellings.is_empty() {
                                let (min, max) = world
                                    .shop_block_bounds_at(plan.id)
                                    .expect("fitted shop municipal block");
                                Some(&*blocks.entry((min, max)).or_insert_with(|| {
                                    StreetBlock::load(world, min, max, &mut chunks)
                                }))
                            } else {
                                None
                            };
                        let mut row = record(&mut map, plan, block);
                        let base_fields = fields - 6 - if transverse { 9 } else { 0 };
                        assert!(row.len() == 8 || row.len() == base_fields);
                        row.resize(base_fields, String::new());
                        if transverse {
                            let old_shop = &originals[&plan.supply];
                            let facing = if plan.door.y < plan.supply.y { 1 } else { -1 };
                            let setback = (plan.door.y - old_shop.door.y) * facing;
                            assert_eq!(plan.door.x, old_shop.door.x);
                            assert!(setback >= 0);
                            let clear = (0..setback).all(|i| {
                                let p = Point::new(plan.door.x, old_shop.door.y + facing * i);
                                map.owner(p).is_none()
                                    && map.tile(p).walkable()
                                    && !matches!(
                                        map.tile(p).terrain,
                                        Terrain::Road
                                            | Terrain::Floor
                                            | Terrain::Bridge
                                            | Terrain::Water
                                    )
                                    && !world.ground_detail_blocks_at(p)
                            });
                            assert!(
                                clear,
                                "obstructed released shop frontage in {:?} seed {seed}",
                                plan.id
                            );
                            let court = world
                                .shop_access_at(plan.id)
                                .is_some_and(|a| a.is_transverse_rear_court());
                            let mut released = 0;
                            let mut reachable = 0;
                            let mut working = 0;
                            if court {
                                let floors = plan.resolved_storeys.as_ref().unwrap();
                                let grade = floors.floor(0).unwrap();
                                for &p in &old_shop.tiles {
                                    if grade.cell(p).is_none() {
                                        assert!((p.y - plan.door.y) * facing < 0);
                                        assert!(
                                            map.owner(p).is_none()
                                                && map.tile(p).terrain != Terrain::Floor
                                        );
                                        released += 1;
                                    }
                                }
                                // Both independent entrances must jointly serve every actual
                                // empty cell and every working side after furniture placement.
                                let commercial = floors.reachable_cells(at(plan.door, 0), |_| true);
                                let domestic =
                                    floors.reachable_cells(floors.stairs[0].lower, |_| true);
                                assert!(
                                    commercial.is_disjoint(&domestic)
                                        && commercial.contains(&at(plan.supply, 0))
                                );
                                for floor in &floors.floors {
                                    for cell in &floor.cells {
                                        if cell.kind.walkable()
                                            && floor.props.iter().all(|p| p.point != cell.point)
                                        {
                                            let pos = at(cell.point, floor.level);
                                            assert!(
                                                commercial.contains(&pos)
                                                    || domestic.contains(&pos),
                                                "unreachable {pos:?} in {:?}",
                                                plan.id
                                            );
                                            reachable += 1;
                                        }
                                    }
                                    for prop in &floor.props {
                                        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                                            [prop.facing as usize];
                                        let pos = at(
                                            Point::new(prop.point.x + dx, prop.point.y + dy),
                                            floor.level,
                                        );
                                        assert!(
                                            commercial.contains(&pos) || domestic.contains(&pos),
                                            "blocked working side {prop:?} in {:?}",
                                            plan.id
                                        );
                                        working += 1;
                                    }
                                }
                            }
                            row.extend([
                                plan.supply.x.to_string(),
                                plan.supply.y.to_string(),
                                plan.storeys.to_string(),
                                u8::from(court).to_string(),
                                setback.to_string(),
                                u8::from(clear).to_string(),
                                released.to_string(),
                                reachable.to_string(),
                                working.to_string(),
                            ]);
                        }
                        writeln!(out, "shop,{prefix},{}", row.join(","))?;
                    }
                }
                out.flush()?;
            }
        }
    }
    Ok(())
}
