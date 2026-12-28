//! Materialise a neighborhood from the shared regional plan. Streaming can
//! visit a block repeatedly. Only first discovery may create a vehicle.
use crate::{
    Sandbox, WorldSource, forward_to_facing,
    nav::{ParkingLedger, VehicleKind},
};
#[cfg(test)]
mod tests;
use worldgen::{ChunkCoord, regional::streets::StreetPlan};

impl Sandbox {
    /// Locate a real parked car in a new regional world. Use its public
    /// entrance and the same discovery and boarding path as ordinary play.
    pub(crate) fn approach_street_car(&mut self) -> Option<Point> {
        let anchor = self.player();
        let home = anchor.chunk();
        for radius in 0..=4i32 {
            let mut choices = Vec::new();
            let WorldSource::Region(region) = self.worldgen() else {
                return None;
            };
            let pin = self.pinned_legacy_building();
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let plan = region.street_plan(ChunkCoord::new(home.x + dx, home.y + dz), pin);
                    for &car in &plan.cars {
                        let p = car.cell;
                        let distance = p.x.abs_diff(anchor.x) + p.y.abs_diff(anchor.y);
                        choices.push((distance, car));
                    }
                }
            }
            choices.sort_unstable_by_key(|(d, c)| (*d, c.cell));
            for (_, car) in choices {
                let pt = car.cell;
                if !self.is_motor_drivable_surface_for_route(pt, VehicleKind::Car) {
                    continue;
                }
                self.parking
                    .discover_curb(pt, car.facing(), VehicleKind::Car, Some(car.into()));
                let Some(parked) = self
                    .parking
                    .vehicle_at(pt)
                    .copied()
                    .filter(|v| v.kind == VehicleKind::Car)
                else {
                    continue;
                };
                if let Some(entrance) = self.vehicle_entrance(parked)
                    && self.move_near_outdoor(entrance, 0)
                {
                    self.discover_street_parking();
                    return Some(pt);
                }
            }
        }
        None
    }

    pub fn street_parking_current(&self) -> bool {
        self.last_parking_visit == Some((self.player.chunk(), self.pinned_legacy_building))
    }

    /// Called by both the headless boarding action and the streaming client.
    /// The transient cursor belongs to this simulation, so a load in the
    /// same player chunk still observes the restored ledger.
    pub fn discover_street_parking(&mut self) {
        if self.street_parking_current() {
            return;
        }
        let center = self.player.chunk();
        let pin = self.pinned_legacy_building;
        self.last_parking_visit = Some((center, pin));
        let WorldSource::Region(region) = self.generator.as_ref() else {
            return;
        };
        for dy in -1..=1 {
            for dx in -1..=1 {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                self.parking.discover_plan(&region.street_plan(coord, pin));
            }
        }
    }
}

impl ParkingLedger {
    fn discover_plan(&mut self, plan: &StreetPlan) {
        for &car in &plan.cars {
            self.discover_curb(car.cell, car.facing(), VehicleKind::Car, Some(car.into()));
        }
        for site in &plan.rv_sites {
            self.discover_curb(
                site.center,
                forward_to_facing(site.forward),
                VehicleKind::Rv,
                None,
            );
        }
    }
}

use crate::nav::{BoundedLru, ParkingIndex};
use std::sync::Arc;
use worldgen::{
    OrientedBox, Point,
    regional::nav_topology::{CrosswalkZone2D, StaticObstacle2D, StaticObstacleShape2D},
};

/// Immutable for the duration of a simulation step, including parallel workers.
#[derive(Default)]
pub struct StreetObstacles {
    crossings: Vec<CrosswalkZone2D>,
    cars: Vec<StaticObstacle2D>,
}

impl StreetObstacles {
    pub fn blocks_crossing(&self, body: OrientedBox, pad: f64) -> bool {
        self.crossings
            .iter()
            .any(|cw| cw.overlaps_vehicle(body, pad))
    }

    pub fn car_distance(&self, x: f64, z: f64) -> f64 {
        self.cars
            .iter()
            .map(|c| c.signed_distance(x, z))
            .fold(f64::INFINITY, f64::min)
    }

