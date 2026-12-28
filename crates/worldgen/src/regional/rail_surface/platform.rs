//! Station section in the track frame. Match the floor at both bogies.
//! Long ramps to the ends and a short flight on each street side give
//! the raised platforms real ground connections.
use super::{
    PassengerService, RailStation, StationAccess,
    alignment::*,
    profile::{HEAD, RailFinish, RailPatch, RailPlate, survey},
};
use crate::{ChunkCoord, Point, regional::RegionalWorld};

impl PassengerService {
    pub const HALF_WHEELBASE_M: f64 = 9.10;
    pub const FLOOR_ABOVE_RAIL_M: f64 = 1.02;
}

const EDGE: f64 = 1.69;
const BACK: f64 = 4.5;
const EXIT: f64 = 6.5;
const STAIRS: f64 = 1.50;
const END: f64 = 22.5;
const LEVEL: f64 = 10.5;
const WALK_HALF: f64 = 1.10;
const STAIR_COUNT: usize = 8;

impl StationAccess {
    pub(super) fn reserves(self, point: Xz, radius: f64) -> bool {
        let along = self.station.tangent();
        let normal = [-along[1], along[0]];
        let off = delta(point, at(self.station.id));
        let x = dot(off, along).abs();
        let z = dot(off, normal).abs();
        if x < END + radius && z < BACK + radius || x < STAIRS + radius && z < EXIT + radius {
            return true;
        }
        let d = delta(closest(point, self.path_origin(), at(self.street)), point);
        dot(d, d) < (WALK_HALF + radius).powi(2)
    }

    fn path_origin(&self) -> Xz {
        let side = self.station.local(self.boarding)[1].signum();
        let [x, z] = self.station.tangent();
        add(at(self.station.id), [-z, x], f64::from(side) * EXIT)
    }
}

struct Datum<'a> {
    world: &'a RegionalWorld,
    origin: Xz,
    axis: Xz,
    normal: Xz,
    intercept: f64,
    slope: f64,
}

impl<'a> Datum<'a> {
    fn new(world: &'a RegionalWorld, st: RailStation) -> Self {
        let origin = at(st.id);
        let axis = st.tangent();
        let normal = [-axis[1], axis[0]];
        let span = PassengerService::HALF_WHEELBASE_M;
        let h = |offset| {
            survey(world, add(origin, axis, offset)) + HEAD + PassengerService::FLOOR_ABOVE_RAIL_M
        };
        let (a, b) = (h(-span), h(span));
        Self {
            world,
            origin,
            axis,
            normal,
            intercept: 0.5 * (a + b),
            slope: (b - a) / (2. * span),
        }
    }

    fn pt(&self, s: f64, u: f64) -> Xz {
        add(add(self.origin, self.axis, s), self.normal, u)
    }

    fn height(&self, s: f64, u: f64) -> f64 {
        let floor = self.intercept + self.slope * s;
        let mix = ((s.abs() - LEVEL) / (END - LEVEL)).clamp(0., 1.);
        if mix == 0. {
            return floor;
        }
        let ground = survey(self.world, self.pt(s, u)) + 0.078;
        floor + (ground - floor) * mix
    }

    fn vertex(&self, s: f64, u: f64) -> [f64; 3] {
        RailPlate::at(self.pt(s, u), self.height(s, u))
    }
}

impl RailPatch {
    pub(super) fn platform(&mut self, w: &RegionalWorld, c: ChunkCoord, st: RailStation) {
        let datum = Datum::new(w, st);
        for side in [-1., 1.] {
            let (u, v) = if side < 0. {
                (-BACK, -EDGE)
            } else {
                (EDGE, BACK)
            };
            for i in -22..=22 {
                let s = f64::from(i) - 0.5;
                let p = |s, u| datum.vertex(s, u);
                self.insert(
                    c,
                    RailFinish::Platform,
                    1.86,
                    [p(s, u), p(s, v), p(s + 1., v), p(s + 1., u)],
                );
            }
            let low = survey(w, datum.pt(0., side * EXIT)) + 0.078;
            for i in 0..STAIR_COUNT {
                let div = STAIR_COUNT as f64;
                let start = i as f64 / div;
                let next = (i + 1) as f64 / div;
                let near = side * (BACK + (EXIT - BACK) * start);
                let far = side * (BACK + (EXIT - BACK) * next);
                let mut step = [
                    (-STAIRS, near),
                    (-STAIRS, far),
                    (STAIRS, far),
                    (STAIRS, near),
                ]
                .map(|(s, u)| {
                    let top = datum.height(s, side * BACK);
                    RailPlate::at(datum.pt(s, u), top + (low - top) * next)
                });
                if side < 0. {
                    step.swap(0, 1);
                    step.swap(2, 3);
                }
                self.insert(c, RailFinish::Stair, 1.86, step);
            }
        }
    }

    pub(super) fn walk(&mut self, w: &RegionalWorld, c: ChunkCoord, access: StationAccess) {
        let start = access.path_origin();
        let delta = delta(at(access.street), start);
        let length = length(delta);
        if length < 0.25 {
            return;
        }
        let n = length.ceil() as i32;
        let perp = unit([-delta[1], delta[0]]);
        let edge = |i: i32, u: f64| {
            let p = add(add(start, delta, f64::from(i) / f64::from(n)), perp, u);
            RailPlate::at(p, survey(w, p) + 0.078)
        };
        for i in 0..n {
            self.insert(
                c,
                RailFinish::Path,
                0.18,
                [
                    edge(i, -WALK_HALF),
                    edge(i, WALK_HALF),
                    edge(i + 1, WALK_HALF),
                    edge(i + 1, -WALK_HALF),
                ],
            );
        }
    }
}

impl RailStation {
    pub(in crate::regional) fn on_stairs(self, p: Point) -> bool {
        let [s, u] = self.local(p);
        s.abs() <= 1 && (5..=6).contains(&u.abs())
    }

    fn edge(self, a: Point, b: Point) -> Option<bool> {
        if !self.contains(a, 3) {
            return None;
        }
        let [s, u] = self.local(a);
        let [t, v] = self.local(b);
        if self.on_stairs(a) || self.on_stairs(b) {
            return Some(s.abs() <= 1 && t.abs() <= 1);
        }
        if !self.contains(a, 0) && !self.contains(b, 0) {
            return None;
        }
        let platform = |z: i32| (2..=4).contains(&z.abs());
        if platform(u) != platform(v) && s.abs() < 21 {
            return Some(false);
        }
        None
    }
}

impl RegionalWorld {
    pub(in crate::regional) fn platform_step(&self, from: Point, to: Point) -> Option<bool> {
        let plan = self.surface_rail.fitted.as_ref()?;
        plan.segments_near(from).next()?;
        plan.stations.iter().find_map(|st| st.edge(from, to))
    }
}
