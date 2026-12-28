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

// The planner may sacrifice a second chair or a shelf in a tight bay.
// Service diversity, privacy, and essential appliances outweigh repetitions.
pub(super) const MISSING_ESSENTIAL: i32 = 30_000;
const OPEN_WASHROOM: i32 = 6_000;
const OMIT_REPEAT: i32 = 90;
const INFILL_BUDGET: usize = 32;
pub(super) const MISSING_SERVICE: i32 = 2_000;

pub(super) fn fit(
    plate: &Plate,
    core: Option<StairCore>,
    role: NonGridBuildingRole,
    program: &Program,
) -> Option<(TownFloor, i32)> {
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
    // A sleeping bay alone does not make the wash fittings private.
    // In a shallow bar the entire rear return may be the better wet room.
    let sanitary = program.wash_fittings() > 0;
    for compact in [false, true] {
        let schemes = if compact {
            if !sanitary || lowest < MISSING_SERVICE {
                break;
            }
            rooms::infill(plate, core, program)
        } else {
            rooms::layouts(plate, core, program)
        };
        for (idx, base) in schemes.into_iter().enumerate() {
            // Stop refining repetitions only after every service is present.
            // Keep searching all possible positions if a service is missing.
            if compact && idx >= INFILL_BUDGET && lowest < MISSING_SERVICE {
                break;
            }
            let returns = if sanitary && base.rooms.len() == 1 {
                plate.outline.inner_wings()
            } else {
                [None, None]
            };
            let washes = returns
                .into_iter()
                .flatten()
                .filter(|r| r.area_mm2() <= 18_000_000)
                .map(Some)
                .chain([None]);
            for wash in washes {
                let mut plan = base.clone();
                let Some(paths) = wings::serve(&mut plan, plate, program, wash) else {
                    continue;
                };
                let penalty = if sanitary && !plan.rooms.iter().any(|r| r.kind == RoomKind::Bath) {
                    OPEN_WASHROOM
                } else if plan.rooms.len() == 1 {
                    460
                } else {
                    0
                };
                if penalty >= lowest || penalty + minimum_cost(&plan, &paths, program) >= lowest {
                    continue;
                }
                if let Some((floor, cost)) =
                    furnish(&plan, paths, role, program, &order, penalty, lowest)
                {
                    if cost < 24 || compact && floor.fixtures.len() == order.len() {
                        return Some((floor, cost));
                    }
                    best = Some(floor);
                    lowest = cost;
                }
            }
        }
    }
    best.map(|floor| (floor, lowest))
}

