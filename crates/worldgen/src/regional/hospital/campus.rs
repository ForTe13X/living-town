//! Departmental hospital on a reserved district site. Transverse pavilions share
//! a longitudinal public hall; the gaps between them are real outdoor courts.
mod admissions;
mod furnishings;

pub use admissions::{HospitalAdmission, HospitalAdmissionDirectory, HospitalAdmissionTier};

use crate::{
    BuildingKind, BuildingPlan, Point, PropSlot, RoomKind,
    furnishing::SupplyFamily,
    sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};
use std::collections::BTreeMap;

const PROGRAM: u64 = 0x228d_a2f4_097b_532e;
const PAVILIONS: [(i32, i32); 4] = [(0, 20), (26, 46), (53, 73), (77, 95)];
type Reserves = BTreeMap<StoreyPosition, SupplyFamily>;

#[derive(Clone, Copy)]
struct Site {
    entrance: Point,
    inward: [i32; 2],
}

impl Site {
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.entrance.x + dy * x + dx * y,
            self.entrance.y - dx * x + dy * y,
        )
    }

    fn pos(self, x: i32, y: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: self.at(x, y),
            level,
        }
    }

    fn facing(self, dx: i32, dy: i32) -> u8 {
        let end = self.at(dx, dy);
        match (end.x - self.entrance.x, end.y - self.entrance.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => unreachable!("furnishings face one cardinal tile"),
        }
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Rect {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
}

impl Rect {
    fn new(x0: i32, x1: i32, y0: i32, y1: i32) -> Self {
        Self {
            x0: x0.min(x1),
            x1: x0.max(x1),
            y0,
            y1,
        }
    }

    fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }
}

#[derive(Clone, Copy)]
struct Department {
    kind: RoomKind,
    reserve: Option<SupplyFamily>,
    open_ward: bool,
}

impl Department {
    fn room(kind: RoomKind) -> Self {
        Self {
            kind,
            reserve: None,
            open_ward: false,
        }
    }
    fn store(family: SupplyFamily) -> Self {
        Self {
            reserve: Some(family),
            ..Self::room(RoomKind::Storage)
        }
    }
}

struct Plate<'a> {
    site: Site,
    seed: u64,
    level: i8,
    cells: BTreeMap<Point, FloorCellKind>,
    props: Vec<PropSlot>,
    reserves: &'a mut Reserves,
    admissions: Option<&'a mut Vec<HospitalAdmission>>,
}

