use crate::Point;

use super::{UrbanCurveSample, shift_point};

const METRE: i64 = 1024;
const STEPS_PER_METRE: usize = 4;
const STEP: i64 = METRE / STEPS_PER_METRE as i64;
const ARC_SCALE: i64 = 256;

/// A symmetric quartic with axial tangents where it meets the two straight
/// gates. The fixed-point quarter-metre chords describe the reserved sweep.
/// The smooth projection of the same polynomial puts paint between tile centres.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct RoundedBend {
    start: Point,
    forward: [i32; 2],
    length: usize,
    shift: i32,
    offsets: Vec<i64>,
    arc: Vec<i64>,
}

impl RoundedBend {
    pub(super) fn new(start: Point, forward: [i32; 2], length: usize, shift: i32) -> Self {
        let steps = (length * STEPS_PER_METRE) as i64;
        let denominator = steps.pow(4).max(1);
        let offsets: Vec<_> = (0..=steps)
            .map(|i| {
                let numerator = 16 * i64::from(shift.abs()) * METRE * (i * (steps - i)).pow(2);
                i64::from(shift.signum()) * ((numerator + denominator / 2) / denominator)
            })
            .collect();
        let mut arc = Vec::with_capacity(offsets.len());
        let mut total = 0;
        arc.push(total);
        for &[a, b] in offsets.array_windows::<2>() {
            total += (ARC_SCALE * ARC_SCALE * (STEP * STEP + (b - a).pow(2))).isqrt();
            arc.push(total);
        }
        Self {
            start,
            forward,
            length,
            shift,
            offsets,
            arc,
        }
    }

    pub(super) fn route_point(&self, metre: usize) -> Point {
        let offset = self.offsets[metre * STEPS_PER_METRE];
        let side = (offset.signum() * ((offset.abs() + METRE / 2) / METRE)) as i32;
        let [dx, dy] = self.forward;
        let anchor = shift_point(self.start, self.forward, metre as i32);
        shift_point(anchor, [dy, -dx], side)
    }

    pub(super) fn contains(&self, point: Point, width: i64) -> bool {
        let [dx, dy] = self.forward;
        let [x, y] = [point.x - self.start.x, point.y - self.start.y];
        let along = i64::from(x * dx + y * dy) * METRE;
        let side = i64::from(x * dy - y * dx) * METRE;
        let radius = width * METRE / 2;
        let first = ((along - radius).div_euclid(STEP) - 1).max(0) as usize;
        let last = ((along + radius).div_euclid(STEP) + 1).max(0) as usize;
        let last = last.min(self.offsets.len() - 1);
        // Only chords whose longitudinal interval can reach the query affect its capsule.
        (first..last).any(|i| {
            let rise = self.offsets[i + 1] - self.offsets[i];
            let a = along - i as i64 * STEP;
            let b = side - self.offsets[i];
            let length = STEP * STEP + rise * rise;
            let dot = a * STEP + b * rise;
            let r_squared = radius * radius;
            if dot <= 0 {
                a * a + b * b <= r_squared
            } else if dot >= length {
                (a - STEP).pow(2) + (b - rise).pow(2) <= r_squared
            } else {
                (a * rise - b * STEP).pow(2) <= r_squared * length
            }
        })
    }

    fn profile(&self, station: f64) -> [f64; 3] {
        let span = self.length as f64;
        let t = station / span;
        let u = t * (1.0 - t);
        let shift = f64::from(self.shift);
        [
            16.0 * shift * u * u,
            32.0 * shift * u * (1.0 - 2.0 * t) / span,
            32.0 * shift * (1.0 - 6.0 * u) / (span * span),
        ]
    }

    pub(super) fn project(&self, point: Point, offset: [f32; 2]) -> UrbanCurveSample {
        let [dx, dy] = self.forward.map(f64::from);
        let x = f64::from(point.x - self.start.x) + f64::from(offset[0]);
        let y = f64::from(point.y - self.start.y) + f64::from(offset[1]);
        let along = x * dx + y * dy;
        let side = x * dy - y * dx;
        let end = self.length as f64;
        let mut station = along.clamp(0.0, end);
        if along > 0.0 && along < end {
            let [mut low, mut high] = [0.0, end];
            for _ in 0..8 {
                let [lateral, slope, curvature] = self.profile(station);
                let residual = lateral - side;
                let normal = station - along + residual * slope;
                if normal.abs() < 1e-8 {
                    break;
                }
                if normal < 0.0 {
                    low = station;
                } else {
                    high = station;
                }
                let next = station - normal / (1.0 + slope * slope + residual * curvature);
                station = if next > low && next < high {
                    next
                } else {
                    (low + high) * 0.5
                };
            }
        }
        let [lateral, slope, _] = self.profile(station);
        let scale = 1.0_f64.hypot(slope);
        let step = station * STEPS_PER_METRE as f64;
        let i = (step as usize).min(self.arc.len() - 2);
        let arc = self.arc[i] as f64 + (self.arc[i + 1] - self.arc[i]) as f64 * (step - i as f64);
        UrbanCurveSample {
            along_metres: (arc / (ARC_SCALE * METRE) as f64) as f32,
            lateral_metres: ((slope * (along - station) - (side - lateral)) / scale) as f32,
            tangent: [
                ((dx + slope * dy) / scale) as f32,
                ((dy - slope * dx) / scale) as f32,
            ],
        }
    }
}
