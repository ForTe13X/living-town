use std::f32::consts::FRAC_PI_2;

use crate::Point;

use super::{BusPose, grade, heading, right, shift};
use crate::regional::RegionalWorld;

const TURN_RADIUS: f32 = 6.0;
const TAPER: f32 = 20.0;
const LANE_OFFSET: f32 = 2.0;
// Post-v215 curb-clearance guard: keeps the right flank (lane_offset + 1.305 m = 2.455 m)
// strictly inside the 2.50 m carriageway edge. Frozen v215 keeps LANE_OFFSET = 2.0.
const POST_V215_LANE_OFFSET: f32 = 1.15;
// The front door is 2.45 m ahead of the model origin and meets the +3 m sidewalk cell.
const BERTH_ADVANCE: f32 = 0.55;

// v216+ AASHTO BUS-40 / New Flyer Xcelsior XD40 (12.50 x 2.59 m) envelope constants.
const XD40_TURN_RADIUS: f32 = 12.5;
const XD40_BERTH_ADVANCE: f32 = 2.80;
const XD40_HALF_LENGTH: f32 = 6.45;
const XD40_HALF_WIDTH: f32 = 1.395;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Circuit {
    origin: Point,
    legs: [(Point, [i32; 2], usize); 4],
    metres: usize,
    lane_offset: f32,
    turn_radius: f32,
    berth_advance: f32,
    half_length: f32,
    half_width: f32,
}

impl Circuit {
    pub(super) fn new_for_version(corners: [Point; 4], version: u32) -> Self {
        let origin = corners[0];
        let legs = std::array::from_fn(|i| {
            let next = corners[(i + 1) % corners.len()];
            (
                Point::new(corners[i].x - origin.x, corners[i].y - origin.y),
                heading(corners[i], next),
                (corners[i].x.abs_diff(next.x) + corners[i].y.abs_diff(next.y)) as usize,
            )
        });
        let metres = legs.iter().map(|(_, _, len)| len).sum();
        let real_scale = version >= crate::regional::REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION;
        let lane_offset = if real_scale {
            POST_V215_LANE_OFFSET
        } else {
            LANE_OFFSET
        };
        let (turn_radius, berth_advance, half_length, half_width) = if real_scale {
            (
                XD40_TURN_RADIUS,
                XD40_BERTH_ADVANCE,
                XD40_HALF_LENGTH,
                XD40_HALF_WIDTH,
            )
        } else {
            (
                TURN_RADIUS,
                BERTH_ADVANCE,
                super::BODY_HALF_LENGTH,
                super::BODY_HALF_WIDTH,
            )
        };
        Self {
            origin,
            legs,
            metres,
            lane_offset,
            turn_radius,
            berth_advance,
            half_length,
            half_width,
        }
    }

    /// Ordered candidate turning/clearance envelopes for a rectangular corner loop.
    /// Frozen versions `<= 215` emit the exact single legacy envelope. Versions `>= 216` prefer the
    /// full AASHTO BUS-40 `R = 12.5 m` turn radius and fall back gracefully on narrow `3–4 m`
    /// urban streets so bus loops (and their dependent subway stations) are not dropped to zero.
    pub(super) fn candidates_for_version(corners: [Point; 4], version: u32) -> Vec<Self> {
        let primary = Self::new_for_version(corners, version);
        if version < crate::regional::REAL_SCALE_TRANSIT_REGION_GENERATOR_VERSION {
            return vec![primary];
        }
        let mut urban_xd40 = primary.clone();
        urban_xd40.turn_radius = TURN_RADIUS;
        let mut urban_compact = urban_xd40.clone();
        urban_compact.berth_advance = BERTH_ADVANCE;
        urban_compact.half_length = super::BODY_HALF_LENGTH;
        urban_compact.half_width = super::BODY_HALF_WIDTH;
        vec![primary, urban_xd40, urban_compact]
    }

    pub(super) fn lane(&self) -> Vec<Point> {
        self.legs
            .into_iter()
            .flat_map(|(start, forward, length)| {
                let first = Point::new(self.origin.x + start.x, self.origin.y + start.y);
                (0..length).map(move |offset| shift(first, forward, offset as i32))
            })
            .collect()
    }

    pub(super) fn straight_berth(&self, index: usize) -> Option<[i32; 2]> {
        let (leg, t) = self.section(index as f32 + self.berth_advance);
        let (_, forward, length) = self.legs[leg];
        let straight = self.turn_radius + TAPER + 2.0;
        (t >= straight && length as f32 - t >= straight).then_some(forward)
    }

    pub(super) fn pose(&self, index: usize, fraction: f32) -> BusPose {
        let mut pose = self.local_pose(index as f32 + self.berth_advance + fraction);
        pose.center[0] += self.origin.x as f32;
        pose.center[1] += self.origin.y as f32;
        pose
    }

    fn section(&self, progress: f32) -> (usize, f32) {
        let total = self.metres as f32;
        let mut remaining = if progress.is_finite() && total > 0.0 {
            let wrapped = progress.rem_euclid(total);
            if wrapped >= total { 0.0 } else { wrapped }
        } else {
            0.0
        };
        for (i, (_, _, length)) in self.legs.iter().enumerate() {
            if remaining < *length as f32 {
                return (i, remaining);
            }
            remaining -= *length as f32;
        }
        (0, 0.0)
    }

