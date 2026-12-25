//! A public reception, meeting room and staff office on a retained civic frontage.

pub(in crate::regional) mod forecourt;
mod upper;

pub use forecourt::NeighborhoodForecourt;

use std::collections::BTreeSet;

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    region::SettlementKind,
    sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StoreyPosition},
};

use super::{
    DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION, NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION,
    NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION, TractParcel,
};

const HANDEDNESS: u64 = 0x3f21_c08e_ac52_47d9;
const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum NeighborhoodHallProgram {
    Local,
    District,
    Community,
}

impl NeighborhoodHallProgram {
    /// Frontage width, preferred depths and the reception's rear partition in metres.
    fn dimensions(self) -> (i32, &'static [i32], i32) {
        match self {
            Self::Local => (12, &[9], 4),
            Self::District => (15, &[12, 10], 5),
            Self::Community => (19, &[15], 6),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NeighborhoodHall {
    pub entrance: Point,
    pub approach: Point,
    pub forward: [i32; 2],
    pub program: NeighborhoodHallProgram,
    pub min: Point,
    /// Exclusive maximum of the building's occupied grade plate.
    pub max: Point,
    pub reception_counter: Point,
    pub reception_approach: Point,
    pub reception_staff: Point,
    /// Stable workstation address, including versions where the fixture is a table.
    pub records_counter: Point,
    pub records_approach: Point,
    pub records_shelf: Point,
    pub records_shelf_approach: Point,
    pub meeting_door: Point,
    pub staff_door: Point,
    pub bath_door: Point,
}

pub(super) fn fit(
    seed: u64,
    version: u32,
    tier: SettlementKind,
    parcel: &TractParcel,
    is_clear: impl Fn(Point, bool) -> bool,
) -> Option<(BuildingPlan, NeighborhoodHall)> {
    use NeighborhoodHallProgram::{Community, District, Local};

    let old = parcel.plan_ref()?;
    let [dx, dy] = parcel.forward;
    if old.id != parcel.id
        || old.door != parcel.id
        || !CARDINAL.contains(&parcel.forward)
        || parcel.approach != Point::new(parcel.id.x - dx, parcel.id.y - dy)
    {
        return None;
    }
    let programs: &[_] = match tier {
        SettlementKind::Village => &[Local],
        SettlementKind::Town => &[District, Local],
        SettlementKind::Regional | SettlementKind::Metro => &[Community, District, Local],
    };
    let old_tiles: BTreeSet<_> = old.tiles.iter().copied().collect();
    let mirror = if sample(seed, HANDEDNESS, old.id.x, old.id.y) & 1 == 0 {
        1
    } else {
        -1
    };
    for &program in programs {
        let (width, depths, staff_wall) = program.dimensions();
        for &depth in depths {
            for handed in [mirror, -mirror] {
                let frame = Frame::new(old.id, parcel.forward, handed, (width, depth, staff_wall));
                let fits = (-1..=frame.back + 1).all(|y| {
                    (frame.left - 1..=frame.right + 1).all(|x| {
                        let at = frame.at(x, y);
                        let occupies_floor = (0..=frame.back).contains(&y)
                            && (frame.left..=frame.right).contains(&x);
                        contains(parcel.min, parcel.max, at)
                            && (old_tiles.contains(&at) || is_clear(at, occupies_floor))
                    })
                });
                if fits
                    && let Some(plan) = frame.plan(old.supply, parcel.approach, program, version)
                {
                    return Some(plan);
                }
            }
        }
    }
    None
}

#[derive(Clone, Copy)]
struct Frame {
    entrance: Point,
    forward: [i32; 2],
    mirror: i32,
    left: i32,
    right: i32,
    back: i32,
    staff_wall: i32,
}

impl Frame {
    fn new(
        entrance: Point,
        forward: [i32; 2],
        mirror: i32,
        (width, depth, staff_wall): (i32, i32, i32),
    ) -> Self {
        let left = -width / 2;
        Self {
            entrance,
            forward,
            mirror,
            left,
            right: left + width - 1,
            back: depth - 1,
            staff_wall,
        }
    }

    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.forward;
        let across = x * self.mirror;
        Point::new(
            self.entrance.x + dx * y + dy * across,
            self.entrance.y + dy * y - dx * across,
        )
    }

    fn cell(self, x: i32, y: i32, records_room: RoomKind) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        use RoomKind::{Bath, Circulation, Meeting, Reception};

        let bath_wall = self.back - 3;
        if matches!((x, y), (0, 0) | (-1, 3))
            || (x, y) == (-1, self.back - 1)
            || (x, y) == (2, self.staff_wall + 2)
        {
            Door
        } else if x == self.left || x == self.right || y == 0 || y == self.back {
            Wall
        } else if (0..=1).contains(&x) {
            Room(Circulation)
        } else if x == -1 || x < -1 && y == bath_wall || x >= 2 && y == self.staff_wall {
            Wall
        } else if x < -1 {
            Room(if y < bath_wall { Meeting } else { Bath })
        } else if y < self.staff_wall {
            Room(Reception)
        } else if x == 2 {
            Wall
        } else {
            Room(records_room)
        }
    }

    fn fixture(self, x: i32, y: i32, role: PropRole, [dx, dy]: [i32; 2]) -> PropSlot {
        let point = self.at(x, y);
        let face = self.at(x + dx, y + dy);
        let facing = CARDINAL
            .iter()
            .position(|&side| side == [face.x - point.x, face.y - point.y])
            .unwrap_or(0) as u8;
        PropSlot {
            point,
            role,
            facing,
        }
    }

    fn furnishings(
        self,
        program: NeighborhoodHallProgram,
        records_role: PropRole,
    ) -> Vec<PropSlot> {
        use NeighborhoodHallProgram::{Community, Local};
        use PropRole::{Chair, Counter, Shelf, Table};
        let meeting = self.left + 2;
        let records = self.right - 1;
        let rear = self.back - 1;
        let mut props = vec![
            self.fixture(3, 2, Counter, [-1, 0]),
            self.fixture(records, self.staff_wall + 1, records_role, [-1, 0]),
            self.fixture(records, rear, Shelf, [-1, 0]),
            self.fixture(self.left + 1, rear - 1, Counter, [1, 0]),
            self.fixture(self.left + 1, rear, Chair, [1, 0]),
            self.fixture(meeting, 3, Table, [1, 0]),
            self.fixture(meeting - 1, 3, Chair, [1, 0]),
            self.fixture(meeting, 2, Chair, [0, 1]),
        ];
        if program != Local {
            let second = self.back - 5;
            // In the shallow District form the two tables sit on opposite
            // sides of the aisle. The deeper plans repeat along the chamber.
            let second_x = if self.back == 9 { meeting + 2 } else { meeting };
            props.extend([
                self.fixture(records, 3, Chair, [-1, 0]),
                self.fixture(second_x, second, Table, [1, 0]),
                self.fixture(second_x - 1, second, Chair, [1, 0]),
                self.fixture(second_x, second - 1, Chair, [0, 1]),
            ]);
        }
        if program == Community {
            props.extend([
                self.fixture(records, 4, Chair, [-1, 0]),
                self.fixture(-4, 4, Table, [1, 0]),
                self.fixture(-4, 3, Chair, [0, 1]),
                self.fixture(-4, 5, Chair, [0, -1]),
                self.fixture(records - 2, rear, Shelf, [0, -1]),
            ]);
        }
        props.sort_unstable_by_key(|prop| prop.point);
        props
    }

    fn plan(
        self,
        former_supply: Point,
        approach: Point,
        program: NeighborhoodHallProgram,
        version: u32,
    ) -> Option<(BuildingPlan, NeighborhoodHall)> {
        let (records_room, records_role) =
            if version >= NEIGHBORHOOD_RECORDS_REGION_GENERATOR_VERSION {
                (RoomKind::Reading, PropRole::Table)
            } else {
                (RoomKind::Staff, PropRole::Counter)
            };
        let a = self.at(self.left, 0);
        let b = self.at(self.right, self.back);
        let hall = NeighborhoodHall {
            entrance: self.entrance,
            approach,
            forward: self.forward,
            program,
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
            reception_counter: self.at(3, 2),
            reception_approach: self.at(2, 2),
            reception_staff: self.at(4, 2),
            records_counter: self.at(self.right - 1, self.staff_wall + 1),
            records_approach: self.at(self.right - 2, self.staff_wall + 1),
            records_shelf: self.at(self.right - 1, self.back - 1),
            records_shelf_approach: self.at(self.right - 2, self.back - 1),
            meeting_door: self.at(-1, 3),
            staff_door: self.at(2, self.staff_wall + 2),
            bath_door: self.at(-1, self.back - 1),
        };
        let mut cells: Vec<_> = (0..=self.back)
            .flat_map(|y| {
                (self.left..=self.right).map(move |x| FloorCell {
                    point: self.at(x, y),
                    kind: self.cell(x, y, records_room),
                })
            })
            .collect();
        cells.sort_unstable_by_key(|cell| cell.point);
        let props = self.furnishings(program, records_role);
        let mut interior = BuildingStoreys {
            id: hall.entrance,
            floors: vec![FloorPlan {
                level: 0,
                cells,
                props: props.clone(),
                edges: Vec::new(),
            }],
            stairs: Vec::new(),
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
        };
        let floor = interior.floor(0)?;
        let start = grade(hall.entrance);
        let reached = interior.reachable_cells(start, |_| true);
        let public = interior.reachable_cells(start, |p| p.point != hall.staff_door);
        if floor.cells.iter().any(|cell| {
            cell.kind.walkable()
                && !props.iter().any(|prop| prop.point == cell.point)
                && !reached.contains(&grade(cell.point))
        }) || props.windows(2).any(|p| p[0].point == p[1].point)
            || props.iter().any(|prop| {
                !matches!(floor.cell(prop.point), Some(FloorCellKind::Room(_)))
                    || !CARDINAL.iter().any(|[dx, dy]| {
                        reached.contains(&grade(Point::new(prop.point.x + dx, prop.point.y + dy)))
                    })
            })
            || !public.contains(&grade(hall.reception_approach))
            || !public.contains(&grade(hall.reception_staff))
            || !public.contains(&grade(hall.meeting_door))
            || !public.contains(&grade(hall.bath_door))
            || [hall.records_approach, hall.records_shelf_approach]
                .into_iter()
                .map(grade)
                .any(|contact| public.contains(&contact) || !reached.contains(&contact))
        {
            return None;
        }

        // Keep the existing supply address when it is still usable. A resized
        // hall otherwise places it at the signed records working side.
        let supply = if reached.contains(&grade(former_supply))
            && matches!(floor.cell(former_supply), Some(FloorCellKind::Room(_)))
        {
            former_supply
        } else {
            hall.records_approach
        };
        let deep = version >= DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION && self.back == 11;
        if version >= NEIGHBORHOOD_UPPER_REGION_GENERATOR_VERSION
            && program == NeighborhoodHallProgram::District
            && (self.left, self.right) == (-7, 7)
            && (self.back == 9 || deep)
        {
            match upper::fit(self, &hall, &interior, supply) {
                Some(extended) => interior = extended,
                None if deep => return None,
                None => {}
            }
        }
        let floor = interior.floor(0)?;
        let mut room_tiles = Vec::new();
        let mut tiles = Vec::new();
        for cell in &floor.cells {
            tiles.push(cell.point);
            match cell.kind {
                FloorCellKind::Room(room) => room_tiles.push((cell.point, room)),
                FloorCellKind::Door => room_tiles.push((cell.point, RoomKind::Circulation)),
                _ => (),
            }
        }
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
        Some((
            BuildingPlan {
                id: hall.entrance,
                kind: BuildingKind::Civic,
                storeys: interior.floors.len() as u8,
                door: hall.entrance,
                supply,
                tiles,
                room_tiles,
                props: floor.props.clone(),
                resolved_storeys: Some(Box::new(interior)),
                dwellings: Vec::new(),
                detached_family: None,
                storefront: None,
            },
            hall,
        ))
    }
}

fn contains(min: Point, max: Point, point: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_district_keeps_its_tables_and_admits_the_same_public_upper_floor() {
        let version = DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION;
        let id = Point::new(-30, 40);
        let program = NeighborhoodHallProgram::District;
        for (forward, mirror) in [([0, -1], 1), ([1, 0], -1)] {
            let frame = Frame::new(id, forward, mirror, (15, 12, 5));
            let shallow = Frame::new(id, forward, mirror, (15, 10, 5));
            let approach = frame.at(0, -1);
            let supply = frame.at(0, 2);
            let (old_deep, _) = frame.plan(supply, approach, program, version - 1).unwrap();
            let (new_deep, hall) = frame.plan(supply, approach, program, version).unwrap();
            let (old_shallow, _) = shallow
                .plan(supply, approach, program, version - 1)
                .unwrap();
            let (new_shallow, _) = shallow.plan(supply, approach, program, version).unwrap();
            assert_eq!(old_shallow, new_shallow);
            assert_eq!(old_deep.tiles, new_deep.tiles);
            assert_eq!(new_deep.tiles.len(), 180);
            assert_eq!((old_deep.storeys, new_deep.storeys), (1, 2));
            assert_eq!(new_deep.supply, supply);

            let old_deep = old_deep.resolved_storeys.unwrap();
            let new_deep = new_deep.resolved_storeys.unwrap();
            let old_shallow = old_shallow.resolved_storeys.unwrap();
            assert_eq!(new_deep.floor(1), old_shallow.floor(1));
            assert_eq!(new_deep.stairs, old_shallow.stairs);
            let floor = new_deep.floor(0).unwrap();
            let old_floor = old_deep.floor(0).unwrap();
            assert!(
                old_floor
                    .props
                    .contains(&frame.fixture(-6, 3, PropRole::Chair, [1, 0]))
            );
            assert!(
                floor
                    .props
                    .contains(&frame.fixture(-3, 5, PropRole::Chair, [0, 1]))
            );
            let reachable = new_deep.reachable_cells(grade(id), |door| {
                door.level != 0 || door.point != hall.staff_door
            });
            assert!(reachable.contains(&new_deep.stairs[0].upper));
            assert!(!reachable.contains(&grade(hall.records_shelf_approach)));
            for point in [frame.at(-4, 3), frame.at(-4, 6), frame.at(-3, 6)] {
                assert!(reachable.contains(&grade(point)));
            }
            for prop in old_floor
                .props
                .iter()
                .filter(|slot| slot.point != frame.at(-6, 3))
            {
                assert!(floor.props.contains(prop));
            }

            // The deeper candidate is rejected if its required upper fit would
            // place the relocated chair over the inherited supply address.
            let blocked = frame.at(-3, 5);
            assert!(
                frame
                    .plan(blocked, approach, program, version - 1)
                    .is_some()
            );
            assert!(frame.plan(blocked, approach, program, version).is_none());
        }
    }
}
