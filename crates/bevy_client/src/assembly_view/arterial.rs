//! Sub-tile shoulders and centreline markings for stitched diagonal arterials.

use bevy::math::DVec2;
use worldgen::{CHUNK_SIZE, Point, Terrain, regional::RoadSpan};

use super::{Batch, Lod, Tint, color, mix_color};

#[path = "arterial/edges.rs"]
mod edges;
pub(super) use edges::StitchedEdges;

const DASH_LENGTH: f64 = 2.8;
const DASH_SPACING: f64 = 8.0;
const DASH_HALF_WIDTH: f64 = 0.055;
const PAINT_CLEARANCE: f64 = 2.0;
const SHOULDER_HEIGHT: f64 = 0.002;
const PAINT_HEIGHT: f64 = 0.006;

pub(super) struct ArterialSurface {
    origin: Point,
    alignments: Vec<Alignment>,
    asphalt: Tint,
    shoulder: Tint,
    paint: Tint,
}

#[derive(Default)]
pub(super) struct PaintedTile {
    pub(super) replaces_markings: bool,
    pub(super) covers_verge: bool,
}

impl ArterialSurface {
    pub(super) fn new(
        origin: Point,
        spans: Vec<RoadSpan>,
        road_color: [f32; 3],
        mut terrain_at: impl FnMut(Point) -> Terrain,
    ) -> Self {
        let asphalt = mix_color(road_color, [0.31, 0.32, 0.31], 0.84);
        let edge = color([0.43, 0.43, 0.39], 1.0);
        Self {
            origin,
            alignments: spans
                .into_iter()
                .filter_map(|span| Alignment::new(span, origin, &mut terrain_at, false))
                .collect(),
            asphalt,
            shoulder: std::array::from_fn(|i| asphalt[i] + 0.34 * (edge[i] - asphalt[i])),
            paint: color([0.71, 0.59, 0.30], 1.0),
        }
    }

    /// Return the paint and verge coverage of the rendered tile fragments.
    pub(super) fn draw_tile(
        &self,
        decor: &mut Batch,
        point: Point,
        terrain: Terrain,
        lod: Lod,
    ) -> PaintedTile {
        if !matches!(
            terrain,
            Terrain::Road | Terrain::Grass | Terrain::Field | Terrain::Sand | Terrain::Forest
        ) {
            return PaintedTile::default();
        }
        let tile = to_vec(point) - to_vec(self.origin);
        let Some((alignment, center)) = self
            .alignments
            .iter()
            .map(|alignment| (alignment, alignment.project(tile)))
            .filter(|(alignment, center)| {
                let reach = alignment.corner_reach;
                center.x >= -reach
                    && center.x <= alignment.length + reach
                    && center.y.abs() <= alignment.half_width + 2.0 * reach
            })
            .min_by(|(_, a), (_, b)| a.y.abs().total_cmp(&b.y.abs()))
        else {
            return PaintedTile::default();
        };

        let width = alignment.half_width;
        let reach = alignment.corner_reach;
        let lateral = center.y.abs();
        let on_arterial = terrain == Terrain::Road
            && lateral <= width + 1.0e-9
            && (0.0..=alignment.length).contains(&center.x);

        // Extend only the shoulder by the projection of a half-tile diagonal.
        // This covers raster-road corners while the 1m collision stays intact.
        let shoulder = if lateral + 2.0 * reach > width && (terrain != Terrain::Road || on_arterial)
        {
            let side = if center.y < 0.0 { -1.0 } else { 1.0 };
            let inner = width - reach;
            let outer = width + reach;
            let across = if side < 0.0 {
                [-outer, -inner]
            } else {
                [inner, outer]
            };
            alignment.patch(
                decor,
                tile,
                [[0.0, alignment.length], across],
                SHOULDER_HEIGHT,
                |point| {
                    let weight = ((alignment.project(point).y.abs() - inner) / (outer - inner))
                        .clamp(0.0, 1.0) as f32;
                    std::array::from_fn(|i| {
                        self.asphalt[i] + weight * (self.shoulder[i] - self.asphalt[i])
                    })
                },
            )
        } else {
            false
        };

        if on_arterial && lod != Lod::Far && lateral <= DASH_HALF_WIDTH + reach {
            alignment.paint(decor, tile, center.x, PAINT_HEIGHT, self.paint);
        }
        PaintedTile {
            replaces_markings: on_arterial,
            covers_verge: shoulder && terrain != Terrain::Road,
        }
    }
}