    pub fn overlaps_vehicle(&self, body: OrientedBox, pad: f64) -> bool {
        self.cars.iter().any(|c| match c.shape {
            StaticObstacleShape2D::Obb {
                center,
                half_extents,
                angle_rad,
            } => worldgen::obb_overlaps_sat(
                body,
                OrientedBox {
                    center,
                    half_extents,
                    angle_rad,
                },
                pad,
            ),
            StaticObstacleShape2D::Circle { center, radius_m } => {
                StaticObstacle2D {
                    shape: StaticObstacleShape2D::Obb {
                        center: body.center,
                        half_extents: body.half_extents,
                        angle_rad: body.angle_rad,
                    },
                    ..*c
                }
                .signed_distance(center[0], center[1])
                    <= pad + radius_m
            }
        })
    }

    pub fn car_contains(&self, x: f64, z: f64, padding: f64) -> bool {
        self.cars
            .iter()
            .any(|car| car.contains_padded(x, z, padding))
    }

    /// A door path can cross its own car body. Other parked vehicles
    /// still block that path, including cars originating in the next chunk.
    pub(crate) fn another_vehicle_blocks(&self, point: Point, own: Point) -> bool {
        let id = worldgen::regional::streets::PlannedCar::obstacle_id(own);
        self.cars.iter().any(|car| {
            car.id != id && car.contains_padded(f64::from(point.x), f64::from(point.y), 0.12)
        })
    }

    pub(super) fn blocks_agent(&self, pt: Point) -> bool {
        self.car_contains(f64::from(pt.x) + 0.5, f64::from(pt.y) + 0.5, 0.20)
    }

    pub(super) fn crosses(&self, pt: Point) -> bool {
        self.crossings
            .iter()
            .any(|cw| cw.contains(f64::from(pt.x) + 0.5, f64::from(pt.y) + 0.5, 0.5))
    }
}

pub(super) struct StreetNavCache {
    parking: ParkingIndex,
    pinned: Option<Point>,
    entries: BoundedLru<ChunkCoord, Arc<StreetObstacles>>,
}

impl Default for StreetNavCache {
    fn default() -> Self {
        Self {
            parking: ParkingIndex::default(),
            pinned: None,
            entries: BoundedLru::new(512),
        }
    }
}

impl Sandbox {
    /// Regional crosswalks and the cars currently occupying the street.
    /// Cache hits do not build walls, terrain, furniture, or a distance field.
    pub fn street_obstacles(&self, coord: ChunkCoord) -> Arc<StreetObstacles> {
        let pinned = self.pinned_legacy_building();
        let index = self.parking.index();
        {
            let mut cache = self.street_nav_cache.lock();
            if pinned != cache.pinned {
                cache.entries.clear();
                cache.pinned = pinned;
            }
            let StreetNavCache {
                parking, entries, ..
            } = &mut *cache;
            parking.sync_cache(index, entries);
            if let Some(hit) = entries.get(&coord) {
                return Arc::clone(hit);
            }
        }
        let data = Arc::new(match self.worldgen() {
            WorldSource::Region(region) => StreetObstacles {
                crossings: region.street_plan(coord, pinned).crossings.clone(),
                cars: index.car_obstacles(region, coord, pinned),
            },
            WorldSource::Expedition(_) => StreetObstacles::default(),
        });
        self.street_nav_cache
            .lock()
            .entries
            .insert(coord, Arc::clone(&data));
        data
    }

    pub(super) fn is_crosswalk_point_uncached(&self, pt: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(_))
            && self.street_obstacles(pt.chunk()).crosses(pt)
    }

    pub(super) fn is_curb_car_point_uncached(&self, pt: Point) -> bool {
        matches!(self.worldgen(), WorldSource::Region(_))
            && self.street_obstacles(pt.chunk()).blocks_agent(pt)
    }

    /// Exact outdoor occupancy at the playable tile center, for both
    /// walking and driving. ORCA uses continuous agent positions instead.
    pub(crate) fn parked_vehicle_blocks(&self, pt: Point) -> bool {
        if self.parking.vehicle_at(pt).is_some() {
            return true;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if !self.parking.index().may_have_parked_neighbor(pt)
            && !(region.features().non_grid_towns && region.point_inside_non_grid_vehicle_lane(pt))
        {
            return false;
        }
        self.street_obstacles(pt.chunk())
            .car_contains(f64::from(pt.x), f64::from(pt.y), 0.12)
    }
}
