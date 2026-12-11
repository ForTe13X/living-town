use super::{Department, Rect, Site};
use crate::{PropRole, PropSlot, RoomKind};
use std::collections::BTreeSet;

type Cell = (i32, i32);

struct Furnish<'a> {
    site: Site,
    room: Rect,
    threshold_inside: Cell,
    props: &'a mut Vec<PropSlot>,
    solid: BTreeSet<Cell>,
    keep_clear: BTreeSet<Cell>,
    check_each_placement: bool,
}

impl Furnish<'_> {
    fn put(&mut self, (x, y): Cell, (dx, dy): Cell, role: PropRole) {
        self.solid.insert((x, y));
        self.props.push(PropSlot {
            point: self.site.at(x, y),
            role,
            facing: self.site.facing(dx, dy),
        });
    }

    /// Every unoccupied room cell must connect to the inside of its door.
    /// Use a solid border so expansion between rows cannot wrap at either wall.
    fn floor_connected(&self, proposed: &[Cell]) -> bool {
        let r = self.room;
        let width = (r.x1 - r.x0 + 1) as usize;
        let height = (r.y1 - r.y0 + 1) as usize;
        let stride = width + 2;
        let index = |(x, y): Cell| (y - r.y0 + 1) as usize * stride + (x - r.x0 + 1) as usize;
        let mut open = vec![false; stride * (height + 2)];
        for row in 1..=height {
            open[row * stride + 1..row * stride + 1 + width].fill(true);
        }
        for &p in self.solid.iter().chain(proposed) {
            open[index(p)] = false;
        }
        let entry = index(self.threshold_inside);
        if !open[entry] {
            return false;
        }
        open[entry] = false;
        let mut pending = vec![entry];
        let mut reached = 0;
        while let Some(p) = pending.pop() {
            reached += 1;
            for neighbor in [p - 1, p + 1, p - stride, p + stride] {
                if open[neighbor] {
                    open[neighbor] = false;
                    pending.push(neighbor);
                }
            }
        }
        reached == width * height - self.solid.len() - proposed.len()
    }

    fn fixture(&mut self, at: Cell, facing: Cell, role: PropRole) -> bool {
        let work = (at.0 + facing.0, at.1 + facing.1);
        if self.room.contains(at)
            && self.room.contains(work)
            && !self.solid.contains(&at)
            && !self.keep_clear.contains(&at)
            && !self.solid.contains(&work)
            && !self.keep_clear.contains(&work)
            && (!self.check_each_placement || self.floor_connected(&[at]))
        {
            self.put(at, facing, role);
            self.keep_clear.insert(work);
            return true;
        }
        false
    }

    fn bed(&mut self, x: i32, y: i32, along: i32) -> bool {
        let head = (x, y);
        let foot = (x, y + along);
        if [head, foot].iter().any(|p| {
            !self.room.contains(*p) || self.solid.contains(p) || self.keep_clear.contains(p)
        }) {
            return false;
        }
        if self.check_each_placement && !self.floor_connected(&[head, foot]) {
            return false;
        }
        for dx in [1, -1] {
            let work = [(x + dx, y), (x + dx, y + along)];
            if work
                .iter()
                .all(|p| self.room.contains(*p) && !self.solid.contains(p))
            {
                self.put(head, (dx, 0), PropRole::Cot);
                self.put(foot, (0, -along), PropRole::BedFoot);
                self.keep_clear.extend(work);
                return true;
            }
        }
        false
    }

    fn ward(&mut self, large: bool, roll: u64) {
        let r = self.room;
        let width = r.x1 - r.x0 + 1;
        let height = r.y1 - r.y0 + 1;
        let fit = (width + 2) / 4;
        let requested = if large {
            6 + (roll % 5) as i32
        } else {
            1 + (roll % 4) as i32
        };
        let total = requested.min(2 * fit);
        // Keep a centered headwall run at the four-tile pitch prevalent in the
        // observed cohort. Two full bed lengths face a three-tile central aisle.
        for (row, along, count) in [(r.y0, 1, (total + 1) / 2), (r.y1, -1, total / 2)] {
            if height < 5 && along < 0 {
                continue;
            }
            let start = r.x0 + (width - 1 - (count - 1) * 4) / 2;
            for i in 0..count {
                let center = start + i * 4;
                for dx in [0, -1, 1, -2, 2] {
                    let x = center + dx;
                    // Every side of a bed head is a possible resting position.
                    // A resting patient must leave the ward's doorway passable.
                    let clear = !large
                        || x.abs_diff(self.threshold_inside.0)
                            + row.abs_diff(self.threshold_inside.1)
                            > 1;
                    if clear && self.bed(x, row, along) {
                        break;
                    }
                }
            }
        }
        // Restocking a ward needs one cabinet with a clear working side.
        // Start on the short wall, away from the opposing rows of beds.
        let middle = (r.y0 + r.y1) / 2;
        let mut rows: Vec<_> = (r.y0..=r.y1).collect();
        rows.sort_by_key(|y| (y.abs_diff(middle), *y));
        for y in rows {
            if self.fixture((r.x0, y), (1, 0), PropRole::Shelf)
                || self.fixture((r.x1, y), (-1, 0), PropRole::Shelf)
            {
                break;
            }
        }
        for x in (r.x0..=r.x1).step_by(4) {
            self.fixture((x, r.y1), (0, -1), PropRole::Table);
        }
        self.fixture((r.x1, (r.y0 + r.y1) / 2), (-1, 0), PropRole::Chair);
    }

    fn service(&mut self, kind: RoomKind) {
        use PropRole::*;
        use RoomKind::*;
        let r = self.room;
        let mid = (r.x0 + r.x1) / 2;
        let center = (r.y0 + r.y1) / 2;
        let (front, back) = match kind {
            Reception => (Counter, Chair),
            Examination => (Counter, Lamp),
            Nursing => (Counter, Shelf),
            Storage => (Shelf, Shelf),
            Kitchen => (Counter, Table),
            Bath => (Counter, Shelf),
            Service | Workshop => (Table, Shelf),
            Staff | Meeting => (Table, Chair),
            _ => (Counter, Chair),
        };
        for x in (r.x0..=r.x1).step_by(3) {
            self.fixture((x, r.y0), (0, 1), front);
            self.fixture((x, r.y1), (0, -1), back);
        }
        if kind == Examination && r.x1 - r.x0 >= 4 {
            self.bed(r.x1, center, 1);
        }
        if matches!(kind, Reception | Meeting | Staff | Nursing | Examination) {
            self.fixture((r.x0, center), (1, 0), Chair);
        }
        if kind == Reception {
            self.fixture((mid, r.y1 - 2), (0, -1), Chair);
        }
    }
}

