//! Continuous poses for the original stock in both marked lots and curved streets.
use super::super::nav_topology::{StaticObstacle2D, StaticObstacleKind, StaticObstacleShape2D};
use super::super::{CurbCarSlot2D, ParkedBody, ParkingBay};
use crate::Point;

impl ParkedBody {
    /// Stable indices shared by the regional parking sampler and model catalogues.
    pub const MODELS: [Self; 4] = [Self::Sedan, Self::CargoVan, Self::Wagon, Self::Compact];

    pub const fn model_index(self) -> usize {
        match self {
            Self::Sedan => 0,
            Self::CargoVan => 1,
            Self::Wagon => 2,
            Self::Compact => 3,
        }
    }
}

/// One occupied space. The angle is measured from +X towards +Z in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedCar {
    pub cell: Point,
    pub center: [f64; 2],
    pub angle_rad: f64,
    pub body: ParkedBody,
    pub paint: u8,
    pub curb_id: Option<u64>,
}

impl PlannedCar {
    pub(super) fn at_bay(bay: &ParkingBay) -> Option<Self> {
        let car = bay.vehicle?;
        let [x, z] = bay.forward.map(f64::from);
        let lateral = f64::from(car.offset_cm) * 0.01;
        Some(Self {
            cell: bay.center,
            center: [
                f64::from(bay.center.x) + z * lateral,
                f64::from(bay.center.y) - x * lateral,
            ],
            angle_rad: if car.reversed {
                (-z).atan2(-x)
            } else {
                z.atan2(x)
            },
            body: car.body,
            paint: car.paint,
            curb_id: None,
        })
    }

    /// Stable cardinal heading for tile-based controls and save files.
    pub fn facing(self) -> u8 {
        let (z, x) = self.angle_rad.sin_cos();
        if x.abs() >= z.abs() {
            if x >= 0. { 1 } else { 3 }
        } else if z >= 0. {
            2
        } else {
            0
        }
    }

    pub fn obstacle(self) -> StaticObstacle2D {
        Self::obstacle_at(self.cell, self.center, self.angle_rad)
    }

    pub const fn obstacle_id(cell: Point) -> u64 {
        ((cell.x as u32 as u64) << 32) | (cell.y as u32 as u64)
    }

    pub fn obstacle_at(cell: Point, center: [f64; 2], angle_rad: f64) -> StaticObstacle2D {
        // Tile ownership also identifies moved cars. Original curb IDs do
        // not cover painted bays and may repeat in different settlements.
        StaticObstacle2D {
            id: Self::obstacle_id(cell),
            kind: StaticObstacleKind::CurbCarObb,
            shape: StaticObstacleShape2D::Obb {
                center,
                half_extents: [2.30, 1.00],
                angle_rad,
            },
            door_world: None,
            approach_world: None,
        }
    }
}

impl From<CurbCarSlot2D> for PlannedCar {
    fn from(slot: CurbCarSlot2D) -> Self {
        Self {
            cell: slot.cell,
            center: slot.center,
            angle_rad: slot.angle_rad,
            body: ParkedBody::MODELS[usize::from(slot.model_variant) % 4],
            paint: slot.paint_idx % 6,
            curb_id: Some(slot.id),
        }
    }
}