impl Plate<'_> {
    fn fill(&mut self, r: Rect, kind: FloorCellKind) {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                self.cells.insert(self.site.at(x, y), kind);
            }
        }
    }

    fn room(&mut self, r: Rect, use_: Department, entry: (i32, i32), roll: u64) {
        self.fill(r, FloorCellKind::Room(use_.kind));
        self.cells
            .insert(self.site.at(entry.0, entry.1), FloorCellKind::Door);
        if let Some(family) = use_.reserve {
            for x in r.x0..=r.x1 {
                for y in r.y0..=r.y1 {
                    self.reserves
                        .insert(self.site.pos(x, y, self.level), family);
                }
            }
        }
        furnishings::fit(self.site, r, use_, entry, roll, &mut self.props);
    }

    fn top(&mut self) {
        use FloorCellKind::{Room, Wall};
        self.fill(Rect::new(-6, 6, 35, 49), Wall);
        self.fill(Rect::new(-1, 2, 36, 48), Room(RoomKind::Circulation));
        self.room(
            Rect::new(-5, -3, 36, 48),
            Department::room(RoomKind::Service),
            (-2, 42),
            0,
        );
        self.room(
            Rect::new(4, 5, 36, 48),
            Department::room(RoomKind::Staff),
            (3, 40),
            1,
        );
    }

    fn pavilion(&mut self, wing: usize, side: i32, reach: i32, roll: u64) {
        use FloorCellKind::{Room, Wall};
        let (start, end) = PAVILIONS[wing];
        let middle = (start + end) / 2;
        self.fill(Rect::new(side * 3, side * reach, start, end), Wall);
        self.fill(
            Rect::new(side * 3, side * (reach - 1), middle - 1, middle + 1),
            Room(RoomKind::Circulation),
        );
        for (bank, (y0, y1, threshold)) in [
            (start + 1, middle - 3, middle - 2),
            (middle + 3, end - 1, middle + 2),
        ]
        .into_iter()
        .enumerate()
        {
            let width = reach - 4;
            // A long open bay has two rows along the outside and hall walls.
            // Other departments subdivide the same shell into smaller rooms.
            let open_bank = self.level > 0
                && width >= 22
                && wing == 1 + ((self.level as usize + usize::from(side > 0)) % 2)
                && bank == usize::from(side > 0);
            let rooms = if open_bank || width < 24 {
                (width / 6).clamp(1, 2)
            } else {
                3
            };
            let usable = width - (rooms - 1);
            let mut first = 4;
            for index in 0..rooms {
                let len = if open_bank && index == 0 {
                    usable - 7
                } else if open_bank {
                    7
                } else {
                    usable / rooms + i32::from(index < usable % rooms)
                };
                let r = Rect::new(side * first, side * (first + len - 1), y0, y1);
                let room_roll = sample(
                    roll,
                    PROGRAM ^ self.level as u64,
                    side * (first + wing as i32),
                    y0,
                );
                let dept = department(self.level, wing, side, bank, index, rooms, open_bank);
                let mut entry = ((r.x0 + r.x1) / 2, threshold);
                if self.level == 0 && wing == 0 && index == 0 && bank == 0 {
                    entry = (3 * side, 3);
                }
                self.room(r, dept, entry, room_roll);
                if self.level == 0
                    && wing == 0
                    && bank == 0
                    && index == 0
                    && dept.kind == RoomKind::Reception
                    && let Some(admissions) = &mut self.admissions
                    && let Some(layout) =
                        admissions::fit(self.site, r, entry, self.seed, &self.cells)
                {
                    self.props
                        .retain(|slot| !layout.room_cells.contains(&slot.point));
                    self.props.extend(layout.desk);
                    self.props.extend(&layout.seats);
                    self.props.push(layout.clerk_seat);
                    admissions.push(layout);
                }
                first += len + 1;
            }
        }
    }

    fn finish(mut self, stairs: &[StairFlight]) -> FloorPlan {
        for flight in stairs.iter().filter(|s| s.upper.level == self.level) {
            for p in flight.treads {
                self.cells.insert(p, FloorCellKind::Opening);
            }
        }
        self.props.sort_unstable_by_key(|prop| prop.point);
        FloorPlan {
            level: self.level,
            edges: vec![],
            props: self.props,
            cells: self
                .cells
                .into_iter()
                .map(|(point, kind)| FloorCell { point, kind })
                .collect(),
        }
    }
}

fn department(
    level: i8,
    wing: usize,
    side: i32,
    bank: usize,
    index: i32,
    rooms: i32,
    open: bool,
) -> Department {
    use RoomKind::*;
    if open && index == 0 {
        return Department {
            open_ward: true,
            ..Department::room(Ward)
        };
    }
    if level == 0 && wing == 3 && bank == 1 && side > 0 && index == rooms - 1 {
        return Department::store(SupplyFamily::Medical);
    }
    let choices = if level == 0 {
        match (wing, side) {
            (0, -1) => [Reception, Meeting, Staff],
            (0, _) => [Examination, Reception, Bath],
            (1, -1) => [Examination, Nursing, Storage],
            (1, _) => [Examination, Bath, Staff],
            (2, -1) => [Examination, Storage, Nursing],
            (2, _) => [Nursing, Examination, Staff],
            (3, -1) => [Kitchen, Staff, Storage],
            _ => [Service, Storage, Workshop],
        }
    } else {
        match (wing, side) {
            (0, -1) => [Staff, Meeting, Nursing],
            (0, _) => [Examination, Nursing, Storage],
            (1 | 2, _) => [Ward, Nursing, Ward],
            (3, -1) => [Bath, Storage, Staff],
            _ => [Nursing, Examination, Ward],
        }
    };
    let kind = choices[(index as usize + bank) % 3];
    if kind == Storage {
        let linen = if level == 0 {
            side < 0 && wing >= 2
        } else {
            wing == 3 || side < 0
        };
        Department::store(if linen {
            SupplyFamily::Wash
        } else {
            SupplyFamily::Medical
        })
    } else {
        Department::room(kind)
    }
}

