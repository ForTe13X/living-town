//! Fit the river approaches along the surveyed connectors. The span ends
//! at the towers' backstays, generally well above the riverbank. Descend on
//! piers to the first suitable landing on the actual road.

use super::super::MegaStructurePlan;
use super::{BridgeContact, CableDeck, RegionalWorld, contact_chunk};
use crate::{ChunkCoord, Point};

type Xz = [f64; 2];

fn advance(a: Xz, d: Xz, s: f64) -> Xz {
    [a[0] + d[0] * s, a[1] + d[1] * s]
}
fn delta(a: Xz, b: Xz) -> Xz {
    [a[0] - b[0], a[1] - b[1]]
}
fn length(d: Xz) -> f64 {
    d[0].hypot(d[1])
}
fn unit(d: Xz) -> Xz {
    let r = length(d).max(1e-9).recip();
    d.map(|v| v * r)
}
fn lerp(a: Xz, b: Xz, u: f64) -> Xz {
    advance(a, delta(b, a), u)
}
fn cross(a: Xz, b: Xz) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn pair(p: Point) -> Xz {
    [f64::from(p.x), f64::from(p.y)]
}

const STRIPS: usize = 16;
const TAPER_M: f64 = 24.;
type Panel = [(Xz, f32); 4];

/// A transverse rib, in world metres. Shared by the two adjoining spans.
#[derive(Debug, Clone, Copy)]
pub struct ApproachStation {
    pub center: Xz,
    pub tangent: Xz,
    pub roadway_y: f32,
    /// Offsets from the centreline. Includes both outer walkway edges.
    offsets: [f32; STRIPS + 3],
    pub terrain_y: f32,
    pub road_half_width: f64,
    pub walk_width: f64,
    pub walk_rise: f32,
    pub distance: f64,
    pub remaining: f64,
}

impl ApproachStation {
    pub fn at(self, lateral: f64) -> Xz {
        advance(self.center, [self.tangent[1], -self.tangent[0]], lateral)
    }

    pub fn half_width(self) -> f64 {
        self.road_half_width + self.walk_width
    }

    fn lateral(&self, i: usize) -> f64 {
        match i {
            0 => -self.half_width(),
            n if n == STRIPS + 2 => self.half_width(),
            n => self.road_half_width * ((n - 1) as f64 * 2. / STRIPS as f64 - 1.),
        }
    }

