//! Motor access has one authority for manual controls, route planning
//! and finding an arrival space. Geometry belongs to the region. Vehicle
//! occupancy belongs to the current simulation and survives a save/load.
use crate::{DriveStepResult, Sandbox, WorldSource, nav::VehicleKind};
use worldgen::{
    OrientedBox, Point, Terrain, regional::streets::paving::PavingKind, storeys::StoreyPosition,
};

mod arrival;
mod bays;
mod doors;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DriveSurface {
    Road,
    Town(f32),
    Access,
    Shoulder,
    CycleTrack,
}

impl DriveSurface {
    fn cost(self) -> u32 {
        match self {
            Self::Road => 2,
            Self::Town(radius) if radius < 1.45 => 6,
            Self::Town(radius) if radius < 1.85 => 3,
            Self::Town(_) => 2,
            Self::Access => 6,
            Self::Shoulder => 10,
            Self::CycleTrack => 5,
        }
    }
}

impl Sandbox {
    pub(crate) fn paved_footway(&self, p: Point) -> bool {
        if let WorldSource::Region(region) = self.worldgen()
            && let Some(deck) = region.fitted_deck_at(p)
        {
            return deck.promenade;
        }
        if let WorldSource::Region(region) = self.worldgen()
            && let Some(c) = region.street_contact(
                f64::from(p.x),
                f64::from(p.y),
                self.pinned_legacy_building(),
            )
        {
            return c.kind == PavingKind::Sidewalk;
        }
        self.base_tile(p).terrain == Terrain::Pavement
    }

