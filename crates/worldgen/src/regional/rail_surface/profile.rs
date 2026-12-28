//! A rail patch owns the top surfaces a pedestrian or tyre can actually
//! reach. Survey stations are indexed from the endpoints of a physical
//! segment. Adjacent chunks evaluate the same rows and clip only when
//! rendering. Keep vehicle support on the steel datum between the wheels.
use super::{RailSegment, alignment::*, plan::Railway};
use crate::{CHUNK_SIZE, ChunkCoord, Point, regional::RegionalWorld};
use std::sync::Arc;

#[cfg(test)]
#[path = "profile/tests.rs"]
mod tests;

const GAUGE_M: f64 = 1.435;
pub(super) const HEAD: f64 = 0.145;
const PITCH: f64 = 0.75;
const SHOULDER: f64 = 4.10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RailFinish {
    Ballast,
    Sleeper,
    RunningRail,
    Crossing,
    Transition,
    Platform,
    Stair,
    Path,
}

/// Ordered vertices are start-left, start-right, end-right, end-left.
/// Both sampling and rendering use the 0..2 diagonal.
#[derive(Clone, Copy, Debug)]
pub struct RailPlate {
    pub corners: [[f64; 3]; 4],
    pub depth_m: f32,
    pub finish: RailFinish,
}

impl RailPlate {
    pub(super) fn at(p: Xz, h: f64) -> [f64; 3] {
        [p[0], h, p[1]]
    }

    fn support(&self, p: Xz) -> Option<f64> {
        let [a, b, c, d] = self.corners;
        let sample = |b: [f64; 3], c: [f64; 3]| {
            let (bx, bz) = (b[0] - a[0], b[2] - a[2]);
            let (cx, cz) = (c[0] - a[0], c[2] - a[2]);
            let (x, z) = (p[0] - a[0], p[1] - a[2]);
            let det = bx * cz - bz * cx;
            if det.abs() < 1e-12 {
                return None;
            }
            let u = (x * cz - z * cx) / det;
            let v = (z * bx - x * bz) / det;
            (u >= -1e-8 && v >= -1e-8 && u + v <= 1. + 1e-8)
                .then_some(a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]))
        };
        sample(b, c).or_else(|| sample(c, d))
    }
}

#[derive(Default)]
pub struct RailPatch {
    plates: Vec<RailPlate>,
    cells: Vec<Vec<usize>>,
}

const CELLS: usize = 6;
const CELL: f64 = CHUNK_SIZE as f64 / CELLS as f64;

impl RailPatch {
    pub fn plates(&self) -> &[RailPlate] {
        &self.plates
    }

    fn index(coord: ChunkCoord, p: Xz) -> [usize; 2] {
        let min = at(coord.origin());
        std::array::from_fn(|i| (((p[i] - min[i] + 0.5) / CELL) as usize).min(CELLS - 1))
    }

    pub fn height(&self, x: f64, z: f64) -> Option<f32> {
        if self.plates.is_empty() {
            return None;
        }
        let [i, j] = Self::index(crate::regional::contact_chunk(x, z), [x, z]);
        self.cells[i + j * CELLS]
            .iter()
            .filter_map(|&n| self.plates[n].support([x, z]))
            .reduce(f64::max)
            .map(|h| h as f32)
    }

    pub(super) fn insert(
        &mut self,
        c: ChunkCoord,
        finish: RailFinish,
        depth_m: f32,
        corners: [[f64; 3]; 4],
    ) {
        let o = at(c.origin());
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for v in &corners {
            for i in 0..2 {
                lo[i] = lo[i].min(v[2 * i]);
                hi[i] = hi[i].max(v[2 * i]);
            }
        }
        if (0..2).any(|i| hi[i] < o[i] - 0.5 || lo[i] > o[i] + f64::from(CHUNK_SIZE) - 0.5) {
            return;
        }
        if self.cells.is_empty() {
            self.cells.resize_with(CELLS * CELLS, Vec::new);
        }
        let (a, b) = (Self::index(c, lo), Self::index(c, hi));
        for j in a[1]..=b[1] {
            for i in a[0]..=b[0] {
                self.cells[i + j * CELLS].push(self.plates.len());
            }
        }
        self.plates.push(RailPlate {
            corners,
            depth_m,
            finish,
        });
    }

    pub(in crate::regional) fn build(w: &RegionalWorld, c: ChunkCoord) -> Self {
        let mut out = Self::default();
        let Some(rail) = &w.surface_rail.fitted else {
            return out;
        };
        for seg in rail.in_chunk(c) {
            out.track(w, c, rail, seg);
        }
        let mid = at(c.origin()).map(|a| a + 0.5 * f64::from(CHUNK_SIZE - 1));
        for &access in &rail.accesses {
            let d = length(delta(at(access.station.id), mid));
            if d <= 48. {
                out.platform(w, c, access.station);
            }
            if d <= 22. + length(delta(at(access.station.id), at(access.street))) {
                out.walk(w, c, access);
            }
        }
        out
    }
}

pub(super) fn survey(w: &RegionalWorld, p: Xz) -> f64 {
    w.road_survey_y(p[0], p[1])
        .expect("rail grade after fitting")
}

impl RegionalWorld {
    pub fn rail_patch(&self, c: ChunkCoord) -> Arc<RailPatch> {
        self.ground_cache
            .rail
            .get_or_init(c, || Arc::new(RailPatch::build(self, c)))
    }

    /// The mean of both running rails under one bogie at station p.
    pub fn rail_head_y(&self, p: Xz) -> Option<f64> {
        self.road_survey_y(p[0], p[1]).map(|y| y + HEAD)
    }
}

