//! Three fitted bays above one admitted shop. Either all private swings face
//! the open rear gallery, or one public swing serves an enclosed return hall.
use super::*;
use crate::storeys::{FloorEdge, FloorEdgeKind};

const THIRD_FLAT: u64 = 0xa65f_d1c7_8e9b_7452;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct ThirdFlat {
    living_entries: [bool; 3],
    walls: [i32; 2],
    pub(super) entry: i32,
    pub(super) hall: bool,
    choice: u64,
}

impl ThirdFlat {
    pub(super) fn fit(
        layout: MixedUseLayout,
        previous: SharedGallery,
        seed: u64,
        version: u32,
    ) -> Option<Self> {
        // Two facade walls, two party walls and six clear columns per home.
        // The old second threshold must stay inside the middle bay.
        let last_max = layout.width - 8;
        let last_min = 14.max(previous.second_entry + 1);
        if last_min > last_max {
            return None;
        }
        let sale = layout.world(Point::new(layout.shop_x, 0));
        let choice = sample(seed, THIRD_FLAT, sale.x, sale.y);
        if choice % 100 >= 79 {
            return None;
        }
        let jitter = |shift: u32| ((choice >> shift) % 5) as i32 - 2;
        let last = (2 * layout.width / 3 + jitter(8)).clamp(last_min, last_max);
        let first =
            (layout.width / 3 + jitter(12)).clamp(7, (last - 7).min(previous.second_entry - 1));
        let entry = last + 2 + ((choice >> 20) % 3) as i32;
        let hall = layout.depth >= 14 && (choice >> 24) % 100 < 56;
        // A separate draw changes the entry room without moving any front doors,
        // party walls, bedrooms or baths. A hall keeps its original room program.
        let living_entries =
            if !hall && version >= crate::regional::GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION {
                let draw = sample(seed, 0xc7b1_593d_046a_ef28, sale.x, sale.y);
                std::array::from_fn(|i| (draw >> (i * 16)) & 1 != 0)
            } else {
                [false; 3]
            };
        Some(Self {
            living_entries,
            walls: [first, last],
            entry,
            choice,
            hall,
        })
    }

