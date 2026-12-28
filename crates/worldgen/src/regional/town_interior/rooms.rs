use super::*;
mod compact;
mod suites;
pub(super) use compact::infill;
pub(super) use suites::private_rooms;

/// Fit once for every band. Both flights start and end at the same
/// landing. A compact winding stair serves narrow rowhouse bays.
pub(super) fn stair_options(p: &Plate) -> impl Iterator<Item = StairCore> + '_ {
    let landing = p.nodes[p.stair.unwrap_or(p.entry)].local;
    let mut options = vec![];
    for (spiral, size) in [
        (false, [1900, 2870]),
        (true, [1760, 1760]),
        (true, [1540, 1540]),
    ] {
        for turn in 0..4 {
            for shift in [0, -380, 380, -580, 580] {
                let [dx, dz] = rotate([shift, -size[1] / 2 - 355], turn);
                let bounds = FloorRect::centered(
                    [landing[0] + dx, landing[1] + dz],
                    oriented_size(size, turn),
                );
                if !p.shell.encloses(bounds) || p.blocks_entrance(bounds) {
                    continue;
                }
                let margin = (0..2)
                    .map(|i| (p.shell.max[i] - bounds.max[i]).min(bounds.min[i] - p.shell.min[i]))
                    .min()
                    .unwrap();
                // Prefer a stair against an exterior wall and a clear rear
                // service band. Avoid forcing a full flight into a small bay.
                let compact = p.nodes.len() < 52;
                let key = i32::from(spiral != compact) * 1500
                    + margin
                    + i32::from(size[0] == 1540) * 2500
                    + (bounds.max[1] - p.shell.center()[1]) / 2
                    + shift.abs() / 3;
                options.push((
                    key,
                    StairCore {
                        bounds,
                        quarter_turns: turn,
                        spiral,
                    },
                ));
            }
        }
    }
    options.sort_by_key(|o| o.0);
    options
        .into_iter()
        .map(|(_, s)| s)
        .filter(|s| Circulation::new(p).reserve(s.bounds, None))
}

#[derive(Clone, Copy)]
struct Band {
    axis: usize,
    sign: i32,
    depth: i32,
    bays: i32,
    wash_width: i32,
    score: i32,
}

pub(super) fn layouts(p: &Plate, core: Option<StairCore>, program: &Program) -> Vec<TownFloor> {
    // A service band with every door directly off the main room. Try both
    // axes and both ends. Landings and the entrance always stay in the hall.
    let shell = p.shell;
    let wash = program.wash_fittings();
    let wash_width = match wash {
        0 => 0,
        1 | 2 => 2650,
        3 => 2960,
        _ => 3650,
    };
    let bed_count = program.count(NonGridFixtureKind::Bed) as i32;
    let max_bays = if program.wing.is_none() {
        0
    } else {
        bed_count.max(1)
    };
    let mut bands = vec![];
    for axis in [1, 0] {
        let span = shell.size()[1 - axis];
        let full = shell.size()[axis];
        for sign in [1, -1] {
            let outer = shell.boundary(axis, sign) * sign;
            let entry = p.nodes[p.entry].local[axis] * sign;
            let mut limit = outer - entry - 920;
            if let Some(landing) = p.stair {
                limit = limit.min(outer - p.nodes[landing].local[axis] * sign - 620);
            }
            if let Some(s) = core {
                let extent = if sign > 0 {
                    s.bounds.max[axis]
                } else {
                    -s.bounds.min[axis]
                };
                limit = limit.min(outer - extent - 220);
            }
            let bays = ((span - wash_width) / 2970).clamp(0, max_bays);
            let target = if bays > 0 {
                (full * 43 / 100).clamp(3400, 4600)
            } else {
                2950
            };
            let available = limit.min(full - 3100).min(target);
            let min_depth = if bays > 0 { 2730 } else { 2120 };
            if available < min_depth || (bays == 0 && (wash == 0 || span > 6200)) {
                continue;
            }
            for trim in [0, 270, 550] {
                let depth = available - trim;
                if depth < min_depth {
                    continue;
                }
                let score = bays * 3400 + depth - entry / 3 - trim
                    + if axis == 1 && sign == 1 { 1350 } else { 0 };
                bands.push(Band {
                    axis,
                    sign,
                    depth,
                    bays,
                    wash_width,
                    score,
                });
            }
        }
    }
    bands.sort_by_key(|b| std::cmp::Reverse(b.score));
    let mut layouts: Vec<_> = bands
        .into_iter()
        .filter_map(|b| b.layout(p, core, program))
        .collect();
    if wash > 0 {
        for trim in [0, 380, 710] {
            if trim > 0 && p.nodes.len() >= 55 {
                break;
            }
            for sign in [[1, 1], [-1, 1], [1, -1], [-1, -1]] {
                for axis in [1, 0] {
                    let depth = match wash {
                        2 => 2780,
                        3 => 3340,
                        _ => 3840,
                    };
                    let band = Band {
                        axis,
                        sign: sign[axis],
                        depth: depth - trim,
                        bays: 0,
                        wash_width: wash_width - trim,
                        score: 0,
                    };
                    if let Some(plan) = band.corner(p, core, program, sign) {
                        layouts.push(plan);
                    }
                }
            }
        }
    }
    layouts.push(TownFloor::open(p, program.hall, shell, core));
    layouts
}

