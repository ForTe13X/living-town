//! Ground-level passenger programs for the municipal and regional terminal envelopes.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::{AirportContact, AirportFixture, AirportFixtureKind, AirportTier, Frame};

pub(super) struct Interior {
    pub(super) building: BuildingPlan,
    pub(super) check_in: AirportContact,
    pub(super) claim: AirportContact,
    pub(super) gate: AirportContact,
    pub(super) arrival: Point,
    pub(super) fixtures: Vec<AirportFixture>,
    pub(super) blocked: BTreeSet<Point>,
}

const OUTWARD: [i32; 2] = [0, -1];

#[derive(Default)]
struct Fixtures {
    placed: Vec<AirportFixture>,
    blocked: BTreeSet<Point>,
}

impl Fixtures {
    /// Reserve every metre cell touched by the model around its integer center.
    fn place(
        &mut self,
        frame: &Frame,
        [x, z]: [i32; 2],
        face: [i32; 2],
        [along, deep]: [i32; 2],
        kind: AirportFixtureKind,
    ) {
        self.placed.push(AirportFixture {
            point: frame.at(x, z),
            facing: frame.facing(face),
            kind,
        });
        let [across, depth] = if face[0] == 0 {
            [along, deep]
        } else {
            [deep, along]
        };
        for dx in -across..=across {
            for dz in -depth..=depth {
                self.blocked.insert(frame.at(x + dx, z + dz));
            }
        }
    }
}

pub(super) fn fit(frame: Frame, tier: AirportTier, real_buildings: bool) -> Interior {
    let half = tier.half_width_for(real_buildings);
    let depth = tier.depth_for(real_buildings);
    let concourse = if real_buildings {
        depth - 13
    } else {
        depth - 9
    };
    let check_in = [-half + 10, concourse - 4];
    let claim = [half - 8, concourse - 4];
    let gate = if real_buildings {
        match tier {
            AirportTier::Municipal => [0, depth - 3],
            AirportTier::Regional => [-24, depth - 3],
        }
    } else {
        [-half / 2, depth - 3]
    };
    let gate_b =
        (real_buildings && matches!(tier, AirportTier::Regional)).then_some([24, depth - 3]);
    let secondary = half - 4;

    let mut cells = Vec::new();
    let mut rooms = Vec::new();
    for z in 0..=depth {
        for x in -half..=half {
            let point = frame.at(x, z);
            let kind = cell_kind(
                x,
                z,
                half,
                depth,
                concourse,
                secondary,
                gate[0],
                gate_b.map(|g| g[0]),
                real_buildings,
            );
            cells.push(FloorCell { point, kind });
            if let FloorCellKind::Room(room) = kind {
                rooms.push((point, room));
            }
        }
    }
    cells.sort_unstable_by_key(|cell| cell.point);
    let tiles = cells.iter().map(|cell| cell.point).collect();

    let fixtures = furnishings(
        &frame,
        tier,
        half,
        concourse,
        check_in,
        claim,
        gate,
        gate_b,
        real_buildings,
    );
    let contact = |[x, z]: [i32; 2], clearance| AirportContact {
        point: frame.at(x, z),
        stand: frame.at(x, z - clearance),
        facing: frame.facing(OUTWARD),
    };
    let door = frame.at(0, 0);
    // Furnish the existing walled terminal washroom (`x <= 5 - half, z >= concourse - 6`)
    // with accessible Vanity (`Counter`) and Toilet (`Shelf`) fixtures without obstructing travel.
    let bath_props = vec![
        PropSlot {
            point: frame.at(1 - half, concourse - 4),
            role: PropRole::Counter,
            facing: frame.facing([1, 0]),
        },
        PropSlot {
            point: frame.at(1 - half, concourse - 2),
            role: PropRole::Shelf,
            facing: frame.facing([1, 0]),
        },
    ];
    let building = BuildingPlan {
        id: door,
        kind: BuildingKind::Civic,
        storeys: 1,
        door,
        supply: door,
        tiles,
        room_tiles: rooms,
        props: bath_props.clone(),
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: BTreeMap::new(),
            lodging: BTreeMap::new(),
            kitchen_runs: BTreeMap::new(),
            domestic_rooms: BTreeMap::new(),
            seating: BTreeMap::new(),
            id: door,
            floors: vec![FloorPlan {
                edges: Vec::new(),
                level: 0,
                cells,
                props: bath_props,
            }],
            stairs: Vec::new(),
        })),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };

    Interior {
        building,
        check_in: contact(check_in, 1),
        claim: contact(claim, 2),
        gate: contact(gate, 1),
        arrival: frame.at(secondary, depth - 1),
        fixtures: fixtures.placed,
        blocked: fixtures.blocked,
    }
}

