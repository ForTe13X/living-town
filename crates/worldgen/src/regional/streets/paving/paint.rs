//! Paint is measured along the original edge, before chunk clipping.
//! A dash crossing a seam has one phase and two complementary fragments.
use super::{PavingKind, PavingVertex, ROAD_Y, RoadTier, Span, StreetSurface};
use crate::CHUNK_SIZE;

struct Stripe {
    center: [f64; 2],
    along: [f64; 2],
    half_length: f64,
    half_width: f64,
    kind: PavingKind,
}

impl StreetSurface {
    fn paint(&self, stripe: Stripe, emit: &mut impl FnMut(PavingKind, &[PavingVertex])) {
        let Stripe {
            center,
            along,
            half_length,
            half_width,
            kind,
        } = stripe;
        let x = (center[0] - self.origin[0]) as f32;
        let z = (center[1] - self.origin[1]) as f32;
        let [tx, tz] = along.map(|v| v as f32);
        let len = half_length as f32;
        let w = half_width as f32;
        let dx = len * tx.abs() + w * tz.abs();
        let dz = len * tz.abs() + w * tx.abs();
        self.triangles([x - dx, z - dz, x + dx, z + dz], |tri| {
            let rect = tri
                .clipped(|p| len + (p.x - x) * tx + (p.z - z) * tz)
                .clipped(|p| len - (p.x - x) * tx - (p.z - z) * tz)
                .clipped(|p| w + (p.x - x) * tz - (p.z - z) * tx)
                .clipped(|p| w - (p.x - x) * tz + (p.z - z) * tx);
            if kind == PavingKind::SlabJoint {
                rect.clipped(|v| v.p.curb()).clipped(|v| -v.p.apron).emit(
                    kind,
                    |p| p.walk_height() + 0.002,
                    emit,
                );
            } else {
                let lift = match kind {
                    PavingKind::Crossing => 0.006,
                    PavingKind::CenterLine => 0.004,
                    _ => 0.002,
                };
                rect.clipped(|v| -v.p.main)
                    .emit(kind, |_| ROAD_Y + lift, emit);
            }
        });
    }

    fn stripe_clear(&self, span: Span, stripe: &Stripe) -> bool {
        let [x, z] = stripe.center;
        let clearance = stripe.half_length.min(1.) + 0.20;
        !self
            .spans
            .iter()
            .any(|s| s.edge != span.edge && s.distance(x, z) < clearance)
            && !self.crossings.iter().any(|cw| cw.contains(x, z, clearance))
    }

    /// Decoration follows the shared surface. Crossings have the same
    /// footprints as the planner and lower the curb under their endpoints.
    pub fn visit_markings(&self, joints: bool, mut emit: impl FnMut(PavingKind, &[PavingVertex])) {
        for cw in &self.crossings {
            let span = (cw.half_width_across_m * 1.65).max(1.8);
            let count = (span / 1.05).round().max(3.) as i32;
            for i in 0..count {
                let lat = span * (f64::from(i) / f64::from(count - 1) - 0.5);
                let center = [
                    cw.center[0] + cw.across_dir[0] * lat,
                    cw.center[1] + cw.across_dir[1] * lat,
                ];
                self.paint(
                    Stripe {
                        center,
                        along: cw.along_dir,
                        half_length: cw.half_depth_along_m.clamp(0.8, 1.25),
                        half_width: 0.23,
                        kind: PavingKind::Crossing,
                    },
                    &mut emit,
                );
            }
        }
        let mid = f64::from(CHUNK_SIZE - 1) * 0.5;
        let radius = f64::from(CHUNK_SIZE) * std::f64::consts::FRAC_1_SQRT_2 + 2.;
        for &s in &self.spans {
            if s.tier == RoadTier::Alley {
                continue;
            }
            let projected = s.along(self.origin[0] + mid, self.origin[1] + mid);
            let lo = (projected - radius).max(0.);
            let hi = (projected + radius).min(s.length);
            if lo >= hi {
                continue;
            }
            let [tx, tz] = s.tangent;
            let mut repeat = |period: f64, depth: f64, lat: f64, width: f64, kind: PavingKind| {
                let first = ((s.chainage + lo) / period).floor() as i64;
                let last = ((s.chainage + hi) / period).floor() as i64;
                for i in first..=last {
                    let station = (i as f64 + 0.5) * period - s.chainage;
                    let a = (station - depth * 0.5).max(0.);
                    let b = (station + depth * 0.5).min(s.length);
                    if b - a < 0.001 {
                        continue;
                    }
                    let t = (a + b) * 0.5;
                    let stripe = Stripe {
                        center: [
                            s.start[0] + tx * t + tz * lat,
                            s.start[1] + tz * t - tx * lat,
                        ],
                        along: s.tangent,
                        half_length: (b - a) * 0.5,
                        half_width: width * 0.5,
                        kind,
                    };
                    if self.stripe_clear(s, &stripe) {
                        self.paint(stripe, &mut emit);
                    }
                }
            };
            if matches!(s.tier, RoadTier::Arterial | RoadTier::Collector) {
                repeat(4.6, 2., 0., 0.12, PavingKind::CenterLine);
            }
            for side in [-1., 1.] {
                if s.has_cycle_lane {
                    repeat(1., 1., side * (s.hw() - 0.68), 0.88, PavingKind::BikeLane);
                }
                if joints {
                    let width = crate::regional::road_tier_walk_width_m(s.tier);
                    repeat(
                        1.5,
                        0.028,
                        side * (s.hw() + width * 0.5),
                        width - 0.08,
                        PavingKind::SlabJoint,
                    );
                }
            }
        }
    }
}
