//! Clip the union of stitched road legs to the tiles that own their finish.

use std::collections::BTreeMap;

use bevy::math::DVec2;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, Terrain, regional::RoadSpan};

use super::{Alignment, DASH_HALF_WIDTH, to_vec};
use crate::assembly_view::{
    ChunkGeometry, Kit, Lod, Role, Surface, Tint, color, county_edges, mix_color,
};

const CORNER_REACH: f64 = std::f64::consts::FRAC_1_SQRT_2;
const SHOULDER: f64 = 0.24;
const ASPHALT_Y: f32 = worldgen::regional::nav_topology::NON_GRID_ROAD_SURFACE_OFFSET_M;
const GRAVEL_Y: f32 = 0.012;
const PAINT_Y: f64 = 0.025;

pub(in crate::assembly_view) struct StitchedEdges {
    origin: Point,
    axes: Vec<Axis>,
    paint_axes: Vec<Alignment>,
    backing: BTreeMap<Point, Terrain>,
    asphalt: Tint,
    gravel: Tint,
}

impl StitchedEdges {
    pub(in crate::assembly_view) fn new(
        coord: ChunkCoord,
        spans: Vec<RoadSpan>,
        kit: &Kit,
        mut terrain_at: impl FnMut(Point) -> Terrain,
        substrate: impl FnMut(Point) -> Option<Terrain>,
    ) -> Self {
        let origin = coord.origin();
        let axes: Vec<_> = spans.iter().copied().filter_map(Axis::new).collect();
        let backing = backing_cells(origin, &axes, substrate);
        let paint_axes = if backing.is_empty() {
            Vec::new()
        } else {
            spans
                .into_iter()
                .filter_map(|span| Alignment::new(span, origin, &mut terrain_at, true))
                .collect()
        };
        Self {
            origin,
            axes,
            paint_axes,
            backing,
            asphalt: mix_color(kit.style(Role::Road).color, [0.31, 0.32, 0.31], 0.84),
            gravel: color([0.41, 0.395, 0.36], 1.0),
        }
    }

    pub(in crate::assembly_view) fn backing_terrain(&self, point: Point) -> Option<Terrain> {
        self.backing.get(&point).copied()
    }

    #[allow(dead_code)]
    pub(in crate::assembly_view) fn draw_tile(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        lod: Lod,
    ) -> bool {
        self.draw_tile_with_paint(geom, point, lod, true)
    }

    pub(in crate::assembly_view) fn draw_tile_with_paint(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        lod: Lod,
        allow_paint: bool,
    ) -> bool {
        if !self.backing.contains_key(&point) {
            return false;
        }
        let center = to_vec(point);
        let origin = to_vec(self.origin);
        let distance = |point| edge_distance(&self.axes, point);
        let center_distance = distance(center);
        let graded = geom.relief.is_some();
        if center_distance + CORNER_REACH <= 0. {
            county_edges::fill_tile(
                county_edges::batch(geom, Surface::Asphalt),
                center - origin,
                ASPHALT_Y,
                self.asphalt,
                graded,
            );
        } else {
            let field = county_edges::TileField::from_distance(center, distance);
            if !field.reaches(SHOULDER) {
                return false;
            }
            field.draw_gravel_surface(geom, origin, SHOULDER, GRAVEL_Y, self.gravel, graded);
            field.draw_surface(
                county_edges::batch(geom, Surface::Asphalt),
                origin,
                0.,
                ASPHALT_Y,
                self.asphalt,
                graded,
            );
        }
        // Only paint centerline dashes on actual asphalt tiles (`center_distance <= 0.0`) and
        // never inside `non_grid_towns` cores or civic plazas (`allow_paint == false`).
        if lod != Lod::Far && allow_paint && center_distance <= 0.0 {
            let tile = center - origin;
            if let Some((axis, projected)) = self
                .paint_axes
                .iter()
                .map(|axis| (axis, axis.project(tile)))
                .filter(|(axis, at)| {
                    at.y.abs() <= DASH_HALF_WIDTH + axis.corner_reach
                        && (0.0..=axis.length).contains(&at.x)
                })
                .min_by(|(_, a), (_, b)| a.y.abs().total_cmp(&b.y.abs()))
            {
                axis.paint(
                    &mut geom.decor,
                    tile,
                    projected.x,
                    PAINT_Y,
                    color([0.71, 0.59, 0.30], 1.0),
                );
            }
        }
        true
    }
}

