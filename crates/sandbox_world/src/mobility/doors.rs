//! The same swept path joins a seated actor to a legal point on the
//! pavement in either direction. Only the intermediate cell may overlap
//! the vehicle in question. Other vehicles and fixed obstacles remain solid.
use crate::{
    Sandbox, WorldSource,
    actions::facing_to_forward,
    agents::AgentId,
    nav::{ParkedVehicle, VehicleKind},
};
use worldgen::{Point, Terrain, storeys::StoreyPosition};

/// A survey has no arrival time or actor. When an actor actually crosses,
/// test the whole passage against live traffic before ranking the doors.
#[derive(Clone, Copy)]
pub(super) enum Crossing {
    Survey,
    Board(Point, AgentId),
    Alight(AgentId),
}

impl Sandbox {
    pub fn vehicle_entrance(&self, car: ParkedVehicle) -> Option<Point> {
        if car.in_use_by.is_some() || !car.kind.is_player_drivable() {
            return None;
        }
        let (center, forward) =
            self.curb_frame(car.parked_at, car.kind, car.facing, car.bay_id.is_some());
        self.door_passage(car.parked_at, car.kind, center, forward, Crossing::Survey)
    }

    pub(crate) fn can_reach_vehicle_door(
        &self,
        agent: AgentId,
        from: Point,
        car: ParkedVehicle,
    ) -> bool {
        // A vehicle can be delivered to an actor's exact cell, including
        // a bike or an older save whose actor already occupies the seat.
        if from == car.parked_at {
            return true;
        }
        let (center, forward) =
            self.curb_frame(car.parked_at, car.kind, car.facing, car.bay_id.is_some());
        self.door_passage(
            car.parked_at,
            car.kind,
            center,
            forward,
            Crossing::Board(from, agent),
        )
        .is_some()
    }

    /// A car can be delivered directly to a waiting player. Preserve this
    /// transient boarding state on reload without permitting a walk through it.
    pub(crate) fn awaiting_vehicle_boarding(&self, at: Point) -> bool {
        self.parking.vehicle_at(at).is_some_and(|car| {
            car.kind.is_player_drivable() && car.in_use_by.is_none() && self.clear_door_step(at, at)
        })
    }

    fn clear_door_step(&self, at: Point, own: Point) -> bool {
        self.footing_clear(at, true)
            && !self.stretcher_blocks_ground(at)
            && !self.market_cart_blocks_ground(at)
            && !self.grocery_handler_blocks_ground(at)
            && !self.preserves_market_blocks_ground(at)
            && (at == own || self.parking.vehicle_at(at).is_none())
            && !self
                .street_obstacles(at.chunk())
                .another_vehicle_blocks(at, own)
    }

    pub(crate) fn curb_frame(
        &self,
        at: Point,
        kind: VehicleKind,
        facing: u8,
        marked: bool,
    ) -> ([f64; 2], [f64; 2]) {
        let hint = facing_to_forward(facing).map(f64::from);
        let center = [f64::from(at.x), f64::from(at.y)];
        let WorldSource::Region(region) = self.worldgen() else {
            return (center, hint);
        };
        let pose = kind.parked_pose(region, self.pinned_legacy_building(), at, facing, marked);
        (pose.center, [pose.angle_rad.cos(), pose.angle_rad.sin()])
    }

    /// Use the same side-door reach for stopping decisions and the
    /// actual action, including a parked car's sub-tile bay alignment.
    pub(super) fn door_passage(
        &self,
        park_at: Point,
        kind: VehicleKind,
        center: [f64; 2],
        forward: [f64; 2],
        crossing: Crossing,
    ) -> Option<Point> {
        let (boarding, actor) = match crossing {
            Crossing::Survey => (None, None),
            Crossing::Board(p, id) => (Some(p), Some(id)),
            Crossing::Alight(id) => (None, Some(id)),
        };
        let half_width = kind.road_half_extents()[1];
        let clear = |p: Point, via: bool| -> bool {
            p != park_at
                && p.in_bounds()
                && (if via {
                    self.clear_door_step(p, park_at)
                } else {
                    self.ground_is_walkable(p)
                        && !self
                            .street_obstacles(p.chunk())
                            .another_vehicle_blocks(p, park_at)
                })
                && self.effective_building_id_at(p).is_none()
                && self.base_tile(p).terrain != Terrain::Floor
                && !self.bus_blocks_ground(p)
                && !self.airport_link_blocks_ground(p)
                && !self.airport_coach_blocks_ground(p)
                && (Some(p) == boarding || !self.resident_at(StoreyPosition { point: p, level: 0 }))
                && actor.is_none_or(|id| !self.traffic_occupied(p, id))
        };
        // Prefer a side door facing a pavement. Every candidate must be in
        // boarding range, outside the vehicle and reachable without jumping
        // an intervening wall. Narrow vehicles can use the adjacent tile.
        let mut best = None;
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let p = Point::new(park_at.x + dx, park_at.y + dz);
            if let Some(from) = boarding
                && from != p
                && (!crate::cardinal_neighbors(from, p) || !self.ground_step_between(from, p))
            {
                continue;
            }
            let x = f64::from(p.x) - center[0];
            let z = f64::from(p.y) - center[1];
            let lateral = (x * forward[1] - z * forward[0]).abs();
            if lateral < half_width + 0.18 || !clear(p, false) {
                continue;
            }
            if dx.abs() + dz.abs() > 1
                && ![(dx.signum(), 0), (0, dz.signum())]
                    .into_iter()
                    .any(|(ex, ez)| {
                        let via = Point::new(park_at.x + ex, park_at.y + ez);
                        via != park_at
                            && clear(via, true)
                            && self.floor_edge(park_at, via, 0).is_none()
                            && self.floor_edge(via, p, 0).is_none()
                            && self.terrain_grade_allows_step(park_at, via)
                            && self.terrain_grade_allows_step(via, p)
                    })
            {
                continue;
            }
            if dx.abs() + dz.abs() == 1
                && (self.floor_edge(park_at, p, 0).is_some()
                    || !self.terrain_grade_allows_step(park_at, p))
            {
                continue;
            }
            if boarding.is_some() {
                return Some(p);
            }
            let score = (
                !self.paved_footway(p),
                ((x * forward[0] + z * forward[1]).abs() * 100.).round() as i32,
                dx.abs() + dz.abs(),
            );
            if best.is_none_or(|(prev, _)| score < prev) {
                best = Some((score, p));
            }
        }
        best.map(|(_, p)| p)
    }
}
