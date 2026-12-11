use bevy::math::{DVec2, DVec3};
use worldgen::{
    CHUNK_SIZE, Point,
    regional::{BridgeCrossing, BridgeSpan},
};

use super::{BRIDGE_DECK, Batch, Lod, Tint, color, mix_color};

pub(super) fn draw(
    span: BridgeSpan,
    origin: Point,
    batch: &mut Batch,
    road_color: [f32; 3],
    lod: Lod,
) {
    let road = mix_color(road_color, [0.31, 0.32, 0.31], 0.84);
    let concrete = color([0.55, 0.55, 0.50], 1.0);
    let rail = color([0.42, 0.47, 0.48], 1.0);
    let stripe = color([0.72, 0.60, 0.32], 1.0);
    let axis = BridgeAxis::new(span, origin);
    let deck = f64::from(BRIDGE_DECK) + 0.002;
    let length = axis.length;
    let width = span.half_width;
    let ramp = BridgeSpan::RAMP_LENGTH;
    let mut section = ChunkSection { axis, batch };

    section.deck_band(0.0, length, width, [0.0, 0.0], [deck, deck], road, concrete);
    section.deck_band(-ramp, 0.0, width, [0.0, 0.0], [0.007, deck], road, concrete);
    section.deck_band(
        length,
        length + ramp,
        width,
        [0.0, 0.0],
        [deck, 0.007],
        road,
        concrete,
    );

    for edge in [-width + 0.11, width - 0.11] {
        section.bar(0.0, length, edge, 0.18, [deck, deck + 0.23], concrete);
        section.bar(0.0, length, edge, 0.075, [deck + 0.55, deck + 0.62], rail);
        let spacing = if lod == Lod::Far { 6.0 } else { 3.0 };
        for meter in axis.repeats(spacing, 0.1) {
            section.bar(
                (meter - 0.07).max(0.0),
                (meter + 0.07).min(length),
                edge,
                0.12,
                [deck + 0.23, deck + 0.58],
                rail,
            );
        }
    }
    if lod != Lod::Far {
        for meter in axis.repeats(8.0, 3.0) {
            let end = (meter + 2.7).min(length);
            if end > meter {
                section.top(meter, end, -0.05, 0.05, [deck + 0.004; 2], stripe);
            }
        }
    }
}