#[allow(clippy::too_many_arguments)]
fn cell_kind(
    x: i32,
    z: i32,
    half: i32,
    depth: i32,
    concourse: i32,
    secondary: i32,
    gate_x: i32,
    gate_b_x: Option<i32>,
    real_buildings: bool,
) -> FloorCellKind {
    use FloorCellKind::{Door, Room, Wall};
    use RoomKind::{Bath, Circulation, Reception, Rest, Service, Staff};

    if (z == 0 && (x == 0 || x == secondary))
        || (z == depth && (x == gate_x || gate_b_x == Some(x) || x == secondary))
    {
        return Door;
    }
    if x.abs() == half || z == 0 || z == depth {
        return Wall;
    }

    let arrival_wall = half - 8;
    // On v217+, bisect the 5 m departure checkpoint with a central screening pillar into two 2 m TSA lanes.
    if (x == arrival_wall && z >= concourse)
        || (z == concourse && x < arrival_wall && (x.abs() > 2 || (real_buildings && x == 0)))
    {
        return Wall;
    }
    if z >= concourse {
        return Room(if x > arrival_wall || z == concourse {
            Circulation
        } else {
            Rest
        });
    }

    let washroom_edge = 5 - half;
    if x <= washroom_edge && z >= concourse - 6 {
        if z == concourse - 6 || (x == washroom_edge && z != concourse - 2) {
            return Wall;
        }
        return Room(Bath);
    }

    // Preserve a five-cell spine and a broad parallel walk between arrivals and departures.
    if x.abs() <= 3 || (4..=7).contains(&z) || x >= half - 4 {
        Room(Circulation)
    } else if x < 0 {
        Room(match z {
            1..=3 => Rest,
            _ if z > concourse - 4 => Staff,
            _ => Reception,
        })
    } else if z >= 8 {
        Room(Service)
    } else {
        Room(Reception)
    }
}

