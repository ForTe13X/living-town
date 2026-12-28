//! Ordinary bridges share one cross-section survey across contact queries,
//! approaches, railings and the render mesh, even across chunk boundaries.

use super::super::{BridgeCrossing, BridgeSpan};
use super::{BridgeContact, RegionalWorld};
use crate::Point;
use std::sync::Arc;

const BAYS: usize = 8;
const PITCH_M: f64 = 2.;

#[derive(Debug)]
pub(super) struct Section {
    station: f64,
    levels: [f64; BAYS + 1],
}

#[derive(Debug, Clone)]
pub struct RoadDeck {
    pub crossing: BridgeCrossing,
    /// A track deck has a service footway and no motor lane.
    pub railway: bool,
    pub toe_y: [f64; 2],
    pub bed_y: f64,
    direction: [f64; 2],
    length: f64,
    rows: Arc<[Section]>,
}

impl RoadDeck {
    pub(crate) const SURFACING_M: f64 = 0.04;

    fn axis(span: BridgeSpan) -> Option<([f64; 2], f64)> {
        let dx = span.end[0] - span.start[0];
        let dz = span.end[1] - span.start[1];
        let length = dx.hypot(dz);
        (length >= 0.25 && span.half_width > 0.).then(|| ([dx / length, dz / length], length))
    }

    /// Pre-formation versions have a flat deck and one ramp at either end.
    pub fn level(crossing: BridgeCrossing, toe_y: [f64; 2], bed_y: f64) -> Option<Self> {
        let (direction, length) = Self::axis(crossing.span)?;
        let top = f64::from(crossing.deck_cm) * 0.01;
        let rows = [
            (-BridgeSpan::RAMP_LENGTH, toe_y[0]),
            (0., top),
            (length, top),
            (length + BridgeSpan::RAMP_LENGTH, toe_y[1]),
        ]
        .map(|(station, y)| Section {
            station,
            levels: [y; BAYS + 1],
        });
        Some(Self {
            crossing,
            railway: false,
            toe_y,
            bed_y,
            direction,
            length,
            rows: Arc::from(rows),
        })
    }

    pub(super) fn fit(region: &RegionalWorld, crossing: BridgeCrossing) -> Option<Self> {
        let span = crossing.span;
        let (direction, length) = Self::axis(span)?;
        let deck_y = f64::from(crossing.deck_cm) * 0.01;
        if !region.features().non_grid_towns {
            let toe = |p: [f64; 2], sign: f64| {
                let x = p[0] + direction[0] * BridgeSpan::RAMP_LENGTH * sign;
                let z = p[1] + direction[1] * BridgeSpan::RAMP_LENGTH * sign;
                f64::from(region.terrain_y_at(x, z)).min(deck_y)
            };
            let bed_y = deck_y - if crossing.is_county { 0.90 } else { 1.20 };
            return Self::level(crossing, [toe(span.start, -1.), toe(span.end, 1.)], bed_y);
        }

        let [x, z] = span.start;
        let [ux, uz] = direction;
        let key = [
            x.to_bits(),
            z.to_bits(),
            span.end[0].to_bits(),
            span.end[1].to_bits(),
            span.half_width.to_bits(),
            u64::from(crossing.is_county),
        ];
        let rows = region.ground_cache.profiles.get_or_init(key, || {
            // Always retain the midspan survey station for datum checks.
            let n = 2 * (length / (PITCH_M * 2.)).ceil() as usize;
            std::iter::once(-BridgeSpan::RAMP_LENGTH)
                .chain((0..=n).map(|i| length * (i as f64 / n as f64)))
                .chain(std::iter::once(length + BridgeSpan::RAMP_LENGTH))
                .map(|station| {
                    let levels = std::array::from_fn(|j| {
                        let u = span.half_width * (2. * j as f64 / BAYS as f64 - 1.);
                        let (wx, wz) = (x + ux * station - uz * u, z + uz * station + ux * u);
                        region
                            .road_survey_y(wx, wz)
                            .map_or(deck_y, |h| h + Self::SURFACING_M)
                    });
                    Section { station, levels }
                })
                .collect()
        });
        let mid = Point::new(
            (x + ux * length * 0.5).round() as i32,
            (z + uz * length * 0.5).round() as i32,
        );
        let bed_y = f64::from(region.atlas().base_height_cm(mid)) * 0.01;
        let toe_y = [
            rows[0].levels[BAYS / 2],
            rows[rows.len() - 1].levels[BAYS / 2],
        ];
        Some(Self {
            crossing,
            railway: false,
            toe_y,
            bed_y,
            direction,
            length,
            rows,
        })
    }

    /// Stations run from bank toe to bank toe. Cross-sections increase
    /// along the positive normal (-uz,ux), in metres from the centreline.
    pub fn intervals(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.rows.windows(2).map(|w| [w[0].station, w[1].station])
    }
    pub fn laterals(&self) -> [f64; BAYS + 1] {
        std::array::from_fn(|j| self.crossing.span.half_width * (2. * j as f64 / BAYS as f64 - 1.))
    }

    /// Exactly the two rendered triangles, split on the diagonal from
    /// (near,negative) to (far,positive). Clamp for the return faces.
    pub fn height_at(&self, station: f64, lateral: f64) -> f64 {
        let i = self
            .rows
            .partition_point(|r| r.station < station)
            .clamp(1, self.rows.len() - 1);
        let (near, far) = (&self.rows[i - 1], &self.rows[i]);
        let t = ((station - near.station) / (far.station - near.station)).clamp(0., 1.);
        let y = ((lateral / self.crossing.span.half_width + 1.) * (BAYS as f64 * 0.5))
            .clamp(0., BAYS as f64);
        let j = (y as usize).min(BAYS - 1);
        let u = y - j as f64;
        let a = near.levels[j];
        let c = far.levels[j + 1];
        if u >= t {
            let b = near.levels[j + 1];
            a + (b - a) * u + (c - b) * t
        } else {
            let d = far.levels[j];
            a + (d - a) * t + (c - d) * u
        }
    }

    #[inline]
    pub fn contact(&self, x: f64, z: f64) -> Option<BridgeContact> {
        let span = self.crossing.span;
        let [ux, uz] = self.direction;
        let (rx, rz) = (x - span.start[0], z - span.start[1]);
        let along = rx * ux + rz * uz;
        let lateral = rz * ux - rx * uz;
        let past = (-along).max(along - self.length);
        if lateral.abs() > span.half_width || past > BridgeSpan::RAMP_LENGTH {
            return None;
        }
        let rim = span.half_width - 0.20 - lateral.abs();
        Some(BridgeContact {
            height_m: self.height_at(along, lateral) as f32,
            tangent: self.direction,
            motor_margin_m: if self.railway {
                f32::NEG_INFINITY
            } else {
                rim as f32
            },
            walking_margin_m: rim as f32,
            divider: None,
            promenade: false,
            open_to_bank: past >= 0.,
        })
    }
}
