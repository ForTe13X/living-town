use std::collections::BTreeSet;

use crate::{Point, PropRole, PropSlot};

use super::{BedroomLayout, BedroomStorage, DIRECTIONS, RoomFit, aperture, step};

pub(super) fn fit(
    room: &RoomFit<'_>,
    walls: &BTreeSet<(Point, u8)>,
    dressed: &BTreeSet<Point>,
    shelving: &BTreeSet<Point>,
) -> Option<(BedroomLayout, Vec<BedroomStorage>, Vec<Point>)> {
    let mut candidates = Vec::new();
    for &point in &room.cells {
        if room.preserved.contains(&point)
            || shelving.contains(&point)
            || dressed.contains(&point)
            || walls.iter().any(|&(at, _)| at == point)
            || room.reserved.protects_body(point)
            || DIRECTIONS
                .into_iter()
                .any(|side| aperture(room.floor, room.seed, room.building, point, side))
        {
            continue;
        }
        for facing in 0..4 {
            let slot = PropSlot {
                point,
                role: PropRole::Shelf,
                facing,
            };
            let reused = room.floor.props.contains(&slot);
            if !reused && !room.free.contains(&point) {
                continue;
            }
            let stand = step(point, facing);
            if room.free.contains(&stand)
                && room.floor.edge_between(point, stand).is_none()
                && room.opaque(point, facing)
            {
                candidates.push(BedroomStorage {
                    slot,
                    stand,
                    reused,
                });
            }
        }
    }
    candidates.sort_unstable_by_key(|bay| {
        (
            bay.reused,
            room.rank(bay.slot.point, 0x71b2_64ad + u64::from(bay.slot.facing)),
            bay.slot.point,
            bay.slot.facing,
        )
    });
    for &first in &candidates {
        let facing = first.slot.facing;
        let side = (facing + 1) % 4;
        let neighbor = step(first.slot.point, side);
        let Some(&second) = candidates
            .iter()
            .find(|bay| bay.slot.point == neighbor && bay.slot.facing == facing)
        else {
            continue;
        };
        if (first.reused && second.reused)
            || room
                .floor
                .edge_between(first.slot.point, neighbor)
                .is_some()
        {
            continue;
        }
        let pad = [
            first.stand,
            second.stand,
            step(first.stand, facing),
            step(second.stand, facing),
        ];
        if pad.iter().all(|p| {
            room.free.contains(p)
                && !room.preserved.contains(p)
                && !room.reserved.protects_opening(*p)
        }) && [[0, 1], [0, 2], [1, 3], [2, 3]]
            .iter()
            .all(|&[a, b]| room.floor.edge_between(pad[a], pad[b]).is_none())
            && room.baseline[&room.threshold.inside]
                .0
                .contains_key(&pad[2])
            && admits(room, &[first, second])
        {
            let bays = if first.reused {
                vec![second, first]
            } else {
                vec![first, second]
            };
            return Some((BedroomLayout::Dressing, bays, pad.to_vec()));
        }
    }
    candidates
        .into_iter()
        .find(|cabinet| admits(room, &[*cabinet]))
        .map(|cabinet| (BedroomLayout::Wardrobe, vec![cabinet], Vec::new()))
}

fn admits(room: &RoomFit<'_>, bays: &[BedroomStorage]) -> bool {
    let added: BTreeSet<_> = bays
        .iter()
        .filter(|bay| !bay.reused)
        .map(|bay| bay.slot.point)
        .collect();
    if bays.iter().any(|bay| added.contains(&bay.stand)) {
        return false;
    }
    room.baseline.iter().all(|(&entry, baseline)| {
        let after = room.paths(entry, &added);
        after.0.len() + added.len() == baseline.0.len()
            && room
                .preserved
                .iter()
                .all(|p| after.0.get(p).map(|v| v.0) == baseline.0.get(p).map(|v| v.0))
            && bays.iter().all(|bay| after.0.contains_key(&bay.stand))
    })
}
