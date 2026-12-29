//! The ground outside a rotated door. Every landing, tread and sloping
//! path has one top plane, shared by the renderer and contact queries.
//! Coordinates stay in f64 until a client subtracts its local origin.

mod platform;
mod survey;
#[cfg(test)]
mod tests;

use super::{RegionalWorld, StreetSurface};
use crate::{
    CHUNK_SIZE, ChunkCoord, OrientedBox, Point,
    regional::{NonGridBuilding, ParcelUse},
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkFinish {
    Landing,
    Tread,
    Path,
}

#[derive(Debug, Clone, Copy)]
pub struct WalkCourse {
    /// Midpoint of the edge nearest the entrance.
    pub start: [f64; 2],
    /// Unit vector pointing down the flight.
    pub direction: [f64; 2],
    pub width_m: f64,
    pub run_m: f64,
    pub top_y: [f32; 2],
    pub underside_y: f32,
    pub finish: WalkFinish,
}

impl WalkCourse {
    /// Metres across the course and down it, both relative to the near edge.
    pub fn point(&self, across: f64, run: f64) -> [f64; 2] {
        let [x, z] = self.direction;
        [
            self.start[0] + z * across + x * run,
            self.start[1] - x * across + z * run,
        ]
    }

    pub fn footprint(&self) -> OrientedBox {
        OrientedBox {
            center: self.point(0., self.run_m * 0.5),
            half_extents: [self.width_m * 0.5, self.run_m * 0.5],
            angle_rad: (-self.direction[0]).atan2(self.direction[1]),
        }
    }

    #[inline]
    pub fn height(&self, x: f64, z: f64) -> Option<f32> {
        let [dx, dz] = [x - self.start[0], z - self.start[1]];
        let [nx, nz] = self.direction;
        let along = dx * nx + dz * nz;
        // Both courses include a shared edge. The higher one owns the nosing.
        if along < -1e-7
            || along > self.run_m + 1e-7
            || (dx * nz - dz * nx).abs() > self.width_m * 0.5 + 1e-7
        {
            return None;
        }
        Some(self.top_y[0] + (self.top_y[1] - self.top_y[0]) * (along / self.run_m) as f32)
    }
}

#[derive(Debug, Default)]
pub struct FrontWalk {
    /// Stable owner emits the shared foundation once for adjacent doors.
    pub owner: u64,
    courses: Vec<WalkCourse>,
    bounds: [[f64; 2]; 2],
}

// All courses must be in the neighbourhood of the exterior approach,
// even when a large courtyard shell belongs to a different chunk.
const REACH: i32 = 6;

impl FrontWalk {
    /// Trunks and planting pits must leave room for more than a
    /// pedestrian's centre point on a return flight.
    pub(in crate::regional) fn reaches(&self, p: Point, radius: f64) -> bool {
        let [x, z] = [f64::from(p.x), f64::from(p.y)];
        self.courses.iter().any(|c| {
            let [nx, nz] = c.direction;
            let (dx, dz) = (x - c.start[0], z - c.start[1]);
            let along = dx * nx + dz * nz;
            let end = along - along.clamp(0., c.run_m);
            let edge = ((dx * nz - dz * nx).abs() - c.width_m * 0.5).max(0.);
            end * end + edge * edge <= radius * radius
        })
    }

    pub fn courses(&self) -> &[WalkCourse] {
        &self.courses
    }

    fn fitted(owner: u64, courses: Vec<WalkCourse>) -> Self {
        let mut bounds = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for c in &courses {
            for side in [-0.5, 0.5] {
                for r in [0., c.run_m] {
                    let p = c.point(side * c.width_m, r);
                    for (i, v) in p.into_iter().enumerate() {
                        bounds[0][i] = bounds[0][i].min(v);
                        bounds[1][i] = bounds[1][i].max(v);
                    }
                }
            }
        }
        Self {
            owner,
            courses,
            bounds,
        }
    }

    #[inline]
    pub fn height(&self, x: f64, z: f64) -> Option<f32> {
        let [lo, hi] = self.bounds;
        if x < lo[0] - 1e-7 || x > hi[0] + 1e-7 || z < lo[1] - 1e-7 || z > hi[1] + 1e-7 {
            return None;
        }
        self.courses
            .iter()
            .filter_map(|c| c.height(x, z))
            .reduce(f32::max)
    }
}

impl RegionalWorld {
    pub fn front_walk(&self, b: &NonGridBuilding, pinned: Option<Point>) -> Arc<FrontWalk> {
        if !self.features().non_grid_towns
            || b.use_kind == ParcelUse::PocketPark
            || pinned.is_some_and(|id| self.non_grid_building_overlaps_legacy(b, id))
        {
            return Arc::default();
        }
        let neighbours = self.non_grid_towns.common_entry(b.approach_world);
        let present = |id: &u64| {
            pinned.is_none_or(|key| {
                self.non_grid_towns
                    .building_by_id(*id)
                    .is_some_and(|lot| !self.non_grid_building_overlaps_legacy(&lot, key))
            })
        };
        let owner = neighbours
            .iter()
            .copied()
            .filter(present)
            .min()
            .unwrap_or(b.id);
        self.ground_cache.walks.get_or_init((owner, pinned), || {
            if neighbours.is_empty() {
                return Arc::new(survey::fit(self, std::slice::from_ref(b), pinned));
            }
            let mut doors: Vec<_> = neighbours
                .iter()
                .copied()
                .filter(present)
                .filter_map(|id| self.non_grid_towns.building_by_id(id))
                .collect();
            doors.sort_unstable_by_key(|d| d.id);
            Arc::new(survey::fit(self, &doors, pinned))
        })
    }

    pub(in crate::regional) fn walks_touching(
        &self,
        coord: ChunkCoord,
        pinned: Option<Point>,
    ) -> Vec<Arc<FrontWalk>> {
        if !self.features().non_grid_towns {
            return Vec::new();
        }
        let o = coord.origin();
        let centre = Point::new(o.x + CHUNK_SIZE / 2, o.y + CHUNK_SIZE / 2);
        let lower = [f64::from(o.x) - 0.5, f64::from(o.y) - 0.5];
        let upper = lower.map(|v| v + f64::from(CHUNK_SIZE));
        self.walks_within(centre, CHUNK_SIZE / 2, lower, upper, pinned)
    }

    /// A point sample must not need an entire neighbourhood's fitted
    /// terrain. Keep exactly the chunk query's owner and overlap tests.
    pub(in crate::regional) fn walk_touches_tile(
        &self,
        point: Point,
        pinned: Option<Point>,
    ) -> bool {
        let center = [f64::from(point.x), f64::from(point.y)];
        self.walks_within(
            point,
            0,
            center.map(|v| v - 0.5),
            center.map(|v| v + 0.5),
            pinned,
        )
        .iter()
        .any(|walk| walk.reaches(point, 0.5))
    }

    fn walks_within(
        &self,
        centre: Point,
        radius: i32,
        lower: [f64; 2],
        upper: [f64; 2],
        pinned: Option<Point>,
    ) -> Vec<Arc<FrontWalk>> {
        let mut out = Vec::new();
        self.non_grid_towns
            .for_each_building_near(centre, radius + REACH + 2, |b| {
                let intersects = |lo: [f64; 2], hi: [f64; 2]| {
                    (0..2).all(|i| lo[i] <= upper[i] && hi[i] >= lower[i])
                };
                let a = [b.approach_world.x, b.approach_world.y].map(f64::from);
                if b.use_kind == ParcelUse::PocketPark
                    || !intersects(
                        a.map(|v| v - f64::from(REACH)),
                        a.map(|v| v + f64::from(REACH)),
                    )
                {
                    return;
                }
                let plan = self.front_walk(b, pinned);
                if plan.owner == b.id
                    && !plan.courses.is_empty()
                    && intersects(plan.bounds[0], plan.bounds[1])
                {
                    out.push(plan);
                }
            });
        out
    }
}
