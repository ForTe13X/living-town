//! Two separate flats opening directly onto the same rear gallery.
//! The ground shop, stock anchor and stair belong to the v35 admitted parcel.
use super::*;

mod three;
use three::ThirdFlat;

const GALLERY: u64 = 0x5ec8_750f_c081_31a9;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct SharedGallery {
    party: i32,
    second_entry: i32,
    choices: u64,
    third: Option<ThirdFlat>,
}

/// Coordinates increase away from the bath side of this flat. Flipping one
/// bay independently places kitchens and wet rooms on different party walls.
#[derive(Clone, Copy)]
struct Bay {
    start: i32,
    end: i32,
    reversed: bool,
    sleep_wall: i32,
    bath_width: i32,
    second_bed_wall: Option<i32>,
}

impl SharedGallery {
    pub(super) fn fit(layout: MixedUseLayout, seed: u64) -> Option<Self> {
        layout.transverse?;
        if layout.width < 17 || layout.depth < 13 {
            return None;
        }
        let sale = layout.world(Point::new(layout.shop_x, 0));
        let roll = sample(seed, GALLERY, sale.x, sale.y);
        if roll % 100 >= 76 {
            return None;
        }
        let party = (layout.width / 2 + ((roll >> 8) % 3) as i32 - 1).clamp(7, layout.width - 8);
        Some(Self {
            party,
            second_entry: party + 2 + ((roll >> 10) & 1) as i32,
            choices: roll >> 13,
            third: None,
        })
    }

    pub(super) fn fit_third(self, layout: MixedUseLayout, seed: u64, version: u32) -> Self {
        Self {
            third: ThirdFlat::fit(layout, self, seed, version),
            ..self
        }
    }

    pub(super) fn unit_count(self) -> u8 {
        2 + u8::from(self.third.is_some())
    }

    pub(super) fn has_hall(self) -> bool {
        self.third.is_some_and(|t| t.hall)
    }

    pub(super) fn first_door(self, layout: MixedUseLayout) -> Point {
        let mut p = layout.unit_door();
        if self.has_hall() {
            p.y -= 2;
        }
        p
    }

    pub(super) fn third_door(self, layout: MixedUseLayout) -> Option<Point> {
        let t = self.third?;
        Some(Point::new(
            Self::oriented_x(layout, t.entry),
            layout.depth - 4,
        ))
    }

    // Measured across the frontage starting at the side used by the flight.
    fn oriented_x(layout: MixedUseLayout, x: i32) -> i32 {
        if layout.inward > 0 {
            x
        } else {
            layout.width - 1 - x
        }
    }

    pub(super) fn second_door(self, layout: MixedUseLayout) -> Point {
        Point::new(
            Self::oriented_x(layout, self.second_entry),
            layout.depth - 4,
        )
    }

    fn bay(self, layout: MixedUseLayout, index: usize) -> Bay {
        let (start, end) = if index == 0 {
            (1, self.party - 1)
        } else {
            (self.party + 1, layout.width - 2)
        };
        self.make_bay(layout, index, start, end)
    }

    fn make_bay(self, layout: MixedUseLayout, index: usize, start: i32, end: i32) -> Bay {
        let roll = self.choices >> (index * 9);
        let width = end - start + 1;
        let bath_width = 2 + i32::from(width >= 9 && roll & 2 != 0);
        let second_bed_wall = (width >= bath_width + 8 && roll & 4 != 0)
            .then_some(bath_width + 2 + (width - bath_width - 3) / 2);
        Bay {
            start,
            end,
            reversed: roll & 1 != 0,
            sleep_wall: 4 + i32::from(layout.depth >= 16 && roll & 8 != 0),
            bath_width,
            second_bed_wall,
        }
    }

