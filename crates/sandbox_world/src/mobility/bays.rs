//! Legacy survey vehicles share ordinary occupancy and door clearance.
//! Modern town cars are discovered directly from the generated street.
use super::{Point, Sandbox, Terrain, VehicleKind, WorldSource};
use crate::{forward_to_facing, nav::ParkedVehicle};
use worldgen::{ChunkCoord, Feature};

impl Sandbox {
    pub(crate) fn survey_road_vehicle(&mut self, kind: VehicleKind) -> Option<ParkedVehicle> {
        let origin = self.player();
        if let Some(v) = self
            .parking
            .vehicles
            .values()
            .filter(|v| v.kind == kind && v.owner_household.is_none() && v.in_use_by.is_none())
            .filter(|v| self.vehicle_entrance(**v).is_some())
            .min_by_key(|v| {
                (
                    v.parked_at.x.abs_diff(origin.x) + v.parked_at.y.abs_diff(origin.y),
                    v.id,
                )
            })
        {
            return Some(*v);
        }
        let (cell, facing) = self.survey_bay(kind)?;
        let bay = self
            .parking
            .index()
            .bay_at(cell, kind)
            .unwrap_or_else(|| self.parking.register_bay(cell, facing, kind));
        let id = self.parking.spawn_vehicle(kind, None, Some(bay), cell);
        self.parking.vehicles.get(&id).copied()
    }

    fn survey_bay(&self, kind: VehicleKind) -> Option<(Point, u8)> {
        let origin = self.player();
        if let WorldSource::Region(region) = self.worldgen() {
            if kind == VehicleKind::Rv {
                // A generated pitch already has an orientation and a door
                // side. Never turn a vacated pitch into another camper.
                return region
                    .rv_sites()
                    .iter()
                    .map(|s| (s.center, forward_to_facing(s.forward)))
                    .find(|&(at, facing)| {
                        !self.parking.index().any_bay_at(at)
                            && self.parking_exit(at, kind, facing, true).is_some()
                    });
            }
            let center_chunk = origin.chunk();
            let mut bays: Vec<(u32, Point, u8)> = (-2..=2)
                .flat_map(|dy| {
                    (-2..=2)
                        .map(move |dx| ChunkCoord::new(center_chunk.x + dx, center_chunk.y + dy))
                })
                .flat_map(|coord| {
                    region
                        .street_plan(coord, self.pinned_legacy_building())
                        .bays
                        .clone()
                })
                .filter(|bay| bay.vehicle.is_none())
                .map(|bay| {
                    let dist = bay.center.x.abs_diff(origin.x) + bay.center.y.abs_diff(origin.y);
                    (dist, bay.center, forward_to_facing(bay.forward))
                })
                .collect();
            bays.sort_unstable_by_key(|&(dist, pt, _)| (dist, pt));
            for (_, center, facing) in bays {
                if self.open_bay(center, facing, kind) {
                    return Some((center, facing));
                }
            }
        }

        // The expedition has no painted bays. Search outwards from the
        // observer. A blocked road never becomes a fallback spawn.
        for surface in [Terrain::Road, Terrain::Pavement] {
            for r in 0..=64_i32 {
                for dy in -r..=r {
                    let step = if dy.abs() == r { 1 } else { (2 * r) as usize };
                    for dx in (-r..=r).step_by(step) {
                        let p = Point::new(origin.x + dx, origin.y + dy);
                        if !p.in_bounds() || self.base_tile(p).terrain != surface {
                            continue;
                        }
                        let facing = self.road_facing_at(p);
                        if self.open_bay(p, facing, kind) {
                            return Some((p, facing));
                        }
                    }
                }
            }
        }
        None
    }

    fn road_facing_at(&self, center: Point) -> u8 {
        // Probe beyond the road half width. Staggered or intersecting
        // centre lines break ties east-first for historical surveys.
        let score = |dx: i32, dy: i32| {
            [-3, -2, 2, 3]
                .into_iter()
                .filter(|n| {
                    self.base_tile(Point::new(center.x + dx * n, center.y + dy * n))
                        .terrain
                        == Terrain::Road
                })
                .count()
        };
        u8::from(score(1, 0) >= score(0, 1))
    }

    fn open_bay(&self, center: Point, facing: u8, kind: VehicleKind) -> bool {
        if !matches!(
            self.base_tile(center).terrain,
            Terrain::Road | Terrain::Pavement
        ) || self.parking.index().any_bay_at(center)
            || self.parking_exit(center, kind, facing, true).is_none()
        {
            return false;
        }
        let half = kind.road_half_extents()[0].round() as i32;
        for along in -half..=half {
            for across in -2..=2 {
                let (dx, dy) = if facing % 2 == 1 {
                    (along, across)
                } else {
                    (across, along)
                };
                let p = Point::new(center.x + dx, center.y + dy);
                if !p.in_bounds() {
                    return false;
                }
                let tile = self.base_tile(p);
                if matches!(
                    tile.terrain,
                    Terrain::Floor | Terrain::Water | Terrain::Rock | Terrain::Forest
                ) {
                    return false;
                }
                if matches!(
                    tile.feature,
                    Some(
                        Feature::Wall
                            | Feature::Door
                            | Feature::ParkedVehicle
                            | Feature::Supply
                            | Feature::Relay
                    )
                ) {
                    return false;
                }
                if !self.ground_is_walkable_without_stretcher(p) {
                    return false;
                }
                if let WorldSource::Region(region) = self.worldgen()
                    && (region.building_id_at(p).is_some()
                        || region.utility_at(p).is_some_and(|u| u.kind.blocks_ground()))
                {
                    return false;
                }
            }
        }
        true
    }
}
