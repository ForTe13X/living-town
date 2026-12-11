//! Retain a park's established public threshold when the bank changes its street setback.
use super::{BankBranch, BankProgram, plan::Frame};
use crate::{
    BuildingPlan, Point, RoomKind,
    storeys::{FloorCell, FloorCellKind},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn retain(
    building: &mut BuildingPlan,
    branch: &mut BankBranch,
    f: Frame,
    depth: i32,
) -> Option<Vec<Point>> {
    use FloorCellKind::{Door, Room, Wall};
    let original = f.at(0, depth);
    let floor = building.resolved_storeys.as_mut()?.floors.first_mut()?;
    let mut cells: BTreeMap<_, _> = floor.cells.iter().map(|c| (c.point, c.kind)).collect();
    let mut passage = BTreeSet::new();
    if depth > 0 {
        if branch.program != BankProgram::OfficeBonsai || depth > 6 {
            return None;
        }
        // Recess a paved outdoor passage beside the new street entrance. Its
        // second threshold opens directly into the lobby; the main entrance
        // keeps its own interior approach and the teller line keeps both aisles.
        passage.extend((0..=depth).map(|n| f.at(2, n)));
        passage.insert(f.at(1, depth));
        for &q in &passage {
            cells.remove(&q);
        }
        for &q in &passage {
            for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let n = Point::new(q.x + dx, q.y + dy);
                if let Some(c) = cells.get_mut(&n) {
                    *c = Wall;
                }
            }
        }
        // The front lobby continues along the former stepped end bay. Reclaim
        // genuine floor and carry the facade around the recess while preserving
        // its outer bounds, the waiting seats and all working surfaces.
        for y in 0..=7 {
            for x in 8..=10 {
                cells.insert(
                    f.at(x, y),
                    if x == 10 || y == 0 {
                        Wall
                    } else {
                        Room(RoomKind::Service)
                    },
                );
            }
        }
        // Move the vault partition back one bay to give the lobby its waiting
        // area around the new passage. Widen the stepped vault wing to recover
        // records storage behind that partition. Work and stock anchors stay put.
        for x in 1..=9 {
            cells.insert(f.at(x, 11), Room(RoomKind::Service));
            cells.insert(f.at(x, 12), if x == 4 { Door } else { Wall });
        }
        for x in 2..=5 {
            for y in 15..=21 {
                cells.insert(
                    f.at(x, y),
                    if y == 21 || x == 5 && y > 15 {
                        Wall
                    } else {
                        Room(RoomKind::Storage)
                    },
                );
            }
        }
    } else {
        if depth != -1 {
            return None;
        }
        // A one-square-deep projecting porch retains the old outer door.
        // Its open side gives the street entrance an independent paved route.
        cells.insert(f.at(-1, -1), Wall);
        let open = f.at(1, 0);
        passage.insert(open);
        cells.remove(&open);
        cells.insert(f.at(1, 1), Wall);
        let last = branch.street_to_door.len();
        branch.street_to_door.truncate(last - 2);
        branch
            .street_to_door
            .extend([f.at(1, -2), f.at(1, -1), open, f.door]);
    }
    cells.insert(original, Door);
    if floor
        .props
        .iter()
        .any(|s| !matches!(cells.get(&s.point), Some(Room(_))))
    {
        return None;
    }
    floor.cells = cells
        .iter()
        .map(|(&point, &kind)| FloorCell { point, kind })
        .collect();
    building.tiles = cells.keys().copied().collect();
    building.tiles.sort_unstable_by_key(|p| (p.y, p.x));
    building.room_tiles = cells
        .into_iter()
        .filter_map(|(p, k)| {
            Some((
                p,
                match k {
                    Door => RoomKind::Circulation,
                    Room(k) => k,
                    _ => return None,
                },
            ))
        })
        .collect();
    building
        .room_tiles
        .sort_unstable_by_key(|(p, _)| (p.y, p.x));
    Some(passage.into_iter().collect())
}