struct Alignment {
    start: DVec2,
    axis: DVec2,
    normal: DVec2,
    length: f64,
    half_width: f64,
    corner_reach: f64,
    dashes: Vec<f64>,
}

impl Alignment {
    fn new(
        span: RoadSpan,
        origin: Point,
        terrain_at: &mut impl FnMut(Point) -> Terrain,
        joined: bool,
    ) -> Option<Self> {
        let from = to_vec(span.start);
        let to = to_vec(span.end);
        let (start, end) = if (from.x, from.y) <= (to.x, to.y) {
            (from, to)
        } else {
            (to, from)
        };
        let delta = end - start;
        let length = delta.length();
        if length == 0.0 || span.half_width <= 0 || (!joined && (delta.x == 0.0 || delta.y == 0.0))
        {
            return None;
        }
        let axis = delta / length;
        let normal = DVec2::new(-axis.y, axis.x);
        let corner_reach = axis.abs().element_sum() * 0.5;
        let half_width = f64::from(span.half_width);
        let mut alignment = Self {
            start: start - to_vec(origin),
            axis,
            normal,
            length,
            half_width,
            corner_reach,
            dashes: Vec::new(),
        };

        let half = f64::from(CHUNK_SIZE) * 0.5;
        let center = DVec2::splat(half - 0.5);
        let along = alignment.project(center).x;
        let reach = corner_reach * 2.0 * half;
        let pause = if joined {
            PAINT_CLEARANCE.max(half_width)
        } else {
            PAINT_CLEARANCE
        };
        let first = ((along - reach - DASH_LENGTH).max(pause) / DASH_SPACING).ceil() as i64;
        let last =
            ((along + reach).min(length - pause - DASH_LENGTH) / DASH_SPACING).floor() as i64;
        for index in first..=last {
            let begin = index as f64 * DASH_SPACING;
            let at = |along: f64, across: f64| {
                let p = start + axis * along + normal * across;
                Point::new(p.x.round() as i32, p.y.round() as i32)
            };
            let mid = begin + DASH_LENGTH * 0.5;
            let dry = [
                begin - PAINT_CLEARANCE,
                mid,
                begin + DASH_LENGTH + PAINT_CLEARANCE,
            ]
            .into_iter()
            .all(|along| terrain_at(at(along, 0.0)) == Terrain::Road);
            let side = half_width + PAINT_CLEARANCE;
            let clear = dry
                && [-side, side].into_iter().all(|across| {
                    !matches!(terrain_at(at(mid, across)), Terrain::Road | Terrain::Bridge)
                });
            if clear {
                alignment.dashes.push(begin);
            }
        }
        Some(alignment)
    }

    fn paint(&self, decor: &mut Batch, tile: DVec2, along: f64, height: f64, tint: Tint) {
        for &start in &self.dashes {
            let end = start + DASH_LENGTH;
            if start < along + self.corner_reach && end > along - self.corner_reach {
                self.patch(
                    decor,
                    tile,
                    [[start, end], [-DASH_HALF_WIDTH, DASH_HALF_WIDTH]],
                    height,
                    |_| tint,
                );
            }
        }
    }

    fn project(&self, point: DVec2) -> DVec2 {
        let delta = point - self.start;
        DVec2::new(delta.dot(self.axis), delta.dot(self.normal))
    }

    fn patch(
        &self,
        batch: &mut Batch,
        tile: DVec2,
        [[start, end], [near, far]]: [[f64; 2]; 2],
        height: f64,
        tint: impl Fn(DVec2) -> Tint,
    ) -> bool {
        let mut polygon = [DVec2::ZERO; 8];
        let mut clipped = polygon;
        polygon[..4].copy_from_slice(
            &[(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)]
                .map(|(x, y)| tile + DVec2::new(x, y)),
        );
        let mut len = 4;
        // A tile clipped by four straight half-planes has at most eight vertices.
        for (direction, edge) in [
            (self.axis, start),
            (-self.axis, -end),
            (self.normal, near),
            (-self.normal, -far),
        ] {
            let distance = |point: DVec2| (point - self.start).dot(direction) - edge;
            let mut previous = polygon[len - 1];
            let mut a = distance(previous);
            let mut used = 0;
            for &current in &polygon[..len] {
                let b = distance(current);
                if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                    clipped[used] = previous.lerp(current, a / (a - b));
                    used += 1;
                }
                if b >= 0.0 {
                    clipped[used] = current;
                    used += 1;
                }
                previous = current;
                a = b;
            }
            if used < 3 {
                return false;
            }
            len = used;
            std::mem::swap(&mut polygon, &mut clipped);
        }

