//! Fit sanitary rooms into short return bays and between the fixed
//! door and stair landings. Run this pass only when standard bays fail.
use super::*;

/// For a tight plan, set the partition on a navigable crossing instead of
/// snapping to standard bays. Both sides fit a jamb, and the hall must keep
/// a strip of usable floor along either wall.
pub(in super::super) fn infill(
    p: &Plate,
    core: Option<StairCore>,
    program: &Program,
) -> Vec<TownFloor> {
    let mut candidates = vec![];
    let shell = p.shell;
    let size = shell.size();
    let uses = program.wash_fittings().min(3);
    for sign in [[1, 1], [-1, 1], [1, -1], [-1, -1]] {
        for axis in [1, 0] {
            let t = 1 - axis;
            for (i, j, _) in p.edges() {
                let a = p.nodes[i].local;
                let b = p.nodes[j].local;
                if (a[axis] - b[axis]).abs() < 540 {
                    continue;
                }
                let dist = |n: usize| (shell.boundary(n, sign[n]) - (a[n] + b[n]) / 2) * sign[n];
                let side = dist(t);
                let jamb = ((a[t] - b[t]).abs() / 2 + WALK_CLEARANCE_MM + 60).max(560) + 130;
                if side < jamb {
                    continue;
                }
                let min = (side + jamb).max(1780);
                let max = 3780.min(size[t] - 1850);
                // At the midpoint each side keeps 270 mm or more. A
                // partition-width adjustment along the same crossing can
                // free enough space for a shower at the back of the room.
                for shift in [0, -(PARTITION_MM + 10), PARTITION_MM + 10] {
                    let depth = dist(axis) - PARTITION_MM / 2 + shift;
                    if !(1780..=3500).contains(&depth) || depth > size[axis] - 1820 {
                        continue;
                    }
                    for w in [min, 2390, 2700, 3030, 3370, max] {
                        if w < min || w > max {
                            continue;
                        }
                        let area = w * depth;
                        if !(4_490_000..=9_900_000).contains(&area) {
                            continue;
                        }
                        // Prefer a centred opening in about 7 m².
                        let score = shift.abs() * 24_000
                            + (area - 6_900_000).abs()
                            + (side * 2 - w).abs() * 450;
                        candidates.push((score, axis, sign, depth, w));
                    }
                }
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    rear_bays(p, core, program)
        .into_iter()
        .chain(
            candidates
                .into_iter()
                .filter_map(|(_, axis, sign, depth, wash_width)| {
                    let b = Band {
                        axis,
                        sign: sign[axis],
                        depth,
                        bays: 0,
                        wash_width,
                        score: 0,
                    };
                    let floor = b.corner(p, core, program, sign)?;
                    let room = floor.rooms[1].bounds;
                    (p.nodes
                        .iter()
                        .filter(|n| room.contains(n.local))
                        .take(uses)
                        .count()
                        >= uses)
                        .then_some(floor)
                })
                .take(90),
        )
        .collect()
}

/// Borrow the back of the hall for a short return. The partition ends
/// against the courtyard wall; the room continues into the bay.
fn rear_bays(p: &Plate, core: Option<StairCore>, program: &Program) -> Vec<TownFloor> {
    let mut options = vec![];
    let (axis, dir) = p.outline.rear();
    let t = 1 - axis;
    for wing in p.outline.inner_wings().into_iter().flatten() {
        let width = wing.size()[t];
        if width > 4650 || width > p.shell.size()[t] - 1600 || wing.size()[axis] > 3300 {
            continue;
        }
        let side = if wing.min[t] == p.shell.min[t] { -1 } else { 1 };
        let mut sign = [dir; 2];
        sign[t] = side;
        for run in [990, 1320, 1570, 1810, 2100, 2400] {
            if run > p.shell.size()[axis] - 2310 || run + wing.size()[axis] > 4700 {
                continue;
            }
            let band = Band {
                axis,
                sign: dir,
                depth: run,
                bays: 0,
                wash_width: width,
                score: 0,
            };
            if let Some(mut plan) = band.corner(p, core, program, sign) {
                plan.rooms[1]
                    .bounds
                    .set_boundary(axis, dir, wing.boundary(axis, dir));
                options.push(plan);
            }
        }
    }
    options
}
