use super::*;

/// Fit once for both templates. Both flights start and end at the same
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
                let [x, z] = bounds.center();
                let [w, d] = bounds.size();
                let margin =
                    (p.shell.max[0] - x.abs() - w / 2).min(p.shell.max[1] - z.abs() - d / 2);
                // Prefer a stair against an exterior wall and a clear rear
                // service band. Avoid forcing a full flight into a small bay.
                let compact = p.nodes.len() < 52;
                let key = i32::from(spiral != compact) * 1500
                    + margin
                    + i32::from(size[0] == 1540) * 2500
                    + bounds.max[1] / 2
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
            let outer = shell.max[axis];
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
    layouts.push(TownFloor::open(program.hall, shell, core));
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
        let boundary = sign * (shell.max[axis] - depth);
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
        let mut plan = TownFloor::open(program.hall, hall, core);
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
                cutout: None,
            });
            let opening = self.opening(p, core, room, wall, index)?;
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
        let mut room = shell;
        let mut cut = shell;
        let mut walls = [shell; 2];
        for i in 0..2 {
            let extent = if self.axis == i {
                self.depth
            } else {
                self.wash_width
            };
            let extent = extent.min(shell.size()[i] - 2420);
            if extent < 2120 {
                return None;
            }
            let edge = sign[i] * (shell.max[i] - extent);
            if sign[i] > 0 {
                room.min[i] = edge;
                cut.min[i] = edge - PARTITION_MM;
                walls[i].min[i] = edge - PARTITION_MM;
                walls[i].max[i] = edge;
            } else {
                room.max[i] = edge;
                cut.max[i] = edge + PARTITION_MM;
                walls[i].min[i] = edge;
                walls[i].max[i] = edge + PARTITION_MM;
            }
        }
        if p.blocks_entrance(cut) || core.is_some_and(|s| cut.intersects(s.bounds)) {
            return None;
        }
        let mut plan = TownFloor::open(program.hall, shell, core);
        plan.rooms[0].cutout = Some(cut);
        plan.rooms.push(TownRoom {
            kind: RoomKind::Bath,
            bounds: room,
            cutout: None,
        });
        let t = 1 - self.axis;
        let mut back = walls[t];
        back.min[self.axis] = room.min[self.axis];
        back.max[self.axis] = room.max[self.axis];
        let mut front = walls[self.axis];
        front.min[t] = cut.min[t];
        front.max[t] = cut.max[t];
        let opening = self.opening(p, core, room, front, 1)?;
        let mut left = front;
        left.max[t] = opening.gap.min[t];
        let mut right = front;
        right.min[t] = opening.gap.max[t];
        plan.partitions.extend([back, left, right]);
        plan.openings.push(opening);
        Some(plan)
    }

    fn opening(
        &self,
        p: &Plate,
        core: Option<StairCore>,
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
                || (v[self.axis] - mid) * self.sign > -PARTITION_MM / 2
                || core.is_some_and(|s| s.bounds.expanded(WALK_CLEARANCE_MM).crosses(u, v))
            {
                continue;
            }
            // The useable cut must admit an oblique cardinal step on both sides.
            let center = (u[t] + v[t]) / 2;
            let half = (u[t] - v[t]).abs() / 2 + WALK_CLEARANCE_MM + 60;
            let half = half.max(560);
            if center - half < room.min[t] + 170 || center + half > room.max[t] - 170 {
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