    pub(super) fn floor(
        self,
        gallery: SharedGallery,
        layout: MixedUseLayout,
        footprint: &[Point],
        flight: StairFlight,
    ) -> (FloorPlan, Vec<DwellingPlan>) {
        let [p1, p2] = self.walls;
        let bays = [(1, p1 - 1), (p1 + 1, p2 - 1), (p2 + 1, layout.width - 2)];
        let back = layout.depth - 4;
        let rooms = bays.map(|(start, end)| {
            let i = usize::from(start > p1) + usize::from(start > p2);
            let rear = if self.hall && i == 0 { back - 2 } else { back };
            let mut bay = gallery.make_bay(layout, i, start, end);
            // Leave two full rows each for sleeping, cooking, and the living
            // area even where the enclosed vestibule shortens the first bay.
            if self.hall && i == 0 && layout.depth == 14 {
                bay.sleep_wall = 3;
            }
            RoomBay {
                bay,
                rear,
                living_entry: self.hall || self.living_entries[i],
                // Keep the kitchen counter, shelf and aisle together. Use
                // spare depth for a living room between the counter and deck.
                entry_depth: if self.living_entries[i] {
                    2 + (rear - bay.sleep_wall - 6).clamp(0, 2)
                } else {
                    2
                },
                kitchen_return: self.living_entries[i] && rear - bay.sleep_wall >= 6,
                side_bath: rear >= 12
                    && bay.second_bed_wall.is_none()
                    && (self.choice.rotate_right(8 * i as u32 + 7) % 100) < 44,
            }
        });
        let doors = [
            gallery.first_door(layout),
            gallery.second_door(layout),
            gallery
                .third_door(layout)
                .unwrap_or_else(|| gallery.second_door(layout)),
        ];
        let mut units = doors.map(|p| DwellingPlan {
            entrance: StoreyPosition {
                point: layout.world(p),
                level: 1,
            },
            cells: vec![],
        });
        let mut floor = FloorPlan {
            level: 1,
            cells: vec![],
            props: vec![],
            edges: vec![],
        };
        let head = SharedGallery::oriented_x(layout, layout.unit_door().x);
        for &point in footprint {
            let local = layout.local(point);
            let x = SharedGallery::oriented_x(layout, local.x);
            let y = local.y;
            let offset = x - head;
            if self.hall
                && y == back + 3
                && (3..self.entry - head).contains(&offset)
                && (offset as u64 + (self.choice >> 36)) % 4 <= 1
            {
                let interior = layout.world(Point::new(local.x, y - 1));
                floor
                    .edges
                    .push(FloorEdge::new(interior, point, FloorEdgeKind::Window));
                continue;
            }
            let i = self.walls.partition_point(|wall| x > *wall);
            let room = rooms[i];
            let kind = if flight.treads.contains(&point) {
                FloorCellKind::Opening
            } else if doors.contains(&local) {
                FloorCellKind::Door
            } else if (0..layout.width).contains(&x) && y <= room.rear {
                if x == 0
                    || x == layout.width - 1
                    || self.walls.contains(&x)
                    || y == 0
                    || y == room.rear
                {
                    FloorCellKind::Wall
                } else {
                    room.cell(x, y)
                }
            } else if self.hall && x == p1 && y <= back {
                FloorCellKind::Wall
            } else if let Some(cell) = self.shared_cell(x - head, y - back, self.entry - head) {
                cell
            } else {
                continue;
            };
            if y <= room.rear && kind.walkable() {
                units[i].cells.push(point);
            }
            floor.cells.push(FloorCell { point, kind });
        }
        for (i, room) in rooms.iter().enumerate() {
            units[i].cells.sort_unstable();
            if self.living_entries[i] && room.side_bath {
                floor.props.push(room.seat(layout, doors[i]));
            }
            for (u, y, role) in room.furnishings() {
                let x = SharedGallery::oriented_x(layout, room.bay.x(u));
                floor.props.push(PropSlot {
                    point: layout.world(Point::new(x, y)),
                    role,
                    facing: if layout.facing > 0 { 2 } else { 0 },
                });
            }
        }
        floor.cells.sort_unstable_by_key(|c| c.point);
        floor.edges.sort_unstable_by_key(|edge| (edge.a, edge.b));
        face_aisles(&mut floor);
        (floor, units.to_vec())
    }

    /// Coordinates from the old private threshold, positive toward the rear.
    fn shared_cell(self, x: i32, y: i32, end: i32) -> Option<FloorCellKind> {
        use FloorCellKind::{Door, Room, Wall};
        let common = Room(RoomKind::Circulation);
        if x == 0 && (1..=3).contains(&y) {
            return Some(common);
        }
        if !self.hall {
            return ((0..=end).contains(&x) && (1..=2).contains(&y)).then_some(common);
        }
        if (x, y) == (0, 0) {
            return Some(Door);
        }
        if (y == -1 && (0..=2).contains(&x))
            || (x, y) == (2, 0)
            || ((1..=2).contains(&y) && (2..=end).contains(&x))
        {
            return Some(common);
        }
        // Physical end walls and roofed hall boundaries between private bays,
        // the outside landing, and the unoccupied remainder of the roof.
        (((-1..=3).contains(&x) && (-1..=0).contains(&y))
            || ((1..=end + 1).contains(&x) && (0..=3).contains(&y)))
        .then_some(Wall)
    }
}

#[derive(Clone, Copy)]
struct RoomBay {
    bay: Bay,
    rear: i32,
    living_entry: bool,
    entry_depth: i32,
    kitchen_return: bool,
    // Place the wet room against a side wall in a deeper home. That frees the
    // entire front strip for two separately entered furnished bedrooms.
    side_bath: bool,
}

