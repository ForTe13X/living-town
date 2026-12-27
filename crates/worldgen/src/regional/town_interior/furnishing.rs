use super::program::Request;
use super::*;
use NonGridFixtureKind::*;

/// Fitting envelopes include projections such as handles, pulled-out chairs,
/// hospital headboards and the bedside cabinet. A compact bed is a single
/// bed with no cabinet. Never shorten a bed or scale the vertical dimension.
impl FixturePlacement {
    pub fn size_mm(kind: NonGridFixtureKind, role: NonGridBuildingRole, compact: bool) -> Local {
        let full = match kind {
            Bed if role == NonGridBuildingRole::ClinicApothecary => [1060, 1940],
            Bed if compact => [990, 1900],
            Bed => [1700, 1900],
            Toilet => [580, 690],
            Shower => [950, 950],
            Vanity => [850, 550],
            Stove => [890, 790],
            Fridge => [750, 790],
            DiningSeat => [870, 1110],
            Workstation => [1270, 700],
            RetailShelf => [1140, 470],
            BookshopShelf => [1160, 410],
            EntertainmentSeat => [1030, 1230],
            ArcadeCabinet => [700, 810],
            StageSeat => [660, 600],
        };
        if !compact {
            return full;
        }
        match kind {
            Bed | Toilet => full,
            Shower => [830, 830],
            Vanity => [560, 438],
            Fridge | Stove => [610, 640],
            DiningSeat => [690, 880],
            BookshopShelf => [720, 350],
            _ => [full[0] * 4 / 5, full[1]],
        }
    }

    pub fn model_scale(self, role: NonGridBuildingRole) -> [f32; 2] {
        if !self.compact {
            return [1., 1.];
        }
        if self.kind == Bed && role != NonGridBuildingRole::ClinicApothecary {
            return [0.75, 1.];
        }
        let compact = Self::size_mm(self.kind, role, true);
        let standard = Self::size_mm(self.kind, role, false);
        std::array::from_fn(|i| compact[i] as f32 / standard[i] as f32)
    }

    /// Origin of the detailed furniture model, relative to its reserved box.
    pub fn model_offset_mm(self, role: NonGridBuildingRole) -> Local {
        match self.kind {
            Bed if !self.compact && role != NonGridBuildingRole::ClinicApothecary => [-200, 0],
            DiningSeat => [0, -160],
            EntertainmentSeat => [0, -220],
            ArcadeCabinet => [0, -75],
            _ => [0, 0],
        }
    }
}

pub(super) fn fit(
    plate: &Plate,
    core: Option<StairCore>,
    role: NonGridBuildingRole,
    program: &Program,
) -> (TownFloor, i32) {
    let mut order = program.requests.clone();
    // Give every use a first fitting before placing repetitions.
    order.sort_by_key(|r| {
        (
            r.ordinal != 0,
            match r.kind {
                Bed => 0,
                Shower => 1,
                Toilet => 2,
                Vanity => 3,
                Stove => 4,
                Workstation => 5,
                RetailShelf => 6,
                Fridge => 7,
                DiningSeat => 8,
                _ => 9,
            },
        )
    });
    let mut best = None;
    let mut lowest = i32::MAX;
    'schemes: for base in rooms::layouts(plate, core, program) {
        // A cramped service bay may only have one viable position for a
        // particular appliance. Refit that demand first, with a small,
        // fixed retry budget. No random resampling or relaxed clearance.
        let mut sequence = order.clone();
        for attempt in 0..6 {
            let mut floor = base.clone();
            let Some(mut paths) = prepare(plate, &floor) else {
                continue 'schemes;
            };
            let mut cost = if floor.rooms.len() == 1 { 460 } else { 0 };
            let mut missed = None;
            for (index, request) in sequence.iter().enumerate() {
                let target = program.destination(request);
                if let Some(item) = place(
                    plate,
                    &floor,
                    &mut paths,
                    role,
                    request,
                    target,
                    attempt >= 2,
                ) {
                    if item.compact {
                        cost += 1;
                    }
                    if floor.rooms[item.room].kind != target {
                        cost += if request.kind == Bed { 24 } else { 4 };
                    }
                    floor.fixtures.push(item);
                } else {
                    if missed.is_none() {
                        missed = Some(index);
                    }
                    cost += if request.ordinal != 0 {
                        50
                    } else if matches!(
                        request.kind,
                        Toilet | Vanity | Shower | Bed | Stove | Workstation | RetailShelf
                    ) {
                        30_000
                    } else {
                        2_000
                    };
                }
                if cost >= lowest {
                    break;
                }
            }
            if cost < lowest {
                for r in 1..floor.rooms.len() {
                    if !floor.fixtures.iter().any(|f| f.room == r) {
                        cost += 80;
                    }
                }
                if cost < lowest {
                    floor.exits = paths.links;
                    best = Some(floor);
                    lowest = cost;
                }
            }
            if lowest < 24 {
                break 'schemes;
            }
            let Some(i) = missed else {
                break;
            };
            if i == 0 || attempt > 2 && sequence[i].ordinal > 0 {
                break;
            }
            sequence[..=i].rotate_right(1);
        }
    }
    (
        best.expect("open floor with the surveyed stair is feasible"),
        lowest,
    )
}

