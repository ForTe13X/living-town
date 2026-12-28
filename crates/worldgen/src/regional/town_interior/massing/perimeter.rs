//! Decompose the exterior ring into disjoint runs, including the two
//! returns of a recessed yard. A run's outward normal uses the same side
//! numbering as the parcel and its door apertures.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WallRun {
    pub side: u8,
    pub bounds: FloorRect,
}

impl WallRun {
    pub fn axis(self) -> usize {
        usize::from(self.side) / 2
    }
    pub fn face(self) -> i32 {
        self.bounds.boundary(
            self.axis(),
            if self.side.is_multiple_of(2) { 1 } else { -1 },
        )
    }

    /// Full dressed length along the outside edge. The structural wall
    /// pieces stop short of one another at a convex corner and run past
    /// the inside of a re-entrant corner. A façade must meet both exactly.
    pub fn facade_span(self, plate: FloorPlate) -> Aperture {
        let t = 1 - self.axis();
        let mut r = self.bounds;
        let (rear, sign) = plate.rear();
        if t == rear {
            r.set_boundary(t, sign, r.boundary(t, sign) + sign * OUTER_WALL_MM);
            if self.on_outer_face(plate) {
                r.set_boundary(t, -sign, r.boundary(t, -sign) - sign * OUTER_WALL_MM);
            }
        } else if !self.on_outer_face(plate)
            && let Some(court) = plate.court()
        {
            r = court;
        }
        Aperture {
            lo: r.min[t],
            hi: r.max[t],
        }
    }

    pub fn on_outer_face(self, plate: FloorPlate) -> bool {
        let bounds = plate.bounds();
        self.face()
            == bounds.boundary(
                self.axis(),
                if self.side.is_multiple_of(2) { 1 } else { -1 },
            )
    }
}

impl FloorPlate {
    pub fn walls(self) -> Vec<WallRun> {
        const T: i32 = OUTER_WALL_MM;
        let m = self.street_frame(self.main);
        let [x, z] = m.min;
        let [right, back] = m.max;
        let [a, b] = self.wings.map(|s| s.map(|w| self.street_frame(w)));
        let mut runs = Vec::with_capacity(8);
        let mut emit = |normal: Local, min, max| {
            let side = match rotate(normal, 4 - front_turns(self.front_side)) {
                [1, 0] => 0,
                [-1, 0] => 1,
                [0, 1] => 2,
                _ => 3,
            };
            runs.push(WallRun {
                side,
                bounds: Self::from_street(self.front_side, FloorRect { min, max }),
            });
        };
        emit([0, -1], [x, z], [right, z + T]);
        emit(
            [-1, 0],
            [x, z + T],
            [x + T, a.map_or(back, |r| r.max[1]) - T],
        );
        emit(
            [1, 0],
            [right - T, z + T],
            [right, b.map_or(back, |r| r.max[1]) - T],
        );
        emit(
            [0, 1],
            [a.map_or(x, |r| r.max[0] - T), back - T],
            [b.map_or(right, |r| r.min[0] + T), back],
        );
        if let Some(w) = a {
            let [u, v] = w.max;
            emit([1, 0], [u - T, back], [u, v - T]);
            emit([0, 1], [x, v - T], [u, v]);
        }
        if let Some(w) = b {
            let (u, v) = (w.min[0], w.max[1]);
            emit([-1, 0], [u, back], [u + T, v - T]);
            emit([0, 1], [u, v - T], [right, v]);
        }
        runs
    }
}