    pub fn y_at(&self, lateral: f64) -> f32 {
        if self.remaining >= TAPER_M {
            return self.roadway_y;
        }
        let slot = if lateral < -self.road_half_width {
            (lateral + self.half_width()) / self.walk_width
        } else if lateral > self.road_half_width {
            (STRIPS + 1) as f64 + (lateral - self.road_half_width) / self.walk_width
        } else {
            1. + (lateral / self.road_half_width + 1.) * 0.5 * STRIPS as f64
        };
        let i = (slot as usize).min(STRIPS + 1);
        let t = (slot - i as f64).clamp(0., 1.) as f32;
        self.roadway_y + self.offsets[i] * (1. - t) + self.offsets[i + 1] * t
    }
    pub fn divided(self) -> bool {
        self.remaining > 12.
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ApproachSection {
    pub a: ApproachStation,
    pub b: ApproachStation,
    pub crossing: u64,
    pub end: i8,
    pub index: usize,
}

impl ApproachSection {
    pub fn owner(&self) -> ChunkCoord {
        let [x, z] = lerp(self.a.center, self.b.center, 0.5);
        contact_chunk(x, z)
    }

    pub fn has_median(&self) -> bool {
        self.b.divided()
    }

    pub(super) fn chunks(&self) -> (ChunkCoord, ChunkCoord) {
        let [ax, az] = self.a.center;
        let [bx, bz] = self.b.center;
        let margin = self.a.half_width().max(self.b.half_width()) + 1e-4;
        (
            contact_chunk(ax.min(bx) - margin, az.min(bz) - margin),
            contact_chunk(ax.max(bx) + margin, az.max(bz) + margin),
        )
    }

    /// Use the 0-2 diagonal for both contact and the rendered face.
    /// Only the final transition onto the bank has non-planar ribs.
    pub fn road_panels(&self) -> impl Iterator<Item = Panel> + '_ {
        let stride = if self.b.remaining < TAPER_M {
            1
        } else {
            STRIPS
        };
        (1..=STRIPS).step_by(stride).map(move |i| {
            let vertex = |r: &ApproachStation, j| {
                let x = r.lateral(j);
                (r.at(x), r.y_at(x))
            };
            [
                vertex(&self.a, i),
                vertex(&self.a, i + stride),
                vertex(&self.b, i + stride),
                vertex(&self.b, i),
            ]
        })
    }

    pub fn footway(&self, side: i8) -> Panel {
        let ends = |r: ApproachStation| {
            let (lo, hi) = match side {
                -1 => (-r.half_width(), -r.road_half_width),
                1 => (r.road_half_width, r.half_width()),
                _ => (-r.road_half_width, r.road_half_width),
            };
            let rise = if side == 0 { 0. } else { r.walk_rise };
            [lo, hi].map(|lat| (r.at(lat), r.y_at(lat) + rise))
        };
        let [a, b] = ends(self.a);
        let [d, c] = ends(self.b);
        [a, b, c, d]
    }

    #[inline]
    pub fn contact(&self, x: f64, z: f64) -> Option<BridgeContact> {
        let p = [x, z];
        let [ax, az] = delta(p, self.a.center);
        let [bx, bz] = delta(p, self.b.center);
        if ax * self.a.tangent[0] + az * self.a.tangent[1] < -1e-7
            || bx * self.b.tangent[0] + bz * self.b.tangent[1] > 1e-7
        {
            return None;
        }
        let (side, t, y) = self
            .road_panels()
            .find_map(|panel| on_band(panel, p).map(|(t, y)| (0, t, y)))
            .or_else(|| {
                [-1, 1]
                    .into_iter()
                    .find_map(|side| on_band(self.footway(side), p).map(|(t, y)| (side, t, y)))
            })?;
        let tangent = unit(lerp(self.a.tangent, self.b.tangent, t));
        let center = lerp(self.a.center, self.b.center, t);
        let lat = cross(delta(p, center), tangent);
        let interp = |a: f64, b: f64| a + (b - a) * t;
        let road = interp(self.a.road_half_width, self.b.road_half_width);
        let rim = interp(self.a.half_width(), self.b.half_width());
        let nose = if self.has_median() {
            lat.abs() - CableDeck::MEDIAN_HALF_M
        } else {
            f64::INFINITY
        };
        Some(BridgeContact {
            height_m: y,
            tangent: tangent.map(|c| c * f64::from(self.end)),
            motor_margin_m: nose.min(road - lat.abs()) as f32,
            walking_margin_m: nose.min(rim - 0.13 - lat.abs()) as f32,
            divider: self
                .has_median()
                .then_some((self.crossing, self.end * lat.signum() as i8)),
            promenade: side != 0,
            open_to_bank: !self.has_median(),
        })
    }
}

fn on_band([(a, ya), (b, yb), (c, yc), (d, yd)]: [(Xz, f32); 4], p: Xz) -> Option<(f64, f32)> {
    let v = delta(p, a);
    let triangle = |l: Xz, r: Xz| {
        let (l, r) = (delta(l, a), delta(r, a));
        let det = cross(l, r);
        if det.abs() < 1e-10 {
            return None;
        }
        let (u, w) = (cross(v, r) / det, cross(l, v) / det);
        (u >= -1e-8 && w >= -1e-8 && u + w <= 1.00000001).then_some((u, w))
    };
    triangle(b, c)
        .map(|(u, w)| (w, ya + (yb - ya) * u as f32 + (yc - ya) * w as f32))
        .or_else(|| {
            triangle(c, d).map(|(u, w)| (u + w, ya + (yc - ya) * u as f32 + (yd - ya) * w as f32))
        })
        .map(|(t, y)| (t.clamp(0., 1.), y))
}

struct Landing {
    toe: Xz,
    tangent: Xz,
    width: f64,
    y: f32,
}

fn landing(
    region: &RegionalWorld,
    plan: &MegaStructurePlan,
    end: usize,
    start_y: f32,
) -> Option<Landing> {
    let portal = plan.portals[end].point;
    let leg = |p| {
        plan.connector_legs
            .iter()
            .find(|&&(a, b, _)| a == p && a != b)
            .copied()
    };
    let first = leg(portal)?;
    // A short straight lead sometimes precedes the permanent connector.
    let (a, b, half) = if length(delta(pair(first.1), pair(portal))) < 32. {
        leg(first.1).unwrap_or(first)
    } else {
        first
    };
    let d = delta(pair(b), pair(a));
    let tangent = unit(d);
    let reach = length(d).min(400.);
    let mut result = None;
    for i in 1..=(reach / 6.).ceil() as u32 {
        let toe = advance(pair(a), tangent, (f64::from(i) * 6.).min(reach));
        let run = length(delta(toe, pair(portal)));
        if run < 48. {
            continue;
        }
        let at = Point::new(toe[0].round() as i32, toe[1].round() as i32);
        let y = region.height_cm(at) as f32 * 0.01;
        let grade = (y - start_y).abs() / (run as f32 - 14.);
        if grade > 0.092 && run < 330. {
            continue;
        }
        if region.building_id_at(at).is_some() || region.bridge_at(at).is_some() {
            continue;
        }
        result = Some(Landing {
            toe,
            tangent,
            width: (f64::from(half) - 0.65).clamp(3.45, 6.15),
            y: region.terrain_y_at(toe[0], toe[1]) + CableDeck::PAVING_M,
        });
        if grade <= 0.087 {
            break;
        }
    }
    result
}

pub(super) fn fit(
    region: &RegionalWorld,
    plan: &MegaStructurePlan,
    deck: CableDeck,
    end: usize,
) -> Vec<ApproachSection> {
    let y0 = deck.beam_y(deck.half_length) + CableDeck::PAVING_M;
    let Some(bank) = landing(region, plan, end, y0) else {
        return Vec::new();
    };
    let sign = if end == 0 { -1. } else { 1. };
    let span = deck.world(0., sign * deck.half_length);
    let direction = deck.tangent.map(|v| v * sign);
    let reach = length(delta(bank.toe, span));
    // A cubic eases the change of heading from the span to the surveyed
    // road. Adjacent sections share the exact same transverse station.
    let lead = advance(span, direction, (reach * 0.25).min(45.));
    let turn = advance(bank.toe, bank.tangent, -reach * 0.50);
    let count = (reach / 3.5).ceil() as usize;
    let mut distance = 0.;
    let mut prev = span;
    let mut ribs = Vec::with_capacity(count + 1);
    for j in 0..=count {
        let t = j as f64 / count as f64;
        let mid = lerp(lead, turn, t);
        let c0 = lerp(lerp(span, lead, t), mid, t);
        let c1 = lerp(mid, lerp(turn, bank.toe, t), t);
        let center = lerp(c0, c1, t);
        distance += length(delta(center, prev));
        prev = center;
        let at = Point::new(center[0].round() as i32, center[1].round() as i32);
        let terrain_y = region.height_cm(at) as f32 * 0.01;
        ribs.push(ApproachStation {
            center,
            tangent: unit(delta(c1, c0)),
            roadway_y: y0,
            offsets: [0.; STRIPS + 3],
            terrain_y,
            distance,
            road_half_width: deck.road_half_width(),
            walk_width: CableDeck::WALK_WIDTH,
            walk_rise: CableDeck::WALK_RISE_M,
            remaining: 0.,
        });
    }
    let ease = 14.0_f64.min(distance * 0.2);
    let ramp = |s: f64| {
        if s <= ease {
            s * s / (2. * ease)
        } else {
            s - ease * 0.5
        }
    };
    for r in &mut ribs {
        r.remaining = distance - r.distance;
        let u = if r.distance < distance * 0.5 {
            ramp(r.distance) / (distance - ease)
        } else {
            1. - ramp(r.remaining) / (distance - ease)
        };
        let full = (r.remaining / TAPER_M).clamp(0., 1.);
        r.roadway_y = y0 + (bank.y - y0) * u as f32;
        r.road_half_width = bank.width + (r.road_half_width - bank.width) * full;
        r.walk_width = 0.45 + (r.walk_width - 0.45) * full;
        r.walk_rise *= full as f32;
        if full < 1. {
            // Follow the finished road across its entire transverse profile.
            // Keep the vertical curve above local bumps in either lane.
            let [x, z] = r.center;
            let ground = region.terrain_y_at(x, z);
            r.roadway_y = r.roadway_y.max(ground + CableDeck::PAVING_M);
            r.offsets = std::array::from_fn(|i| {
                let [x, z] = r.at(r.lateral(i));
                let bank_y = region.terrain_y_at(x, z);
                ((bank_y - ground) * (1. - full as f32))
                    .max(bank_y + CableDeck::PAVING_M - r.roadway_y)
            });
        }
    }
    ribs.windows(2)
        .enumerate()
        .map(|(index, pair)| ApproachSection {
            a: pair[0],
            b: pair[1],
            index,
            crossing: deck.id,
            end: sign as i8,
        })
        .collect()
}