impl RoomBay {
    fn cell(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        let bay = self.bay;
        let u = (bay.x(0) - x).abs();
        // A short return shelters the kitchen worktop from the front door.
        // Keep the main aisle open beside it. Side-bath plans already have
        // a projecting wet-room wall, and shallow homes need the full aisle.
        if self.kitchen_return && !self.side_bath && y == self.rear - self.entry_depth - 1 && u < 2
        {
            return Wall;
        }
        let kind = if self.side_bath {
            let divider = (bay.end - bay.start) / 2;
            if y < bay.sleep_wall {
                if u == divider {
                    Wall
                } else {
                    Room(RoomKind::Rest)
                }
            } else if y == bay.sleep_wall {
                if u == 1 || u == divider + 2 {
                    Door
                } else {
                    Wall
                }
            } else if u <= 2 && (self.rear - 5..=self.rear - 2).contains(&y) {
                if u == 2 && y == self.rear - 3 {
                    Door
                } else if u == 2 || y == self.rear - 5 || y == self.rear - 2 {
                    Wall
                } else {
                    Room(RoomKind::Bath)
                }
            } else if y >= self.rear - 2 {
                Room(RoomKind::Kitchen)
            } else {
                Room(RoomKind::Living)
            }
        } else {
            bay.cell(x, y, self.rear)
        };
        match (self.living_entry, kind) {
            (true, Room(RoomKind::Kitchen)) => Room(RoomKind::Living),
            (true, Room(RoomKind::Living)) if y < self.rear - self.entry_depth => {
                Room(RoomKind::Kitchen)
            }
            _ => kind,
        }
    }

    /// A side-bath home has its table at the end opposite the bath. Back the
    /// seat onto the deck wall, leaving the short aisles behind both fixtures
    /// connected. If the door occupies that wall, sit beside the table instead.
    fn seat(self, layout: MixedUseLayout, door: Point) -> PropSlot {
        let last = self.bay.end - self.bay.start;
        let x = |u| SharedGallery::oriented_x(layout, self.bay.x(u));
        if let Some(u) = (4..last - 1)
            .filter(|&u| x(u).abs_diff(door.x) >= 2)
            .min_by_key(|u| (2 * u - last).abs())
        {
            PropSlot {
                point: layout.world(Point::new(x(u), self.rear - 1)),
                role: PropRole::Chair,
                facing: if layout.facing > 0 { 0 } else { 2 },
            }
        } else {
            PropSlot {
                point: layout.world(Point::new(x(last), self.rear - 3)),
                role: PropRole::Chair,
                facing: if x(last - 1) > x(last) { 1 } else { 3 },
            }
        }
    }

    fn furnishings(self) -> Vec<(i32, i32, PropRole)> {
        let bay = self.bay;
        if !self.side_bath {
            let mut items = bay.furnishings(self.rear);
            if self.living_entry {
                for (_, y, role) in &mut items {
                    if *y == self.rear - 2 {
                        *role = if *role == PropRole::Counter {
                            PropRole::Table
                        } else {
                            PropRole::Chair
                        };
                    } else if *y > bay.sleep_wall {
                        *role = if *role == PropRole::Table {
                            PropRole::Counter
                        } else {
                            PropRole::Shelf
                        };
                    }
                }
            }
            return items;
        }
        let last = bay.end - bay.start;
        let (front, back) = if self.living_entry {
            (PropRole::Counter, PropRole::Table)
        } else {
            (PropRole::Table, PropRole::Counter)
        };
        vec![
            (0, 1, PropRole::Cot),
            (last, 1, PropRole::Cot),
            (0, self.rear - 4, PropRole::Counter),
            (last, bay.sleep_wall + 1, front),
            (last, self.rear - 2, back),
        ]
    }
}
