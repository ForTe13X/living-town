//! Shared corner geometry for the two foliage rings and the skyline.
use super::{
    Batch, CoverMap, LandUse, Point, RegionalWorld, Season, TERRAIN_Y_BIAS, Terrain, Tint, color,
};
use crate::assembly_view::{chunk::field_pattern, sward::distance_tint};
use bevy::prelude::Vec3;
use worldgen::region::{
    RegionSample,
    geology::{WhittakerBiome, sample_geology},
};

#[derive(Clone, Copy)]
pub(super) enum Relief {
    Graded(u8),
    Horizon(super::horizon::Cutout),
}

pub(super) struct Grid {
    origin: Point,
    step: i32,
    stride: usize,
    relief: Relief,
    pub heights: Vec<f32>,
}

impl Grid {
    pub fn survey(
        region: &RegionalWorld,
        origin: Point,
        n: usize,
        step: i32,
        relief: Relief,
    ) -> Self {
        let stride = n + 1;
        let mut grid = Self {
            origin,
            step,
            stride,
            relief,
            heights: vec![0.; stride * stride],
        };
        if region.features().pcg_v2 || region.features().geology_v3 {
            for z in 0..stride {
                for x in 0..stride {
                    let p = grid.point(x, z);
                    // The horizon has no streets or pads to fit. Reserve
                    // their graded elevations for the shared boundary.
                    let h = match relief {
                        Relief::Horizon(cutout) if !cutout.on_edge(p) => {
                            region.atlas().base_height_cm(p)
                        }
                        _ => region.height_cm(p),
                    };
                    grid.heights[z * stride + x] = h as f32 * 0.01;
                }
            }
            if let Relief::Graded(mask) = relief {
                grid.snap_edges(mask);
            }
        }
        grid
    }

    fn point(&self, x: usize, z: usize) -> Point {
        Point::new(
            self.origin.x + x as i32 * self.step,
            self.origin.y + z as i32 * self.step,
        )
    }

    // A coarse edge spans four intervals of its finer neighbour. Walk the
    // strided rows or columns directly, including both end points.
    fn snap_edges(&mut self, mask: u8) {
        if mask == 0 {
            return;
        }
        let n = self.stride - 1;
        debug_assert!(n.is_multiple_of(4));
        for (side, (start, delta)) in [
            (0, 1),
            (n, self.stride),
            (n * self.stride, 1),
            (0, self.stride),
        ]
        .into_iter()
        .enumerate()
        {
            if mask & (1 << side) == 0 {
                continue;
            }
            for from in (0..n).step_by(4) {
                let i = start + from * delta;
                let low = self.heights[i];
                let high = self.heights[i + 4 * delta];
                for k in 1..4 {
                    self.heights[i + k * delta] = low + (high - low) * (k as f32 * 0.25);
                }
            }
        }
    }

    /// Sample the emitted NW–SE triangles, including the -0.5 m
    /// vertex offset. A bilinear surface would put a different height
    /// under roads, crowns and buildings on the same sloping quad.
    pub fn surface_y(&self, x: f32, z: f32) -> f32 {
        let n = self.stride - 1;
        let axis = |v: f32| {
            let q = ((v + 0.5) / self.step as f32).clamp(0., n as f32);
            let i = (q as usize).min(n - 1);
            (i, q - i as f32)
        };
        let (ix, u) = axis(x);
        let (iz, v) = axis(z);
        let i = iz * self.stride + ix;
        let nw = self.heights[i];
        let se = self.heights[i + self.stride + 1];
        if u >= v {
            nw * (1. - u) + self.heights[i + 1] * (u - v) + se * v
        } else {
            nw * (1. - v) + self.heights[i + self.stride] * (v - u) + se * u
        }
    }

    fn normal(&self, x: usize, z: usize) -> Vec3 {
        let i = z * self.stride + x;
        let slope = |pos: usize, delta: usize| {
            let left = usize::from(pos > 0);
            let right = usize::from(pos + 1 < self.stride);
            let rise = self.heights[i + right * delta] - self.heights[i - left * delta];
            rise / ((left + right) as f32 * self.step as f32)
        };
        Vec3::new(-slope(x, 1), 1., -slope(z, self.stride)).normalize_or_zero()
    }