#[allow(clippy::too_many_arguments)]
fn furnishings(
    frame: &Frame,
    tier: AirportTier,
    half: i32,
    concourse: i32,
    check_in: [i32; 2],
    claim: [i32; 2],
    gate: [i32; 2],
    gate_b: Option<[i32; 2]>,
    real_buildings: bool,
) -> Fixtures {
    use AirportFixtureKind::{Bench, CheckIn, Claim, Gate};

    let mut fixtures = Fixtures::default();
    fixtures.place(frame, check_in, OUTWARD, [1, 0], CheckIn);
    if real_buildings || matches!(tier, AirportTier::Regional) {
        fixtures.place(
            frame,
            [check_in[0] + 4, check_in[1]],
            OUTWARD,
            [1, 0],
            CheckIn,
        );
    }
    if real_buildings && matches!(tier, AirportTier::Regional) {
        fixtures.place(
            frame,
            [check_in[0] + 8, check_in[1]],
            OUTWARD,
            [1, 0],
            CheckIn,
        );
    }
    // The claim model is 5.64 by 1.32 metres. Its outer edge crosses seven columns and three rows.
    fixtures.place(frame, claim, OUTWARD, [3, 1], Claim);
    if real_buildings && matches!(tier, AirportTier::Regional) {
        fixtures.place(frame, [claim[0] - 9, claim[1]], OUTWARD, [3, 1], Claim);
    }
    fixtures.place(frame, gate, OUTWARD, [1, 0], Gate);
    if let Some(gb) = gate_b {
        fixtures.place(frame, gb, OUTWARD, [1, 0], Gate);
    }

    for x in [-half + 4, -half + 9] {
        fixtures.place(frame, [x, 2], [0, 1], [1, 0], Bench);
    }
    fixtures.place(frame, [half - 2, 4], [-1, 0], [1, 0], Bench);
    let rows = if real_buildings {
        [concourse + 3, concourse + 7]
    } else {
        [concourse + 2, concourse + 5]
    };
    for z in rows {
        for x in [-half + 4, 4] {
            fixtures.place(frame, [x, z], OUTWARD, [1, 0], Bench);
        }
        if matches!(tier, AirportTier::Regional) {
            fixtures.place(frame, [-5, z], OUTWARD, [1, 0], Bench);
            fixtures.place(frame, [11, z], OUTWARD, [1, 0], Bench);
            if real_buildings {
                fixtures.place(frame, [-28, z], OUTWARD, [1, 0], Bench);
                fixtures.place(frame, [-19, z], OUTWARD, [1, 0], Bench);
                fixtures.place(frame, [20, z], OUTWARD, [1, 0], Bench);
                fixtures.place(frame, [29, z], OUTWARD, [1, 0], Bench);
            }
        } else if real_buildings {
            fixtures.place(frame, [-14, z], OUTWARD, [1, 0], Bench);
            fixtures.place(frame, [13, z], OUTWARD, [1, 0], Bench);
        }
    }
    fixtures
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARDINAL: [[i32; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];

    fn reachable(floor: &FloorPlan, from: Point, blocked: &BTreeSet<Point>) -> BTreeSet<Point> {
        let mut visited = BTreeSet::from([from]);
        let mut stack = vec![from];
        while let Some(point) = stack.pop() {
            for [dx, dz] in CARDINAL {
                let next = Point::new(point.x + dx, point.y + dz);
                if !blocked.contains(&next)
                    && floor.cell(next).is_some_and(FloorCellKind::walkable)
                    && visited.insert(next)
                {
                    stack.push(next);
                }
            }
        }
        visited
    }

    #[test]
    fn each_terminal_orientation_connects_real_fixture_approaches() {
        for real_buildings in [false, true] {
            for inward in CARDINAL {
                for tier in [AirportTier::Municipal, AirportTier::Regional] {
                    let frame = Frame {
                        origin: Point::new(-93, 178),
                        inward,
                    };
                    let airport = fit(frame, tier, real_buildings);
                    let floors = airport.building.resolved_storeys.as_ref().unwrap();
                    let floor = floors.floor(0).unwrap();
                    let visited = reachable(floor, airport.building.door, &airport.blocked);
                    let room_cells = floor
                        .cells
                        .iter()
                        .filter(|cell| {
                            cell.kind.walkable() && !airport.blocked.contains(&cell.point)
                        })
                        .count();
                    assert_eq!(visited.len(), room_cells);
                    for contact in [&airport.check_in, &airport.claim, &airport.gate] {
                        assert!(airport.blocked.contains(&contact.point));
                        assert!(visited.contains(&contact.stand));
                    }
                    for point in &airport.blocked {
                        assert!(matches!(floor.cell(*point), Some(FloorCellKind::Room(_))));
                    }
                    let claim = frame.local(airport.claim.point);
                    for x in claim.x - 3..=claim.x + 3 {
                        for z in claim.y - 1..=claim.y + 1 {
                            assert!(airport.blocked.contains(&frame.at(x, z)));
                        }
                    }
                    assert!(visited.contains(&airport.arrival));
                }
            }
        }
    }

    #[test]
    fn arrivals_reach_claim_and_pickup_with_departure_approach_blocked() {
        let frame = Frame {
            origin: Point::new(41, -103),
            inward: [0, 1],
        };
        for real_buildings in [false, true] {
            for tier in [AirportTier::Municipal, AirportTier::Regional] {
                let half = tier.half_width_for(real_buildings);
                let depth = tier.depth_for(real_buildings);
                let concourse = if real_buildings {
                    depth - 13
                } else {
                    depth - 9
                };
                let airport = fit(frame, tier, real_buildings);
                let floor = airport
                    .building
                    .resolved_storeys
                    .as_ref()
                    .unwrap()
                    .floor(0)
                    .unwrap();
                let mut blocked = airport.blocked.clone();
                blocked.extend((-2..=2).map(|x| frame.at(x, concourse)));
                let returned = reachable(floor, airport.arrival, &blocked);
                assert!(returned.contains(&airport.claim.stand));
                assert!(returned.contains(&frame.at(half - 4, 0)));
                assert!(!returned.contains(&airport.gate.stand));
            }
        }
    }
}
