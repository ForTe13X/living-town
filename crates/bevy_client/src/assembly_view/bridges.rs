use bevy::math::{DVec2, DVec3};
use worldgen::{
    CHUNK_SIZE, Point,
    regional::{BridgeSpan, RoadDeck},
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

/// Build the same bank transitions, crossfall and running surface used
/// by navigation and contact queries. Only exposed edges have a parapet.
pub(super) fn draw_crossing(
    deck: &RoadDeck,
    neighbors: &[RoadDeck],
    origin: Point,
    batch: &mut Batch,
    road_color: [f32; 3],
    lod: Lod,
) {
    let crossing = deck.crossing;
    let span = crossing.span;
    let axis = BridgeAxis::new(span, origin);
    let deck_thickness = if crossing.is_county { 0.28 } else { 0.36 };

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
    let mut section = ChunkSection { axis, batch };
    let grid = deck.laterals();
    let reach = axis.window();
    let at = |s, u| axis.at(s, u, deck.height_at(s, u));
    let low = |p: DVec3| p - DVec3::Y * deck_thickness;
    let exposed = |s: f64, u: f64| {
        let p = axis.at(s, u, 0.);
        let x = f64::from(origin.x) + p.x;
        let z = f64::from(origin.y) + p.z;
        !neighbors
            .iter()
            .any(|r| r.crossing.span != span && r.contact(x, z).is_some())
    };
    let curb_w = if crossing.is_county { 0.14 } else { 0.18 };
    let rail_h = if crossing.is_county { 0.52 } else { 0.62 };
    let edges = [-width + 0.11, width - 0.11];

    // Clip each triangle separately. A non-planar quad clipped first would
    // change its diagonal, bending the running surface at chunk boundaries.
    for [a, b] in deck
        .intervals()
        .filter(|[a, b]| *a <= reach[1] && *b >= reach[0])
    {
        for pair in grid.windows(2) {
            let (u, v) = (pair[0], pair[1]);
            let [p, q, r, t] = [at(a, u), at(a, v), at(b, v), at(b, u)];
            section.face([p, q, r], road);
            section.face([p, r, t], road);
            section.face([low(p), low(r), low(q)], concrete);
            section.face([low(p), low(t), low(r)], concrete);
            if a < 0. {
                section.face([low(p), low(q), q, p], concrete);
            }
            if b > length {
                section.face([low(r), low(t), t, r], concrete);
            }
        }
        for (u, v) in [(-width, false), (width, true)] {
            let (p, q) = if v {
                (at(a, u), at(b, u))
            } else {
                (at(b, u), at(a, u))
            };
            section.face([low(p), low(q), q, p], concrete);
        }
        if a < 0. || b > length {
            continue;
        }
        for edge in edges {
            // A continuation or intersecting span opens the parapet.
            if ![a, (a + b) * 0.5, b].into_iter().all(|s| exposed(s, edge)) {
                continue;
            }
            let prism = |section: &mut ChunkSection<'_>, w, base, top, tint| {
                let lo = edge - w * 0.5;
                let hi = edge + w * 0.5;
                let line = [at(a, lo), at(a, hi), at(b, hi), at(b, lo)];
                section.prism(
                    line.map(|p| p + DVec3::Y * base),
                    line.map(|p| p + DVec3::Y * top),
                    tint,
                    tint,
                );
            };
            prism(&mut section, curb_w, -0.005, 0.21, concrete);
            prism(&mut section, 0.075, rail_h - 0.07, rail_h, rail);
        }
    }
    let mut pier = |a: f64, b: f64, w: f64| {
        if a > reach[1] || b < reach[0] {
            return;
        }
        let levels = [a, b].map(|s| deck.height_at(s, 0.) - deck_thickness + 0.10);
        let footing = levels
            .into_iter()
            .fold(deck.bed_y - 0.75, |f, y| f.min(y - 0.65));
        section.deck_band(a, b, w, [footing; 2], levels, abutment_tint, abutment_tint);
    };
    let abutment_depth = 0.90_f64.min(length * 0.22);
    pier(0., abutment_depth, width);
    pier(length - abutment_depth, length, width);
    if length > 14. {
        let n = (length / 11.).floor() as usize;
        for idx in 1..=n {
            let center = length * (idx as f64 / (n + 1) as f64);
            pier(center - 0.35, center + 0.35, width * 0.86);
        }
    }
    let spacing = if lod == Lod::Far {
        6.
    } else if crossing.is_county {
        2.5
    } else {
        3.
    };
    for edge in edges {
        for s in axis.repeats(spacing, 0.1) {
            if !exposed(s, edge) {
                continue;
            }
            let y = deck.height_at(s, edge);
            section.bar(
                (s - 0.07).max(0.),
                (s + 0.07).min(length),
                edge,
                0.11,
                [y + 0.20, y + rail_h - 0.04],
                rail,
            );
        }
    }
    if !crossing.is_county && lod != Lod::Far {
        for s in axis.repeats(8., 3.) {
            let end = (s + 2.7).min(length);
            if end > s && exposed(s, 0.) {
                // Split at survey rows so the stripe never dives under a crest.
                for [a, b] in deck.intervals() {
                    let (lo, hi) = (s.max(a), end.min(b));
                    if hi > lo {
                        let corners = [at(lo, -0.05), at(lo, 0.05), at(hi, 0.05), at(hi, -0.05)];
                        section.face(corners.map(|p| p + DVec3::Y * 0.010), stripe);
                    }
                }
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

    fn window(self) -> [f64; 2] {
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
        [min, max]
    }

    fn repeats(self, spacing: f64, margin: f64) -> impl Iterator<Item = f64> {
        let [min, max] = self.window();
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

    fn face<const N: usize>(&mut self, corners: [DVec3; N], tint: Tint) {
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
fn clip_to_chunk<const N: usize>(corners: [DVec3; N]) -> Vec<DVec3> {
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
    use worldgen::regional::BridgeCrossing;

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
            let deck = RoadDeck::level(crossing, [44.2, 44.5], 42.).unwrap();
            draw_crossing(
                &deck,
                &[],
                Point::new(0, 0),
                &mut batch,
                [0.4; 3],
                Lod::Near,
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

    #[test]
    fn road_triangles_and_ground_support_match_across_rebased_chunks() {
        // Discover the crossing on the public road survey. No start or end
        // coordinates from a showcase are part of this test.
        fn sample(
            w: &worldgen::regional::RegionalWorld,
            limit: usize,
        ) -> Vec<worldgen::regional::BridgeSpan> {
            let mut spans = Vec::new();
            for road in w.atlas().roads() {
                for pair in road.points.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let n = (a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) / 16).max(1);
                    for i in 0..=n {
                        let t = f64::from(i) / f64::from(n);
                        let p = Point::new(
                            a.x + (f64::from(b.x - a.x) * t).round() as i32,
                            a.y + (f64::from(b.y - a.y) * t).round() as i32,
                        );
                        for span in w.bridge_spans_in_chunk(p.chunk()) {
                            if spans.contains(&span) {
                                continue;
                            }
                            spans.push(span);
                            if spans.len() == limit {
                                return spans;
                            }
                        }
                    }
                }
            }
            spans
        }
        use worldgen::regional::{PCG_V3_REGION_GENERATOR_VERSION as V3, RegionalWorld};
        for seed in [42, 573114, 99173] {
            let w = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
            let spans = sample(&w, 8);
            let (mut decks, mut witness, mut joins) = (0, 0, 0);
            for span in spans {
                let delta = DVec2::from_array(span.end) - DVec2::from_array(span.start);
                let n = (delta.length() / 8.).ceil() as u32;
                let mut previous = None;
                for i in 0..=n {
                    let p = DVec2::from_array(span.start) + delta * (f64::from(i) / f64::from(n));
                    let chunk = Point::new(p.x.round() as i32, p.y.round() as i32).chunk();
                    if previous == Some(chunk) {
                        continue;
                    }
                    if previous.is_some() {
                        joins += 1;
                    }
                    previous = Some(chunk);
                    let set = w.road_decks_in_chunk(chunk);
                    let deck = set
                        .iter()
                        .find(|d| {
                            d.crossing.span.start == span.start && d.crossing.span.end == span.end
                        })
                        .unwrap();
                    let origin = chunk.origin();
                    let mut batch = Batch::default();
                    draw_crossing(deck, &set, origin, &mut batch, [0.42; 3], Lod::Near);
                    let asphalt = if deck.crossing.is_county {
                        mix_color([0.42; 3], [0.36, 0.35, 0.32], 0.80)
                    } else {
                        mix_color([0.42; 3], [0.31, 0.32, 0.31], 0.84)
                    };
                    let patch = w.ground_patch(chunk, None);
                    let mut faces = 0;
                    for tri in batch.indices.chunks_exact(3) {
                        if batch.colors[tri[0] as usize] != asphalt {
                            continue;
                        }
                        let [a, b, c] = [tri[0], tri[1], tri[2]]
                            .map(|i| DVec3::from(batch.positions[i as usize].map(f64::from)));
                        let center = (a + b + c) / 3.;
                        let x = f64::from(origin.x) + center.x;
                        let z = f64::from(origin.y) + center.z;
                        let Some(support) = deck.contact(x, z) else {
                            assert!((b - a).cross(c - a).length() < 1.0e-5);
                            continue;
                        };
                        assert!(
                            (center.y - f64::from(support.height_m)).abs() < 0.00004,
                            "{seed} {center:?} {support:?}"
                        );
                        if worldgen::regional::contact_chunk(x, z) == chunk {
                            let y = patch.surface_y(x, z, 0.);
                            assert!(
                                (y - support.height_m).abs() < 0.025,
                                "{seed} {x},{z} {y} {support:?}"
                            );
                        }
                        faces += 1;
                    }
                    assert!(faces > 0);
                    witness += faces;
                    decks += 1;
                }
            }
            assert!(witness > 100 && joins > 0 && decks > 8);
            eprintln!(
                "{seed} {decks} deck sections, {joins} chunk joins, {witness} centroid matches"
            );
        }
    }
}