    pub fn emit(
        &self,
        region: &RegionalWorld,
        batch: &mut Batch,
        mut surface: Option<(Season, &mut CoverMap)>,
    ) -> u32 {
        let first = batch.positions.len() as u32;
        // The skyline uses an opaque material without seasonal uniforms.
        let season = surface
            .as_ref()
            .map_or(Season::Summer, |(season, _)| *season);
        let palette = Palette {
            seed: region.seed(),
            version: region.version(),
            geology: region.features().geology_v3,
            season,
        };
        let atlas = region.atlas();
        for z in 0..self.stride {
            for x in 0..self.stride {
                let p = self.point(x, z);
                let height = self.heights[z * self.stride + x];
                let n = self.normal(x, z);
                let mut ground = palette.sample(p, atlas.sample(p), height, n.y);
                if let Some((_, map)) = &mut surface {
                    map.ground(ground.weights);
                } else {
                    ground.tint[3] = 1.;
                }
                let bias = match self.relief {
                    Relief::Horizon(cutout) if !cutout.on_edge(p) => TERRAIN_Y_BIAS - 0.08,
                    _ => TERRAIN_Y_BIAS,
                };
                batch.positions.push([
                    (x as i32 * self.step) as f32 - 0.5,
                    height + bias,
                    (z as i32 * self.step) as f32 - 0.5,
                ]);
                batch.normals.push(n.to_array());
                batch.colors.push(ground.tint);
            }
        }
        first
    }
}

/// Close both sides of a grade change. The detailed mesh has vertices
/// every half metre. Its profile can cross the straight coarse edge
/// several times, so extending only the lower surface downward leaves
/// holes. The connecting strip has no horizontal footprint.
pub(super) fn join_edge(
    batch: &mut Batch,
    cover: &mut CoverMap,
    ends: [u32; 2],
    relief: bool,
    elevation: impl Fn(Vec3) -> f32,
) {
    let [a, b] = ends.map(|i| i as usize);
    let [start, end] = [a, b].map(|i| Vec3::from_array(batch.positions[i]));
    let [na, nb] = [a, b].map(|i| Vec3::from_array(batch.normals[i]));
    let [ca, cb] = [a, b].map(|i| batch.colors[i]);
    let extent = (end - start).abs();
    let steps = if relief {
        (2. * extent.x.max(extent.z)) as u32
    } else {
        1
    };
    let delta = (end - start) / steps as f32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let p = start + delta * i as f32;
        let y = elevation(p);
        let v = batch.positions.len() as u32;
        // Small overlap for the rasterized T junction on the coarse side.
        batch.positions.extend([
            [p.x, y.max(p.y) + 0.005, p.z],
            [p.x, y.min(p.y) - 0.005, p.z],
        ]);
        let normal = na.lerp(nb, t).normalize_or(Vec3::Y);
        let tint = std::array::from_fn(|k| ca[k] + t * (cb[k] - ca[k]));
        batch.normals.extend([normal.to_array(); 2]);
        batch.colors.extend([tint; 2]);
        cover.edge_pair(a, b, t);
        if i > 0 {
            for [a, b, c] in [[v - 2, v - 1, v], [v - 1, v + 1, v]] {
                batch.indices.extend([a, b, c, c, b, a]);
            }
        }
    }
}

// No extra vertex attributes. U is wetness. V runs from pavement (0)
// through natural soil (1) to fully exposed rock (2). The alpha channel
// on terrain carries grass coverage into the same batch as tree profiles.
struct Surface {
    tint: Tint,
    weights: [f32; 2],
}

pub(super) fn water_tint(geology: bool) -> Tint {
    color(
        if geology {
            [0.16, 0.44, 0.48]
        } else {
            [0.27, 0.42, 0.43]
        },
        1.,
    )
}

struct Palette {
    seed: u64,
    version: u32,
    geology: bool,
    season: Season,
}

impl Palette {
    fn sample(&self, p: Point, site: Option<RegionSample>, height: f32, up: f32) -> Surface {
        let Some(site) = site else {
            return Surface {
                tint: color([0.22, 0.29, 0.18], 1.),
                weights: [0.; 2],
            };
        };
        if site.water || site.land_use == LandUse::Water {
            return Surface {
                tint: water_tint(self.geology),
                weights: [1., 1.],
            };
        }
        let wild = site.road.is_none()
            && site.settlement.is_none()
            && !matches!(site.terrain, Terrain::Road | Terrain::Bridge);
        let natural = if !wild {
            0.
        } else if site.terrain == Terrain::Rock {
            2.
        } else {
            1.
        };
        let tint = self.pigment(p, site, height, up, wild);
        Surface {
            tint,
            weights: [0., natural],
        }
    }

