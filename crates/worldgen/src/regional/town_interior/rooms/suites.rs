//! Private rooms off the lobby or nurses' station. A shallow service
//! band can accommodate sanitation and still have too few sleeping bays.
use super::*;
use NonGridFixtureKind::Bed;

pub(in super::super) fn private_rooms(p: &Plate, floor: &mut TownFloor, role: NonGridBuildingRole) {
    use RoomKind::*;
    let private = match floor.rooms[0].kind {
        Circulation | Reception => Rest,
        Nursing => Ward,
        Retail => Examination,
        _ => return,
    };
    let beds = floor.fixtures.iter().filter(|f| f.kind == Bed).count();
    let mut rooms = floor.rooms.iter().filter(|r| r.kind == private).count();
    let overflow = floor.fixtures.iter().any(|f| f.kind == Bed && f.room == 0);
    if beds == 0 || rooms >= beds && !overflow {
        return;
    }
    let mut plan = floor.clone();
    plan.fixtures.retain(|f| f.kind != Bed || f.room != 0);
    // Keep every operating room intact. If there is no separate room
    // yet, refit the pharmacy or nursing desks around the first bay.
    let mut relocate = vec![];
    if rooms == 0 {
        relocate.extend(plan.fixtures.iter().filter(|f| f.room == 0).copied());
        plan.fixtures.retain(|f| f.room != 0);
    }
    while rooms < beds {
        let Some(extra) = annex(p, &plan, role, private, &relocate) else {
            break;
        };
        plan = extra;
        rooms += 1;
        relocate.clear();
    }
    if rooms == 0 || plan.rooms.len() == floor.rooms.len() && !overflow {
        return;
    }
    let Some(mut paths) = furnishing::prepare(p, &plan) else {
        return;
    };
    let mut count = plan.fixtures.iter().filter(|f| f.kind == Bed).count();
    // First give each suite a bed. A second is appropriate in a larger
    // shared room. Drop surplus requests once the private bays are full.
    for min in [0, 1] {
        for i in 1..plan.rooms.len() {
            if count >= beds {
                break;
            }
            let room = plan.rooms[i];
            if room.kind != private
                || plan
                    .fixtures
                    .iter()
                    .filter(|f| f.kind == Bed && f.room == i)
                    .count()
                    != min
            {
                continue;
            }
            if min > 0 && room.bounds.area_mm2() < 16_000_000 {
                continue;
            }
            if furnishing::install(&mut plan, &mut paths, role, i, Bed, room.bounds.center()) {
                count += 1;
            }
        }
    }
    if count > 0 {
        plan.exits = paths.links;
        *floor = plan;
    }
}

// Place the bay at a corner, flush against a neighbouring room or
// stair, or along the middle of a wall. Reserve common floor area for
// circulation, staff and waiting patients. Use the smaller single
// bays only when there is no private room at all.
fn annex(
    p: &Plate,
    base: &TownFloor,
    role: NonGridBuildingRole,
    kind: RoomKind,
    relocate: &[FixturePlacement],
) -> Option<TownFloor> {
    let hall = base.rooms[0];
    let critical = !base.rooms.iter().any(|r| r.kind == kind);
    let remaining = if critical {
        6_000_000
    } else if kind == RoomKind::Rest {
        14_000_000
    } else {
        26_000_000
    };
    let area = hall.area_mm2() - base.core.map_or(0, |s| s.bounds.area_mm2());
    let mut positions = vec![];
    for [depth, width] in [
        [4050, 3700],
        [3620, 3320],
        [3200, 2900],
        [2800, 2740],
        [2500, 2540],
        [2320, 2620],
        [2590, 2250],
        [2240, 2140],
    ] {
        if !critical && depth < 2800 {
            break;
        }
        let width = width + PARTITION_MM;
        let depth = depth + PARTITION_MM;
        if area - i64::from(depth) * i64::from(width) < remaining {
            continue;
        }
        for axis in [1, 0] {
            let t = 1 - axis;
            let shell = hall.bounds;
            if depth > shell.size()[axis] - 1350 || width > shell.size()[t] {
                continue;
            }
            let lo = shell.min[t];
            let hi = shell.max[t] - width;
            positions.clear();
            positions.extend([lo, hi]);
            for r in hall.cutouts().chain(base.core.map(|s| s.bounds)) {
                positions.extend([r.max[t], r.min[t] - width]);
            }
            positions.push((hi + lo) / 2);
            positions.retain(|&x| (lo..=hi).contains(&x));
            positions.sort_unstable_by_key(|&x| (x != lo && x != hi, x));
            positions.dedup();
            for sign in [-1, 1] {
                let band = Band {
                    axis,
                    sign,
                    depth,
                    bays: 0,
                    wash_width: width,
                    score: 0,
                };
                let mut cut = shell;
                cut.set_boundary(axis, -sign, shell.boundary(axis, sign) - sign * depth);
                for &start in &positions {
                    cut.min[t] = start;
                    cut.max[t] = start + width;
                    if let Some(plan) = fit_bay(p, base, role, kind, relocate, band, cut) {
                        return Some(plan);
                    }
                }
            }
        }
    }
    None
}

fn fit_bay(
    p: &Plate,
    base: &TownFloor,
    role: NonGridBuildingRole,
    kind: RoomKind,
    relocate: &[FixturePlacement],
    band: Band,
    cut: FloorRect,
) -> Option<TownFloor> {
    let mut candidate = band.add_room(p, base, cut, kind)?;
    let mut paths = furnishing::prepare(p, &candidate)?;
    let room = candidate.rooms.len() - 1;
    let target = candidate.rooms[room].bounds.center();
    if !furnishing::install(&mut candidate, &mut paths, role, room, Bed, target) {
        return None;
    }
    for item in relocate {
        furnishing::install(
            &mut candidate,
            &mut paths,
            role,
            0,
            item.kind,
            item.bounds.center(),
        );
    }
    relocate
        .iter()
        .all(|q| candidate.fixtures.iter().any(|f| q.kind == f.kind))
        .then_some(candidate)
}
