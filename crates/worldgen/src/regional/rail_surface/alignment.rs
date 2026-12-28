//! Survey in metres. Circumvent the built-up envelope with tangencies
//! and chords, then round the joins. The very same vertices are used by
//! the railway index, the passenger timetable and the train transform.
use super::{Point, RailStation};
use std::f64::consts::TAU;

pub(super) type Xz = [f64; 2];

pub(super) fn at(p: Point) -> Xz {
    [f64::from(p.x), f64::from(p.y)]
}

pub(super) fn grid([x, z]: Xz) -> Point {
    Point::new(x.round() as i32, z.round() as i32)
}

pub(super) fn add(p: Xz, v: Xz, length: f64) -> Xz {
    [p[0] + length * v[0], p[1] + length * v[1]]
}

pub(super) fn delta(a: Xz, b: Xz) -> Xz {
    [a[0] - b[0], a[1] - b[1]]
}

pub(super) fn dot(a: Xz, b: Xz) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub(super) fn length(v: Xz) -> f64 {
    v[0].hypot(v[1])
}

pub(super) fn unit(v: Xz) -> Xz {
    let len = length(v).max(1e-10);
    [v[0] / len, v[1] / len]
}

pub(super) fn closest(p: Xz, a: Xz, b: Xz) -> Xz {
    let d = delta(b, a);
    add(
        a,
        d,
        (dot(delta(p, a), d) / dot(d, d).max(1e-8)).clamp(0., 1.),
    )
}

/// Envelope around the actual town streets and lots. The regional
/// settlement radius also encompasses miles of procedural grid suburbs.
#[derive(Clone, Copy)]
pub(super) struct Reserve {
    pub center: Xz,
    pub radius: f64,
}

impl Reserve {
    fn intercept(self, a: Xz, b: Xz) -> Option<f64> {
        let [x, z] = self.center;
        let r = self.radius;
        if x < a[0].min(b[0]) - r
            || x > a[0].max(b[0]) + r
            || z < a[1].min(b[1]) - r
            || z > a[1].max(b[1]) + r
        {
            return None;
        }
        let c = closest(self.center, a, b);
        let v = delta(self.center, c);
        if dot(v, v) >= r * r {
            return None;
        }
        // A terminal within its own service site is allowed to reach
        // that site. It cannot turn a different town into a shortcut.
        if length(delta(a, self.center)) <= r || length(delta(b, self.center)) <= r {
            return None;
        }
        Some(dot(delta(c, a), delta(b, a)))
    }

    fn around(self, a: Xz, b: Xz) -> Vec<Xz> {
        let (start, end) = (delta(a, self.center), delta(b, self.center));
        let r = (self.radius + 6.).min(length(start)).min(length(end));
        let tangent =
            |p: Xz, sign: f64| p[1].atan2(p[0]) + sign * (r / length(p)).clamp(0., 1.).acos();
        let arc = |sign: f64| {
            let from = tangent(start, sign);
            let end = tangent(end, -sign);
            (from, sign * ((end - from) * sign).rem_euclid(TAU))
        };
        let (cw, ccw) = (arc(-1.), arc(1.));
        let (start, angle) = if ccw.1.abs() <= cw.1.abs() { ccw } else { cw };
        let max_angle = (2. * (1. - 1.4 / r).clamp(0., 1.).acos()).min(0.15);
        let n = (angle.abs() / max_angle).ceil().max(1.) as usize;
        (0..=n)
            .map(|i| {
                let phi = start + angle * (i as f64 / n as f64);
                add(self.center, [phi.cos(), phi.sin()], r)
            })
            .collect()
    }
}

/// Keep the platform and its two switch leads straight. The departure
/// direction depends on the destination, including reverse service.
fn lead(station: RailStation, to: Point) -> Xz {
    let axis = station.tangent();
    let center = at(station.id);
    let side = if dot(delta(at(to), center), axis) < 0. {
        -1.
    } else {
        1.
    };
    add(center, axis, side * 132.)
}

pub(super) fn route(
    a: Point,
    b: Point,
    start: Option<RailStation>,
    end: Option<RailStation>,
    blocks: &[Reserve],
) -> Vec<Point> {
    let mut line = vec![at(a)];
    if let Some(s) = start {
        line.push(lead(s, b));
    }
    if let Some(s) = end {
        line.push(lead(s, a));
    }
    line.push(at(b));
    let mut i = 0;
    let mut detours = 0;
    while i + 1 < line.len() {
        let (p, q) = (line[i], line[i + 1]);
        if detours < blocks.len()
            && let Some((_, wall)) = blocks
                .iter()
                .filter_map(|block| block.intercept(p, q).map(|d| (d, block)))
                .min_by(|(a, _), (b, _)| a.total_cmp(b))
        {
            let around = wall.around(p, q);
            line.splice(i + 1..i + 1, around);
            detours += 1;
        } else {
            i += 1;
        }
    }
    smooth(&line)
}