/// Render a `BridgeCrossing` deck, approach ramps, stone/concrete abutments, piers, and
/// trunk-vs-county railings at its continuous `height_cm` (`deck_cm`) elevation.
pub(super) fn draw_crossing(
    crossing: BridgeCrossing,
    origin: Point,
    batch: &mut Batch,
    road_color: [f32; 3],
    lod: Lod,
    end_heights: [f64; 2],
    bed_y: f64,
) {
    let span = crossing.span;
    let axis = BridgeAxis::new(span, origin);
    if axis.length < 0.25 {
        return;
    }
    let deck_y = f64::from(crossing.deck_cm) * 0.01;
    let deck_thickness = if crossing.is_county { 0.28 } else { 0.36 };
    let deck_bot = (deck_y - deck_thickness).max(bed_y + 0.15);
    let footing_y = (bed_y - 0.75).min(deck_bot - 0.65);

    let road = if crossing.is_county {
        mix_color(road_color, [0.36, 0.35, 0.32], 0.80)
    } else {
        mix_color(road_color, [0.31, 0.32, 0.31], 0.84)
    };
    let concrete = if crossing.is_county {
        color([0.49, 0.48, 0.43], 1.0)
    } else {
        color([0.55, 0.55, 0.50], 1.0)
    };
    let abutment_tint = color([0.44, 0.43, 0.39], 1.0);
    let rail = if crossing.is_county {
        color([0.40, 0.33, 0.25], 1.0)
    } else {
        color([0.42, 0.47, 0.48], 1.0)
    };
    let stripe = color([0.72, 0.60, 0.32], 1.0);

    let length = axis.length;
    let width = span.half_width;
    let ramp = BridgeSpan::RAMP_LENGTH.max(1.5);
    let mut section = ChunkSection { axis, batch };

    // Main structural bridge deck & sloped approach ramps connecting to riverbank grades.
    section.deck_band(
        0.0,
        length,
        width,
        [deck_bot, deck_bot],
        [deck_y, deck_y],
        road,
        concrete,
    );
    let start_y = end_heights[0].min(deck_y);
    let end_y = end_heights[1].min(deck_y);
    section.deck_band(
        -ramp,
        0.0,
        width,
        [footing_y, footing_y],
        [start_y, deck_y],
        road,
        abutment_tint,
    );
    section.deck_band(
        length,
        length + ramp,
        width,
        [footing_y, footing_y],
        [deck_y, end_y],
        road,
        abutment_tint,
    );

    // Solid concrete/stone abutments & flared wingwalls at both riverbanks.
    let abutment_depth = 0.90_f64.min(length * 0.22);
    for (a0, a1) in [(0.0, abutment_depth), (length - abutment_depth, length)] {
        if a1 > a0 {
            section.deck_band(
                a0,
                a1,
                width + 0.22,
                [footing_y, footing_y],
                [deck_bot, deck_bot],
                abutment_tint,
                abutment_tint,
            );
        }
    }
    // Intermediate piers for longer river spans.
    if length > 14.0 {
        let pier_count = (length / 11.0).floor() as usize;
        for idx in 1..=pier_count {
            let center = length * (idx as f64 / (pier_count + 1) as f64);
            section.deck_band(
                center - 0.35,
                center + 0.35,
                width * 0.86,
                [footing_y, footing_y],
                [deck_bot, deck_bot],
                abutment_tint,
                abutment_tint,
            );
        }
    }

    // Bridge curbs, posts, and railings.
    let curb_w = if crossing.is_county { 0.14 } else { 0.18 };
    let rail_h = if crossing.is_county { 0.52 } else { 0.62 };
    for edge in [-width + 0.11, width - 0.11] {
        section.bar(0.0, length, edge, curb_w, [deck_y, deck_y + 0.21], concrete);
        section.bar(
            0.0,
            length,
            edge,
            0.075,
            [deck_y + rail_h - 0.07, deck_y + rail_h],
            rail,
        );
        let spacing = if lod == Lod::Far {
            6.0
        } else if crossing.is_county {
            2.5
        } else {
            3.0
        };
        for meter in axis.repeats(spacing, 0.1) {
            section.bar(
                (meter - 0.07).max(0.0),
                (meter + 0.07).min(length),
                edge,
                0.11,
                [deck_y + 0.21, deck_y + rail_h - 0.04],
                rail,
            );
        }
    }

    if !crossing.is_county && lod != Lod::Far {
        for meter in axis.repeats(8.0, 3.0) {
            let end = (meter + 2.7).min(length);
            if end > meter {
                section.top(meter, end, -0.05, 0.05, [deck_y + 0.006; 2], stripe);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct BridgeAxis {
    start: DVec2,
    direction: DVec2,
    perpendicular: DVec2,
    length: f64,
}

impl BridgeAxis {
    fn new(span: BridgeSpan, origin: Point) -> Self {
        let start = DVec2::from_array(span.start);
        let delta = DVec2::from_array(span.end) - start;
        let direction = delta.normalize();
        Self {
            start: start - DVec2::new(f64::from(origin.x), f64::from(origin.y)),
            direction,
            perpendicular: DVec2::new(-direction.y, direction.x),
            length: delta.length(),
        }
    }

    fn at(self, distance: f64, lateral: f64, height: f64) -> DVec3 {
        let xy = self.start + self.direction * distance + self.perpendicular * lateral;
        DVec3::new(xy.x, height, xy.y)
    }

    fn repeats(self, spacing: f64, margin: f64) -> impl Iterator<Item = f64> {
        let lo = -0.5;
        let hi = f64::from(CHUNK_SIZE) + lo;
        let corners = [
            DVec2::new(lo, lo),
            DVec2::new(lo, hi),
            DVec2::new(hi, lo),
            DVec2::new(hi, hi),
        ];
        let (min, max) = corners
            .into_iter()
            .map(|corner| (corner - self.start).dot(self.direction))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), along| {
                (min.min(along), max.max(along))
            });
        let first = ((min - margin) / spacing).ceil().max(0.0) as i64;
        let last = ((max + margin).min(self.length) / spacing).floor() as i64;
        (first..=last).map(move |index| index as f64 * spacing)
    }
}

struct ChunkSection<'a> {
    axis: BridgeAxis,
    batch: &'a mut Batch,
}

impl ChunkSection<'_> {
    fn deck_band(
        &mut self,
        start: f64,
        end: f64,
        width: f64,
        bottom: [f64; 2],
        top: [f64; 2],
        surface: Tint,
        edge: Tint,
    ) {
        let [a, b] = top;
        let [ba, bb] = bottom;
        let upper = [
            self.axis.at(start, -width, a),
            self.axis.at(start, width, a),
            self.axis.at(end, width, b),
            self.axis.at(end, -width, b),
        ];
        let lower = [
            self.axis.at(start, -width, ba),
            self.axis.at(start, width, ba),
            self.axis.at(end, width, bb),
            self.axis.at(end, -width, bb),
        ];
        self.prism(lower, upper, surface, edge);
    }

    fn bar(&mut self, start: f64, end: f64, across: f64, width: f64, height: [f64; 2], tint: Tint) {
        if end <= start {
            return;
        }
        let [bottom, top] = height;
        let lo = across - width * 0.5;
        let hi = across + width * 0.5;
        let lower = [
            self.axis.at(start, lo, bottom),
            self.axis.at(start, hi, bottom),
            self.axis.at(end, hi, bottom),
            self.axis.at(end, lo, bottom),
        ];
        let upper = lower.map(|point| DVec3::new(point.x, top, point.z));
        self.prism(lower, upper, tint, tint);
    }

    fn top(&mut self, a: f64, b: f64, lo: f64, hi: f64, height: [f64; 2], tint: Tint) {
        self.face(
            [
                self.axis.at(a, lo, height[0]),
                self.axis.at(a, hi, height[0]),
                self.axis.at(b, hi, height[1]),
                self.axis.at(b, lo, height[1]),
            ],
            tint,
        );
    }

    fn prism(&mut self, lower: [DVec3; 4], upper: [DVec3; 4], top: Tint, side: Tint) {
        self.face(upper, top);
        for i in 0..4 {
            let next = (i + 1) % 4;
            self.face([lower[i], lower[next], upper[next], upper[i]], side);
        }
    }

    fn face(&mut self, corners: [DVec3; 4], tint: Tint) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero();
        if normal == DVec3::ZERO {
            return;
        }
        let polygon = clip_to_chunk(corners);
        if polygon.len() < 3 {
            return;
        }
        let start = self.batch.positions.len() as u32;
        for point in &polygon {
            self.batch.positions.push(point.as_vec3().to_array());
            self.batch.normals.push(normal.as_vec3().to_array());
            self.batch.colors.push(tint);
        }
        for i in 1..polygon.len() as u32 - 1 {
            let [a, b, c] = [polygon[0], polygon[i as usize], polygon[i as usize + 1]];
            if (b - a).cross(c - a).length_squared() > 1.0e-16 {
                self.batch.indices.extend([start, start + i, start + i + 1]);
            }
        }
    }
}