impl Band {
    fn layout(&self, p: &Plate, core: Option<StairCore>, program: &Program) -> Option<TownFloor> {
        let Self {
            axis,
            sign,
            depth,
            bays,
            wash_width,
            ..
        } = *self;
        let lateral = 1 - axis;
        let shell = p.shell;
        let boundary = shell.boundary(axis, sign) - sign * depth;
        let mut hall = shell;
        let mut suite = shell;
        let r = PARTITION_MM / 2;
        if sign > 0 {
            hall.max[axis] = boundary - r;
            suite.min[axis] = boundary + r;
        } else {
            hall.min[axis] = boundary + r;
            suite.max[axis] = boundary - r;
        }
        let mut plan = TownFloor::open(p, program.hall, hall, core);
        let width = shell.size()[lateral];
        let mut start = shell.min[lateral];
        let total = bays + i32::from(wash_width > 0);
        for k in 0..total {
            let mut room = suite;
            let kind = if k == bays {
                RoomKind::Bath
            } else {
                program.wing?
            };
            let mut end = shell.max[lateral];
            if k + 1 < total {
                let mid = shell.min[lateral] + (width - wash_width) * (k + 1) / bays;
                let mut divider = suite;
                divider.min[lateral] = mid - r;
                divider.max[lateral] = mid + r;
                plan.partitions.push(divider);
                end = mid - r;
            }
            room.min[lateral] = start;
            room.max[lateral] = end;
            let mut wall = room;
            wall.min[axis] = boundary - r;
            wall.max[axis] = boundary + r;
            if k > 0 {
                wall.min[lateral] -= PARTITION_MM;
            }
            let index = plan.rooms.len();
            plan.rooms.push(TownRoom {
                kind,
                bounds: room,
                cutouts: [None; 4],
            });
            let opening = self.opening(p, &plan, room, wall, index)?;
            let mut left = wall;
            left.max[lateral] = opening.gap.min[lateral];
            let mut right = wall;
            right.min[lateral] = opening.gap.max[lateral];
            plan.partitions.extend([left, right]);
            plan.openings.push(opening);
            start = end + PARTITION_MM;
        }
        Some(plan)
    }

    fn corner(
        &self,
        p: &Plate,
        core: Option<StairCore>,
        program: &Program,
        sign: Local,
    ) -> Option<TownFloor> {
        let shell = p.shell;
        let mut cut = shell;
        for (i, direction) in sign.into_iter().enumerate() {
            let extent = if self.axis == i {
                self.depth
            } else {
                self.wash_width
            };
            if extent > shell.size()[i] - 1600 || extent < 980 {
                return None;
            }
            cut.set_boundary(
                i,
                -direction,
                shell.boundary(i, direction) - direction * (extent + PARTITION_MM),
            );
        }
        let plan = TownFloor::open(p, program.hall, p.shell, core);
        self.add_room(p, &plan, cut, RoomKind::Bath)
    }

