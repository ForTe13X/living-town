//! Batched skyline ground. Only the perimeter meeting the forest ring
//! needs the graded surface and the extra sample between sector corners.
use super::{
    Batch, LandUse, Point, RING3_CELL_M, RegionalWorld, TERRAIN_Y_BIAS,
    ground::{self, Grid, Relief},
};
use bevy::prelude::{Vec2, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Cutout {
    min: Point,
    max: Point,
}

impl Cutout {
    pub(super) fn new(min: Point, max: Point) -> Self {
        let world = |p: Point| {
            Point::new(
                p.x.saturating_mul(RING3_CELL_M),
                p.y.saturating_mul(RING3_CELL_M),
            )
        };
        Self {
            min: world(min),
            max: world(max),
        }
    }

    pub(super) fn contains(self, p: Point) -> bool {
        (self.min.x..self.max.x).contains(&p.x) && (self.min.y..self.max.y).contains(&p.y)
    }

    pub(super) fn on_edge(self, p: Point) -> bool {
        self.min != self.max
            && ((p.x == self.min.x || p.x == self.max.x)
                && (self.min.y..=self.max.y).contains(&p.y)
                || (p.y == self.min.y || p.y == self.max.y)
                    && (self.min.x..=self.max.x).contains(&p.x))
    }

    // Corners in front-face order: NW, SW, SE, NE. The hole is aligned
    // to the coarse grid, so at most one edge borders the inner terrain.
    fn seam(self, center: Point) -> Option<(usize, Point)> {
        if self.min == self.max {
            return None;
        }
        let h = RING3_CELL_M / 2;
        [(-h, 0), (0, h), (h, 0), (0, -h)]
            .into_iter()
            .enumerate()
            .map(|(i, (dx, dz))| (i, Point::new(center.x + dx, center.y + dz)))
            .find(|(_, p)| self.on_edge(*p))
    }

    pub(super) fn terrain(
        self,
        region: &RegionalWorld,
        cell_origin: Point,
        span_m: i32,
        n: usize,
    ) -> Batch {
        let step = span_m / n as i32;
        let stride = n + 1;
        let atlas = region.atlas();
        let geology_v3 = region.features().geology_v3;
        let use_relief = region.features().pcg_v2 || geology_v3;
        let grid = Grid::survey(region, cell_origin, n, step, Relief::Horizon(self));
        let mut batch = Batch::default();
        let base_idx = grid.emit(region, &mut batch, None);
        let heights_m = grid.heights;
        let water_tint = ground::water_tint(geology_v3);
        for gz in 0..n {
            let qz = cell_origin.y + gz as i32 * step + step / 2;
            for gx in 0..n {
                let qx = cell_origin.x + gx as i32 * step + step / 2;
                let qp = Point::new(qx, qz);
                if self.contains(qp) {
                    continue;
                }
                let i00 = base_idx + (gz * stride + gx) as u32;
                let i10 = i00 + 1;
                let i01 = i00 + stride as u32;
                let i11 = i01 + 1;
                let quad = [i00, i01, i11, i10];
                if step == RING3_CELL_M
                    && let Some((side, p)) = self.seam(qp)
                {
                    let h = if use_relief {
                        region.height_cm(p) as f32 * 0.01
                    } else {
                        0.0
                    };
                    split_edge(&mut batch, quad, side, h + TERRAIN_Y_BIAS);
                } else {
                    batch.indices.extend([i00, i01, i11, i00, i11, i10]);
                }

                // Lake & Great Lake coast flat water horizon planes.
                if let Some(sample) = atlas.sample(qp)
                    && (sample.water || sample.land_use == LandUse::Water)
                {
                    let h_avg = (heights_m[gz * stride + gx]
                        + heights_m[gz * stride + gx + 1]
                        + heights_m[(gz + 1) * stride + gx]
                        + heights_m[(gz + 1) * stride + gx + 1])
                        * 0.25;
                    let water_y = if use_relief {
                        f32::from(sample.elevation_m).max(h_avg + 0.12)
                    } else {
                        h_avg + 0.12
                    };
                    let lx = (gx as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                    let lz = (gz as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                    batch.horizontal(
                        Vec3::new(lx, water_y, lz),
                        Vec2::splat(step as f32),
                        water_tint,
                    );
                }
            }
        }
        batch
    }
}

// The forest ring snaps groups of four 48 m steps to a straight edge.
// Retain its central 192 m sample here without subdividing a whole sector.
fn split_edge(batch: &mut Batch, mut corners: [u32; 4], side: usize, height: f32) {
    corners.rotate_left(side);
    let [a, b, c, d] = corners;
    let m = batch.positions.len() as u32;
    let (i, j) = (a as usize, b as usize);
    let u = batch.positions[i];
    let v = batch.positions[j];
    batch
        .positions
        .push([(u[0] + v[0]) * 0.5, height, (u[2] + v[2]) * 0.5]);
    let n = Vec3::from_array(batch.normals[i]) + Vec3::from_array(batch.normals[j]);
    batch.normals.push(n.normalize_or(Vec3::Y).to_array());
    batch.colors.push(std::array::from_fn(|k| {
        (batch.colors[i][k] + batch.colors[j][k]) * 0.5
    }));
    // Keep the same NW-SE diagonal and winding as the other quads.
    if side.is_multiple_of(2) {
        batch.indices.extend([a, m, c, m, b, c, a, c, d]);
    } else {
        batch.indices.extend([a, m, d, m, b, d, b, c, d]);
    }
}

#[cfg(test)]
pub(super) fn check_seam(region: &RegionalWorld) {
    let origin = Point::new(-RING3_CELL_M, 0);
    let clip = Cutout::new(Point::new(-1, 0), Point::new(0, 1));
    let fine = Grid::survey(region, origin, 8, RING3_CELL_M / 8, Relief::Graded(0b1111));
    let span = RING3_CELL_M;
    for (dx, dz, start, delta) in [(0, -1, 0, 1), (1, 0, 8, 9), (0, 1, 72, 1), (-1, 0, 0, 9)] {
        let base = Point::new(origin.x + dx * span, origin.y + dz * span);
        let mesh = clip.terrain(region, base, span, 1);
        let mut area = 0.0;
        for face in mesh.indices[..9].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(mesh.positions[face[i] as usize]));
            let twice = (b - a).cross(c - a).y;
            assert!(twice > 0.);
            area += 0.5 * twice;
        }
        assert_eq!(area, (span * span) as f32);
        for k in [0, 4, 8] {
            let i = start + k * delta;
            let x = origin.x + (i % 9) as i32 * (span / 8) - base.x;
            let z = origin.y + (i / 9) as i32 * (span / 8) - base.y;
            let vertex = [
                x as f32 - 0.5,
                fine.heights[i] + TERRAIN_Y_BIAS,
                z as f32 - 0.5,
            ];
            assert!(
                mesh.indices[..9]
                    .iter()
                    .any(|&j| mesh.positions[j as usize] == vertex)
            );
        }
    }
}