/// Clip only the real bridge faces. A chunk boundary creates no artificial
/// end cap or railing post. Integer tile centers put each boundary at n-.5.
fn clip_to_chunk(corners: [DVec3; 4]) -> Vec<DVec3> {
    let lo = -0.5;
    let hi = f64::from(CHUNK_SIZE) + lo;
    let mut polygon = corners.to_vec();
    let mut buffer = Vec::with_capacity(8);
    for (axis, clip, keep_above) in [(0, lo, true), (0, hi, false), (2, lo, true), (2, hi, false)] {
        let Some(&last) = polygon.last() else {
            break;
        };
        let inside = |point: DVec3| {
            if keep_above {
                point[axis] >= clip
            } else {
                point[axis] <= clip
            }
        };
        let mut a = last;
        for &b in &polygon {
            if inside(a) != inside(b) {
                let mut edge = a.lerp(b, (clip - a[axis]) / (b[axis] - a[axis]));
                edge[axis] = clip;
                buffer.push(edge);
            }
            if inside(b) {
                buffer.push(b);
            }
            a = b;
        }
        std::mem::swap(&mut polygon, &mut buffer);
        buffer.clear();
    }
    polygon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_deck_and_rails_share_exact_frames_across_a_chunk_boundary() {
        fn boundary(batch: &Batch, origin_x: f32, x: f32) -> Vec<(i32, i32)> {
            let mut vertices = batch
                .positions
                .iter()
                .filter(|p| p[0] + origin_x == x)
                .map(|p| {
                    (
                        (p[1] * 10_000.0).round() as i32,
                        (p[2] * 10_000.0).round() as i32,
                    )
                })
                .collect::<Vec<_>>();
            vertices.sort_unstable();
            vertices.dedup();
            vertices
        }

        let span = BridgeSpan {
            start: [-14.0, 4.1],
            end: [14.0, 19.0],
            half_width: 3.1,
        };
        let mut left = Batch::default();
        let mut right = Batch::default();
        draw(span, Point::new(-24, 0), &mut left, [0.4; 3], Lod::Mid);
        draw(span, Point::new(0, 0), &mut right, [0.4; 3], Lod::Mid);
        let left_edge = boundary(&left, -24.0, -0.5);
        assert!(left_edge.len() >= 8);
        assert_eq!(left_edge, boundary(&right, 0.0, -0.5));
        assert!(
            left.positions
                .iter()
                .chain(&right.positions)
                .all(|p| { (-0.5..=23.5).contains(&p[0]) && (-0.5..=23.5).contains(&p[2]) })
        );
    }

    #[test]
    fn bridge_crossing_renders_trunk_and_county_decks_with_abutments_at_deck_cm() {
        let span = BridgeSpan {
            start: [2.0, 4.0],
            end: [20.0, 4.0],
            half_width: 3.1,
        };
        for is_county in [false, true] {
            let crossing = BridgeCrossing {
                span,
                is_county,
                deck_cm: 4_520,
            };
            let mut batch = Batch::default();
            draw_crossing(
                crossing,
                Point::new(0, 0),
                &mut batch,
                [0.4; 3],
                Lod::Near,
                [44.2, 44.5],
                42.0,
            );
            assert!(!batch.positions.is_empty());
            let min_y = batch
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::INFINITY, f32::min);
            let max_y = batch
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::NEG_INFINITY, f32::max);
            // Abutments and piers extend below river bed (42.0 - 0.75 = 41.25).
            assert!(min_y <= 41.30, "abutment must extend below bed_y: {min_y}");
            // Railings sit above deck_cm (45.20 m).
            assert!(
                max_y >= 45.70,
                "bridge deck+rail must reach >= 45.70: {max_y}"
            );
            // Deck surface vertices exist right at 45.20 m.
            assert!(
                batch.positions.iter().any(|p| (p[1] - 45.20).abs() < 0.01),
                "expected deck surface at 45.20 m"
            );
        }
    }
}
