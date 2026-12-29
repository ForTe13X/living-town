//! Align repeated fittings in physical rows. Each installed unit gets
//! an independent standing point on its front, reachable from the landing.
//! Leave an aisle in long runs. Compare all four directions.
use super::*;

#[derive(Clone, Copy)]
struct Bank {
    kind: F,
    room: usize,
    size: Local,
    pitch: Local,
    goal: usize,
}

pub(super) fn arrange(floor: &mut TownFloor, p: &Plate, role: Role, d: Demand) {
    let Demand {
        kind,
        room,
        installed,
        goal,
        ..
    } = d;
    let size = FixturePlacement::size_mm(kind, role, false);
    let pitch = match kind {
        F::StageSeat => [1080, 2000],
        F::DiningSeat => [1480, 2550],
        F::Workstation => [1730, 2520],
        F::EntertainmentSeat => [1420, 2800],
        _ => [1200, 2110],
    };
    let bank = Bank {
        kind,
        room,
        size,
        pitch,
        goal,
    };
    let mut base = floor.clone();
    base.fixtures.retain(|f| f.kind != kind || f.room != room);
    let Some(connected) = furnishing::prepare(p, &base) else {
        return;
    };
    let shell = base.rooms[room].bounds;
    let first = u8::from(shell.size()[1] > shell.size()[0]);
    // In an auditorium every installed seat needs to face the show.
    // Prefer a shorter unified row to filling a corner backwards.
    let minimum = if floor.department(role, room) == Some(TownDepartment::Auditorium) {
        1
    } else {
        installed.max(1)
    };
    let mut best = (minimum, 0, 0);
    let mut winner = None;
    for offset in [0, 480] {
        for turn in [first, first + 2, 1 - first, 3 - first] {
            let mut paths = connected.clone();
            let mut plan = base.clone();
            let mut score = bank.populate(&mut plan, &mut paths, turn, offset);
            // At a short end or in a corner, recover each original place
            // in the same direction without imposing a full row pitch.
            if offset != 0 || score.0 + 3 >= installed {
                while score.0 < installed {
                    if !furnishing::install_facing(
                        &mut plan,
                        &mut paths,
                        role,
                        room,
                        kind,
                        shell.center(),
                        Some(turn),
                    ) {
                        break;
                    }
                    score.0 += 1;
                }
            }
            score.2 = paths.links.iter().filter(|&&m| m != 0).count();
            if score > best {
                best = score;
                plan.exits = paths.links;
                winner = Some(plan);
            }
            if best.0 >= goal {
                break;
            }
        }
        if best.0 >= goal {
            break;
        }
    }
    if let Some(w) = winner {
        *floor = w;
    }
}

impl Bank {
    fn populate(
        self,
        plan: &mut TownFloor,
        paths: &mut Circulation<'_>,
        turn: u8,
        offset: i32,
    ) -> (usize, usize, usize) {
        let p = paths.plate;
        let room = plan.rooms[self.room];
        let shell = room.bounds.expanded(-60);
        let t = (turn & 1) as usize;
        let n = 1 - t;
        let sign = rotate([0, 1], turn)[n];
        let w = shell.size()[t];
        let d = shell.size()[n];
        let [width, depth] = self.size;
        let [across, along] = self.pitch;
        let back = shell.boundary(n, -sign) + sign * offset;
        let break_run = w >= 4 * across + 1300;
        let aisle = if break_run { 1300 } else { 0 };
        let cols = if break_run {
            2 * ((w - aisle) / (2 * across))
        } else {
            w / across
        };
        if cols == 0 || d < offset + depth + 330 {
            return (0, 0, 0);
        }
        let margin = (w - cols * across - aisle) / 2;
        let start = shell.min[t] + margin;
        let mid = shell.center()[t];
        let mut slots = Vec::new();
        for (i, node) in p.nodes.iter().enumerate() {
            if !paths.is_free(i) || paths.is_threshold(i) || !room.contains(node.local) {
                continue;
            }
            let reach = (node.local[n] - back) * sign - depth;
            if reach < 0 {
                continue;
            }
            let row = reach / along;
            let dist = reach % along;
            if !(WALK_CLEARANCE_MM + 20..=890).contains(&dist) {
                continue;
            }
            let gap = if node.local[t] > mid { aisle } else { 0 };
            let col = (node.local[t] - start - gap).div_euclid(across);
            if col < 0 || col >= cols || break_run && (col >= cols / 2) != (gap > 0) {
                continue;
            }
            let slot = start + gap + col * across + across / 2;
            let drift = (across - width - 36).max(0) / 2;
            let mut center = [0; 2];
            center[n] = back + sign * (row * along + depth / 2);
            center[t] = node.local[t].clamp(slot - drift, slot + drift);
            let slide = (node.local[t] - center[t]).abs();
            if slide > width / 2 - 76 {
                continue;
            }
            let bounds = FloorRect::centered(center, oriented_size(self.size, turn));
            if !room.encloses(bounds) || p.blocks_entrance(bounds) {
                continue;
            }
            let score = slide + (dist - 400).abs();
            slots.push((row, col, score, i, center));
        }
        slots.sort_unstable();
        let mut last = None;
        let mut placed = 0;
        let mut neighbours = 0;
        for (row, col, _, i, center) in slots {
            if last == Some((row, col)) || !paths.is_free(i) {
                continue;
            }
            let bounds = FloorRect::centered(center, oriented_size(self.size, turn));
            let fitting = FixturePlacement {
                kind: self.kind,
                room: self.room,
                point: p.nodes[i].point,
                bounds,
                quarter_turns: turn,
                compact: false,
            };
            if plan.obstacles().any(|r| r.expanded(12).intersects(bounds))
                || !furnishing::reserve(plan, paths, i, &fitting)
            {
                continue;
            }
            plan.fixtures.push(fitting);
            neighbours +=
                usize::from(last == Some((row, col - 1)) && !(break_run && col == cols / 2));
            last = Some((row, col));
            placed += 1;
            if placed >= self.goal {
                break;
            }
        }
        (placed, neighbours, 0)
    }
}