    pub(super) fn floor(
        self,
        layout: MixedUseLayout,
        footprint: &[Point],
        flight: StairFlight,
    ) -> (FloorPlan, Vec<DwellingPlan>) {
        if let Some(third) = self.third {
            return third.floor(self, layout, footprint, flight);
        }
        let first = layout.world(layout.unit_door());
        let second = layout.world(self.second_door(layout));
        let deck_start = Self::oriented_x(layout, layout.local(first).x);
        let back_wall = layout.depth - 4;
        let bays = [self.bay(layout, 0), self.bay(layout, 1)];
        let mut units = [first, second].map(|point| DwellingPlan {
            entrance: StoreyPosition { point, level: 1 },
            cells: Vec::new(),
        });
        let mut floor = FloorPlan {
            level: 1,
            cells: Vec::new(),
            props: Vec::new(),
            edges: Vec::new(),
        };
        for &point in footprint {
            let local = layout.local(point);
            let x = Self::oriented_x(layout, local.x);
            let y = local.y;
            let kind = if flight.treads.contains(&point) {
                FloorCellKind::Opening
            } else if y > back_wall {
                let landing = x == deck_start;
                let gallery = y == back_wall + 1 && (deck_start..=self.second_entry).contains(&x);
                if !landing && !gallery {
                    continue;
                }
                FloorCellKind::Room(RoomKind::Circulation)
            } else if !(0..layout.width).contains(&x) {
                continue;
            } else if point == first || point == second {
                FloorCellKind::Door
            } else if x == 0 || x == layout.width - 1 || x == self.party || y == 0 || y == back_wall
            {
                FloorCellKind::Wall
            } else {
                bays[usize::from(x > self.party)].cell(x, y, back_wall)
            };
            if y <= back_wall && kind.walkable() {
                units[usize::from(x > self.party)].cells.push(point);
            }
            floor.cells.push(FloorCell { point, kind });
        }
        floor.cells.sort_unstable_by_key(|cell| cell.point);
        for (index, bay) in bays.into_iter().enumerate() {
            units[index].cells.sort_unstable();
            for (u, y, role) in bay.furnishings(back_wall) {
                let x = Self::oriented_x(layout, bay.x(u));
                floor.props.push(PropSlot {
                    point: layout.world(Point::new(x, y)),
                    role,
                    facing: if layout.facing > 0 { 2 } else { 0 },
                });
            }
        }
        face_aisles(&mut floor);
        (floor, units.to_vec())
    }
}

impl Bay {
    fn x(self, u: i32) -> i32 {
        if self.reversed {
            self.end - u
        } else {
            self.start + u
        }
    }

    fn cell(self, x: i32, y: i32, back_wall: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        let u = (self.x(0) - x).abs();
        if y < self.sleep_wall {
            if u < self.bath_width {
                Room(RoomKind::Bath)
            } else if u == self.bath_width || Some(u) == self.second_bed_wall {
                Wall
            } else {
                Room(RoomKind::Rest)
            }
        } else if y == self.sleep_wall {
            if u == 1 || u == self.bath_width + 2 || self.second_bed_wall == Some(u - 1) {
                Door
            } else {
                Wall
            }
        } else if y >= back_wall - 2 {
            Room(RoomKind::Kitchen)
        } else {
            Room(RoomKind::Living)
        }
    }

    fn furnishings(self, back_wall: i32) -> Vec<(i32, i32, PropRole)> {
        let last = self.end - self.start;
        let mut slots = vec![
            (0, 1, PropRole::Counter),
            (self.bath_width + 1, 1, PropRole::Cot),
            (last, back_wall - 2, PropRole::Counter),
            (0, back_wall - 2, PropRole::Shelf),
            (0, self.sleep_wall + 1, PropRole::Table),
        ];
        if let Some(wall) = self.second_bed_wall {
            slots.push((wall + 1, 1, PropRole::Cot));
        }
        if back_wall - self.sleep_wall >= 6 {
            slots.push((0, self.sleep_wall + 2, PropRole::Chair));
        }
        slots
    }
}
