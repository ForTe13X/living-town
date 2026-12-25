//! Landside passenger fixtures fitted around the retained airport circulation.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    Point, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{AirportContact, AirportTerminal, AirportTier, RegionalWorld};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AirportHallFixtureKind {
    Information,
    LoungeSeat,
    CartBay,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportHallFixture {
    pub anchor: Point,
    /// World-space direction toward the public side.
    pub facing: [i32; 2],
    /// Signed occupied cells. Multi-cell models mount at their midpoint.
    pub footprint: Vec<Point>,
    pub kind: AirportHallFixtureKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AirportHallZone {
    GroundTransfers,
    CheckInQueue,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirportPassengerHall {
    pub terminal: Point,
    pub fixtures: Vec<AirportHallFixture>,
    pub shuttle_board: Option<AirportContact>,
    /// Signed cells from the public cross aisle to the first check-in stand.
    pub check_in_queue: Vec<Point>,
    zones: BTreeMap<Point, AirportHallZone>,
}

impl AirportPassengerHall {
    pub fn zone(&self, point: Point) -> Option<AirportHallZone> {
        self.zones.get(&point).copied()
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct AirportPassengerHallAtlas {
    halls: BTreeMap<Point, AirportPassengerHall>,
    blocked: BTreeSet<Point>,
}

impl AirportPassengerHallAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let mut atlas = Self::default();
        let halls: Vec<AirportPassengerHall> = world
            .airports()
            .par_iter()
            .filter_map(|terminal| fit_hall(world, terminal))
            .collect();
        for hall in halls {
            for fixture in &hall.fixtures {
                atlas.blocked.extend(&fixture.footprint);
            }
            atlas.halls.insert(hall.terminal, hall);
        }
        atlas
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.blocked.contains(&point)
    }
}

impl RegionalWorld {
    pub fn airport_passenger_halls(&self) -> impl Iterator<Item = &AirportPassengerHall> {
        self.airport_passenger_halls.halls.values()
    }

    pub fn airport_passenger_hall(&self, terminal: Point) -> Option<&AirportPassengerHall> {
        self.airport_passenger_halls.halls.get(&terminal)
    }

    pub fn airport_hall_zone_at(&self, point: Point) -> Option<AirportHallZone> {
        let (terminal, _) = self.airport_at(point)?;
        self.airport_passenger_hall(terminal.id)?.zone(point)
    }

    pub fn airport_hall_blocks_at(&self, point: Point) -> bool {
        self.airport_passenger_halls.blocks(point)
    }
}

fn fit_hall(world: &RegionalWorld, terminal: &AirportTerminal) -> Option<AirportPassengerHall> {
    let floor = terminal.terminal.resolved_storeys.as_ref()?.floor(0)?;
    let clear: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind.walkable() && !world.ground_detail_blocks_at(cell.point))
        .map(|cell| cell.point)
        .collect();
    let reception: BTreeSet<_> = clear
        .iter()
        .copied()
        .filter(|&point| floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Reception)))
        .collect();
    let known_walk = world
        .airport_link(terminal.id)
        .map(|line| &line.stops[1].walk);
    let routes = reachable(terminal.terminal.door, &clear, &BTreeSet::new());
    let half = terminal.half_width();
    let public_facing = terminal.inward;
    let seats = match terminal.tier {
        AirportTier::Municipal => 1,
        AirportTier::Regional => 2,
    };

    for setback in [0, -1, 1] {
        let board_x = half - 6 + setback;
        let mut fixtures = vec![
            fixture(terminal, board_x, 2, 1, AirportHallFixtureKind::Information),
            fixture(terminal, board_x - 3, 1, 2, AirportHallFixtureKind::CartBay),
        ];
        fixtures.extend((0..seats).map(|bay| {
            fixture(
                terminal,
                5 + bay * 5 + setback,
                1,
                2,
                AirportHallFixtureKind::LoungeSeat,
            )
        }));
        let blocks: BTreeSet<_> = fixtures
            .iter()
            .flat_map(|fixture| fixture.footprint.iter().copied())
            .collect();
        if blocks.len() != fixtures.iter().map(|fixture| fixture.footprint.len()).sum()
            || !blocks.is_subset(&reception)
        {
            continue;
        }
        let connected = reachable(terminal.terminal.door, &clear, &blocks);
        let essential = terminal.doors.iter().copied().chain([
            terminal.check_in.stand,
            terminal.claim.stand,
            terminal.gate.stand,
            terminal.arrival,
        ]);
        if essential
            .into_iter()
            .any(|point| !connected.contains(&point))
            || routes
                .iter()
                .any(|point| !blocks.contains(point) && !connected.contains(point))
            || known_walk.is_some_and(|walk| walk.iter().any(|point| blocks.contains(point)))
            || fixtures
                .iter()
                .flat_map(|fixture| &fixture.footprint)
                .any(|&point| !connected.contains(&shift(point, public_facing)))
        {
            continue;
        }

        let point = fixtures[0].anchor;
        let shuttle_board = CARDINAL
            .iter()
            .position(|&facing| facing == public_facing)
            .map(|facing| AirportContact {
                point,
                stand: shift(point, public_facing),
                facing: facing as u8,
            });
        let check_in_queue = fit_queue(terminal, floor, &connected);
        let mut zones: BTreeMap<_, _> = (5 + setback..=board_x + 1)
            .flat_map(|x| (1..=3).map(move |z| terminal.at(x, z)))
            .filter(|point| reception.contains(point))
            .map(|point| (point, AirportHallZone::GroundTransfers))
            .collect();
        zones.extend(
            check_in_queue
                .iter()
                .map(|&point| (point, AirportHallZone::CheckInQueue)),
        );
        return Some(AirportPassengerHall {
            terminal: terminal.id,
            fixtures,
            shuttle_board,
            check_in_queue,
            zones,
        });
    }
    None
}

fn fixture(
    terminal: &AirportTerminal,
    x: i32,
    z: i32,
    width: i32,
    kind: AirportHallFixtureKind,
) -> AirportHallFixture {
    AirportHallFixture {
        anchor: terminal.at(x, z),
        facing: terminal.inward,
        footprint: (x..x + width).map(|x| terminal.at(x, z)).collect(),
        kind,
    }
}

fn fit_queue(
    terminal: &AirportTerminal,
    floor: &FloorPlan,
    connected: &BTreeSet<Point>,
) -> Vec<Point> {
    let mut queue = Vec::new();
    let mut point = terminal.check_in.stand;
    let backward = terminal.inward.map(|axis| -axis);
    while connected.contains(&point) {
        match floor.cell(point) {
            Some(FloorCellKind::Room(RoomKind::Reception)) => queue.push(point),
            Some(FloorCellKind::Room(RoomKind::Circulation)) => {
                queue.reverse();
                return queue;
            }
            _ => break,
        }
        point = shift(point, backward);
    }
    Vec::new()
}

fn reachable(
    start: Point,
    allowed: &BTreeSet<Point>,
    blocked: &BTreeSet<Point>,
) -> BTreeSet<Point> {
    let mut visited = BTreeSet::new();
    if !allowed.contains(&start) || blocked.contains(&start) {
        return visited;
    }
    let mut pending = VecDeque::from([start]);
    visited.insert(start);
    while let Some(point) = pending.pop_front() {
        for direction in CARDINAL {
            let next = shift(point, direction);
            if allowed.contains(&next) && !blocked.contains(&next) && visited.insert(next) {
                pending.push_back(next);
            }
        }
    }
    visited
}

fn shift(point: Point, [x, z]: [i32; 2]) -> Point {
    Point::new(point.x + x, point.y + z)
}
