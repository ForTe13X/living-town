use super::*;
use crate::windows::CurtainBay;

#[derive(Clone, Copy)]
pub(super) struct ScreenWall<'a> {
    pub bays: &'a [CurtainBay],
    pub entry: Point,
}

impl ScreenWall<'_> {
    /// A console can stand against a partition or an opaque bay on the outer
    /// wall. Prefer a face visible from the doorway and from the usual camera.
    pub fn backing(&self, f: &FloorPlan, p: Point, outward: u8) -> Option<(bool, bool)> {
        let q = step(p, outward);
        let (dx, dy) = DELTA[usize::from(outward)];
        if self
            .bays
            .iter()
            .any(|bay| bay.inside == p && bay.outward == (dx, dy))
        {
            return None;
        }
        let solid = match f.edge_between(p, q).map(|e| e.kind) {
            Some(FloorEdgeKind::Wall) => true,
            None => f.cell(q) == Some(FloorCellKind::Wall),
            _ => false,
        };
        solid.then(|| {
            (
                matches!(outward, 0 | 3),
                (p.x - self.entry.x) * dx + (p.y - self.entry.y) * dy > 0,
            )
        })
    }

    pub fn screen_ahead(
        &self,
        row: Row,
        f: &FloorPlan,
        room: &BTreeSet<Point>,
        occupied: &BTreeMap<Point, PropRole>,
        reserved: &BTreeSet<Point>,
    ) -> Option<(bool, bool)> {
        let mut best = None;
        for seat in row.seats() {
            let mut previous = seat;
            for depth in 1..=5 {
                let p = step(previous, row.facing);
                if !room.contains(&p) || f.edge_between(previous, p).is_some() {
                    break;
                }
                let prop = occupied.get(&p);
                if depth >= 2
                    && !reserved.contains(&p)
                    && prop.is_none_or(|r| *r == PropRole::Table)
                {
                    best = best.max(self.backing(f, p, row.facing));
                }
                if prop.is_some() {
                    break;
                }
                previous = p;
            }
        }
        best
    }

    /// Fit a single armchair against one half of a pair. The other half
    /// remains an operating square for both curtains after furniture is solid.
    pub fn window_chair(
        &self,
        seed: u64,
        routes: Passages<'_>,
        room: &BTreeSet<Point>,
        main: &SeatingGroup,
        eligible: &BTreeSet<Point>,
    ) -> Option<SeatingGroup> {
        let f = routes.floor;
        let tv = main.television?;
        let (sx, sy) = DELTA[usize::from(tv.facing)];
        let primary_view = main.viewing_lane();
        let occupied: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
        let approaches: BTreeSet<_> = f.props.iter().map(|s| step(s.point, s.facing)).collect();
        let mut candidates = Vec::new();
        for bay in self.bays {
            let seat = bay.inside;
            let (dx, dy) = bay.outward;
            let facing = DELTA.iter().position(|d| *d == (-dx, -dy))? as u8;
            let stand = step(seat, facing);
            if !eligible.contains(&seat)
                || primary_view.contains(&seat)
                || approaches.contains(&seat)
                || occupied.contains(&seat)
                || occupied.contains(&stand)
                || !room.contains(&stand)
                || f.edge_between(seat, stand).is_some()
            {
                continue;
            }
            // Only a chair looking in towards the screen, on its viewing
            // side, belongs to this group. Preserve the other sofa's sightline.
            if (seat.x - tv.point.x) * dx + (seat.y - tv.point.y) * dy <= 0
                || (seat.x - tv.point.x) * sx + (seat.y - tv.point.y) * sy <= 0
            {
                continue;
            }
            for other in self.bays.iter().filter(|b| b.outward == bay.outward) {
                let q = other.inside;
                if seat.x.abs_diff(q.x) != dy.unsigned_abs()
                    || seat.y.abs_diff(q.y) != dx.unsigned_abs()
                    || f.edge_between(seat, q).is_some()
                    || occupied.contains(&q)
                {
                    continue;
                }
                candidates.push((sample(seed, 0x67c4_987a, seat.x, seat.y), seat, facing, q));
            }
        }
        candidates.sort_unstable();
        let (roll, seat, facing, _) = candidates.into_iter().find(|&(_, seat, _, handle)| {
            super::super::room_fit::contacts_connected(
                routes,
                seat,
                &occupied,
                &BTreeSet::from([seat]),
            ) && reachable_handle(routes, self.entry, seat, handle, &occupied)
        })?;
        Some(SeatingGroup {
            seats: vec![seat],
            facing,
            form: SeatForm::Armchair,
            side_table: None,
            rug: None,
            television: None,
            coffee_table: None,
            variant: ((roll >> 8) % 8) as u8,
        })
    }
}

fn reachable_handle(
    routes: Passages<'_>,
    entry: Point,
    seat: Point,
    handle: Point,
    occupied: &BTreeSet<Point>,
) -> bool {
    let f = routes.floor;
    if seat == entry
        || occupied.contains(&entry)
        || !f.cell(entry).is_some_and(FloorCellKind::walkable)
    {
        return false;
    }
    let mut seen = BTreeSet::from([entry]);
    let mut queue = std::collections::VecDeque::from([entry]);
    while let Some(at) = queue.pop_front() {
        if at == handle {
            return true;
        }
        for side in 0..4 {
            let q = step(at, side);
            if q != seat
                && !occupied.contains(&q)
                && f.cell(q).is_some_and(FloorCellKind::walkable)
                && routes.connected(at, q)
                && seen.insert(q)
            {
                queue.push_back(q);
            }
        }
    }
    false
}
