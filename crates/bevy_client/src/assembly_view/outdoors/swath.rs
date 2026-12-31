//! Fine ribbons are an additive layer on top of the same seed heads, tufts
//! and flowers used one level farther out. No random stream or camera state.
use super::{Batch, FoliageExclusionGrid, HabitatClusterProfile, Vec2, Vec3, color, lerp3};
use crate::assembly_view::sward::Sward;
use sandbox_world::Season;
use std::f32::consts::TAU;

/// A stem from the ecological survey and a patch of low cover often
/// describe the same metre. Fold both into the blade field once, leaving
/// reeds, ferns and flowers available to the botanical atlas.
pub(super) struct GrassRoots {
    density: [u8; AREA],
    tone: [i8; AREA],
    ferns: [bool; AREA],
    pub floor: Vec<worldgen::ecology::CoverPatch>,
}
const SIDE: usize = worldgen::CHUNK_SIZE as usize;
const AREA: usize = SIDE * SIDE;

impl GrassRoots {
    pub fn gather(
        ecology: Option<&mut super::EcologyChunk>,
        cover: Option<&mut worldgen::ecology::HabitatCover>,
    ) -> Self {
        use worldgen::ecology::CoverKind;
        let mut roots = Self {
            density: [0; AREA],
            tone: [0; AREA],
            ferns: [false; AREA],
            floor: Vec::new(),
        };
        if let Some(chunk) = ecology {
            chunk.vegetation.retain(|plant| {
                if plant.kind == super::PlantKind::Fern {
                    roots.ferns[Self::index(plant.at)] = true;
                }
                if plant.kind != super::PlantKind::MeadowGrass {
                    return true;
                }
                let i = Self::index(plant.at);
                roots.density[i] = roots.density[i].max(plant.density);
                false
            });
        }
        if let Some(cover) = cover {
            cover.patches.retain(|patch| {
                let tone = match patch.kind {
                    CoverKind::Bunchgrass => -1,
                    CoverKind::Fern => {
                        // A rooted plant and its lower-cover sample refer to
                        // the same square. Let the established plant own it.
                        return !std::mem::replace(&mut roots.ferns[Self::index(patch.at)], true);
                    }
                    CoverKind::Moss | CoverKind::LeafLitter => {
                        roots.floor.push(*patch);
                        return false;
                    }
                    CoverKind::Straw => 1,
                    _ => return true,
                };
                let i = Self::index(patch.at);
                roots.density[i] = roots.density[i].max(patch.density);
                roots.tone[i] = tone;
                false
            });
        }
        roots
    }

    fn index(p: worldgen::Point) -> usize {
        p.y.rem_euclid(worldgen::CHUNK_SIZE) as usize * SIDE
            + p.x.rem_euclid(worldgen::CHUNK_SIZE) as usize
    }

    pub fn has_fern(&self, p: worldgen::Point) -> bool {
        self.ferns[Self::index(p)]
    }

    pub fn apply(&self, p: worldgen::Point, mut field: Sward) -> Sward {
        let i = Self::index(p);
        field.stand = (field.stand + 0.034 * f32::from(self.density[i].min(4))).min(1.);
        field.warmth = (field.warmth + 0.12 * f32::from(self.tone[i])).clamp(0., 1.);
        field
    }
}

pub(super) struct Meadow<'a> {
    pub batch: &'a mut Batch,
    pub wind: &'a mut Vec<[f32; 2]>,
    pub mask: &'a FoliageExclusionGrid,
}

pub(super) struct Patch {
    pub hash: u64,
    pub field: Sward,
    pub grade: Vec2,
    pub habitat: HabitatClusterProfile,
    pub season: Season,
    pub verge: bool,
    pub root: [f32; 3],
    pub tip: [f32; 3],
}

impl Patch {
    /// Distance to the soil below the displaced point. Dropping every tip
    /// by its height above the root leaves downhill-facing blades floating.
    fn clearance(&self, delta: Vec3) -> f32 {
        (delta.y - self.grade.dot(Vec2::new(delta.x, delta.z))).max(0.001)
    }
}

fn unit(v: u64, shift: u32) -> f32 {
    ((v >> shift) & 255) as f32 / 255.
}