fn normal(v: Xz) -> Xz {
    [-v[1], v[0]]
}

impl Railway {
    /// Adjacent curved panels end in the same section at a joint.
    /// At a switch each diverging route keeps its own gauge.
    fn section_normal(&self, p: Point, to: Point) -> Xz {
        let d = unit(delta(at(to), at(p)));
        let mut neighbors = self.segments_near(p).filter_map(|s| {
            if s.from == p && s.to != to {
                Some(s.to)
            } else if s.to == p && s.from != to {
                Some(s.from)
            } else {
                None
            }
        });
        if let Some(other) = neighbors.next()
            && neighbors.next().is_none()
        {
            let prev = unit(delta(at(p), at(other)));
            let v = normal(unit(add(prev, d, 1.)));
            let scale = dot(v, normal(d));
            if scale > 0.85 {
                return v.map(|a| a / scale);
            }
        }
        normal(d)
    }
}

#[derive(Clone, Copy)]
struct Row {
    center: Xz,
    normal: Xz,
    base: f64,
    cant: f64,
}

impl Row {
    fn new(w: &RegionalWorld, center: Xz, normal: Xz) -> Self {
        let base = survey(w, center);
        let h = |sign| survey(w, add(center, normal, sign));
        Self {
            center,
            normal,
            base,
            cant: (h(1.) - h(-1.)) * 0.5,
        }
    }
    fn at(self, u: f64, h: f64) -> [f64; 3] {
        RailPlate::at(
            add(self.center, self.normal, u),
            self.base + self.cant * u + h,
        )
    }

    fn crosses(self, w: &RegionalWorld) -> bool {
        [-1.5, 0., 1.5].into_iter().any(|u| {
            let p = grid(add(self.center, self.normal, u));
            !w.surface_rail.stations().iter().any(|s| s.contains(p, 1)) && w.road_beneath_rail(p)
        })
    }
}

impl RailPatch {
    fn track(&mut self, w: &RegionalWorld, c: ChunkCoord, rail: &Railway, s: RailSegment) {
        let start = at(s.from);
        let end = at(s.to);
        let delta_seg = delta(end, start);
        let len = length(delta_seg);
        let dir = unit(delta_seg);
        let across = normal(dir);
        let count = (len / PITCH).ceil() as i32;
        if count == 0 {
            return;
        }
        let pitch = len / f64::from(count);
        let center = at(c.origin()).map(|a| a + 0.5 * f64::from(CHUNK_SIZE - 1));
        // The diagonal of a half chunk plus the widest crossing wing.
        let reach = f64::from(CHUNK_SIZE) * std::f64::consts::FRAC_1_SQRT_2 + SHOULDER + 1.;
        let nearest = dot(delta(center, start), dir);
        let first = (((nearest - reach) / pitch).floor() as i32).max(0);
        let last = (((nearest + reach) / pitch).ceil() as i32).min(count);
        if last <= first {
            return;
        }
        let row = |i: i32| {
            if i == 0 {
                Row::new(w, start, rail.section_normal(s.from, s.to))
            } else if i == count {
                Row::new(w, end, rail.section_normal(s.to, s.from).map(|v| -v))
            } else {
                Row::new(w, add(start, dir, f64::from(i) * pitch), across)
            }
        };
        let mut a = row(first);
        let mut paved = a.crosses(w);
        for i in first..last {
            let b = row(i + 1);
            let next = b.crosses(w);
            let mut band = |finish, depth, u, v, h| {
                self.insert(
                    c,
                    finish,
                    depth,
                    [a.at(u, h), a.at(v, h), b.at(v, h), b.at(u, h)],
                );
            };
            let rail = GAUGE_M * 0.5;
            let half = 1.58;
            if paved || next {
                // Flush elastomer panels instead of protruding sleepers.
                // Narrow flangeways keep the rail edge visible.
                for [u, v] in [
                    [-half, -rail - 0.05],
                    [-rail + 0.06, rail - 0.06],
                    [rail + 0.05, half],
                ] {
                    band(RailFinish::Crossing, 0.16, u, v, HEAD - 0.005);
                }
            } else {
                band(RailFinish::Ballast, 0.14, -half, half, 0.084);
            }
            for u in [-rail, rail] {
                band(RailFinish::RunningRail, 0.052, u - 0.037, u + 0.037, HEAD);
            }
            if paved || next {
                for side in [-1., 1.] {
                    let near = side * half;
                    let outer = |row: Row| {
                        let p = add(row.center, row.normal, side * SHOULDER);
                        let h = if w.point_inside_non_grid_vehicle_lane(grid(p)) {
                            0.084
                        } else {
                            0.027
                        };
                        RailPlate::at(p, survey(w, p) + h)
                    };
                    let mut plate = [
                        a.at(near, HEAD - 0.005),
                        outer(a),
                        outer(b),
                        b.at(near, HEAD - 0.005),
                    ];
                    if side < 0. {
                        plate.swap(0, 1);
                        plate.swap(2, 3);
                    }
                    self.insert(c, RailFinish::Transition, 0.12, plate);
                }
            } else {
                let tie = |u, h: f64| {
                    let x = a.at(u, 0.105);
                    let y = b.at(u, 0.105);
                    std::array::from_fn(|j| x[j] + (y[j] - x[j]) * h)
                };
                self.insert(
                    c,
                    RailFinish::Sleeper,
                    0.038,
                    [
                        tie(-1.25, 0.36),
                        tie(1.25, 0.36),
                        tie(1.25, 0.64),
                        tie(-1.25, 0.64),
                    ],
                );
            }
            a = b;
            paved = next;
        }
    }
}