    fn local_pose(&self, progress: f32) -> BusPose {
        let (leg, t) = self.section(progress);
        let (corner, forward, length) = self.legs[leg];
        let remaining = length as f32 - t;
        let tr = self.turn_radius;
        if t < tr {
            let (_, incoming, _) = self.legs[(leg + 3) % self.legs.len()];
            return arc(corner, incoming, forward, tr, (t + tr) / (2.0 * tr));
        }
        if remaining < tr {
            let (next, outgoing, _) = self.legs[(leg + 1) % self.legs.len()];
            return arc(next, forward, outgoing, tr, (tr - remaining) / (2.0 * tr));
        }
        // Short legs return to the next intersection before reaching the curbside lane.
        // Reducing their lateral offset keeps the full vehicle envelope on the carriageway.
        let reach = (0.5 * length as f32 - tr).clamp(0.01, TAPER);
        let taper = ((t.min(remaining) - tr) / reach).min(1.0);
        let lateral = (self.lane_offset * reach / TAPER) * taper * taper * (3.0 - 2.0 * taper);
        let slope = self.lane_offset * 6.0 * taper * (1.0 - taper) / TAPER
            * if t < remaining { 1.0 } else { -1.0 };
        let [dx, dy] = forward.map(|axis| axis as f32);
        let [rx, ry] = right(forward).map(|axis| axis as f32);
        let norm = (1.0 + slope * slope).sqrt();
        BusPose {
            center: [
                corner.x as f32 + t * dx + lateral * rx,
                corner.y as f32 + t * dy + lateral * ry,
            ],
            forward: [(dx + slope * rx) / norm, (dy + slope * ry) / norm],
        }
    }

    pub(super) fn footprint(
        &self,
        index: usize,
        world: &RegionalWorld,
        ground: &mut impl FnMut(Point) -> Option<u16>,
    ) -> Option<Vec<Point>> {
        // Successive 1/8-m index samples and 0.13 m padded half extents cover translation and rotation.
        let center = self.pose(index, 0.0).center;
        let datum = grade(
            world,
            Point::new(center[0].round() as i32, center[1].round() as i32),
        )?;
        // Enclose the same nine poses in circuit-local metres. Test each
        // tile once, in Point order, so overlapping samples need no set.
        let poses: [_; 9] = std::array::from_fn(|step| {
            let pose = self.local_pose(index as f32 + self.berth_advance + step as f32 / 8.0);
            Envelope::new(pose, self.half_length, self.half_width)
        });
        let mut low = [i32::MAX; 2];
        let mut high = [i32::MIN; 2];
        for body in &poses {
            for axis in 0..2 {
                let center = body.pose.center[axis];
                let radius = body.reach[axis];
                low[axis] = low[axis].min((center - radius).floor() as i32);
                high[axis] = high[axis].max((center + radius).ceil() as i32);
            }
        }
        let mut sweep = Vec::new();
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                if poses.iter().any(|body| body.overlaps([x, y])) {
                    let point = Point::new(self.origin.x + x, self.origin.y + y);
                    if ground(point)?.abs_diff(datum) > 1 {
                        return None;
                    }
                    sweep.push(point);
                }
            }
        }
        Some(sweep)
    }
}

fn arc(
    corner: Point,
    incoming: [i32; 2],
    outgoing: [i32; 2],
    turn_radius: f32,
    fraction: f32,
) -> BusPose {
    let (sin, cos) = (fraction * FRAC_PI_2).sin_cos();
    let before = turn_radius * (sin - 1.0);
    let after = turn_radius * (1.0 - cos);
    let [ix, iy] = incoming.map(|axis| axis as f32);
    let [ox, oy] = outgoing.map(|axis| axis as f32);
    BusPose {
        center: [
            corner.x as f32 + before * ix + after * ox,
            corner.y as f32 + before * iy + after * oy,
        ],
        forward: [cos * ix + sin * ox, cos * iy + sin * oy],
    }
}

/// Separating-axis limits against a unit road tile. Both limits are
/// constant over all candidate tiles at this pose.
struct Envelope {
    pose: BusPose,
    reach: [f32; 2],
    along: f32,
    across: f32,
}

impl Envelope {
    fn new(pose: BusPose, half_length: f32, half_width: f32) -> Self {
        let [x, y] = pose.forward.map(f32::abs);
        let tile = 0.5 * (x + y);
        Self {
            pose,
            reach: [
                0.5 + half_length * x + half_width * y,
                0.5 + half_length * y + half_width * x,
            ],
            along: half_length + tile,
            across: half_width + tile,
        }
    }

    fn overlaps(&self, [x, y]: [i32; 2]) -> bool {
        let [fx, fy] = self.pose.forward;
        let dx = x as f32 - self.pose.center[0];
        let dy = y as f32 - self.pose.center[1];
        dx.abs() < self.reach[0]
            && dy.abs() < self.reach[1]
            && (dx * fx + dy * fy).abs() < self.along
            && (dx * -fy + dy * fx).abs() < self.across
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_circuit_section_handles_boundary_negative_and_non_finite_progress() {
        let circuit = Circuit::new_for_version(
            [
                Point::new(0, 0),
                Point::new(40, 0),
                Point::new(40, 40),
                Point::new(0, 40),
            ],
            0,
        );
        for p in [
            -1.0e-10_f32,
            0.0,
            40.0,
            160.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let (leg, offset) = circuit.section(p);
            assert!(leg < 4);
            assert!(offset.is_finite() && offset >= 0.0);
        }
    }
}
