//! Fit the main registration room to the already signed public pavilion.
use super::{FloorCellKind, Point, PropSlot, Rect, Site};
use crate::PropRole;
use std::collections::{BTreeMap, BTreeSet};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum HospitalAdmissionTier {
    Compact,
    Standard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HospitalAdmissionDirectory {
    pub wall: Point,
    /// Cardinal direction from the opaque support toward the reader.
    pub facing: [i32; 2],
    pub read: Point,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HospitalAdmission {
    pub door: Point,
    /// The first floor cell inside the door.
    pub room: Point,
    pub room_cells: Vec<Point>,
    /// The opposite signed examination door reached through the public hall.
    pub exam: Option<Point>,
    /// Lowered segment at model-local -X and standing segment at +X.
    pub desk: [PropSlot; 2],
    pub visitor: [Point; 2],
    pub clerk: [Point; 2],
    pub clerk_seat: PropSlot,
    /// In walking order from the doorway toward the lowered work surface.
    pub queue: Vec<Point>,
    pub seats: Vec<PropSlot>,
    pub companion: Point,
    pub directory: Option<HospitalAdmissionDirectory>,
    pub tier: HospitalAdmissionTier,
}

type Cell = (i32, i32);

/// Columns run from the hall toward the wing end. Rows follow the main hall.
#[derive(Clone, Copy)]
struct Room {
    site: Site,
    width: i32,
    depth: i32,
    origin: Cell,
    across: i32,
    entry_row: i32,
}

impl Room {
    fn world(self, (column, row): Cell) -> Point {
        self.site
            .at(self.origin.0 + self.across * column, self.origin.1 + row)
    }

    fn floor(self, (column, row): Cell) -> bool {
        (0..self.width).contains(&column) && (0..self.depth).contains(&row)
    }

    fn reachable(self, solid: &BTreeSet<Cell>, allowed: impl Fn(Cell) -> bool) -> BTreeSet<Cell> {
        let start = (0, self.entry_row);
        let mut seen = BTreeSet::from([start]);
        let mut pending = vec![start];
        while let Some((column, row)) = pending.pop() {
            for next in [
                (column + 1, row),
                (column - 1, row),
                (column, row + 1),
                (column, row - 1),
            ] {
                if self.floor(next) && !solid.contains(&next) && allowed(next) && seen.insert(next)
                {
                    pending.push(next);
                }
            }
        }
        seen
    }

    fn slot(self, at: Cell, (column, row): Cell, role: PropRole) -> PropSlot {
        PropSlot {
            point: self.world(at),
            role,
            facing: self.site.facing(column * self.across, row),
        }
    }

    fn fit(
        self,
        tier: HospitalAdmissionTier,
        walls: &BTreeMap<Point, FloorCellKind>,
    ) -> Option<HospitalAdmission> {
        use HospitalAdmissionTier::*;
        let (desk_column, seat_row, count) = match tier {
            Compact => (self.width - 4, self.depth - 1, 3),
            Standard => (self.width - 3, 0, 4),
        };
        let lowered_row = self.entry_row + 1;
        let row_step = if seat_row == 0 { 1 } else { -1 };
        let rows = [lowered_row, lowered_row + self.across];
        let desk = rows.map(|row| (desk_column, row));
        let visitor = rows.map(|row| (desk_column - 1, row));
        let clerk = rows.map(|row| (desk_column + 1, row));
        let clerk_seat = (desk_column + 2, lowered_row);
        let seats: Vec<_> = (1..=count).map(|column| (column, seat_row)).collect();
        let seat_approaches = seats.iter().map(|&(column, row)| (column, row + row_step));
        let companion = (count + 1, seat_row);
        let turning = [
            companion,
            (companion.0 + 1, seat_row),
            (companion.0, seat_row + row_step),
            (companion.0 + 1, seat_row + row_step),
        ];
        let queue: Vec<_> = (2..desk_column - 1)
            .map(|column| (column, lowered_row))
            .collect();
        let solid: BTreeSet<_> = desk
            .into_iter()
            .chain([clerk_seat])
            .chain(seats.iter().copied())
            .collect();
        let landing = [(0, self.entry_row), (1, self.entry_row)];
        if queue.len() < 2
            || solid.len() != 3 + seats.len()
            || solid.iter().any(|&cell| !self.floor(cell))
            || visitor
                .into_iter()
                .chain(clerk)
                .chain(landing)
                .chain(turning)
                .chain(seat_approaches)
                .chain(queue.iter().copied())
                .any(|cell| !self.floor(cell) || solid.contains(&cell))
            || seats.iter().any(|&(column, row)| {
                walls.get(&self.world((column, row - row_step))) != Some(&FloorCellKind::Wall)
            })
        {
            return None;
        }

        let reached = self.reachable(&solid, |_| true);
        let public = self.reachable(&solid, |(column, _)| column < desk_column);
        if reached.len() + solid.len() != (self.width * self.depth) as usize
            || visitor
                .iter()
                .chain(&queue)
                .any(|cell| !public.contains(cell))
            || turning
                .iter()
                .any(|cell| queue.contains(cell) || visitor.contains(cell))
        {
            return None;
        }

        let directory_row = if seat_row == 0 { self.depth - 1 } else { 0 };
        let directory = (1..desk_column).find_map(|column| {
            let read = (column, directory_row);
            let wall = (column, directory_row + row_step);
            (!solid.contains(&read)
                && !turning.contains(&read)
                && !queue.contains(&read)
                && !visitor.contains(&read)
                && walls.get(&self.world(wall)) == Some(&FloorCellKind::Wall))
            .then(|| {
                let wall = self.world(wall);
                let read = self.world(read);
                HospitalAdmissionDirectory {
                    wall,
                    facing: [read.x - wall.x, read.y - wall.y],
                    read,
                }
            })
        });

        let mut room_cells = Vec::new();
        for row in 0..self.depth {
            room_cells.extend((0..self.width).map(|column| self.world((column, row))));
        }
        room_cells.sort_unstable();
        Some(HospitalAdmission {
            door: self.world((-1, self.entry_row)),
            room: self.world((0, self.entry_row)),
            room_cells,
            exam: None,
            desk: desk.map(|cell| self.slot(cell, (-1, 0), PropRole::Counter)),
            visitor: visitor.map(|cell| self.world(cell)),
            clerk: clerk.map(|cell| self.world(cell)),
            clerk_seat: self.slot(clerk_seat, (-1, 0), PropRole::Chair),
            queue: queue.into_iter().map(|cell| self.world(cell)).collect(),
            seats: seats
                .into_iter()
                .map(|cell| self.slot(cell, (0, row_step), PropRole::Chair))
                .collect(),
            companion: self.world(companion),
            directory,
            tier,
        })
    }
}

pub(super) fn fit(
    site: Site,
    shape: Rect,
    entry: Cell,
    seed: u64,
    cells: &BTreeMap<Point, FloorCellKind>,
) -> Option<HospitalAdmission> {
    let across = if entry.0 + 1 == shape.x0 {
        1
    } else if entry.0 - 1 == shape.x1 {
        -1
    } else {
        return None;
    };
    let entry_row = entry.1 - shape.y0;
    let width = shape.x1 - shape.x0 + 1;
    let depth = shape.y1 - shape.y0 + 1;
    if !(0..depth).contains(&entry_row) || width < 7 || depth < 5 {
        return None;
    }
    let room = Room {
        site,
        width,
        depth,
        origin: (entry.0 + across, shape.y0),
        across,
        entry_row,
    };
    let mut tiers = [
        HospitalAdmissionTier::Standard,
        HospitalAdmissionTier::Compact,
    ];
    if seed % 2 == 1 {
        tiers.reverse();
    }
    tiers.into_iter().find_map(|tier| room.fit(tier, cells))
}
