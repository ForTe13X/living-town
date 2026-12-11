//! Export the two realized floors and immediate street of any specified v33 shop flats.
//! Arguments are a world seed followed by one or more pairs of shop entrance coordinates.
//! Use --street-block VERSION before the seed to export the entire block, its normal grade
//! streets and the shortest outdoor walks to an exterior flight.
#[path = "district_inventory/street_grid.rs"]
#[allow(dead_code)]
mod street_grid;
use std::{
    collections::{HashMap, VecDeque},
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    BuildingKind, Point, RoomKind,
    regional::{AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

fn walked_upper(floor: &FloorPlan, landing: Point) -> Option<Vec<Point>> {
    let mut prev = HashMap::from([(landing, landing)]);
    let mut next = VecDeque::from([landing]);
    while let Some(p) = next.pop_front() {
        if floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Rest)) {
            let mut route = vec![p];
            while *route.last()? != landing {
                route.push(prev[route.last()?]);
            }
            route.reverse();
            return Some(route);
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if !prev.contains_key(&q)
                && floor.edge_between(p, q).is_none()
                && floor.cell(q).is_some_and(|c| c.walkable())
                && !floor.props.iter().any(|v| v.point == q)
            {
                prev.insert(q, p);
                next.push_back(q);
            }
        }
    }
    None
}