fn reach(seed: u64, level: i8, levels: i8, wing: usize, side: i32) -> i32 {
    let noise = sample(seed, PROGRAM, wing as i32, side);
    // Two grade extremities anchor the measured 70-square named width. The
    // others may step back independently around the four public courts.
    let grade = if (wing == 1 && side < 0) || (wing == 3 && side > 0) {
        35 + i32::from(side > 0)
    } else if wing == 0 {
        // Divide a fixed amount of frontage between admission and examination.
        // This also keeps the smallest seed above the measured grade area.
        let share = (seed % 4) as i32;
        if side < 0 { 32 + share } else { 35 - share }
    } else {
        32 + (noise % 4) as i32
    };
    let corner = (wing + 4 * usize::from(side > 0) + (seed % 8) as usize) % 8;
    match level {
        0 => grade,
        1 if corner == 0 => 7,
        1 => grade - 2,
        2 if levels == 5 => grade - 1,
        2 if corner == 0 || corner == 3 => 7,
        2 => grade - 5,
        _ if corner.is_multiple_of(2) => 7,
        _ => grade - 8,
    }
}

/// Procedural program for a pre-reserved district footprint. Every exterior
/// portal, room threshold, service shelf and bed uses the ordinary plan types.
pub(in crate::regional) fn build(
    seed: u64,
    entrance: Point,
    inward: [i32; 2],
    fit_admissions: bool,
) -> (BuildingPlan, Reserves, Vec<HospitalAdmission>) {
    let site = Site { entrance, inward };
    let roll = sample(seed, PROGRAM, entrance.x, entrance.y);
    let levels = 4 + (roll % 2) as i8;
    let mut reserves = BTreeMap::new();
    let mut admissions = Vec::new();
    let mut stairs = Vec::new();
    for level in 0..levels - 1 {
        for y in [39, 65] {
            if y == 65 && level + 1 == levels - 1 {
                continue;
            }
            stairs.push(StairFlight {
                lower: site.pos(0, y, level),
                upper: site.pos(0, y + 4, level + 1),
                treads: [1, 2, 3].map(|n| site.at(0, y + n)),
            });
        }
    }
    let mut floors = Vec::new();
    for level in 0..levels {
        let mut p = Plate {
            site,
            seed,
            level,
            cells: BTreeMap::new(),
            props: vec![],
            reserves: &mut reserves,
            admissions: fit_admissions.then_some(&mut admissions),
        };
        if level == levels - 1 {
            p.top();
        } else {
            p.fill(Rect::new(-7, 7, 0, 95), FloorCellKind::Wall);
            p.fill(
                Rect::new(-2, 2, 1, 94),
                FloorCellKind::Room(RoomKind::Circulation),
            );
            for side in [-1, 1] {
                for wing in 0..4 {
                    p.pavilion(wing, side, reach(roll, level, levels, wing, side), roll);
                    if wing + 1 < 4 {
                        let a = PAVILIONS[wing].1 + 1;
                        let b = PAVILIONS[wing + 1].0 - 1;
                        let department = if side > 0 {
                            Department::room(RoomKind::Bath)
                        } else {
                            Department::store(SupplyFamily::Wash)
                        };
                        p.room(
                            Rect::new(side * 4, side * 6, a, b),
                            department,
                            (side * 3, (a + b) / 2),
                            roll,
                        );
                    }
                }
            }
            if level == 0 {
                for (x, y) in [(0, 0), (0, 95), (-35, 36), (36, 91)] {
                    p.cells.insert(site.at(x, y), FloorCellKind::Door);
                }
            }
        }
        floors.push(p.finish(&stairs));
    }
    let grade = &floors[0];
    let exam = site.at(3, 3);
    if grade.cell(exam) == Some(FloorCellKind::Door)
        && grade.cell(site.at(4, 3)) == Some(FloorCellKind::Room(RoomKind::Examination))
    {
        for layout in &mut admissions {
            layout.exam = Some(exam);
        }
    }
    let plan = BuildingPlan {
        id: entrance,
        door: entrance,
        kind: BuildingKind::Hospital,
        storeys: levels as u8,
        supply: site.at(1, 1),
        tiles: grade.cells.iter().map(|c| c.point).collect(),
        room_tiles: grade
            .cells
            .iter()
            .filter_map(|c| match c.kind {
                FloorCellKind::Room(k) => Some((c.point, k)),
                FloorCellKind::Door if c.point == entrance => {
                    Some((c.point, RoomKind::Circulation))
                }
                _ => None,
            })
            .collect(),
        props: grade.props.clone(),
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: entrance,
            floors,
            stairs,
        })),
        dwellings: vec![],
        detached_family: None,
        storefront: None,
    };
    (plan, reserves, admissions)
}

#[cfg(test)]
mod tests;