fn variant(h: u64, i: usize) -> u64 {
    let n = h ^ (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let n = (n ^ n >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n ^ (n >> 27)
}

fn direction(angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    Vec3::new(c, 0., s)
}

impl Meadow<'_> {
    pub fn grow(&mut self, p: Patch, near: bool, ground: impl Fn(f32, f32) -> Vec3) {
        // Fit the root edge to the local tangent plane. Only the root
        // follows the slope. The free end grows against gravity.
        let on_slope = |axis: Vec3| axis + Vec3::Y * (p.grade.x * axis.x + p.grade.y * axis.z);
        let open = !p.verge;
        let stand = p.field.stand;
        let season = match p.season {
            Season::Winter => 0.59,
            Season::Autumn => 0.84,
            _ => 1.,
        };
        let scale = p.habitat.height_scale * season * if open { 1. } else { 0.65 };
        // Long leaves fill a mature open meadow. Keep the shorter growth
        // beside hard edges, in shade, and after the growing season.
        let vigor = if open && matches!(p.season, Season::Spring | Season::Summer) {
            0.16 * (1. - p.habitat.shade_coolness)
        } else {
            0.
        };
        let height = (0.21 + (0.36 + vigor) * stand) * scale;
        let density = p.habitat.grass_density_mul * (0.62 + 0.67 * stand);
        let clumps = (8.5 * density).round().clamp(5., 9.) as usize;
        let root = color(p.root, 0.76);
        let middle = color(lerp3(p.root, p.tip, 0.55), 0.95);
        let tip = color(p.tip, 1.);
        let lay = direction(1.7 * (p.field.warmth - 0.5) + 0.64);
        for i in 0..clumps {
            let h = variant(p.hash, i);
            let mut base = ground(unit(h, 0) - 0.5, unit(h, 8) - 0.5);
            if self.mask.is_excluded_local(base.x, base.z) {
                continue;
            }
            base.y -= 0.012;
            let length = height * (0.53 + 0.72 * unit(h, 16));
            let yaw = unit(h, 24) * TAU;
            let spread = (0.23 + 0.61 * unit(h, 32)) * length;
            let gain = 0.65 + 0.62 * unit(h, 48);
            let tint = |[r, g, b, _]: [f32; 4]| [r * gain, g * gain, b * gain, 1.];
            // Three slightly wider leaves retain the silhouette in the middle distance.
            for j in 0..3 {
                let dir = direction(yaw + j as f32 * (1.75 + 0.66 * unit(h, 56)));
                let axis = Vec3::new(-dir.z, 0., dir.x);
                let side = on_slope(axis) * (0.010 + 0.010 * unit(h, 40));
                let rise = length * (0.51 + 0.18 * j as f32 + 0.15 * unit(h, j * 8 + 24));
                let end = base + dir * spread + lay * (0.35 * length) + Vec3::Y * rise;
                if self.mask.is_excluded_local(end.x, end.z) {
                    continue;
                }
                let normal = (Vec3::Y + dir * 0.43).normalize().to_array();
                let idx = self.batch.positions.len() as u32;
                self.batch
                    .positions
                    .extend([base - side, base + side, end].map(|v| v.to_array()));
                self.batch
                    .normals
                    .extend([Vec3::Y.to_array(), Vec3::Y.to_array(), normal]);
                self.batch
                    .colors
                    .extend([tint(root), tint(root), tint(tip)]);
                self.wind.extend([
                    [0., 0.],
                    [0., 0.],
                    [(rise * 2.7).min(1.), p.clearance(end - base)],
                ]);
                self.batch.indices.extend([idx, idx + 1, idx + 2]);
            }
        }

        let flower = p.field.bloom;
        let threshold = 0.82 - 0.22 * p.habitat.wildflower_weight;
        if matches!(p.season, Season::Spring | Season::Summer) && flower > threshold {
            let heads = ((flower - threshold) * 26. + unit(p.hash, 52)).min(7.) as usize;
            for i in 0..heads {
                let h = variant(p.hash, 19 + i);
                let base = ground(unit(h, 0) - 0.5, unit(h, 8) - 0.5);
                let rise = height * (1.04 + 0.32 * unit(h, 16));
                let dir = direction(TAU * unit(h, 24));
                let top = base + Vec3::Y * rise + dir * (rise * 0.24);
                if self.mask.is_excluded_local(base.x, base.z)
                    || self.mask.is_excluded_local(top.x, top.z)
                {
                    continue;
                }
                self.flower(&p, base, top, dir, 0.026 + unit(h, 40) * 0.019, middle);
            }
        }
        if !near {
            return;
        }

        // Separate roots for the fine layer. A slight fold along the midrib
        // gives each ribbon a moving highlight even when seen from above.
        let blades = (34. * density).round().clamp(15., 42.) as usize;
        for i in 0..blades {
            let h = variant(p.hash, i + 32);
            let mut base = ground(unit(h, 0) - 0.5, unit(h, 8) - 0.5);
            if self.mask.is_excluded_local(base.x, base.z) {
                continue;
            }
            base.y -= 0.008;
            let dir = direction(unit(h, 16) * TAU);
            let length = height * (0.58 + 0.76 * unit(h, 24));
            // Ripe grass leans with its neighbours. Short, sheltered
            // blades remain more upright between the sweeping tips.
            let arch = unit(h, 40);
            let rise = length * (0.86 + unit(h, 32) * 0.24 - 0.28 * arch);
            let lean = (dir * (0.15 + 0.76 * arch) + lay * 0.34) * length;
            let end = base + lean + Vec3::Y * rise;
            if self.mask.is_excluded_local(end.x, end.z) {
                continue;
            }
            let mid = base + lean * (0.32 - 0.14 * arch) + Vec3::Y * (rise * (0.56 + 0.21 * arch));
            let axis = Vec3::new(-dir.z, 0., dir.x);
            let half = 0.005 + 0.007 * unit(h, 48);
            let foot = on_slope(axis) * half;
            // Let the two edges twist into the bend. Keep the base on
            // the tangent plane and measure clearance at each edge.
            let side = (axis + dir * (0.54 * (unit(h, 8) - 0.5))) * (half * 0.62);
            let normal = (Vec3::Y + dir * (0.35 + 0.46 * arch))
                .normalize()
                .to_array();
            let idx = self.batch.positions.len() as u32;
            self.batch.positions.extend(
                [base - foot, base + foot, mid - side, mid + side, end].map(|v| v.to_array()),
            );
            self.batch.normals.extend([
                Vec3::Y.to_array(),
                Vec3::Y.to_array(),
                (Vec3::Y - axis * 0.31).normalize().to_array(),
                (Vec3::Y + axis * 0.31).normalize().to_array(),
                normal,
            ]);
            let gain = 0.60 + 0.80 * unit(h, 56);
            let tint = |[r, g, b, _]: [f32; 4], amount| {
                let k = gain * amount;
                [r * k, g * k, b * k, 1.]
            };
            self.batch.colors.extend([
                tint(root, 0.89),
                tint(root, 0.96),
                tint(middle, 0.84),
                tint(middle, 1.16),
                tint(tip, 1.07),
            ]);
            let flex = (rise * 2.7).min(1.);
            self.wind.extend([
                [0., 0.],
                [0., 0.],
                [flex * 0.52, -p.clearance(mid - side - base)],
                [flex * 0.52, -p.clearance(mid + side - base)],
                [flex, -p.clearance(end - base)],
            ]);
            self.batch.indices.extend([
                idx,
                idx + 1,
                idx + 2,
                idx + 2,
                idx + 1,
                idx + 3,
                idx + 2,
                idx + 3,
                idx + 4,
            ]);
        }
    }

    fn flower(
        &mut self,
        patch: &Patch,
        base: Vec3,
        top: Vec3,
        dir: Vec3,
        radius: f32,
        stalk: [f32; 4],
    ) {
        let rise = top.y - base.y;
        let side = Vec3::new(-dir.z, 0., dir.x);
        let idx = self.batch.positions.len() as u32;
        let up = Vec3::Y.to_array();
        let flex = (rise * 2.7).min(1.);
        let centre = [0.90, 0.46, 0.035, 1.];
        self.batch
            .positions
            .extend([base - side * 0.004, base + side * 0.004, top].map(|v| v.to_array()));
        self.batch.normals.extend([up; 3]);
        self.batch.colors.extend([stalk, stalk, centre]);
        self.batch.indices.extend([idx, idx + 1, idx + 2]);
        self.wind
            .extend([[0., 0.], [0., 0.], [flex, patch.clearance(top - base)]]);
        let ivory = [0.86, 0.84, 0.67, 1.];
        let normal = (Vec3::Y + dir * 0.35).normalize().to_array();
        for j in 0..5 {
            let (s, c) = (TAU * j as f32 / 5.).sin_cos();
            let out = dir * c + side * s;
            let end = top + (out + Vec3::Y * (0.23 - 0.35 * c)) * radius;
            let cross = (dir * s - side * c) * (radius * 0.44);
            let tip = self.batch.positions.len() as u32;
            self.batch
                .positions
                .extend([(end - cross).to_array(), (end + cross).to_array()]);
            self.batch.normals.extend([normal; 2]);
            self.batch.colors.extend([ivory; 2]);
            self.wind.extend([
                [flex, patch.clearance(end - cross - base)],
                [flex, patch.clearance(end + cross - base)],
            ]);
            self.batch.indices.extend([idx + 2, tip, tip + 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::outdoors::{EXCLUSION_ANY_HARD, HabitatClusterKind, HabitatSample};
    use worldgen::Point;

    #[test]
    fn detail_only_adds_blades_to_the_same_flowering_slope() {
        let mut mask = FoliageExclusionGrid::new(Point::new(-24, 48));
        let grow = |mask: &FoliageExclusionGrid, near, season, hash| {
            let mut batch = Batch::default();
            let mut wind = Vec::new();
            let site = HabitatSample {
                moisture: 0.48,
                slope: 0.19,
                canopy_shade: 0.03,
                altitude: 13.,
            };
            let field = Sward {
                stand: 0.73,
                warmth: 0.48,
                bloom: 0.93,
            };
            Meadow {
                batch: &mut batch,
                wind: &mut wind,
                mask,
            }
            .grow(
                Patch {
                    hash,
                    field,
                    grade: Vec2::new(0.19, -0.47),
                    season,
                    verge: false,
                    habitat: HabitatClusterKind::classify(site, field.stand).profile(site),
                    root: [0.19, 0.32, 0.08],
                    tip: [0.47, 0.63, 0.26],
                },
                near,
                |x, z| Vec3::new(x, 13. + 0.19 * x - 0.47 * z, z),
            );
            assert_eq!(wind.len(), batch.positions.len());
            assert_eq!(batch.colors.len(), batch.normals.len());
            assert_eq!(batch.colors.len(), wind.len());
            assert!(batch.indices.iter().all(|&i| (i as usize) < wind.len()));
            assert!(batch.indices.len() <= 3 * if near { 195 } else { 69 });
            for (&[x, y, z], &[bend, rise]) in batch.positions.iter().zip(&wind) {
                // At the end of the fade even a petal extending downhill
                // should be flush with, or just below, the grass bed.
                assert!(y - rise.abs() <= 13. + 0.19 * x - 0.47 * z + 0.003);
                if bend == 0. {
                    assert_eq!(rise, 0.);
                    assert!((y - 13. - 0.19 * x + 0.47 * z).abs() < 0.013);
                }
            }
            (batch, wind)
        };
        let petals = |b: &Batch| b.colors.iter().filter(|c| c[2] > 0.6).count();
        for seed in [42, 99_173, 573_114] {
            let (near, n) = grow(&mask, true, Season::Summer, seed);
            let (mid, m) = grow(&mask, false, Season::Summer, seed);
            assert!(near.positions.starts_with(&mid.positions));
            assert!(near.indices.starts_with(&mid.indices));
            assert!(near.colors.starts_with(&mid.colors));
            assert!(n.starts_with(&m));
            assert!(n[m.len()..].iter().any(|v| v[1] < 0.));
            assert!(m.iter().all(|v| v[1] >= 0.));
            assert!(petals(&mid) >= 10);
            assert_eq!(petals(&near), petals(&mid));
            use bevy::mesh::{Indices, Mesh, VertexAttributeValues};
            let packed = super::super::blade_mesh(near, n.clone());
            assert_eq!(packed.get_vertex_buffer_size(), n.len() * 24);
            assert!(matches!(packed.indices(), Some(Indices::U16(_))));
            let Some(VertexAttributeValues::Float16x2(wind)) =
                packed.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing wind data");
            };
            for (original, encoded) in n.iter().zip(wind) {
                assert_eq!(original[1].signum(), encoded[1].to_f32().signum());
                assert!((original[1] - encoded[1].to_f32()).abs() < 0.001);
            }
            assert_eq!(petals(&grow(&mask, true, Season::Winter, seed).0), 0);
        }
        mask.stamp_tile_flags_local(0, 0, EXCLUSION_ANY_HARD, 0.01);
        assert!(grow(&mask, true, Season::Summer, 42).0.positions.is_empty());
    }
}
