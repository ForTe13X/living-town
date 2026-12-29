//! Separate the roofed room from the outdoor gathering place. The
//! street entrance remains the address of the plaza. The washroom
//! opens onto its promenade and has its own parcel, door and stock.
use super::*;

const WIDTH: i32 = 5;
pub(super) const DEPTH: i32 = 4;

impl ThirdPlaceSite {
    /// Includes the indoor service space when reserving lots and indexing chunks.
    pub(crate) fn parcel_bounds(&self) -> (Point, Point) {
        let start = if self.kind.is_open_air() {
            Point::new(self.min.x, self.min.y - DEPTH)
        } else {
            self.min
        };
        (start, self.max)
    }

    pub(super) fn indoors(&self, point: Point) -> bool {
        if self.kind.is_open_air() {
            self.plan.tiles.contains(&point)
        } else {
            self.contains(point)
        }
    }

    pub(in crate::regional) fn building_tile(&self, point: Point, elevation: u8) -> Tile {
        let feature = if self.plan.door == point {
            Some(Feature::Door)
        } else if self.plan.room_tiles.iter().any(|&(p, _)| p == point) {
            None
        } else {
            Some(Feature::Wall)
        };
        Tile {
            terrain: Terrain::Floor,
            feature,
            elevation,
        }
    }
}

pub(super) fn square(
    settlement_id: u32,
    min: Point,
    max: Point,
    frontage: Point,
    spawn_point: Point,
) -> ThirdPlaceSite {
    let door = Point::new(frontage.x, min.y - 1);
    let left = door.x - WIDTH / 2;
    let rear = min.y - DEPTH;
    let mut tiles = Vec::new();
    let mut room_tiles = Vec::new();
    for y in rear..min.y {
        for x in left..left + WIDTH {
            let p = Point::new(x, y);
            tiles.push(p);
            if x > left && x < left + WIDTH - 1 && y > rear && y < door.y {
                room_tiles.push((p, RoomKind::Bath));
            }
        }
    }
    let mut props = Vec::new();
    let mut fixtures = Vec::new();
    // Two independent approaches flank the centre aisle from the door.
    for (x, kind) in [
        (left + 1, FixtureKind::Toilet),
        (left + WIDTH - 2, FixtureKind::Vanity),
    ] {
        let point = Point::new(x, rear + 1);
        let facing = 2;
        props.push(PropSlot {
            point,
            role: super::super::venues_v2::prop_role_for_fixture(kind),
            facing,
        });
        fixtures.push(FixtureSlot {
            point,
            kind,
            room: RoomKind::Bath,
            facing,
        });
    }
    let mut plan = BuildingPlan {
        id: door,
        kind: BuildingKind::Civic,
        storeys: 1,
        door,
        supply: Point::new(door.x, rear + 1),
        tiles,
        room_tiles,
        props,
        resolved_storeys: None,
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };
    plan.resolved_storeys = Some(Box::new(crate::storeys::plan_building(&plan)));

    // Keep the outdoor programme off the enclosed floor.
    for (x, y, kind, facing) in [
        (5, 4, FixtureKind::StageSeat, 2),
        (10, 4, FixtureKind::StageSeat, 2),
        (4, 11, FixtureKind::StageSeat, 0),
        (11, 11, FixtureKind::StageSeat, 0),
        (12, 3, FixtureKind::DiningTable, 0),
        (13, 8, FixtureKind::DiningTable, 0),
        (2, 8, FixtureKind::BookshopShelf, 1),
    ] {
        fixtures.push(FixtureSlot {
            point: Point::new(min.x + x, min.y + y),
            kind,
            room: RoomKind::Circulation,
            facing,
        });
    }
    ThirdPlaceSite {
        id: frontage,
        settlement_id,
        kind: ThirdPlaceKind::CivicPlaza,
        min,
        max,
        spawn_point,
        plan,
        fixtures,
    }
}

#[cfg(test)]
mod tests;