fn backing_cells(
    origin: Point,
    axes: &[Axis],
    mut substrate: impl FnMut(Point) -> Option<Terrain>,
) -> BTreeMap<Point, Terrain> {
    let mut backing = BTreeMap::new();
    if axes.is_empty() {
        return backing;
    }
    // The substrate stencil reads one tile outside the chunk.
    for z in -1..=CHUNK_SIZE {
        for x in -1..=CHUNK_SIZE {
            let point = Point::new(origin.x + x, origin.y + z);
            if edge_distance(axes, to_vec(point)) <= SHOULDER + CORNER_REACH
                && let Some(terrain) = substrate(point)
            {
                backing.insert(point, terrain);
            }
        }
    }
    backing
}

struct Axis {
    from: DVec2,
    delta: DVec2,
    length_squared: f64,
    half_width: f64,
}

impl Axis {
    fn new(span: RoadSpan) -> Option<Self> {
        let from = to_vec(span.start);
        let delta = to_vec(span.end) - from;
        let length_squared = delta.length_squared();
        (length_squared > 0. && span.half_width > 0).then_some(Self {
            from,
            delta,
            length_squared,
            half_width: f64::from(span.half_width),
        })
    }

    fn edge_distance(&self, point: DVec2) -> f64 {
        let from_start = point - self.from;
        let fraction = (from_start.dot(self.delta) / self.length_squared).clamp(0., 1.);
        (from_start - fraction * self.delta).length() - self.half_width
    }
}