/// Every fitting needs its own standing point. A point in a private room
/// cannot serve the rest of the floor. Count only unavoidable omissions
/// here; the circulation trial still settles which proposals actually fit.
fn minimum_cost(floor: &TownFloor, paths: &Circulation<'_>, program: &Program) -> i32 {
    let Some(wash) = floor.rooms.iter().find(|r| r.kind == RoomKind::Bath) else {
        return 0;
    };
    let mut inside = 0;
    let mut outside = 0;
    for (i, n) in paths.plate.nodes.iter().enumerate() {
        if paths.is_free(i) {
            if wash.contains(n.local) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    let count = program.wash_fittings();
    let essentials = program
        .requests
        .iter()
        .filter(|r| r.ordinal == 0 && matches!(r.kind, Shower | Vanity | Toilet))
        .count();
    let missing = essentials.saturating_sub(inside);
    let repeats = count.saturating_sub(inside) - missing;
    let rest = (program.requests.len() - count).saturating_sub(outside);
    MISSING_ESSENTIAL * missing as i32 + OMIT_REPEAT * (repeats + rest) as i32
}

fn furnish(
    base: &TownFloor,
    connected: Circulation<'_>,
    role: NonGridBuildingRole,
    program: &Program,
    order: &[Request],
    penalty: i32,
    mut lowest: i32,
) -> Option<(TownFloor, i32)> {
    let mut best = None;
    // A cramped service bay may only have one viable position for a
    // particular appliance. Refit that demand first, with a small,
    // fixed retry budget. No random resampling or relaxed clearance.
    let mut sequence = order.to_vec();
    for attempt in 0..6 {
        let mut floor = base.clone();
        let mut paths = connected.clone();
        let mut cost = penalty;
        let mut missed = None;
        for (index, request) in sequence.iter().enumerate() {
            let target = program.destination(request);
            if let Some(item) = place(
                &floor,
                &mut paths,
                role,
                request,
                Assignment::Prefer(target),
                attempt >= 2,
            ) {
                if item.compact {
                    cost += 1;
                }
                if floor.rooms[item.room].kind != target {
                    cost += match request.kind {
                        Bed if request.ordinal == 0 && program.prioritize_enclosure => {
                            MISSING_SERVICE
                        }
                        Bed => 24,
                        _ => 4,
                    };
                }
                floor.fixtures.push(item);
            } else {
                if missed.is_none() {
                    missed = Some(index);
                }
                cost += if request.ordinal != 0 {
                    OMIT_REPEAT
                } else if matches!(
                    request.kind,
                    Toilet | Vanity | Shower | Bed | Stove | Workstation | RetailShelf
                ) {
                    MISSING_ESSENTIAL
                } else {
                    MISSING_SERVICE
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
        if lowest < 24
            || best
                .as_ref()
                .is_some_and(|p| p.fixtures.len() == order.len())
        {
            break;
        }
        let Some(i) = missed else {
            break;
        };
        if i == 0 || attempt > 2 && sequence[i].ordinal > 0 {
            break;
        }
        sequence[..=i].rotate_right(1);
    }

    best.map(|floor| (floor, lowest))
}

pub(super) fn prepare<'a>(p: &'a Plate, floor: &TownFloor) -> Option<Circulation<'a>> {
    let mut paths = Circulation::new(p);
    if !paths.reserve_all(floor.obstacles(), None) {
        return None;
    }
    for gap in &floor.openings {
        let index = |point| p.nodes.iter().position(|n| n.point == point);
        if !paths.keep_opening(index(gap.inside)?, index(gap.outside)?) {
            return None;
        }
    }
    // Refining a furnished plan must preserve every existing use.
    for item in &floor.fixtures {
        if !paths.protect(p.index(item.point)) {
            return None;
        }
    }
    Some(paths)
}

pub(super) fn install(
    floor: &mut TownFloor,
    paths: &mut Circulation<'_>,
    role: NonGridBuildingRole,
    room: usize,
    kind: NonGridFixtureKind,
    target: Local,
) -> bool {
    install_facing(floor, paths, role, room, kind, target, None)
}

pub(super) fn install_facing(
    floor: &mut TownFloor,
    paths: &mut Circulation<'_>,
    role: NonGridBuildingRole,
    room: usize,
    kind: NonGridFixtureKind,
    target: Local,
    turn: Option<u8>,
) -> bool {
    let req = Request {
        kind,
        target,
        ordinal: 0,
    };
    if let Some(item) = place(
        floor,
        paths,
        role,
        &req,
        Assignment::Fixed { room, turn },
        false,
    ) {
        floor.fixtures.push(item);
        return true;
    }
    false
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

// Order also breaks ties on the use point and local orientation so
// mirrored placements agree across workers and independent cold loads.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pose {
    score: i64,
    index: usize,
    turn: u8,
    compact: bool,
    orientation: u8,
    room: usize,
    min: Local,
    max: Local,
}

enum Assignment {
    Prefer(RoomKind),
    Fixed { room: usize, turn: Option<u8> },
}

fn place(
    floor: &TownFloor,
    paths: &mut Circulation<'_>,
    role: NonGridBuildingRole,
    req: &Request,
    assignment: Assignment,
    prefer_compact: bool,
) -> Option<FixturePlacement> {
    let p = paths.plate;
    let rooms = &floor.rooms;
    let kind = req.kind;
    let (target, preferred, fixed, turn) = match assignment {
        Assignment::Fixed { room, turn } => (rooms[room].kind, room, true, turn),
        Assignment::Prefer(kind) => {
            let mut rooms_of_kind = rooms.iter().enumerate().filter(|(_, r)| r.kind == kind);
            let n = rooms_of_kind.clone().count();
            let index = rooms_of_kind
                .nth(req.ordinal % n.max(1))
                .map_or(0, |(i, _)| i);
            (kind, index, false, None)
        }
    };
    let mut points = vec![];
    for (i, node) in p.nodes.iter().enumerate() {
        if !paths.is_free(i) {
            continue;
        }
        let Some(room) = rooms.iter().position(|r| r.contains(node.local)) else {
            continue;
        };
        if fixed && preferred != room {
            continue;
        }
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
    use std::{cmp::Reverse, collections::BinaryHeap};
    // A node's distance is a lower bound on every pose at that node.
    // Expand nearby positions first. A pose becomes final as soon as the
    // next untested node cannot beat its rank.
    points.sort_unstable();
    let mut nodes = points.into_iter().peekable();
    let mut pending = BinaryHeap::<Reverse<Pose>>::new();
    let full = FixturePlacement::size_mm(kind, role, false);
    let compact = FixturePlacement::size_mm(kind, role, true);
    let angles = if matches!(kind, Bed | DiningSeat | EntertainmentSeat) {
        8
    } else {
        4
    };
    loop {
        let next = pending.peek().map_or(i64::MAX, |Reverse(k)| k.score);
        if let Some(&(distance, i, room)) = nodes.peek()
            && distance <= next
        {
            nodes.next();
            let at = p.nodes[i].local;
            for (small, size) in [(false, full), (true, compact)] {
                if small && full == compact {
                    continue;
                }
                let bias = if small != prefer_compact {
                    12_000_000
                } else {
                    0
                };
                for orientation in 0..angles {
                    if turn.is_some_and(|d| d != orientation) {
                        continue;
                    }
                    let side = orientation >= 4;
                    let turn = orientation % 4;
                    let usable = if side { [size[1], size[0]] } else { size };
                    let Some((bounds, penalty)) = candidate(rooms[room].bounds, at, usable, turn)
                    else {
                        continue;
                    };
                    let turn = if side { (turn + 1) % 4 } else { turn };
                    if !rooms[room].encloses(bounds)
                        || p.blocks_entrance(bounds)
                        || floor.obstacles().any(|r| r.expanded(12).intersects(bounds))
                    {
                        continue;
                    }
                    let score = distance
                        + bias
                        + i64::from(penalty) * 3000
                        + if side && kind != Bed { 3_000_000 } else { 0 };
                    pending.push(Reverse(Pose {
                        score,
                        index: i,
                        turn,
                        compact: small,
                        orientation,
                        room,
                        min: bounds.min,
                        max: bounds.max,
                    }));
                }
            }
            continue;
        }
        let Reverse(Pose {
            index: i,
            turn: quarter_turns,
            compact,
            room,
            min,
            max,
            ..
        }) = pending.pop()?;
        let bounds = FloorRect { min, max };
        if reserve(floor, paths, i, bounds) {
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
}

pub(super) fn reserve(
    floor: &TownFloor,
    paths: &mut Circulation<'_>,
    i: usize,
    bounds: FloorRect,
) -> bool {
    let p = paths.plate;
    // Keep the hand reach from standing position to fitting clear in
    // both directions, even for a shallow shelf in a narrow recess.
    if floor
        .obstacles()
        .any(|r| r.crosses(p.nodes[i].local, bounds.center()))
        || floor
            .fixtures
            .iter()
            .any(|f| bounds.crosses(p.nodes[p.index(f.point)].local, f.bounds.center()))
    {
        return false;
    }
    paths.reserve(bounds, Some(i))
}