pub(super) fn fit(
    site: Site,
    r: Rect,
    use_: Department,
    entry: Cell,
    roll: u64,
    props: &mut Vec<PropSlot>,
) {
    let start = (entry.0.clamp(r.x0, r.x1), entry.1.clamp(r.y0, r.y1));
    let dir = (start.0 - entry.0, start.1 - entry.1);
    // First keep the established layout if its finished floor is connected. Only
    // a broken layout is refitted, rejecting individual footprints that cut a route.
    let start_len = props.len();
    for check_each_placement in [false, true] {
        let mut furniture = Furnish {
            site,
            room: r,
            threshold_inside: start,
            props,
            solid: BTreeSet::new(),
            check_each_placement,
            keep_clear: BTreeSet::from([start, (start.0 + dir.0, start.1 + dir.1)]),
        };
        // Preserve the receiving threshold as well as the interior hall door.
        if use_.kind == RoomKind::Storage && r.contains((35, 91)) {
            furniture.keep_clear.extend([(35, 91), (34, 91)]);
        }
        if use_.kind == RoomKind::Ward {
            furniture.ward(use_.open_ward, roll);
        } else {
            furniture.service(use_.kind);
        }
        if check_each_placement || furniture.floor_connected(&[]) {
            return;
        }
        furniture.props.truncate(start_len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;

    #[test]
    fn furnishings_leave_a_route_from_the_corner_beside_a_bed() {
        let site = Site {
            entrance: Point::new(0, 0),
            inward: [0, 1],
        };
        let mut props = Vec::new();
        let mut room = Furnish {
            site,
            room: Rect::new(0, 2, 0, 2),
            threshold_inside: (2, 2),
            props: &mut props,
            solid: BTreeSet::new(),
            keep_clear: BTreeSet::from([(2, 2)]),
            check_each_placement: true,
        };
        room.put((1, 0), (0, 1), PropRole::Table);
        // The opening at (0,1) is the only route from the corner. Both proposals
        // have free working squares, including the two beside the bed.
        assert!(!room.fixture((0, 1), (0, 1), PropRole::Shelf));
        assert!(!room.bed(0, 1, 1));
        assert!(room.fixture((2, 0), (0, 1), PropRole::Shelf));
        assert_eq!(room.props.len(), 2);
    }
}
