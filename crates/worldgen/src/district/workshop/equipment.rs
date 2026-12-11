//! Fit secondary equipment to the open work bay and storage rooms.
use std::collections::BTreeSet;

use super::*;

const EQUIPMENT: u64 = 0x29d4_61ef_bb08_d101;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

pub(super) fn fit(layout: WorkshopLayout, seed: u64, plan: &mut BuildingPlan) {
    let Some(storeys) = plan.resolved_storeys.as_mut() else {
        return;
    };
    let entrance = StoreyPosition {
        point: plan.door,
        level: 0,
    };
    let mut reachable = storeys.reachable_cells(entrance, |_| true).len();
    for level in [0, 1] {
        let Some(index) = storeys.floors.iter().position(|f| f.level == level) else {
            continue;
        };
        let floor = &storeys.floors[index];
        let mut reserved = BTreeSet::new();
        for point in [plan.door, plan.supply]
            .into_iter()
            .chain(floor.props.iter().map(|p| p.point))
            .chain(
                floor
                    .cells
                    .iter()
                    .filter(|c| matches!(c.kind, FloorCellKind::Door | FloorCellKind::Opening))
                    .map(|c| c.point),
            )
            .chain(
                storeys
                    .stairs
                    .iter()
                    .filter(|s| [s.lower.level, s.upper.level].contains(&level))
                    .flat_map(|s| [s.lower.point, s.upper.point].into_iter().chain(s.treads)),
            )
        {
            reserved.insert(point);
            reserved.extend(SIDES.map(|d| offset(point, d, 1)));
        }
        for room in [RoomKind::Workshop, RoomKind::Storage] {
            let kind = FloorCellKind::Room(room);
            let area = storeys.floors[index]
                .cells
                .iter()
                .filter(|c| c.kind == kind)
                .count();
            let target = match (level, room) {
                (0, RoomKind::Workshop) => (area / 24).min(8),
                (1, RoomKind::Workshop) => (area / 29).min(5),
                (0, RoomKind::Storage) => (area / 14).min(2),
                _ => 0,
            };
            if target == 0 {
                continue;
            }
            let floor = &storeys.floors[index];
            let mut candidates = Vec::new();
            for cell in floor.cells.iter().filter(|c| c.kind == kind) {
                for (facing, direction) in SIDES.into_iter().enumerate() {
                    let front = offset(cell.point, direction, 1);
                    let aisle = offset(cell.point, direction, 2);
                    let behind = offset(cell.point, direction, -1);
                    if floor.cell(front) != Some(kind) || floor.cell(aisle) != Some(kind) {
                        continue;
                    }
                    let wall = floor.cell(behind) == Some(FloorCellKind::Wall);
                    if !wall && room == RoomKind::Storage {
                        continue;
                    }
                    let signed = layout.local(cell.point);
                    candidates.push((
                        !wall,
                        sample(
                            seed,
                            EQUIPMENT + facing as u64,
                            signed.x + plan.id.x,
                            signed.y + plan.id.y,
                        ),
                        cell.point,
                        facing as u8,
                        [front, aisle],
                    ));
                }
            }
            candidates.sort_unstable();
            let mut installed = 0;
            let mut new_equipment = Vec::<Point>::new();
            for (_, _, point, facing, apron) in candidates {
                if installed == target {
                    break;
                }
                if reserved.contains(&point)
                    || apron.iter().any(|p| reserved.contains(p))
                    || new_equipment
                        .iter()
                        .any(|p| p.x.abs_diff(point.x) + p.y.abs_diff(point.y) < 3)
                {
                    continue;
                }
                storeys.floors[index].props.push(PropSlot {
                    point,
                    role: PropRole::MachineFrame,
                    facing,
                });
                // Link the door, both landings and the stock room through the actual
                // signed topology. Moving a solid support removes exactly one cell.
                let clear = storeys.reachable_cells(entrance, |_| true).len();
                if clear + 1 == reachable {
                    reachable = clear;
                    reserved.insert(point);
                    reserved.extend(apron);
                    new_equipment.push(point);
                    installed += 1;
                } else {
                    storeys.floors[index].props.pop();
                }
            }
        }
    }
    if let Some(floor) = storeys.floor(0) {
        plan.props.clone_from(&floor.props);
    }
}

fn offset(point: Point, (dx, dy): (i32, i32), steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}