fn edge_distance(axes: &[Axis], point: DVec2) -> f64 {
    axes.iter()
        .map(|axis| axis.edge_distance(point))
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::Batch;
    use bevy::prelude::Vec2;

    fn joined(origin: Point) -> Vec<Axis> {
        [
            RoadSpan {
                start: Point::new(origin.x - 11, origin.y - 5),
                end: origin,
                half_width: 3,
            },
            RoadSpan {
                start: origin,
                end: Point::new(origin.x + 10, origin.y),
                half_width: 2,
            },
        ]
        .into_iter()
        .filter_map(Axis::new)
        .collect()
    }

    fn mesh_tile(axes: &[Axis], tile: Point, width: f64) -> Batch {
        let origin = to_vec(tile.chunk().origin());
        let field = county_edges::TileField::from_distance(to_vec(tile), |point| {
            edge_distance(axes, point)
        });
        let mut mesh = Batch::default();
        field.draw(&mut mesh, origin, width, ASPHALT_Y, [1.; 4]);
        mesh
    }

    fn boundary_intervals(
        axes: &[Axis],
        origin: Point,
        normal: usize,
        after: bool,
        width: f64,
    ) -> Vec<(i32, i32)> {
        let tangent = 1 - normal;
        let base = [origin.x, origin.y];
        let seam = f64::from(base[normal]) - 0.5;
        let mut intervals = Vec::new();
        for along in -18..=17 {
            let mut point = base;
            point[normal] -= i32::from(!after);
            point[tangent] += along;
            let tile = Point::new(point[0], point[1]);
            let chunk_origin = tile.chunk().origin();
            let offsets = [chunk_origin.x, chunk_origin.y];
            let mesh = mesh_tile(axes, tile, width);
            let coordinates = |index: u32| {
                let [x, _, z] = mesh.positions[index as usize];
                [
                    f64::from(x) + f64::from(offsets[0]),
                    f64::from(z) + f64::from(offsets[1]),
                ]
            };
            for triangle in mesh.indices.chunks_exact(3) {
                for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                    let a = coordinates(triangle[i]);
                    let b = coordinates(triangle[j]);
                    if a[normal] == seam && b[normal] == seam {
                        let to_mm = |point: [f64; 2]| {
                            ((point[tangent] - f64::from(base[tangent])) * 1000.).round() as i32
                        };
                        let (a, b) = (to_mm(a), to_mm(b));
                        if a != b {
                            intervals.push((a.min(b), a.max(b)));
                        }
                    }
                }
            }
        }
        intervals.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for (a, b) in intervals {
            if let Some(last) = merged.last_mut()
                && last.1 >= a
            {
                last.1 = last.1.max(b);
            } else {
                merged.push((a, b));
            }
        }
        merged
    }

    #[test]
    fn mixed_width_diagonal_and_cardinal_join_is_continuous_across_both_signed_chunk_axes() {
        let origin = Point::new(-24_000, -48_000);
        let axes = joined(origin);
        for normal in [0, 1] {
            for width in [0., SHOULDER] {
                let a = boundary_intervals(&axes, origin, normal, false, width);
                let b = boundary_intervals(&axes, origin, normal, true, width);
                assert_eq!(a, b);
                assert_eq!(a.len(), 1);
                assert!(a[0].0 % 1000 != -500 || a[0].1 % 1000 != -500);
            }
        }
        assert!(edge_distance(&axes, to_vec(origin)) <= -2.);
        assert!(edge_distance(&axes, DVec2::new(-23_998., -48_000.)) <= -2.);
    }

    #[test]
    fn intersecting_legs_emit_a_single_layer_and_occupied_cells_keep_their_owner() {
        let origin = Point::new(-24, -48);
        let mut axes = joined(origin);
        axes.extend(joined(origin));
        let omitted = Point::new(origin.x, origin.y + 1);
        let backing = backing_cells(origin, &axes, |point| {
            (point != omitted).then_some(Terrain::Grass)
        });
        assert_eq!(backing.get(&origin), Some(&Terrain::Grass));
        assert!(!backing.contains_key(&omitted));

        for dx in -7..=7 {
            for dz in -7..=7 {
                let tile = Point::new(origin.x + dx, origin.y + dz);
                let chunk = tile.chunk().origin();
                let center = (to_vec(tile) - to_vec(chunk)).as_vec2();
                for width in [0., SHOULDER] {
                    let mesh = mesh_tile(&axes, tile, width);
                    let mut area = 0.;
                    for triangle in mesh.indices.chunks_exact(3) {
                        let [a, b, c] = [0, 1, 2].map(|i| {
                            let [x, _, z] = mesh.positions[triangle[i] as usize];
                            let point = Vec2::new(x, z);
                            assert!((point - center).abs().max_element() <= 0.5);
                            point
                        });
                        area += (b - a).perp_dot(c - a).abs() * 0.5;
                    }
                    assert!(area <= 1.0 + 1.0e-5, "{tile:?} layer area {area}");
                }
            }
        }
    }

    #[test]
    fn graded_stitched_interior_tile_matches_nine_vertex_ground_patch() {
        let center = DVec2::new(4.0, 6.0);
        let mut ungraded = Batch::default();
        county_edges::fill_tile(&mut ungraded, center, ASPHALT_Y, [1.0; 4], false);
        assert_eq!(ungraded.positions.len(), 4);
        assert_eq!(ungraded.indices.len(), 6);

        let mut graded = Batch::default();
        county_edges::fill_tile(&mut graded, center, ASPHALT_Y, [1.0; 4], true);
        assert_eq!(graded.positions.len(), 9);
        assert_eq!(graded.indices.len(), 24);
        assert!(
            graded
                .positions
                .iter()
                .all(|p| (p[1] - ASPHALT_Y).abs() < 1e-6)
        );
    }
}