        let first = batch.positions.len() as u32;
        for &point in &polygon[..len] {
            batch
                .positions
                .push([point.x as f32, height as f32, point.y as f32]);
            batch.normals.push([0.0, 1.0, 0.0]);
            batch.colors.push(tint(point));
        }
        for i in 1..len as u32 - 1 {
            batch.indices.extend([first, first + i, first + i + 1]);
        }
        true
    }
}

fn to_vec(point: Point) -> DVec2 {
    DVec2::new(f64::from(point.x), f64::from(point.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagonal() -> RoadSpan {
        RoadSpan {
            start: Point::new(-22, -14),
            end: Point::new(20, 10),
            half_width: 4,
        }
    }

    fn terrain(point: Point) -> Terrain {
        let span = diagonal();
        let axis = (to_vec(span.end) - to_vec(span.start)).normalize();
        let normal = DVec2::new(-axis.y, axis.x);
        if (to_vec(point) - to_vec(span.start)).dot(normal).abs() <= f64::from(span.half_width) {
            Terrain::Road
        } else {
            Terrain::Grass
        }
    }

    #[test]
    fn diagonal_shoulders_and_markings_share_vertices_across_signed_chunks() {
        let boundary = |origin: Point| {
            let view = ArterialSurface::new(origin, vec![diagonal()], [0.42; 3], terrain);
            let mut decor = Batch::default();
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let point = Point::new(origin.x + x, origin.y + z);
                    view.draw_tile(&mut decor, point, terrain(point), Lod::Mid);
                }
            }
            let mut vertices: Vec<_> = decor
                .positions
                .iter()
                .zip(decor.colors)
                .filter(|(p, _)| p[0] + origin.x as f32 == -0.5)
                .map(|(p, tint)| {
                    (
                        ((p[2] + origin.y as f32) * 10_000.0).round() as i32,
                        (p[1] * 10_000.0).round() as i32,
                        (tint[0] * 10_000.0).round() as i32,
                    )
                })
                .collect();
            vertices.sort_unstable();
            vertices.dedup();
            vertices
        };
        let left = boundary(Point::new(-24, -24));
        assert!(left.iter().any(|&(_, h, _)| h == 20));
        assert!(left.iter().any(|&(_, h, _)| h == 60));
        assert_eq!(left, boundary(Point::new(0, -24)));
    }

    #[test]
    fn shoulders_follow_analytic_edge_past_tile_corners() {
        let origin = Point::new(0, 0);
        let view = ArterialSurface::new(origin, vec![diagonal()], [0.42; 3], terrain);
        let alignment = &view.alignments[0];
        let point = Point::new(10, 9);
        let mut decor = Batch::default();
        assert_eq!(terrain(point), Terrain::Grass);
        let painted = view.draw_tile(&mut decor, point, terrain(point), Lod::Far);
        assert!(!painted.replaces_markings);
        assert!(painted.covers_verge);
        let outer = alignment.half_width + alignment.corner_reach;
        assert!(decor.positions.iter().any(|p| {
            let lateral = alignment
                .project(DVec2::new(f64::from(p[0]), f64::from(p[2])))
                .y;
            (lateral.abs() - outer).abs() < 1.0e-6
        }));
        let vertex_count = decor.positions.len();
        for terrain in [
            Terrain::Bridge,
            Terrain::Water,
            Terrain::Pavement,
            Terrain::Floor,
        ] {
            let painted = view.draw_tile(&mut decor, point, terrain, Lod::Near);
            assert!(!painted.replaces_markings);
            assert!(!painted.covers_verge);
        }
        assert_eq!(vertex_count, decor.positions.len());
    }

    #[test]
    fn lane_markings_pause_at_intersections_and_bridge_approaches() {
        let origin = Point::new(-24, -24);
        let make = |extra: Option<Terrain>| {
            ArterialSurface::new(origin, vec![diagonal()], [0.42; 3], |point| {
                if let Some(terrain) = extra.filter(|_| point.x.abs() <= 3) {
                    return terrain;
                }
                terrain(point)
            })
        };
        let normal = make(None);
        let junction = make(Some(Terrain::Road));
        let crossing = make(Some(Terrain::Bridge));
        assert!(normal.alignments[0].dashes.contains(&24.0));
        assert!(!junction.alignments[0].dashes.contains(&24.0));
        assert!(!crossing.alignments[0].dashes.contains(&24.0));
        assert!(junction.alignments[0].dashes.contains(&8.0));
        assert!(crossing.alignments[0].dashes.contains(&8.0));
    }
}