    /// Carve a bay against an existing outside wall. The other three
    /// sides only need partitions where they face the common area.
    fn add_room(
        &self,
        p: &Plate,
        base: &TownFloor,
        cut: FloorRect,
        kind: RoomKind,
    ) -> Option<TownFloor> {
        let hall = &base.rooms[0];
        let slot = hall.cutouts.iter().position(Option::is_none)?;
        if !hall.encloses(cut)
            || p.blocks_entrance(cut)
            || base.obstacles().any(|r| cut.intersects(r))
        {
            return None;
        }
        let local = |q: Point| p.nodes[p.index(q)].local;
        if base.openings.iter().any(|g| cut.contains(local(g.outside)))
            || base
                .fixtures
                .iter()
                .any(|f| cut.crosses(local(f.point), f.bounds.center()))
        {
            return None;
        }
        let mut plan = base.clone();
        plan.rooms[0].cutouts[slot] = Some(cut);
        let mut room = cut;
        let n = self.axis;
        let t = 1 - n;
        let rear = cut.boundary(n, self.sign);
        debug_assert_eq!(rear, hall.bounds.boundary(n, self.sign));
        let edge = cut.boundary(n, -self.sign) + self.sign * PARTITION_MM;
        room.set_boundary(n, -self.sign, edge);
        let mut front = cut;
        front.set_boundary(n, self.sign, edge);
        for side in [-1, 1] {
            let bound = cut.boundary(t, side);
            if bound == hall.bounds.boundary(t, side) {
                continue;
            }
            let mut wall = room;
            let jamb = bound - side * PARTITION_MM;
            wall.set_boundary(t, -side, jamb);
            room.set_boundary(t, side, jamb);
            plan.partitions.push(wall);
        }
        let index = plan.rooms.len();
        plan.rooms.push(TownRoom {
            kind,
            bounds: room,
            cutouts: [None; 4],
        });
        let opening = self.opening(p, &plan, room, front, index)?;
        let mut left = front;
        left.max[t] = opening.gap.min[t];
        let mut right = front;
        right.min[t] = opening.gap.max[t];
        plan.partitions.extend([left, right]);
        plan.openings.push(opening);
        Some(plan)
    }

    fn opening(
        &self,
        p: &Plate,
        plan: &TownFloor,
        room: FloorRect,
        wall: FloorRect,
        index: usize,
    ) -> Option<RoomOpening> {
        let t = 1 - self.axis;
        let mid = wall.center()[self.axis];
        let mut best = None;
        let mut least = i32::MAX;
        for (i, j, _) in p.edges() {
            let (a, b) = (&p.nodes[i], &p.nodes[j]);
            let (inside, outside) =
                if a.local[self.axis] * self.sign > b.local[self.axis] * self.sign {
                    (a, b)
                } else {
                    (b, a)
                };
            let (u, v) = (inside.local, outside.local);
            if !room.contains(u)
                || !plan.rooms[0].contains(v)
                || (v[self.axis] - mid) * self.sign > -PARTITION_MM / 2
                || plan
                    .core
                    .is_some_and(|s| s.bounds.expanded(WALK_CLEARANCE_MM).crosses(u, v))
            {
                continue;
            }
            // The useable cut must admit an oblique cardinal step on both sides.
            let center = (u[t] + v[t]) / 2;
            let half = (u[t] - v[t]).abs() / 2 + WALK_CLEARANCE_MM + 60;
            let half = half.max(560);
            if center - half < room.min[t] + 115 || center + half > room.max[t] - 115 {
                continue;
            }
            let cost = (center - room.center()[t]).abs() + (u[t] - v[t]).abs() / 2;
            if cost >= least {
                continue;
            }
            let mut gap = wall;
            gap.min[t] = center - half;
            gap.max[t] = center + half;
            least = cost;
            best = Some(RoomOpening {
                room: index,
                gap,
                inside: inside.point,
                outside: outside.point,
            });
        }
        best
    }
}
