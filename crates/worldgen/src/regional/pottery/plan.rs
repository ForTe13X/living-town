use super::{PotteryProgram, PotteryShop};
use crate::regional::POTTERY_SALES_REGION_GENERATOR_VERSION;
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub origin: Point,
    pub forward: [i32; 2],
}

impl Frame {
    pub fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.forward;
        Point::new(
            self.origin.x + x * dy + y * dx,
            self.origin.y - x * dx + y * dy,
        )
    }
}

impl PotteryProgram {
    pub(super) fn size(self, version: u32) -> (i32, i32) {
        match self {
            Self::Production if version >= POTTERY_SALES_REGION_GENERATOR_VERSION => (12, 20),
            Self::Production => (12, 16),
            Self::UpperWet => (12, 13),
            Self::Compact => (12, 12),
        }
    }
}

pub(super) fn build(
    seed: u64,
    version: u32,
    f: Frame,
    bank: Point,
    program: PotteryProgram,
    street_to_door: Vec<Point>,
) -> (BuildingPlan, PotteryShop) {
    use FloorCellKind::{Door, Opening, Room, Wall};
    use PotteryProgram::{Compact, Production, UpperWet};
    use PropRole::{Counter, MachineFrame, Shelf, Table};
    use RoomKind::{Circulation, Retail, Service, Storage, Workshop};

    let (width, depth) = program.size(version);
    let fitted_sales = program == Production && version >= POTTERY_SALES_REGION_GENERATOR_VERSION;
    // The deeper front shop moves the intact rear workshop and receiving door together.
    let work_shift = if fitted_sales { 4 } else { 0 };
    let at = |x, y| f.at(x - width / 2, y);
    let place = |x, y, role, u, v| {
        let p = f.at(u, v);
        let facing = match (p.x - f.origin.x, p.y - f.origin.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => unreachable!(),
        };
        PropSlot {
            point: at(x, y),
            role,
            facing,
        }
    };
    let slot = |x, y, role, u, v| place(x, y + if y >= 5 { work_shift } else { 0 }, role, u, v);
    // Place the high bank against the north/west wall of the parcel, leaving the
    // public side of the wares and the lower central cases visible across the aisle.
    let reverse_sales = f.forward[1] < 0 || f.forward[0] > 0;
    let sales_slot = |x, y, role, u: i32, v| {
        if reverse_sales {
            place(11 - x, y, role, -u, v)
        } else {
            place(x, y, role, u, v)
        }
    };
    let position = |x, y, level| StoreyPosition {
        point: at(x, y),
        level,
    };
    let upstairs = program == UpperWet;
    let level = i8::from(upstairs);
    let stair = upstairs.then(|| StairFlight {
        lower: position(10, 4, 0),
        upper: position(10, 8, 1),
        treads: [5, 6, 7].map(|y| at(10, y)),
    });
    let work_entrance = (program == Production).then(|| at(0, 8 + work_shift));
    let mut floors = Vec::new();
    for z in 0..=level {
        let mut cells = Vec::new();
        for x in 0..width {
            for y in 0..depth {
                let p = at(x, y);
                // The 6 by 8 sales wing fronts a wider 10 by 6 workroom.
                let sales_wing = fitted_sales && y <= 8;
                if sales_wing && !(2..=9).contains(&x) {
                    continue;
                }
                let kind = if z == 0 && (p == f.origin || Some(p) == work_entrance) {
                    Door
                } else if x == 0
                    || x == width - 1
                    || y == 0
                    || y == depth - 1
                    || (sales_wing && matches!(x, 2 | 9))
                {
                    Wall
                } else {
                    match (program, z) {
                        (Production, _) if y == 12 + work_shift => {
                            if x == 5 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (Production, _) if y > 12 + work_shift => Room(Storage),
                        (Compact, _) if y == 8 => {
                            if x == 7 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (Compact, _) if y > 8 => Room(Storage),
                        (Production, _) if y == 5 + work_shift => {
                            if x == 5 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (Production, _) if y > 5 + work_shift => Room(Workshop),
                        (Compact, _) if x == 6 && y >= 3 => {
                            if y == 5 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (Compact, _) if x <= 5 && y == 3 => {
                            if x == 3 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (Compact, _) if x <= 5 && y > 3 => Room(Workshop),
                        (Compact, _) if x >= 7 && y >= 5 => Room(Service),
                        (UpperWet, 1) if stair.is_some_and(|s| s.treads.contains(&p)) => Opening,
                        (UpperWet, 1) if x == 8 => {
                            if y == 4 || y == 9 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (UpperWet, 1) if x < 8 && y == 7 => {
                            if x == 4 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (UpperWet, 1) if x < 8 && y < 7 => Room(Workshop),
                        (UpperWet, 1) if x < 8 => Room(Storage),
                        (UpperWet, 1) => Room(Circulation),
                        (UpperWet, 0) if x < 8 && y == 7 => {
                            if x == 4 {
                                Door
                            } else {
                                Wall
                            }
                        }
                        (UpperWet, 0) if x < 8 && y > 7 => Room(Storage),
                        _ => Room(Retail),
                    }
                };
                cells.push(FloorCell { point: p, kind });
            }
        }
        cells.sort_unstable_by_key(|c| c.point);
        floors.push(FloorPlan {
            level: z,
            cells,
            edges: vec![],
            props: vec![],
        });
    }
    // In the wet room the wheel beds are parallel, with a clear operator's aisle
    // beside each. The sink and fitted cases face them across the cross-aisle.
    let wheels = match program {
        UpperWet => [1, 3, 5]
            .map(|x| [1, 2].map(|y| slot(x, y, MachineFrame, 1, 0)))
            .to_vec(),
        Production => [2, 4, 6, 8]
            .map(|x| [6, 7].map(|y| slot(x, y, MachineFrame, 1, 0)))
            .to_vec(),
        Compact => vec![[1, 2].map(|x| slot(x, 4, MachineFrame, 0, 1))],
    };
    let (sink, sink_run, bench, press, clay, rack, kiln) = match program {
        UpperWet => {
            let run = [2, 1, 3, 4].map(|x| slot(x, 6, Counter, 0, -1)).to_vec();
            (
                run[0],
                run,
                [1, 2].map(|y| slot(7, y, Table, -1, 0)).to_vec(),
                Some(slot(7, 3, MachineFrame, -1, 0)),
                slot(2, 11, Shelf, 0, -1),
                slot(6, 11, Shelf, 0, -1),
                None,
            )
        }
        Production => {
            let run = [8, 9].map(|x| slot(x, 11, Counter, 0, -1)).to_vec();
            (
                run[0],
                run,
                [8, 9].map(|y| slot(10, y, Table, -1, 0)).to_vec(),
                None,
                slot(6, 11, Shelf, 0, -1),
                slot(4, 11, Shelf, 0, -1),
                Some([1, 2].map(|x| slot(x, 11, MachineFrame, 0, -1))),
            )
        }
        Compact => {
            let sink = slot(2, 7, Counter, 0, -1);
            (
                sink,
                vec![sink],
                vec![slot(1, 6, Table, 1, 0)],
                None,
                slot(4, 7, Shelf, 0, -1),
                slot(5, 4, Shelf, -1, 0),
                Some([8, 9].map(|x| slot(x, 7, MachineFrame, 0, -1))),
            )
        }
    };
    let entrance_tables = if fitted_sales {
        [[3, 4], [7, 8]]
            .map(|pair| pair.map(|x| sales_slot(x, 1, Table, 0, 1)))
            .to_vec()
    } else {
        Vec::new()
    };
    let retail_island = match program {
        Production if fitted_sales => (3..=6).map(|y| sales_slot(5, y, Shelf, 1, 0)).collect(),
        Production => [2, 3]
            .into_iter()
            .flat_map(|y| [slot(7, y, Shelf, -1, 0), slot(8, y, Shelf, 1, 0)])
            .collect(),
        UpperWet => [5, 6, 7].map(|x| slot(x, 4, Shelf, 0, 1)).to_vec(),
        Compact => vec![],
    };
    let wares = match program {
        // Leave one free cross-aisle behind both entrance tables. Every table
        // segment and all six high cases have a reachable restocking side.
        Production if fitted_sales => (3..=8)
            .map(|y| sales_slot(3, y, Shelf, 1, 0))
            .chain(retail_island.iter().copied())
            .collect(),
        Production => {
            let mut v = (1..=4).map(|y| slot(1, y, Shelf, 1, 0)).collect::<Vec<_>>();
            v.extend([2, 3].map(|y| slot(10, y, Shelf, -1, 0)));
            v.extend(&retail_island);
            v
        }
        UpperWet => (1..=5)
            .map(|y| slot(1, y, Shelf, 1, 0))
            .chain(retail_island.iter().copied())
            .collect(),
        Compact => vec![
            slot(1, 1, Shelf, 1, 0),
            slot(1, 2, Shelf, 1, 0),
            slot(10, 2, Shelf, -1, 0),
        ],
    };
    let checkout = if fitted_sales {
        sales_slot(7, 4, Counter, -1, 0)
    } else if program == Compact {
        slot(8, 1, Counter, 0, 1)
    } else {
        slot(4, 1, Counter, 0, 1)
    };
    let reserve = match program {
        Production => [1, 2, 3, 7, 8, 9]
            .map(|x| slot(x, 14, Shelf, 0, -1))
            .to_vec(),
        UpperWet => [1, 2, 6].map(|x| slot(x, 11, Shelf, 0, -1)).to_vec(),
        Compact => [2, 4, 9].map(|x| slot(x, 10, Shelf, 0, -1)).to_vec(),
    };
    floors[0].props.extend(&reserve);
    floors[0].props.extend(&wares);
    floors[0].props.extend(entrance_tables.iter().flatten());
    let checkout_run = if fitted_sales {
        (3..=6).map(|y| sales_slot(7, y, Counter, -1, 0)).collect()
    } else if program == Production {
        vec![
            slot(3, 1, Counter, 0, 1),
            checkout,
            slot(5, 1, Counter, 1, 0),
            slot(5, 2, Counter, 1, 0),
        ]
    } else if program == UpperWet {
        vec![
            slot(3, 1, Counter, 0, 1),
            checkout,
            slot(5, 1, Counter, 0, 1),
        ]
    } else {
        vec![checkout]
    };
    let counter_plants = if program == Production {
        vec![checkout_run[0], checkout_run[3]]
    } else if program == UpperWet {
        vec![checkout_run[0]]
    } else {
        vec![]
    };
    let amphora = if fitted_sales {
        Some(sales_slot(8, 8, PropRole::MachineFrame, -1, 0))
    } else {
        (program == Production).then(|| slot(10, 4, PropRole::MachineFrame, -1, 0))
    };
    floors[0].props.extend(&checkout_run);
    floors[0].props.extend(amphora);
    let draw = crate::sample(seed, 0x63ba_d555, f.origin.x, f.origin.y);
    let checkout_plant = (!fitted_sales && program != Compact && draw & 1 == 0)
        .then(|| slot(9, 1, PropRole::PottedFicus, -1, 0));
    let sample_board = (program != Compact || draw & 2 == 0).then(|| {
        let face = slot(4, 0, Counter, 0, 1);
        (face.point, face.facing)
    });
    floors[0].props.extend(checkout_plant);
    let production = &mut floors[level as usize].props;
    production.extend(wheels.iter().flatten());
    production.extend(&sink_run);
    production.extend(&bench);
    production.extend(press);
    production.extend([clay, rack]);
    production.extend(kiln.iter().flatten());
    if upstairs {
        // Separate material and drying storage behind the upper wet room.
        production.extend([3, 5].map(|x| slot(x, 11, Shelf, 0, -1)));
        production.extend([1, 2, 3].map(|x| slot(x, 8, Table, 0, 1)));
    }
    for floor in &mut floors {
        floor.props.sort_unstable_by_key(|s| s.point);
    }
    let ground = &floors[0];
    let mut room_tiles: Vec<_> = ground
        .cells
        .iter()
        .filter_map(|c| match c.kind {
            Room(r) => Some((c.point, r)),
            Door => Some((c.point, Circulation)),
            _ => None,
        })
        .collect();
    room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
    let building = BuildingPlan {
        id: f.origin,
        door: f.origin,
        supply: f.at(0, 1),
        kind: BuildingKind::Shop,
        storeys: (level + 1) as u8,
        tiles: ground.cells.iter().map(|c| c.point).collect(),
        room_tiles,
        props: ground.props.clone(),
        dwellings: vec![],
        detached_family: None,
        storefront: None,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: Default::default(),
            id: f.origin,
            floors,
            stairs: stair.into_iter().collect(),
            seating: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
        })),
    };
    let shop = PotteryShop {
        building: f.origin,
        entrance: f.origin,
        bank,
        program,
        level,
        wheels,
        sink,
        sink_run,
        bench,
        press,
        clay,
        rack,
        kiln,
        display: wares[0],
        fitted_sales_displays: version >= POTTERY_SALES_REGION_GENERATOR_VERSION,
        wares,
        retail_island,
        entrance_tables,
        reserve,
        checkout_run,
        counter_plants,
        amphora,
        checkout,
        street_to_door,
        work_entrance,
        sample_board,
        checkout_plant,
    };
    (building, shop)
}
