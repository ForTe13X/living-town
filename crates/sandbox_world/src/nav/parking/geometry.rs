//! Merge the pre-discovery street with saved parking. The same oriented
//! footprints drive tile costs, the clearance field, and crowd placement.
use super::{ParkedVehicle, ParkingIndex, VehicleKind};
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point,
    regional::{RegionalWorld, nav_topology::StaticObstacle2D, streets::PlannedCar},
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct ParkedPose {
    pub center: [f64; 2],
    pub angle_rad: f64,
    curb_id: Option<u64>,
}

impl VehicleKind {
    /// Resolve both a proposed stop and its eventual ledger record in the
    /// same coordinate frame as the painted bay or the local road tangent.
    pub(crate) fn parked_pose(
        self,
        region: &RegionalWorld,
        pinned: Option<Point>,
        cell: Point,
        facing: u8,
        marked: bool,
    ) -> ParkedPose {
        if self == Self::Car
            && marked
            && let Some(slot) = region
                .street_plan(cell.chunk(), pinned)
                .cars
                .iter()
                .find(|slot| slot.cell == cell)
        {
            return ParkedPose {
                center: slot.center,
                angle_rad: slot.angle_rad,
                curb_id: slot.curb_id,
            };
        }
        let hint = crate::actions::facing_to_forward(facing).map(f64::from);
        let [x, z] = region.road_tangent_at(cell, hint).unwrap_or(hint);
        ParkedPose {
            center: [f64::from(cell.x), f64::from(cell.y)],
            angle_rad: z.atan2(x),
            curb_id: None,
        }
    }
}

impl ParkedVehicle {
    pub fn street_pose(&self, region: &RegionalWorld, pinned: Option<Point>) -> PlannedCar {
        let cell = self.parked_at;
        let look = self.car_appearance();
        let pose = self
            .kind
            .parked_pose(region, pinned, cell, self.facing, self.bay_id.is_some());
        PlannedCar {
            cell,
            center: pose.center,
            angle_rad: pose.angle_rad,
            body: look.body,
            paint: look.paint,
            curb_id: pose.curb_id,
        }
    }
}
impl ParkingIndex {
    /// Include cars owned across chunk edges. A known empty space never
    /// falls back to pre-discovery stock. Include moved vehicles off-bay.
    pub fn car_obstacles(
        &self,
        region: &RegionalWorld,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> Vec<StaticObstacle2D> {
        let mut out = Vec::new();
        let origin = coord.origin();
        // A camper centred just inside this chunk can project another
        // four metres into the next one, crossing a parked bumper.
        let reach = 4.5;
        let mut emit = |car: PlannedCar| {
            let obs = car.obstacle();
            if obs.overlaps_aabb(
                f64::from(origin.x) - reach,
                f64::from(origin.y) - reach,
                f64::from(origin.x + CHUNK_SIZE) + reach,
                f64::from(origin.y + CHUNK_SIZE) + reach,
            ) {
                out.push(obs);
            }
        };
        for dy in -1..=1 {
            for dx in -1..=1 {
                let owner = ChunkCoord::new(coord.x + dx, coord.y + dy);
                let plan = region.street_plan(owner, pinned);
                for &car in &plan.cars {
                    if self.bay_at(car.cell, VehicleKind::Car).is_none()
                        && self.parked_at(car.cell).next().is_none()
                    {
                        emit(car);
                    }
                }
                for car in self
                    .parked_in_chunk(owner)
                    .filter(|v| v.kind == VehicleKind::Car)
                {
                    emit(car.street_pose(region, pinned));
                }
            }
        }
        out.sort_unstable_by_key(|o| o.id);
        out
    }
}