    pub(crate) fn point_on_non_grid_road_surface(&self, point: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(region) if
            region.point_inside_non_grid_vehicle_lane(point) || region.is_citadel_graded_surface(point))
    }

    fn is_parking_or_driveway_surface(
        &self,
        point: Point,
        terrain: Terrain,
        kind: VehicleKind,
    ) -> bool {
        let parking = self.parking.index();
        if parking.any_bay_at(point)
            || (terrain == Terrain::Pavement
                && (-1..=1).any(|dx| {
                    (-1..=1).any(|dy| parking.any_bay_at(Point::new(point.x + dx, point.y + dy)))
                }))
        {
            return true;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if region.features().non_grid_towns
            && region
                .street_footprint(point.chunk())
                .covers(point, Terrain::Pavement)
        {
            return false;
        }
        if region.parking_pavement_at(point) || region.residential_drive_at(point).is_some() {
            return true;
        }
        let plan = region.street_plan(point.chunk(), self.pinned_legacy_building());
        if plan.bays.iter().any(|bay| {
            bay.center == point
                || (terrain == Terrain::Pavement
                    && bay.center.x.abs_diff(point.x) <= 2
                    && bay.center.y.abs_diff(point.y) <= 2)
        }) {
            return true;
        }
        kind == VehicleKind::Rv
            && plan.rv_sites.iter().any(|site| {
                site.center.x.abs_diff(point.x) <= 3 && site.center.y.abs_diff(point.y) <= 4
            })
    }

    pub(crate) fn is_motor_drivable_surface_for_route(
        &self,
        point: Point,
        kind: VehicleKind,
    ) -> bool {
        point.in_bounds()
            && !self.is_restricted_vehicle_zone(point)
            && self
                .motor_surface(point, self.base_tile(point).terrain, kind)
                .is_some()
    }

    fn motor_surface(&self, p: Point, terrain: Terrain, kind: VehicleKind) -> Option<DriveSurface> {
        if let WorldSource::Region(region) = self.worldgen()
            && let Some(deck) = region.fitted_deck_at(p)
        {
            return (deck.motor_margin_m >= kind.road_half_extents()[1] as f32 + 0.06)
                .then_some(DriveSurface::Town(deck.motor_margin_m));
        }
        if terrain == Terrain::Bridge || self.is_bridge_tile(p) {
            return Some(DriveSurface::Road);
        }
        if let WorldSource::Region(region) = self.worldgen() {
            if let Some(c) = region.street_contact(
                f64::from(p.x),
                f64::from(p.y),
                self.pinned_legacy_building(),
            ) {
                if !matches!(c.kind, PavingKind::Asphalt | PavingKind::Gutter) {
                    return None;
                }
                // A gateway opens onto a continuing regional road. The
                // longitudinal end cut is not the edge of that highway.
                if c.motor_margin_m < kind.road_half_extents()[1] as f32 {
                    return (terrain == Terrain::Road).then_some(DriveSurface::Road);
                }
                return Some(DriveSurface::Town(c.motor_margin_m));
            }
            if region.is_citadel_graded_surface(p) {
                return Some(DriveSurface::Road);
            }
        }
        if terrain == Terrain::Road {
            return Some(DriveSurface::Road);
        }
        if self.is_parking_or_driveway_surface(p, terrain, kind) {
            return Some(DriveSurface::Access);
        }
        if terrain == Terrain::Pavement
            && [(0, -1), (1, 0), (0, 1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| {
                    let q = Point::new(p.x + dx, p.y + dy);
                    q.in_bounds()
                        && (matches!(self.base_tile(q).terrain, Terrain::Road | Terrain::Bridge)
                            || self.is_bridge_tile(q)
                            || self.point_on_non_grid_road_surface(q))
                })
        {
            return Some(DriveSurface::Shoulder);
        }
        None
    }

    fn drive_surface(&self, p: Point, terrain: Terrain, kind: VehicleKind) -> Option<DriveSurface> {
        self.motor_surface(p, terrain, kind).or_else(|| {
            (kind == VehicleKind::Bicycle
                && matches!(
                    terrain,
                    Terrain::Pavement
                        | Terrain::Grass
                        | Terrain::Sand
                        | Terrain::Field
                        | Terrain::Forest
                ))
            .then_some(DriveSurface::CycleTrack)
        })
    }

    fn moving_footprint(&self, from: Point, to: Point, kind: VehicleKind) -> OrientedBox {
        // The visible heading follows the street on oblique roads,
        // even while cardinal inputs alternate from step to step.
        let hint = [f64::from(to.x - from.x), f64::from(to.y - from.y)];
        let [tx, tz] = match self.worldgen() {
            WorldSource::Region(region) => region.road_tangent_at(to, hint).unwrap_or(hint),
            WorldSource::Expedition(_) => hint,
        };
        OrientedBox {
            center: [f64::from(to.x), f64::from(to.y)],
            half_extents: kind.road_half_extents(),
            angle_rad: tz.atan2(tx),
        }
    }

    /// A commute can pause on any edge, even while looking for a bay.
    /// Keep the walk from the frontage to the street open to the next
    /// person. A manually controlled vehicle can still be backed out.
    pub(crate) fn commute_step_cost(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Option<u32> {
        let cost = self.drive_step_cost_at_ground(from, to, kind).ok()?;
        if let WorldSource::Region(region) = self.worldgen()
            && region.obstructs_entrance(
                self.moving_footprint(from, to, kind),
                self.pinned_legacy_building(),
            )
        {
            return None;
        }
        Some(cost)
    }

    fn vehicle_clearance_cost(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
        surface: DriveSurface,
    ) -> Result<u32, DriveStepResult> {
        let [length, width] = kind.road_half_extents();
        let x = f64::from(to.x);
        let z = f64::from(to.y);
        let obstacles = self.street_obstacles(to.chunk());
        let gap = obstacles.car_distance(x, z);
        if gap < width + 0.04 {
            return Err(DriveStepResult::BlockedObstacle);
        }
        if gap < length.hypot(width) + 0.05 {
            let body = self.moving_footprint(from, to, kind);
            if obstacles.overlaps_vehicle(body, 0.04) {
                return Err(DriveStepResult::BlockedObstacle);
            }
        }
        let buffer = if gap < width + 0.45 {
            6
        } else if gap < width + 0.95 {
            2
        } else {
            0
        };
        Ok(surface.cost() + buffer)
    }

    pub(crate) fn can_drive_vehicle_between_kind_at_ground(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Result<(), DriveStepResult> {
        self.drive_step_cost_at_ground(from, to, kind).map(|_| ())
    }

    pub(crate) fn drive_step_cost_at_ground(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Result<u32, DriveStepResult> {
        if !kind.is_player_drivable() {
            return Err(DriveStepResult::NotDriving);
        }
        if !crate::cardinal_neighbors(from, to) {
            return Err(DriveStepResult::InvalidDirection);
        }
        let to_tile = self.base_tile(to);
        if to_tile.terrain == Terrain::Floor
            || self.effective_building_id_at(to).is_some()
            || self.is_blocked_by_non_grid_building(to)
            || self.is_restricted_vehicle_zone(to)
        {
            return Err(DriveStepResult::BlockedSurface);
        }
        let surface = self
            .drive_surface(to, to_tile.terrain, kind)
            .ok_or(DriveStepResult::BlockedSurface)?;
        let cost = self.vehicle_clearance_cost(from, to, kind, surface)?;
        if !self.terrain_grade_allows_step(from, to) {
            return Err(DriveStepResult::BlockedSurface);
        }
        if self.is_raised_plaza_obstacle([to.x as f32, to.y as f32])
            || self.is_raised_plaza_obstacle([
                (from.x + to.x) as f32 * 0.5,
                (from.y + to.y) as f32 * 0.5,
            ])
        {
            return Err(DriveStepResult::BlockedSurface);
        }
        if self.floor_edge(from, to, 0).is_some() {
            return Err(DriveStepResult::BlockedSurface);
        }
        if !self.ground_is_walkable_without_stretcher(to) {
            return if self.parking.vehicle_at(to).is_some() || self.outdoor_fixture_blocks(to) {
                Err(DriveStepResult::BlockedObstacle)
            } else {
                Err(DriveStepResult::BlockedSurface)
            };
        }
        if self.bus_blocks_ground(to)
            || self.airport_link_blocks_ground(to)
            || self.airport_coach_blocks_ground(to)
            || self.stretcher_blocks_ground(to)
            || self.market_cart_blocks_ground(to)
            || self.grocery_handler_blocks_ground(to)
            || self.preserves_market_blocks_ground(to)
            || self.resident_at(StoreyPosition {
                point: to,
                level: 0,
            })
        {
            return Err(DriveStepResult::BlockedObstacle);
        }
        Ok(cost)
    }
}

/// A stop that can be approached, left on foot and driven away from.
/// A stop is never inferred merely from the ground on adjacent tiles.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CurbAccess {
    pub directions: u8,
    /// Park on this heading to keep the selected door clear.
    pub facing: u8,
    pub pedestrian_exit: Point,
    pub faces_footway: bool,
}

impl Sandbox {
    pub(crate) fn road_link_open(&self, a: Point, b: Point, kind: VehicleKind) -> bool {
        self.can_drive_vehicle_between_kind_at_ground(a, b, kind)
            .is_ok()
            && self
                .can_drive_vehicle_between_kind_at_ground(b, a, kind)
                .is_ok()
    }

    /// A parked bike occupies one walking cell. Its four neighbours can
    /// currently reach one another through that cell. Keep those connections
    /// around the bike instead of cutting a one-tile passage in two.
    fn bike_leaves_passage(&self, center: Point) -> bool {
        let ring = [
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ]
        .map(|(dx, dy)| Point::new(center.x + dx, center.y + dy));
        let mut required = 0u8;
        for i in (0..8).step_by(2) {
            if self.ground_step_between(center, ring[i]) {
                required |= 1 << i;
            }
        }
        if required.count_ones() < 2 {
            return true;
        }
        let start = required.trailing_zeros() as usize;
        let mut connected = 1 << start;
        for stride in [1usize, 7] {
            let mut prev = start;
            for _ in 1..8 {
                let next = (prev + stride) % 8;
                if connected & (1 << next) != 0
                    || !self.ground_step_between(ring[prev], ring[next])
                    || !self.ground_step_between(ring[next], ring[prev])
                {
                    break;
                }
                connected |= 1 << next;
                if connected & required == required {
                    return true;
                }
                prev = next;
            }
        }
        false
    }

    /// Commit a stop only if the same footprint and exit are available
    /// to the next pedestrian after the vehicle becomes an obstacle.
    pub(crate) fn parking_exit(
        &self,
        at: Point,
        kind: VehicleKind,
        facing: u8,
        marked: bool,
    ) -> Option<Point> {
        self.parking_exit_for(at, kind, facing, marked, None)
    }

    pub(crate) fn parking_exit_for(
        &self,
        at: Point,
        kind: VehicleKind,
        facing: u8,
        marked: bool,
        driver: Option<crate::agents::AgentId>,
    ) -> Option<Point> {
        if !kind.is_player_drivable() || self.parking.vehicle_at(at).is_some() {
            return None;
        }
        let (center, forward) = self.curb_frame(at, kind, facing, marked);
        let body = OrientedBox {
            center,
            half_extents: kind.road_half_extents(),
            angle_rad: forward[1].atan2(forward[0]),
        };
        let street = self.street_obstacles(at.chunk());
        if street.blocks_crossing(body, 0.3) || street.obstructs_stop(body) {
            return None;
        }
        if let WorldSource::Region(region) = self.worldgen()
            && (region
                .rail_space_reserved(center, body.half_extents[0].hypot(body.half_extents[1]))
                || region.obstructs_entrance(body, self.pinned_legacy_building()))
        {
            return None;
        }
        if kind == VehicleKind::Bicycle && !self.bike_leaves_passage(at) {
            return None;
        }
        let crossing = driver.map_or(doors::Crossing::Survey, doors::Crossing::Alight);
        self.door_passage(at, kind, center, forward, crossing)
    }

    /// The last driving edge fixes the parked body unless a marked bay
    /// supplies its own heading. The pedestrian side must match the one
    /// that was checked when planning the walk from the stop.
    pub(crate) fn arrival_exit(&self, from: Point, at: Point, kind: VehicleKind) -> Option<Point> {
        let bay = self.parking.index().bay_at(at, kind);
        let facing = bay.and_then(|id| self.parking.bays.get(&id)).map_or_else(
            || crate::forward_to_facing([at.x - from.x, at.y - from.y]),
            |b| b.facing,
        );
        self.parking_exit(at, kind, facing, bay.is_some())
    }

    /// Return a feasible pedestrian exit and the heading which serves it.
    pub fn curb_access(&self, at: Point, kind: VehicleKind) -> Option<CurbAccess> {
        if !kind.is_player_drivable()
            || !self.is_motor_drivable_surface_for_route(at, kind)
            || self.is_bridge_tile(at)
            || self.base_tile(at).terrain == Terrain::Bridge
        {
            return None;
        }
        let bay = self.parking.index().bay_at(at, kind);
        let mut directions = 0;
        let mut preferred = None;
        for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Point::new(at.x + dx, at.y + dz);
            if !self.road_link_open(at, next, kind) {
                continue;
            }
            let facing = bay
                .and_then(|id| self.parking.bays.get(&id))
                .map_or_else(|| crate::forward_to_facing([dx, dz]), |b| b.facing);
            let Some(exit) = self.parking_exit(at, kind, facing, bay.is_some()) else {
                continue;
            };
            directions += 1;
            let option = (!self.paved_footway(exit), exit, facing);
            if preferred.is_none_or(|prev| option < prev) {
                preferred = Some(option);
            }
        }
        preferred.map(|(unmarked, pedestrian_exit, facing)| CurbAccess {
            directions,
            facing,
            pedestrian_exit,
            faces_footway: !unmarked,
        })
    }
}
