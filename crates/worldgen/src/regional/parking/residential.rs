use super::{ParkingBay, ParkingUse, at};
use crate::Point;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ResidentialDriveFinish {
    Concrete,
    Aggregate,
}

/// A six-metre private yard pad and an aligned two-metre public sidewalk crossing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResidentialDrive {
    pub bay: ParkingBay,
    pub finish: ResidentialDriveFinish,
}

impl ResidentialDrive {
    pub(in crate::regional) fn new(
        seed: u64,
        address: Point,
        center: Point,
        forward: [i32; 2],
        stable_address: Point,
        roll: u64,
    ) -> Self {
        // The old, undisturbed plot address controls the parked vehicle even
        // when the legal driveway has to move to the other side of the walk.
        let mut bay = ParkingBay::new(
            seed,
            address,
            stable_address,
            forward,
            ParkingUse::Residential,
            false,
        );
        bay.center = center;
        let finish = if (roll >> 25) % 100 < 48 {
            ResidentialDriveFinish::Aggregate
        } else {
            ResidentialDriveFinish::Concrete
        };
        Self { bay, finish }
    }

    pub fn local(self, point: Point) -> (i32, i32) {
        let [x, y] = self.bay.forward;
        let dx = point.x - self.bay.center.x;
        let dy = point.y - self.bay.center.y;
        (dx * y - dy * x, dx * x + dy * y)
    }

    pub fn cells(self) -> impl Iterator<Item = Point> {
        (-5..=2).flat_map(move |depth| {
            (-1..=1).map(move |side| at(self.bay.center, self.bay.forward, side, depth))
        })
    }

    pub(in crate::regional) fn on_pad(self, point: Point) -> bool {
        let (side, depth) = self.local(point);
        side.abs() <= 1 && (-3..=2).contains(&depth)
    }
}
