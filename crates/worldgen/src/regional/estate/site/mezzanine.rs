//! An inset warehouse work deck with separate storage and staff rooms.

use crate::{
    PropRole, PropSlot, RoomKind,
    storeys::{FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::EstateBuilding;

impl EstateBuilding {
    pub(super) fn mezzanine(self) -> (FloorPlan, StairFlight) {
        let left = 2;
        let right = self.width - 4;
        let front = self.depth - 14;
        let back = self.depth - 2;
        let rear_partition = self.depth - 7;
        let dividing_wall = self.width / 2;
        let stair_x = dividing_wall + 2;
        let treads = [1, 2, 3].map(|rise| self.world(stair_x, front + rise));
        let stair = StairFlight {
            lower: StoreyPosition {
                point: self.world(stair_x, front),
                level: 0,
            },
            upper: StoreyPosition {
                point: self.world(stair_x, front + 4),
                level: 1,
            },
            treads,
        };
        let mut cells = Vec::new();
        let mut props = Vec::new();
        for y in front..=back {
            for x in left..=right {
                use FloorCellKind::{Door, Opening, Room, Wall};
                let point = self.world(x, y);
                let kind = if treads.contains(&point) {
                    Opening
                } else if x == left || x == right || y == front || y == back {
                    Wall
                } else if y == rear_partition {
                    if x == dividing_wall - 2 || x == dividing_wall + 2 {
                        Door
                    } else {
                        Wall
                    }
                } else if y < rear_partition {
                    Room(RoomKind::Service)
                } else if x == dividing_wall {
                    Wall
                } else if x < dividing_wall {
                    Room(RoomKind::Storage)
                } else {
                    Room(RoomKind::Staff)
                };
                cells.push(FloorCell { point, kind });
                let role = match kind {
                    Room(RoomKind::Service) if x == left + 1 && y == front + 3 => PropRole::Counter,
                    Room(RoomKind::Storage) if y == back - 1 && x % 4 != 0 => PropRole::Shelf,
                    Room(RoomKind::Staff) if x == right - 1 && y == back - 1 => PropRole::Table,
                    Room(RoomKind::Staff) if x == right - 2 && y == back - 1 => PropRole::Chair,
                    _ => continue,
                };
                props.push(PropSlot {
                    point,
                    role,
                    facing: self.facing(),
                });
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        (
            FloorPlan {
                edges: Vec::new(),
                level: 1,
                cells,
                props,
            },
            stair,
        )
    }
}
