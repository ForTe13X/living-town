//! Fit a small run of guest cabinets to a real wall, with a continuous working aisle.
use super::*;
use std::collections::BTreeMap;

pub(super) fn allocate(
    version: u32,
    style: Property,
    profile: u64,
    units: &[(HotelGuest, BTreeSet<Point>)],
    twins: &BTreeMap<Point, GuestTwinFit>,
) -> BTreeMap<Point, usize> {
    let mut selected = BTreeMap::new();
    if version < crate::regional::COURT_DISTRICT_REGION_GENERATOR_VERSION
        || !matches!(
            style,
            Property::GalleryLampCourt | Property::GalleryPrintCourt
        )
    {
        return selected;
    }
    let mut compact = Vec::new();
    for (g, cells) in units {
        let rank = sample(profile, 0x0060_ca57, g.entrance.x, g.entrance.y);
        if cells.len() == 20 && style == Property::GalleryLampCourt {
            compact.push((
                twins.get(&g.entrance) != Some(&GuestTwinFit::SharedDrawers),
                rank,
                g.entrance,
            ));
        } else if cells.len() >= 22 && rank % 8 < 3 {
            selected.insert(g.entrance, 1 + ((rank >> 16) % 4) as usize);
        }
    }
    // One two-bay run among the eight compact bedrooms at the measured lamp court.
    let quota = (compact.len() + (profile >> 38) as usize % 8) / 8;
    compact.sort_unstable();
    for (_, _, entrance) in compact.into_iter().take(quota) {
        selected.insert(entrance, 2);
    }
    selected
}

pub(super) fn install(room: &mut Room<'_>, beds: &[GuestBed], bays: usize) -> Vec<PropSlot> {
    let mut candidates = Vec::new();
    for &start in &room.free {
        for facing in 0..4 {
            let mut p = start;
            let mut points = Vec::new();
            for _ in 0..bays {
                let front = step(p, facing);
                if !room.clear(p)
                    || !inward_wall(room.f, p, facing)
                    || !room.free.contains(&front)
                    || room.f.edge_between(p, front).is_some()
                    || points.last().is_some_and(|&q| {
                        room.f.edge_between(q, p).is_some()
                            || room.f.edge_between(step(q, facing), front).is_some()
                    })
                {
                    break;
                }
                points.push(p);
                if room.can_block(&points) {
                    let bed_gap = beds
                        .iter()
                        .flat_map(GuestBed::occupied)
                        .flat_map(|head| points.iter().map(move |&q| dist(head, q)))
                        .min()
                        .unwrap_or_default();
                    let rank = (
                        std::cmp::Reverse(points.len()),
                        std::cmp::Reverse(bed_gap),
                        sample(room.seed, 0x60c4 + u64::from(facing), start.x, start.y),
                        start,
                        facing,
                    );
                    candidates.push((rank, facing, points.clone()));
                }
                p = step(p, facing + 1);
            }
        }
    }
    let Some((_, facing, points)) = candidates.into_iter().min_by_key(|c| c.0) else {
        return Vec::new();
    };
    points
        .into_iter()
        .map(|p| {
            let bay = slot(p, facing, PropRole::Counter);
            room.add(bay);
            room.keep.insert(step(p, facing));
            bay
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storeys::{FloorCell, FloorEdge};
    #[test]
    fn cabinets_fit_a_wall_with_continuous_reachable_faces_and_clear_doors() {
        let cells: BTreeSet<_> = (0..4)
            .flat_map(|x| (0..5).map(move |y| Point::new(x, y)))
            .collect();
        let mut floor = FloorPlan {
            level: 1,
            cells: cells
                .iter()
                .map(|&point| FloorCell {
                    point,
                    kind: FloorCellKind::Room(RoomKind::Rest),
                })
                .collect(),
            edges: (0..4)
                .map(|x| FloorEdge::new(Point::new(x, -1), Point::new(x, 0), FloorEdgeKind::Wall))
                .collect(),
            props: Vec::new(),
        };
        let door = Point::new(3, 0);
        let mut room = Room::new(&mut floor, &cells, &BTreeSet::from([door]), 13);
        let bays = install(&mut room, &[], 4);
        assert_eq!(bays.len(), 3);
        for bay in &bays {
            assert_eq!(bay.facing, 2);
            assert!(room.free.contains(&step(bay.point, bay.facing)));
            assert!(room.keep.contains(&step(bay.point, bay.facing)));
            assert!(room.f.props.contains(bay));
        }
        assert!(room.free.contains(&door));
        assert!(install(&mut room, &[], 2).is_empty());
    }
}