fn output(
    out: &mut impl Write,
    world: &RegionalWorld,
    seed: u64,
    entrance: Point,
    street: bool,
) -> Result<(), Box<dyn Error>> {
    let plan = world
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|b| b.kind == BuildingKind::Shop && b.door == entrance)
        .ok_or("no shop at entrance")?;
    let access = world
        .shop_access_at(entrance)
        .ok_or("shop lacks an upstairs access record")?;
    let floors = plan
        .resolved_storeys
        .as_deref()
        .ok_or("missing shop storeys")?;
    let (Some(lo_x), Some(hi_x), Some(lo_y), Some(hi_y)) = (
        plan.tiles.iter().map(|p| p.x).min(),
        plan.tiles.iter().map(|p| p.x).max(),
        plan.tiles.iter().map(|p| p.y).min(),
        plan.tiles.iter().map(|p| p.y).max(),
    ) else {
        return Err("empty shop".into());
    };
    let facing = if entrance.y == lo_y { 1 } else { -1 };
    let [flight] = floors.stairs.as_slice() else {
        return Err("expected one shop stair".into());
    };
    let upper = floors.floor(1).ok_or("missing upper floor")?;
    let open = floors.reachable_cells(flight.upper, |_| true);
    let private_closed = floors.reachable_cells(flight.upper, |door| {
        !access.dwelling_doors().any(|private| private == door)
    });
    let beds = upper
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Rest))
        .map(|cell| StoreyPosition {
            point: cell.point,
            level: 1,
        })
        .collect::<Vec<_>>();
    if !beds.iter().any(|p| open.contains(p)) || beds.iter().any(|p| private_closed.contains(p)) {
        return Err("the private doorway does not control the flat's bedroom".into());
    }
    let detailed = if street {
        let (min, max) = world
            .shop_block_bounds_at(entrance)
            .ok_or("missing block")?;
        let block = street_grid::StreetBlock::load(world, min, max, &mut HashMap::new());
        let walks = block
            .measure(floors.floor(0).ok_or("missing grade")?, flight.lower.point)
            .ok_or("no public outdoor route to this stair")?;
        let top = walked_upper(upper, flight.upper.point)
            .ok_or("upper bedroom unreachable after furnishing")?;
        Some((min, max, walks, top))
    } else {
        None
    };
    for floor in &floors.floors {
        assert!(
            floor
                .edges
                .iter()
                .all(|e| e.kind == worldgen::storeys::FloorEdgeKind::Window),
            "shop export supports cell-based partitions and explicit window edges"
        );
        let low = lo_y - if facing == 1 { 4 } else { 1 };
        let high = hi_y + if facing == -1 { 4 } else { 1 };
        let (left, right, low, high) = if floor.level == 0
            && let Some((min, max, _, _)) = &detailed
        {
            (min.x - 8, max.x + 7, min.y - 8, max.y + 7)
        } else {
            (lo_x - 1, hi_x + 1, low, high)
        };
        for y in low..=high {
            for x in left..=right {
                let p = Point::new(x, y);
                let cell = floor.cell(p);
                if cell.is_none() && floor.level != 0 {
                    continue;
                }
                let kind = match cell {
                    Some(FloorCellKind::Room(room)) => format!("{room:?}"),
                    Some(other) => format!("{other:?}"),
                    None if world.building_id_at(p).is_some() => String::from("OtherBuilding"),
                    None => format!("{:?}", world.tile(p).terrain),
                };
                let pos = StoreyPosition {
                    point: p,
                    level: floor.level,
                };
                let mut marks = Vec::new();
                for (dx, dy, label) in [
                    (0, -1, "window_n"),
                    (1, 0, "window_e"),
                    (0, 1, "window_s"),
                    (-1, 0, "window_w"),
                ] {
                    if floor.edge_between(p, Point::new(x + dx, y + dy)).is_some() {
                        marks.push(label);
                    }
                }
                if floor.level == 0 {
                    if p == entrance {
                        marks.push("shop");
                    }
                    if p == access.stockroom_door {
                        marks.push("stock");
                    }
                    if Some(p) == access.sales_stair_door() {
                        marks.push("sales_gate");
                    }
                    if cell == Some(FloorCellKind::Door)
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .any(|(dx, dy)| {
                                floor.cell(Point::new(x + dx, y + dy))
                                    == Some(FloorCellKind::Room(RoomKind::Retail))
                            })
                    {
                        marks.push("commercial_door");
                    }
                }
                if pos == access.dwelling_door {
                    marks.push("private");
                }
                if Some(pos) == access.second_dwelling_door {
                    marks.push("private2");
                }
                if Some(pos) == access.third_dwelling_door {
                    marks.push("private3");
                }
                if Some(pos) == access.gallery_hall_door {
                    marks.push("common_gate");
                }
                if access.is_gallery_hall_cell(p, floor.level) {
                    marks.push("common_hall");
                }
                if pos == flight.lower {
                    marks.push("lower");
                }
                if pos == flight.upper {
                    marks.push("upper");
                }
                if flight.treads.contains(&p) {
                    marks.push("tread");
                }
                if access.is_exterior_stair_cell(p, floor.level) && cell.is_some() {
                    marks.push("exterior");
                }
                let fixture = floor
                    .props
                    .iter()
                    .find(|prop| prop.point == p)
                    .map(|prop| format!("{:?}", prop.role))
                    .unwrap_or_default();
                let mut marks = marks.join("|");
                if let Some((_, _, walks, upper_walk)) = &detailed {
                    for (name, line, z) in [
                        ("road", &walks.road_path, 0),
                        ("sales", &walks.sales_path, 0),
                        ("bed", upper_walk, 1),
                    ] {
                        if floor.level == z
                            && let Some(i) = line.iter().position(|&q| p == q)
                        {
                            if !marks.is_empty() {
                                marks.push('|');
                            }
                            marks.push_str(&format!("{name}:{i}"));
                        }
                    }
                }
                writeln!(
                    out,
                    "{seed},{},{},{facing},{},{x},{y},{kind},{fixture},{}",
                    entrance.x, entrance.y, floor.level, marks
                )?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let first = args
        .next()
        .ok_or("use [--street-block VERSION] SEED X Y [X Y ...]")?;
    let street = first == "--street-block";
    let (version, seed) = if street {
        (
            args.next().ok_or("missing region version")?.parse()?,
            args.next().ok_or("missing seed")?.parse()?,
        )
    } else {
        (AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, first.parse()?)
    };
    let coords = args.map(|n| n.parse()).collect::<Result<Vec<i32>, _>>()?;
    if coords.is_empty() || !coords.len().is_multiple_of(2) {
        return Err("supply one or more entrance x/y pairs".into());
    }
    let world = RegionalWorld::with_version(seed, version).ok_or("region version")?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,shop_x,shop_y,facing,level,x,y,kind,fixture,marks"
    )?;
    for pair in coords.chunks_exact(2) {
        output(&mut out, &world, seed, Point::new(pair[0], pair[1]), street)?;
    }
    out.flush()?;
    Ok(())
}