fn smooth(line: &[Xz]) -> Vec<Point> {
    let mut out = vec![grid(line[0])];
    for v in line.windows(3) {
        let (a, p, b) = (v[0], v[1], v[2]);
        let u = delta(a, p);
        let w = delta(b, p);
        let turn = (-dot(unit(u), unit(w))).clamp(-1., 1.).acos();
        if turn < 0.04 {
            out.push(grid(p));
            continue;
        }
        let cut = (length(u).min(length(w)) * 0.46).min(84.);
        let left = add(p, unit(u), cut);
        let right = add(p, unit(w), cut);
        // Round long switches. Short chords already follow the curve
        // closely and would accumulate rounding error if oversampled.
        if turn <= 0.20 || cut < 10. {
            out.push(grid(p));
            continue;
        }
        let n = (2. * cut / 12.).ceil() as i32;
        for j in 0..=n {
            let t = f64::from(j) / f64::from(n);
            let q = std::array::from_fn(|k| {
                left[k] * (1. - t).powi(2) + 2. * p[k] * t * (1. - t) + right[k] * t * t
            });
            out.push(grid(q));
        }
    }
    out.push(grid(line[line.len() - 1]));
    out.dedup();
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailPosition {
    pub point: [f64; 2],
    pub tangent: [f64; 2],
}

/// Identity is independent of the physical station coordinates, the
/// number of junctions on the service and its direction of travel.
#[derive(Debug)]
pub struct PassengerService {
    pub id: Point,
    pub stops: [Point; 2],
    pub length_m: f64,
    /// Original stops allow older active rides to be located on the fitted route.
    pub original: [Point; 2],
    path: Vec<Point>,
    stations: Vec<f64>,
}

impl PassengerService {
    pub(super) fn new(id: Point, original: [Point; 2], path: Vec<Point>) -> Self {
        let stops = [path[0], path[path.len() - 1]];
        let mut stations = vec![0.];
        let mut length_m = 0.;
        for pair in path.windows(2) {
            length_m += length(delta(at(pair[1]), at(pair[0])));
            stations.push(length_m);
        }
        Self {
            id,
            stops,
            length_m,
            original,
            path,
            stations,
        }
    }

    pub fn path(&self) -> &[Point] {
        &self.path
    }

    /// Signed chainage beyond a terminus follows its straight buffer
    /// track. The car reverses travel without rotating at the platform.
    pub fn bogies(&self, s: f64) -> [[f64; 2]; 2] {
        let position = |distance: f64| {
            if (0.0..=self.length_m).contains(&distance) {
                return self.at(distance);
            }
            let t = distance.clamp(0., self.length_m);
            let p = self.position(t);
            add(p.point, p.tangent, distance - t)
        };
        let mut d = Self::HALF_WHEELBASE_M;
        let centers = |d| [position(s - d), position(s + d)];
        for _ in 0..2 {
            let [rear, front] = centers(d);
            let chord = length(delta(front, rear));
            if (chord - 2. * Self::HALF_WHEELBASE_M).abs() < 0.001 {
                break;
            }
            d = (d * 2. * Self::HALF_WHEELBASE_M / chord.max(1.)).min(12.);
        }
        centers(d)
    }

    pub fn at(&self, s: f64) -> [f64; 2] {
        let s = s.clamp(0., self.length_m);
        let j = self
            .stations
            .partition_point(|d| *d < s)
            .clamp(1, self.path.len() - 1);
        let (p, q) = (at(self.path[j - 1]), at(self.path[j]));
        add(
            p,
            delta(q, p),
            (s - self.stations[j - 1]) / (self.stations[j] - self.stations[j - 1]),
        )
    }

    /// The wheelbase is a chord across the path, not the angular
    /// discontinuity between two adjacent rail survey segments.
    pub fn position(&self, s: f64) -> RailPosition {
        let s = s.clamp(0., self.length_m);
        let (p, q) = (self.at(s - 5.), self.at(s + 5.));
        RailPosition {
            point: self.at(s),
            tangent: unit(delta(q, p)),
        }
    }
}