    fn pigment(&self, p: Point, site: RegionSample, h_m: f32, up: f32, wild: bool) -> Tint {
        let Self { seed, season, .. } = *self;
        if site.road.is_some() || matches!(site.terrain, Terrain::Road | Terrain::Bridge) {
            return color([0.28, 0.29, 0.30], 1.);
        }
        if site.land_use == LandUse::Cropland && site.terrain != Terrain::Rock {
            return field_pattern(seed, p).soil(self.version, 0.5);
        }
        if self.geology && wild {
            use WhittakerBiome::*;
            // Use the same fitted grass as the resident patch. A dry regional
            // biome can still contain pasture. Its default soil has no sward.
            let high = h_m >= 1_440.0;
            let exposed = site.terrain == Terrain::Rock || up < 0.72;
            if !high
                && !exposed
                && site.terrain == Terrain::Grass
                && site.land_use == LandUse::Pasture
            {
                return distance_tint(seed, p, season);
            }
            let g = sample_geology(seed, p);
            let strata = 0.88 + 0.16 * g.strata_band;
            if high {
                let snow_w = ((h_m - 1_420.0) / 280.0).clamp(0.0, 1.0)
                    * ((up - 0.54) / 0.24).clamp(0.0, 1.0);
                let rock = [0.36 * strata, 0.38 * strata, 0.42 * strata];
                let snow = [0.90, 0.93, 0.97];
                return color(
                    std::array::from_fn(|i| rock[i] + (snow[i] - rock[i]) * snow_w),
                    1.,
                );
            }
            let band = (h_m * 0.19 + g.strata_band * 3.1).sin() * 0.5 + 0.5;
            if exposed {
                return match g.biome {
                    RedrockBadlands | SandDesert => {
                        color([0.66, 0.49, 0.35].map(|v| v * (0.84 + 0.24 * band)), 1.)
                    }
                    _ => color([0.30, 0.29, 0.27].map(|v| v * strata), 1.),
                };
            }
            if site.terrain == Terrain::Grass && g.biome == PrairieSavanna {
                return distance_tint(seed, p, season);
            }
            let rgb = match g.biome {
                AlpineGlacier => [0.84, 0.88, 0.94],
                SubalpineConifer => [0.13, 0.25, 0.18],
                MontanePine => [0.17, 0.30, 0.19],
                TemperateBroadleaf => [0.22, 0.35, 0.18],
                RiparianBottomland => [0.25, 0.40, 0.22],
                PrairieSavanna => [0.28, 0.31, 0.16],
                AridSteppe => [0.56, 0.50, 0.33],
                SandDesert => [0.74, 0.65, 0.48],
                RedrockBadlands => [0.69, 0.54, 0.39].map(|v| v * (0.86 + 0.22 * band)),
                CoastalHeath => [0.34, 0.41, 0.29],
            };
            return color(rgb, 1.);
        }
        let base = match site.terrain {
            Terrain::Rock => [0.30, 0.29, 0.27],
            Terrain::Sand => [0.36, 0.32, 0.24],
            Terrain::Forest => [0.105, 0.184, 0.094],
            _ => match site.land_use {
                LandUse::Woodland => [0.130, 0.205, 0.110],
                LandUse::Cropland => unreachable!("non-rock fields use the parcel soil"),
                LandUse::Wetland => [0.28, 0.36, 0.21],
                LandUse::Urban | LandUse::Suburban | LandUse::Town | LandUse::Village => {
                    [0.34, 0.40, 0.25]
                }
                LandUse::Pasture => return distance_tint(seed, p, season),
                LandUse::Water => unreachable!("water was sampled before land"),
            },
        };
        color(base, 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rocky_pasture_never_becomes_turf_and_a_field_keeps_its_parcel() {
        for (seed, version, geology) in [
            (42, 215, false),
            (42, 300, true),
            (99173, 300, true),
            (573114, 400, false),
        ] {
            let palette = Palette {
                seed,
                version,
                geology,
                season: Season::Summer,
            };
            // Cross the regional rain shadow and both sides of the divide.
            let transects =
                (-5..=5).flat_map(|x| (-15..=15).map(move |y| Point::new(x * 20_000, y * 20_000)));
            for p in transects {
                let mut s = RegionSample {
                    land_use: LandUse::Pasture,
                    terrain: Terrain::Rock,
                    road: None,
                    settlement: None,
                    water: false,
                    elevation_m: 50,
                };
                let sample = |site| palette.sample(p, Some(site), 50., 1.);
                let rock = sample(s);
                assert_eq!(rock.weights, [0., 2.]);
                assert_eq!(rock.tint[3], 1.);
                s.terrain = Terrain::Grass;
                assert_eq!(sample(s).tint, distance_tint(seed, p, palette.season));
                if geology {
                    for (h, up) in [(1_540., 1.), (50., 0.68)] {
                        assert_eq!(palette.sample(p, Some(s), h, up).tint[3], 1.);
                    }
                }
                s.terrain = Terrain::Rock;
                s.land_use = LandUse::Cropland;
                assert_eq!(sample(s).tint, rock.tint);
                s.terrain = Terrain::Grass;
                assert_eq!(sample(s).tint, field_pattern(seed, p).soil(version, 0.5));
                s.terrain = Terrain::Road;
                assert_eq!(sample(s).weights, [0.; 2]);
                s.water = true;
                assert_eq!(sample(s).weights, [1., 1.]);
            }
        }
    }

    #[test]
    fn resident_join_spans_both_sides_of_the_coarse_grade_without_widening_it() {
        for axis in [0, 2] {
            for relief in [false, true] {
                let mut batch = Batch::default();
                let mut cover = CoverMap::default();
                let mut end = [-0.5, 6., -0.5];
                end[axis] += 12.;
                batch.positions.extend([[-0.5, -6., -0.5], end]);
                batch.normals.extend([[0., 1., 0.]; 2]);
                batch.colors.extend([[1.; 4]; 2]);
                cover.ground([0., 1.]);
                cover.ground([1., 0.]);
                let fine = |p: Vec3| {
                    if relief {
                        5.0 * (p[axis] * 2.).sin()
                    } else {
                        0.
                    }
                };
                join_edge(&mut batch, &mut cover, [0, 1], relief, fine);
                let steps = if relief { 24 } else { 1 };
                assert_eq!(batch.indices.len(), 12 * steps);
                assert_eq!(batch.positions.len(), 2 + 2 * (steps + 1));
                for pair in batch.positions[2..].chunks_exact(2) {
                    let p = Vec3::from_array(pair[0]);
                    assert_eq!(p[2 - axis], -0.5);
                    assert_eq!(pair[1][axis], p[axis]);
                    let coarse = p[axis] - 5.5;
                    assert!(p.y >= coarse.max(fine(p)));
                    assert!(pair[1][1] <= coarse.min(fine(p)));
                    assert!(p.y - pair[1][1] <= (coarse - fine(p)).abs() + 0.011);
                }
                assert!(
                    batch
                        .indices
                        .iter()
                        .all(|&i| (i as usize) < batch.positions.len())
                );
                assert_eq!(cover.finish(batch).count_vertices(), 2 + 2 * (steps + 1));
            }
        }
    }

    #[test]
    fn proxies_rest_on_both_triangles_and_their_shared_diagonal() {
        let grid = Grid {
            origin: Point::new(-12, -12),
            step: 12,
            stride: 2,
            relief: Relief::Graded(0),
            heights: vec![0., 4., 8., 24.],
        };
        assert_eq!(grid.surface_y(5.5, 5.5), 12.);
        assert_eq!(grid.surface_y(8.5, 2.5), 8.);
        assert_eq!(grid.surface_y(2.5, 8.5), 10.);
        assert_eq!(grid.surface_y(-1., 20.), 8.);
        assert_eq!(grid.surface_y(11.5, 11.5), 24.);
    }

    #[test]
    fn snapped_edges_match_the_coarser_grid_in_signed_space() {
        let mut grid = Grid {
            origin: Point::new(-96, -48),
            step: 12,
            stride: 9,
            relief: Relief::Graded(0),
            heights: (0..81).map(|i| (i * i) as f32).collect(),
        };
        let original = grid.heights.clone();
        grid.snap_edges(0b1111);
        assert_eq!(grid.point(8, 4), Point::new(0, 0));
        for (i0, d) in [(0, 1), (8, 9), (72, 1), (0, 9)] {
            for k in 0..8 {
                let i = i0 + k * d;
                let left = i0 + (k / 4) * 4 * d;
                let right = left + 4 * d;
                let t = (k % 4) as f32 * 0.25;
                assert_eq!(
                    grid.heights[i],
                    original[left] * (1. - t) + original[right] * t
                );
            }
        }
        assert_eq!(grid.heights[40], original[40]);
        grid.heights.fill(7.);
        for z in 0..9 {
            for x in 0..9 {
                assert_eq!(grid.normal(x, z), Vec3::Y);
            }
        }
    }
}
