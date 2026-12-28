use super::{BankBranch, BankProgram, BankWallArt, interior};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub door: Point,
    pub inward: [i32; 2],
}

impl Frame {
    pub fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(self.door.x + x * dy + y * dx, self.door.y - x * dx + y * dy)
    }

    fn face(self, x: i32, y: i32) -> u8 {
        let q = self.at(x, y);
        match (q.x - self.door.x, q.y - self.door.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => unreachable!(),
        }
    }
}

impl BankProgram {
    pub(super) fn dimensions(self) -> (i32, i32) {
        match self {
            Self::OfficeBonsai => (22, 22),
            Self::TellerTerminal => (16, 20),
            Self::Compact => (12, 9),
        }
    }
}

pub(super) fn build(
    seed: u64,
    frame: Frame,
    program: BankProgram,
    street_to_door: Vec<Point>,
    washrooms: bool,
) -> (BuildingPlan, BankBranch) {
    use FloorCellKind::{Door, Room, Wall};
    use PropRole::{Chair, Counter, DepositBox, PottedFicus, Shelf, Table};
    use RoomKind::{Bath, Circulation, Service, Staff, Storage};
    let (width, depth) = program.dimensions();
    let roll = sample(seed, 0xb86e_2a3c, frame.door.x, frame.door.y);
    let at = |x, y| frame.at(x - width / 2, y);
    // Keep the back office intact; the lobby and vault wings step back independently.
    let contains = |x, y| {
        (0..width).contains(&x)
            && (0..depth).contains(&y)
            && !(program == BankProgram::OfficeBonsai && (y <= 6 && x >= 20 || y >= 16 && x >= 14))
    };
    let compact = program == BankProgram::Compact;
    let office_program = program == BankProgram::OfficeBonsai;
    let divider = if compact {
        5
    } else if office_program {
        11
    } else {
        12
    };
    let office_width = if compact {
        4
    } else if office_program {
        11
    } else {
        7
    };
    let office_door = if compact {
        3
    } else if office_program {
        6
    } else {
        4
    };
    let vault_door = if compact {
        8
    } else if office_program {
        15
    } else {
        11
    };
    let (bath_x0, bath_x1, bath_y0, bath_y1, bath_dx) = if compact {
        (1, 2, 6, 7, 1)
    } else if office_program {
        (9, 10, 12, 13, -1)
    } else {
        (1, 2, 13, 14, 1)
    };
    let mut cells = Vec::new();
    for x in 0..width {
        for y in 0..depth {
            if !contains(x, y) {
                continue;
            }
            let point = at(x, y);
            let kind = if point == frame.door {
                Door
            } else if [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .iter()
                .any(|&(u, v)| !contains(x + u, y + v))
            {
                Wall
            } else if y == divider {
                if x == office_door || x == vault_door {
                    Door
                } else {
                    Wall
                }
            } else if y < divider {
                if program == BankProgram::TellerTerminal && (y == 11 || y == 10 && x > 6) {
                    Room(Circulation)
                } else {
                    Room(Service)
                }
            } else if x == office_width {
                Wall
            } else if x > office_width {
                Room(Storage)
            } else if washrooms
                && (bath_x0..=bath_x1).contains(&x)
                && (bath_y0..=bath_y1).contains(&y)
            {
                Room(Bath)
            } else if office_program && y == 14 {
                if x == office_door { Door } else { Wall }
            } else if office_program && y < 14 {
                Room(Circulation)
            } else {
                Room(Staff)
            };
            cells.push(FloorCell { point, kind });
        }
    }
    cells.sort_unstable_by_key(|c| c.point);
    let slot = |x, y, role, dx, dy| PropSlot {
        point: at(x, y),
        role,
        facing: frame.face(dx, dy),
    };
    let mut props = Vec::new();
    // The customer approaches the employee line from the entrance, and a continuous
    // staff aisle passes behind it to both rear doors. Both ends permit circulation.
    let run = if compact { 3 } else { 8 };
    let start = if compact {
        3
    } else if office_program {
        4
    } else {
        3
    };
    let counter_y = if compact { 3 } else { divider - 3 };
    let counter_run: Vec<_> = (start..start + run)
        .map(|x| slot(x, counter_y, Counter, 0, -1))
        .collect();
    props.extend(&counter_run);
    let active = 1 + (roll as usize % (run as usize - 1));
    let teller = counter_run[active];
    let teller_x = start + active as i32;
    let seats = if compact {
        1
    } else if office_program {
        3 + (roll >> 4) % 3
    } else {
        2 + (roll >> 4) % 2
    };
    let waiting: Vec<_> = (0..seats)
        .map(|i| slot(1, 1 + i as i32, Chair, 1, 0))
        .collect();
    props.extend(&waiting);
    let public = if program == BankProgram::TellerTerminal {
        interior::terminal(&slot, &mut props)
    } else {
        Default::default()
    };
    let terminal = public.counter.first().copied();
    let office =
        office_program.then(|| interior::office(roll, &slot, at(office_door, 14), &mut props));
    if program == BankProgram::TellerTerminal {
        // This small rear office is independent of the public computer and has no
        // planted executive desk. The support desk is usable from the adjoining aisle.
        props.push(slot(2, depth - 2, Table, 0, -1));
        props.push(slot(4, depth - 2, Chair, 0, -1));
    }
    if washrooms {
        let bath_prop_x = if bath_dx > 0 { bath_x0 } else { bath_x1 };
        props.push(slot(bath_prop_x, bath_y0, Counter, bath_dx, 0));
        props.push(slot(bath_prop_x, bath_y1, Shelf, bath_dx, 0));
    }
    let box_y = if office_program { 14 } else { depth - 2 };
    for x in (office_width + 2)..(width - 2) {
        props.push(slot(x, box_y, DepositBox, 0, -1));
    }
    let mut plants = Vec::new();
    if !compact && (!(roll >> 6).is_multiple_of(4) || office_program) {
        plants.push(if program == BankProgram::TellerTerminal {
            slot(1, 7, PottedFicus, 1, 0)
        } else {
            slot(width - 4, 1, PottedFicus, 0, 1)
        });
    }
    if office_program && !(roll >> 12).is_multiple_of(3) {
        plants.push(slot(2, depth - 2, PottedFicus, 1, 0));
    }
    plants.extend(public.plant);
    props.extend(&plants);
    // Mount in interior partitions facing the lobby, avoiding both rear door bays.
    let picture_bays: &[i32] = match program {
        BankProgram::TellerTerminal => &[2, 13],
        BankProgram::OfficeBonsai => &[3],
        BankProgram::Compact => &[],
    };
    let wall_art = picture_bays
        .iter()
        .map(|&x| BankWallArt {
            wall: at(x, divider),
            facing: frame.face(0, -1),
        })
        .collect();
    props.sort_unstable_by_key(|s| s.point);
    let mut tiles: Vec<_> = cells.iter().map(|c| c.point).collect();
    tiles.sort_unstable_by_key(|p| (p.y, p.x));
    let mut room_tiles: Vec<_> = cells
        .iter()
        .filter_map(|c| {
            Some((
                c.point,
                match c.kind {
                    Room(k) => k,
                    Door => Circulation,
                    _ => return None,
                },
            ))
        })
        .collect();
    room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
    let id = frame.door;
    let plan = BuildingPlan {
        id,
        door: id,
        supply: frame.at(0, 1),
        kind: BuildingKind::Civic,
        storeys: 1,
        tiles,
        room_tiles,
        props: props.clone(),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: Default::default(),
            id,
            floors: vec![FloorPlan {
                level: 0,
                edges: Vec::new(),
                cells,
                props,
            }],
            stairs: Vec::new(),
            seating: public
                .sofa
                .clone()
                .map(|s| (0, vec![s]))
                .into_iter()
                .collect(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
        })),
    };
    let branch = BankBranch {
        building: id,
        level: 0,
        entrance: id,
        program,
        counter_run,
        teller,
        customer: at(teller_x, counter_y - 1),
        clerk: at(teller_x, counter_y + 1),
        waiting,
        terminal,
        public_counter: public.counter,
        terminal_plant: public.plant,
        queue_rails: public.rails,
        terminal_files: public.files,
        waiting_sofa: public.sofa,
        waste_bins: public.bins,
        office,
        wall_art,
        plants,
        street_to_door,
    };
    (plan, branch)
}
