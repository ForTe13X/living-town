//! Pave and mark the signed sweep of an urban approach in chunk-owned pieces.

use super::*;
use std::collections::{HashMap, HashSet};
use worldgen::regional::{CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION, UrbanApproachCurve};

const PAVING_HEIGHT: f32 = 0.002;
const PAINT_HEIGHT: f32 = 0.007;
const HALF_WIDTH: f32 = 3.5;
const INNER_EDGE: f32 = HALF_WIDTH - 0.36;
const SHOULDER: f32 = 4.12;
const DASH_LENGTH: f32 = 2.2;
const DASH_SPACING: f32 = 6.6;
const DASH_HALF_WIDTH: f32 = 0.067;
const GATE_PAUSE: f32 = 2.0;

#[derive(Clone, Copy)]
struct Stamp<'a> {
    curve: &'a UrbanApproachCurve,
    length: f32,
    road: bool,
}

pub(super) struct ChunkCurves<'a> {
    origin: Point,
    cells: HashMap<Point, Stamp<'a>>,
    asphalt: Tint,
    road_edge: Tint,
    gravel: Tint,
    grass: Tint,
}

impl<'a> ChunkCurves<'a> {
    pub(super) fn new(world: &'a Sandbox, coord: ChunkCoord, kit: &Kit) -> Self {
        let origin = coord.origin();
        let mut cells = HashMap::new();
        if world.generation_version() >= CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION
            && let WorldSource::Region(region) = world.worldgen()
        {
            let mut seen = HashSet::new();
            // The asphalt index owns exact road chunks. Its shoulder can reach an adjacent chunk.
            for dx in [-CHUNK_SIZE, 0, CHUNK_SIZE] {
                for dz in [-CHUNK_SIZE, 0, CHUNK_SIZE] {
                    let neighbor = Point::new(origin.x + dx, origin.y + dz).chunk();
                    for district in region.urban_districts_in_chunk(neighbor) {
                        if !seen.insert(district.id) {
                            continue;
                        }
                        for curve in district.approach_curves() {
                            let length = curve.project(curve.waypoints[3]).along_metres;
                            for &p in curve.reserved_cells().iter().filter(|p| p.chunk() == coord) {
                                cells.insert(
                                    p,
                                    Stamp {
                                        curve,
                                        length,
                                        road: curve.asphalt_cells().binary_search(&p).is_ok(),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
        Self {
            origin,
            cells,
            asphalt: mix_color(kit.style(Role::Road).color, [0.33, 0.335, 0.327], 0.77),
            road_edge: color([0.365, 0.354, 0.325], 1.0),
            gravel: color([0.45, 0.425, 0.368], 1.0),
            grass: color(kit.style(Role::Grass).color, 0.94),
        }
    }

    pub(super) fn reserves(&self, point: Point) -> bool {
        self.cells.contains_key(&point)
    }

    pub(super) fn draw_tile(
        &self,
        geom: &mut ChunkGeometry,
        point: Point,
        terrain: Terrain,
        lod: Lod,
        seed: u64,
    ) -> bool {
        let Some(&stamp) = self.cells.get(&point) else {
            return false;
        };
        let road = terrain == Terrain::Road && stamp.road;
        if !road
            && !matches!(
                terrain,
                Terrain::Grass | Terrain::Field | Terrain::Forest | Terrain::Sand
            )
        {
            return false;
        }
        let base = Vec2::new(
            (point.x - self.origin.x) as f32,
            (point.y - self.origin.y) as f32,
        );
        if road {
            let ground = if geom.habitat_trees {
                geom.ground_surfaces.with(Surface::Grass)
            } else {
                &mut geom.ground
            };
            ground.horizontal(Vec3::new(base.x, 0., base.y), Vec2::ONE, self.grass);
        }
        let mut draw = |patch: TilePatch| {
            self.draw_patch(geom, &patch, stamp, road, lod, seed);
        };
        let project = |offset| stamp.project(point, offset);
        if stamp.curve.is_rounded() {
            for patch in TilePatch::rounded(base, project) {
                draw(patch);
            }
        } else {
            draw(TilePatch::new(base, project));
        }
        road
    }

    fn draw_patch(
        &self,
        geom: &mut ChunkGeometry,
        patch: &TilePatch,
        stamp: Stamp<'_>,
        road: bool,
        lod: Lod,
        seed: u64,
    ) {
        let station = if road {
            [f32::NEG_INFINITY, f32::INFINITY]
        } else {
            [0.0, stamp.length]
        };
        let gravel_edge = if geom.blended_road_shoulders {
            SHOULDER - county_edges::SHOULDER_FEATHER as f32
        } else {
            SHOULDER
        };
        let asphalt = county_edges::batch(geom, Surface::Asphalt);
        for (lateral, tint) in [
            ([-INNER_EDGE, INNER_EDGE], self.asphalt),
            ([-HALF_WIDTH, -INNER_EDGE], self.road_edge),
            ([INNER_EDGE, HALF_WIDTH], self.road_edge),
        ] {
            patch.draw(asphalt, station, lateral, PAVING_HEIGHT, tint);
        }
        let fade = GATE_PAUSE.min(stamp.length * 0.5);
        let middle = [fade, stamp.length - fade];
        let opaque = if geom.blended_road_shoulders {
            middle
        } else {
            station
        };
        let gravel = county_edges::batch(geom, Surface::Gravel);
        let cores = [[-gravel_edge, -HALF_WIDTH], [HALF_WIDTH, gravel_edge]];
        for lateral in cores {
            patch.draw(gravel, opaque, lateral, PAVING_HEIGHT, self.gravel);
        }

        if geom.blended_road_shoulders {
            // The taper also runs along both gates so the gravel can meet the next street.
            let batch = geom.ground_surfaces.with(Surface::ShoulderGravel);
            let fringes = [[-SHOULDER, -gravel_edge], [gravel_edge, SHOULDER]];
            let shade = |metric: Vec2| {
                let end = metric.x.min(stamp.length - metric.x);
                let cap = (end / fade).clamp(0.0, 1.0);
                let edge = ((SHOULDER - metric.y.abs()) / (SHOULDER - gravel_edge)).clamp(0.0, 1.0);
                county_edges::shoulder_tint(self.gravel, f64::from(cap * edge))
            };
            for lateral in fringes {
                patch.draw_tinted(batch, middle, lateral, PAVING_HEIGHT, shade);
            }
            for cap in [[0.0, fade], [stamp.length - fade, stamp.length]] {
                for lateral in cores.into_iter().chain(fringes) {
                    patch.draw_tinted(batch, cap, lateral, PAVING_HEIGHT, shade);
                }
            }
        }
        if road && lod != Lod::Far {
            let [min, max] = patch.range(0);
            let first = ((min - GATE_PAUSE - DASH_LENGTH) / DASH_SPACING).ceil() as i32;
            let last = ((max - GATE_PAUSE) / DASH_SPACING).floor() as i32;
            for dash in first.max(0)..=last {
                let start = GATE_PAUSE + dash as f32 * DASH_SPACING;
                let end = start + DASH_LENGTH;
                if end > stamp.length - GATE_PAUSE {
                    continue;
                }
                let wear = visual_sample(seed ^ dash as u64, stamp.curve.waypoints[0]);
                patch.draw(
                    &mut geom.decor,
                    [start, end],
                    [-DASH_HALF_WIDTH, DASH_HALF_WIDTH],
                    PAINT_HEIGHT,
                    color([0.70, 0.605, 0.36], 0.82 + 0.18 * unit(wear)),
                );
            }
        }
    }
}

impl Stamp<'_> {
    fn project(self, point: Point, offset: Vec2) -> Vec2 {
        let sample = self.curve.project_offset(point, offset.to_array());
        let along = sample.along_metres;
        let tangent = Vec2::from_array(sample.tangent);
        let from = |anchor: Point| {
            Vec2::new((point.x - anchor.x) as f32, (point.y - anchor.y) as f32) + offset
        };
        // Restore the signed distances past the two capped gates. Neighboring natural
        // tiles may carry the shoulder only within the curve's longitudinal extent.
        let along = if along == 0.0 {
            along + from(self.curve.waypoints[0]).dot(tangent).min(0.0)
        } else if along == self.length {
            along + from(self.curve.waypoints[3]).dot(tangent).max(0.0)
        } else {
            along
        };
        Vec2::new(along, sample.lateral_metres)
    }
}

#[derive(Clone, Copy, Default)]
struct Vertex {
    offset: Vec2,
    metric: Vec2,
}

struct TilePatch {
    base: Vec2,
    corners: [Vertex; 4],
}

impl TilePatch {
    fn new(base: Vec2, project: impl Fn(Vec2) -> Vec2) -> Self {
        let corners = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)]
            .map(|(x, z)| Vec2::new(x, z))
            .map(|offset| Vertex {
                offset,
                metric: project(offset),
            });
        Self { base, corners }
    }

    fn rounded(base: Vec2, project: impl Fn(Vec2) -> Vec2) -> [Self; 4] {
        // Fit tighter bends and paint using four half-metre patches. Adjacent
        // tiles still evaluate the same projection at every shared edge vertex.
        let offsets = [-0.5, 0.0, 0.5];
        let grid = offsets.map(|x| {
            offsets.map(|z| {
                let offset = Vec2::new(x, z);
                Vertex {
                    offset,
                    metric: project(offset),
                }
            })
        });
        [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(x, z)| Self {
            base,
            corners: [
                grid[x][z],
                grid[x][z + 1],
                grid[x + 1][z + 1],
                grid[x + 1][z],
            ],
        })
    }

    fn range(&self, axis: usize) -> [f32; 2] {
        self.corners
            .iter()
            .fold([f32::INFINITY, f32::NEG_INFINITY], |[min, max], v| {
                [min.min(v.metric[axis]), max.max(v.metric[axis])]
            })
    }

    fn draw(&self, batch: &mut Batch, station: [f32; 2], lateral: [f32; 2], y: f32, tint: Tint) {
        self.draw_tinted(batch, station, lateral, y, |_| tint);
    }

    fn draw_tinted(
        &self,
        batch: &mut Batch,
        station: [f32; 2],
        lateral: [f32; 2],
        y: f32,
        tint: impl Fn(Vec2) -> Tint,
    ) {
        let bands = [station, lateral];
        for (axis, [lo, hi]) in bands.into_iter().enumerate() {
            let [first, last] = self.range(axis);
            if last <= lo || first >= hi {
                return;
            }
        }
        // Nearest-span projection can change across a tile. Interpolating within
        // two triangles keeps the clipped pieces convex, even at a real bend.
        for triangle in [[0, 1, 2], [0, 2, 3]] {
            self.draw_triangle(batch, triangle.map(|i| self.corners[i]), bands, y, &tint);
        }
    }

    fn draw_triangle(
        &self,
        batch: &mut Batch,
        triangle: [Vertex; 3],
        bands: [[f32; 2]; 2],
        y: f32,
        tint: &impl Fn(Vec2) -> Tint,
    ) {
        let mut polygon = [Vertex::default(); 8];
        let mut clipped = polygon;
        polygon[..3].copy_from_slice(&triangle);
        let mut count = 3;
        for (axis, [low, high]) in bands.into_iter().enumerate() {
            for (edge, sign) in [(low, 1.0), (high, -1.0)] {
                if !edge.is_finite() {
                    continue;
                }
                let mut used = 0;
                let mut previous = polygon[count - 1];
                let mut a = sign * (previous.metric[axis] - edge);
                for &current in &polygon[..count] {
                    let b = sign * (current.metric[axis] - edge);
                    if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                        // Shared edges get the same interpolation even when visited in reverse.
                        let (lo, hi) = if a < 0.0 {
                            (previous, current)
                        } else {
                            (current, previous)
                        };
                        let t = (edge - lo.metric[axis]) / (hi.metric[axis] - lo.metric[axis]);
                        let mut metric = lo.metric.lerp(hi.metric, t);
                        metric[axis] = edge;
                        clipped[used] = Vertex {
                            offset: lo.offset.lerp(hi.offset, t),
                            metric,
                        };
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
                    return;
                }
                count = used;
                std::mem::swap(&mut polygon, &mut clipped);
            }
        }
        let first = batch.positions.len() as u32;
        for vertex in &polygon[..count] {
            let p = self.base + vertex.offset;
            batch.positions.push([p.x, y, p.y]);
            batch.normals.push(Vec3::Y.to_array());
            batch.colors.push(tint(vertex.metric));
        }
        for i in 1..count as u32 - 1 {
            batch.indices.extend([first, first + i, first + i + 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_edge_strips_agree_at_both_signed_chunk_axes() {
        for (a, b) in [
            (Vec2::new(-1.0, -2.0), Vec2::new(0.0, -2.0)),
            (Vec2::new(-2.0, -1.0), Vec2::new(-2.0, 0.0)),
        ] {
            let axis = if a.x == b.x { 1 } else { 0 };
            let seam = (a[axis] + b[axis]) * 0.5;
            let rail = (a + b) * 0.5;
            let tangent = Vec2::new(0.832_050_3, 0.554_700_2);
            let mark = |center| {
                let patch = TilePatch::new(center, |offset| {
                    let r = center + offset - rail;
                    Vec2::new(tangent.dot(r), tangent.perp_dot(r))
                });
                let mut batch = Batch::default();
                patch.draw(
                    &mut batch,
                    [-0.9, 0.9],
                    [-0.21, 0.21],
                    PAVING_HEIGHT,
                    [1.0; 4],
                );
                let mut edge: Vec<_> = batch
                    .positions
                    .iter()
                    .filter_map(|v| {
                        let p = Vec2::new(v[0], v[2]);
                        (p[axis] == seam).then_some(p[1 - axis])
                    })
                    .collect();
                edge.sort_by(f32::total_cmp);
                edge.dedup();
                edge
            };
            let [left, right] = [mark(a), mark(b)];
            assert_eq!(left.len(), 2);
            assert_eq!(left, right);
        }
    }

    #[test]
    fn rounded_half_metre_patches_share_shaped_edges_on_both_axes() {
        for axis in [0, 1] {
            let a = Vec2::new(-2.0, -2.0);
            let b = a + [Vec2::X, Vec2::Y][axis];
            let rail = (a + b) * 0.5;
            let mark = |center| {
                let mut batch = Batch::default();
                for patch in TilePatch::rounded(center, |offset| {
                    let relative = center + offset - rail;
                    let [along, side] = [relative[axis], relative[1 - axis]];
                    Vec2::new(along, side + 0.11 - 0.24 * along - 0.18 * along * along)
                }) {
                    patch.draw(
                        &mut batch,
                        [-0.9, 0.9],
                        [-0.21, 0.21],
                        PAVING_HEIGHT,
                        [1.0; 4],
                    );
                }
                let mut edge: Vec<_> = batch
                    .positions
                    .iter()
                    .filter_map(|v| {
                        let p = Vec2::new(v[0], v[2]);
                        (p[axis] == rail[axis]).then_some(p[1 - axis])
                    })
                    .collect();
                edge.sort_by(f32::total_cmp);
                edge.dedup();
                edge
            };
            let [left, right] = [mark(a), mark(b)];
            assert_eq!(left.len(), 3);
            assert_eq!(left, right);
        }
    }

    #[test]
    fn dash_ends_are_perpendicular_to_the_projected_road_axis() {
        for tangent in [
            Vec2::new(4.0, -3.0),
            Vec2::new(3.0, 4.0),
            Vec2::new(-4.0, 3.0),
        ] {
            let tangent = tangent.normalize();
            let patch = TilePatch::new(Vec2::ZERO, |offset| {
                Vec2::new(tangent.dot(offset), tangent.perp_dot(offset))
            });
            let mut batch = Batch::default();
            patch.draw(
                &mut batch,
                [-0.23, 0.23],
                [-DASH_HALF_WIDTH, DASH_HALF_WIDTH],
                PAINT_HEIGHT,
                [1.0; 4],
            );
            assert!(!batch.indices.is_empty());
            for cap in [-0.23_f32, 0.23] {
                let mut cross: Vec<_> = batch
                    .positions
                    .iter()
                    .filter_map(|p| {
                        let offset = Vec2::new(p[0], p[2]);
                        ((offset.dot(tangent) - cap).abs() < 0.0001)
                            .then_some(tangent.perp_dot(offset))
                    })
                    .collect();
                cross.sort_by(f32::total_cmp);
                assert!((cross.first().unwrap() + DASH_HALF_WIDTH).abs() < 0.0001);
                assert!((cross.last().unwrap() - DASH_HALF_WIDTH).abs() < 0.0001);
            }
            for tri in batch.indices.chunks_exact(3) {
                let [a, b, c] =
                    [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(batch.positions[i as usize]));
                assert!((b - a).cross(c - a).y > 0.0);
            }
        }
    }
}