fn prepare<'a>(p: &'a Plate, floor: &TownFloor) -> Option<Circulation<'a>> {
    let mut paths = Circulation::new(p);
    for rect in floor.obstacles() {
        if !paths.reserve(rect, None) {
            return None;
        }
    }
    for gap in &floor.openings {
        let index = |point| p.nodes.iter().position(|n| n.point == point);
        if !paths.keep_opening(index(gap.inside)?, index(gap.outside)?) {
            return None;
        }
    }
    Some(paths)
}

/// A use point faces a fitting. Test the back against the room wall first,
/// then allow a free-standing unit. The centre may slide along the wall but
/// the use point must still project onto the front of the fitting.
fn candidate(room: FloorRect, at: Local, size: Local, turn: u8) -> Option<(FloorRect, i32)> {
    let normal = rotate([0, 1], turn);
    let t = (turn & 1) as usize;
    let n = 1 - t;
    let size = oriented_size(size, turn);
    let inside = room.expanded(-18);
    if !room.contains(at) || inside.size()[t] < size[t] {
        return None;
    }
    let mut center = at;
    center[t] = at[t].clamp(inside.min[t] + size[t] / 2, inside.max[t] - size[t] / 2);
    let slide = (center[t] - at[t]).abs();
    if slide > size[t] / 2 - 96 {
        return None;
    }
    let edge = if normal[n] > 0 {
        inside.min[n]
    } else {
        inside.max[n]
    };
    let available = (at[n] - edge) * normal[n] - size[n];
    if available <= WALK_CLEARANCE_MM + 12 {
        return None;
    }
    let gap = if available <= 660 { available } else { 330 };
    center[n] -= normal[n] * (size[n] / 2 + gap);
    let bounds = FloorRect::centered(center, size);
    let penalty = slide * 2 + (gap - 330).abs() + ((available - gap) / 3).min(1200);
    Some((bounds, penalty))
}

fn place(
    p: &Plate,
    floor: &TownFloor,
    paths: &mut Circulation<'_>,
    role: NonGridBuildingRole,
    req: &Request,
    target: RoomKind,
    prefer_compact: bool,
) -> Option<FixturePlacement> {
    let rooms = &floor.rooms;
    let kind = req.kind;
    let desired = rooms.iter().enumerate().filter(|(_, r)| r.kind == target);
    let n = desired.clone().count();
    let preferred = desired
        .clone()
        .nth(req.ordinal % n.max(1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mut points = vec![];
    for (i, node) in p.nodes.iter().enumerate() {
        if !paths.is_free(i) {
            continue;
        }
        let Some(room) = rooms.iter().position(|r| r.contains(node.local)) else {
            continue;
        };
        let assigned = room == preferred;
        if !assigned && rooms[room].kind != target && (room != 0 || target == RoomKind::Bath) {
            continue;
        }
        let distance = dist2(req.target, node.local);
        let cost = distance
            + if assigned {
                0
            } else if room > 0 {
                500_000_000
            } else {
                1_000_000_000
            }
            + if paths.is_threshold(i) { 9_000_000 } else { 0 };
        points.push((cost, i, room));
    }
    let mut alternatives = Vec::new();
    for compact in [false, true] {
        if compact
            && (kind == Toilet || (kind == Bed && role == NonGridBuildingRole::ClinicApothecary))
        {
            break;
        }
        let size = FixturePlacement::size_mm(kind, role, compact);
        for &(distance, i, room) in &points {
            let at = p.nodes[i].local;
            let angles = if matches!(kind, Bed | DiningSeat | EntertainmentSeat) {
                8
            } else {
                4
            };
            for orientation in 0..angles {
                let side = orientation >= 4;
                let turn = orientation % 4;
                let space = if side { [size[1], size[0]] } else { size };
                let Some((bounds, penalty)) = candidate(rooms[room].bounds, at, space, turn) else {
                    continue;
                };
                let turn = if side { (turn + 1) % 4 } else { turn };
                if floor.obstacles().any(|r| r.expanded(12).intersects(bounds)) {
                    continue;
                }
                if !rooms[room].encloses(bounds) || p.blocks_entrance(bounds) {
                    continue;
                }
                let score = distance
                    + i64::from(penalty) * 3000
                    + if side && kind != Bed { 3_000_000 } else { 0 }
                    + if compact != prefer_compact {
                        12_000_000
                    } else {
                        0
                    };
                alternatives.push((score, i, turn, room, compact, bounds));
            }
        }
    }
    alternatives.sort_unstable_by_key(|&(score, i, turn, _, compact, _)| (score, i, turn, compact));
    for (_, i, quarter_turns, room, compact, bounds) in alternatives {
        // Keep the hand reach from standing position to fitting clear in
        // both directions, even for a shallow shelf in a narrow recess.
        if floor
            .obstacles()
            .any(|r| r.crosses(p.nodes[i].local, bounds.center()))
            || floor.fixtures.iter().any(|f| {
                bounds.crosses(
                    p.nodes[floor_point_index(p, f.point)].local,
                    f.bounds.center(),
                )
            })
        {
            continue;
        }
        if paths.reserve(bounds, Some(i)) {
            return Some(FixturePlacement {
                kind,
                point: p.nodes[i].point,
                room,
                quarter_turns,
                compact,
                bounds,
            });
        }
    }
    None
}

fn floor_point_index(p: &Plate, q: Point) -> usize {
    p.nodes
        .binary_search_by_key(&(q.y, q.x), |n| (n.point.y, n.point.x))
        .expect("use point on plate")
}
