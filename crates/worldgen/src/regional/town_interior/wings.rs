//! An occupied return serves the same programme as the rest of the floor.
//! Fit the connection to an actual crossing step. A large diagonal step can
//! need a wider opening than a door centred on the geometric seam.
use super::*;

pub(super) fn serve<'a>(
    plan: &mut TownFloor,
    p: &'a Plate,
    program: &Program,
    wash: Option<FloorRect>,
) -> Option<Circulation<'a>> {
    let wings = p.outline.inner_wings();
    // A return can close a link but cannot restore one already cut by
    // the main stair or suite. Solve that common prefix only once.
    let graph = furnishing::prepare(p, plan)?;
    connect(plan, graph, program, &wings, wash)
}

// Backtrack over the two seams only. A centred opening can leave the
// outside cell trapped behind the very jamb meant to serve it. Keep
// the first combination that preserves all routes from the landing.
fn connect<'a>(
    plan: &mut TownFloor,
    graph: Circulation<'a>,
    program: &Program,
    wings: &[Option<FloorRect>],
    wash: Option<FloorRect>,
) -> Option<Circulation<'a>> {
    let p = graph.plate;
    let Some((first, rest)) = wings.split_first() else {
        return Some(graph);
    };
    let Some(&room) = first.as_ref() else {
        return connect(plan, graph, program, rest, wash);
    };
    // A room extended back from the hall already includes this wing.
    if plan.rooms.iter().skip(1).any(|r| r.bounds.encloses(room)) {
        return connect(plan, graph, program, rest, wash);
    }
    let private = wash == Some(room);
    let (axis, sign) = p.outline.rear();
    let t = 1 - axis;

    let seam = room.boundary(axis, -sign);
    let mut wall = room;
    wall.set_boundary(axis, sign, seam + sign * PARTITION_MM);
    let mut choices = vec![];
    for (i, j, _) in p.edges() {
        let (a, b) = (&p.nodes[i], &p.nodes[j]);
        let (u, v) = if a.local[axis] * sign > b.local[axis] * sign {
            (a, b)
        } else {
            (b, a)
        };
        if !room.contains(u.local)
            || !plan.rooms[0].contains(v.local)
            || plan
                .obstacles()
                .any(|r| r.expanded(WALK_CLEARANCE_MM).crosses(u.local, v.local))
        {
            continue;
        }
        let center = (u.local[t] + v.local[t]) / 2;
        let mut gap = wall;
        let half = ((u.local[t] - v.local[t]).abs() / 2 + WALK_CLEARANCE_MM + 64).max(560);
        gap.min[t] = (center - half).max(room.min[t]);
        gap.max[t] = (center + half).min(room.max[t]);
        // Full-width connections are left open when the survey has
        // no cell on the room side of a 128 mm partition.
        let open = (u.local[axis] - seam) * sign < PARTITION_MM;
        if open {
            gap = wall;
        }
        let penalty = (center - room.center()[t]).abs() + i32::from(open) * 5000;
        choices.push((
            penalty,
            open,
            RoomOpening {
                room: plan.rooms.len(),
                gap,
                inside: u.point,
                outside: v.point,
            },
        ));
    }
    choices.sort_by_key(|o| o.0);
    let start = plan.partitions.len();
    let doorways = choices.iter().copied().filter(|o| !o.1);
    let archways = choices.iter().copied().map(|(_, _, mut g)| {
        g.gap = wall;
        (0, true, g)
    });
    for (_, open, connection) in doorways.chain(archways) {
        if private && (open || connection.gap.size()[t] > wall.size()[t] - 320) {
            continue;
        }
        let mut room = room;
        if !open {
            room.set_boundary(axis, -sign, seam + sign * PARTITION_MM);
            for dir in [-1, 1] {
                let mut jamb = wall;
                jamb.set_boundary(t, -dir, connection.gap.boundary(t, dir));
                if jamb.size()[t] > 0 {
                    plan.partitions.push(jamb);
                }
            }
        }
        let mut next = graph.clone();
        let index = |at| {
            p.nodes
                .iter()
                .position(|n| n.point == at)
                .expect("opening follows a surveyed edge")
        };
        if (!open && !next.reserve_all(plan.partitions[start..].iter().copied(), None))
            || !next.keep_opening(index(connection.inside), index(connection.outside))
        {
            plan.partitions.truncate(start);
            continue;
        }
        // Separate patient beds or sleeping bays where the brief asks for
        // them. Additional returns can hold a second part of the public room.
        let mut kind = program.hall;
        if private {
            kind = RoomKind::Bath;
        } else if let Some(k) = program.wing {
            let uses = program
                .requests
                .iter()
                .filter(|r| program.destination(r) == k)
                .count();
            let served = plan.rooms.iter().filter(|r| r.kind == k).count();
            if served < uses {
                kind = k;
            }
        }
        plan.rooms.push(TownRoom {
            kind,
            bounds: room,
            cutouts: [None; 4],
        });
        plan.openings.push(connection);
        if let Some(paths) = connect(plan, next, program, rest, wash) {
            return Some(paths);
        }
        plan.openings.pop();
        plan.rooms.pop();
        plan.partitions.truncate(start);
    }
    None
}
