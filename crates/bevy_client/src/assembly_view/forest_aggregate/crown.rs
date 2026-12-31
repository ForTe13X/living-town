//! Two crossed branch profiles and a sloping roof share a root and summit.
//! Silhouettes are fixed in world space. Only projected texture detail changes
//! with the camera. The relief tier keeps the four upward roof triangles.
use super::{Batch, CanopyPalette, Tint, Vec3, hash_unit_01, shade_tint};
use bevy::{mesh::AttributeQuantization, prelude::Mesh};
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) const MAX_VERTICES: usize = 13;
pub(super) const MAX_INDICES: usize = 48;

pub(super) struct Crown {
    pub base: Vec3,
    pub skirt: f32,
    pub height: f32,
    pub radius: f32,
    pub conifer: bool,
    pub colors: CanopyPalette,
    pub hash: u32,
}

#[derive(Default)]
pub(in crate::assembly_view) struct CoverMap(Vec<[f32; 2]>);

impl CoverMap {
    pub(in crate::assembly_view) fn decode_normal(encoded: [i16; 2]) -> Vec3 {
        let xy = encoded.map(|v| (f32::from(v) / f32::from(i16::MAX)).max(-1.));
        bevy::mesh::octahedral_decode_signed(bevy::prelude::Vec2::from_array(xy))
    }

    /// Terrain uses the same two half-floats as the atlas. Buildings and
    /// pavement get zero weights through align, regardless of draw order.
    pub(in crate::assembly_view) fn ground(&mut self, weights: [f32; 2]) {
        self.0.push(weights);
    }

    pub(in crate::assembly_view) fn edge_pair(&mut self, a: usize, b: usize, t: f32) {
        let (a, b) = (self.0[a], self.0[b]);
        let weights = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
        self.0.extend([weights; 2]);
    }

    // Other terrain, roads and water can be appended on either side of the
    // forest. They need no knowledge of the canopy atlas.
    pub(super) fn align(&mut self, batch: &Batch) {
        self.0.resize(batch.positions.len(), [0.; 2]);
    }

    pub(in crate::assembly_view) fn finish(mut self, batch: Batch) -> Mesh {
        self.align(&batch);
        let mut mesh = batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.0);
        mesh.compress_normals().expect("terrain normals");
        mesh.compress_indices();
        mesh.quantize_colors(AttributeQuantization::Unorm8)
            .expect("terrain pigment");
        mesh.quantize_float32_attribute(Mesh::ATTRIBUTE_UV_0, AttributeQuantization::Float16)
            .expect("canopy coordinates");
        mesh
    }
}

struct Writer<'a> {
    batch: &'a mut Batch,
    uv: &'a mut CoverMap,
    sheet: u32,
    light_radius: f32,
}

impl Writer<'_> {
    fn push(&mut self, p: Vec3, n: Vec3, mut tint: Tint, [u, v]: [f32; 2]) {
        // The fourth channel distinguishes leaves from terrain in both passes.
        tint[3] = self.light_radius;
        self.batch.positions.push(p.to_array());
        self.batch.normals.push(n.normalize_or(Vec3::Y).to_array());
        self.batch.colors.push(tint);
        let axis = |i: u32, t: f32| (i as f32 * 128. + 0.5 + t * 127.) / 512.;
        self.uv
            .0
            .push([axis(self.sheet % 4, u), axis(self.sheet / 4, v)]);
    }

    fn two_sided(&mut self, a: u32, b: u32, c: u32) {
        self.batch.indices.extend([a, b, c, c, b, a]);
    }
}

fn radial(yaw: f32) -> Vec3 {
    let (sin, cos) = yaw.sin_cos();
    Vec3::new(cos, 0., -sin)
}

impl Crown {
    pub fn emit(&self, batch: &mut Batch, uv: &mut CoverMap, relief: bool) {
        let start = batch.positions.len() as u32;
        let before = batch.indices.len();
        let mut out = Writer {
            batch,
            uv,
            sheet: 0,
            // Unorm8. Keep room above the largest proxy for the terrain
            // range (0.5..1) and cap the displacement of a whole stand.
            // Reserve zero for the stand-alone roof. With no paired
            // profiles it needs neither edge thinning nor a shadow offset.
            light_radius: if relief {
                0.
            } else {
                (self.radius * (1. / 16.)).clamp(0.03, 0.42)
            },
        };
        let yaw = hash_unit_01(self.hash, 16) * TAU;
        let lean = if self.conifer { 0.04 } else { 0.13 };
        let offset = radial(hash_unit_01(self.hash, 4) * TAU) * (lean * self.radius);
        let crest = self.base + offset + Vec3::Y * self.height;
        let root = Vec3::new(self.base.x, self.skirt, self.base.z);
        let p = self.colors;
        let variant = self.hash.rotate_left(7);
        let width = self.radius * if self.conifer { 1.24 } else { 1.36 };
        if !relief {
            for axis in 0..2 {
                let dir = radial(yaw + FRAC_PI_2 * axis as f32);
                let i = out.batch.positions.len() as u32;
                let pick = variant >> (axis * 7);
                out.sheet = if self.radius > self.height {
                    4 + 2 * u32::from(self.conifer) + (pick & 1)
                } else if self.conifer {
                    // The two projections can differ in detail while keeping
                    // the same crown habit and height of the lowest whorl.
                    8 + (variant & 2) + (pick & 1)
                } else {
                    pick & 3
                };
                let gain = 0.89 + hash_unit_01(pick, 3) * 0.21;
                for [bottom, top] in super::silhouette::profile(out.sheet) {
                    let low = dir * (bottom * 2. - 1.);
                    let high = dir * (top * 2. - 1.);
                    out.push(
                        root + low * width,
                        Vec3::Y + low * 0.58,
                        p.skirt_top,
                        [bottom, 1.],
                    );
                    out.push(
                        crest + high * width,
                        Vec3::Y + high * 0.82,
                        shade_tint(p.crown_side, gain),
                        [top, 0.],
                    );
                }
                out.two_sided(i, i + 2, i + 1);
                out.two_sided(i + 1, i + 2, i + 3);
            }
        }
        // A shallow, tilted layer fills gaps between the branch profiles from
        // above. Keep it inside the crown so the tips still break the skyline.
        // Relief alone spans the entire height down to the downhill skirt.
        out.sheet = 12 + 2 * u32::from(self.conifer) + (variant & 1);
        let rim = out.batch.positions.len() as u32;
        let altitude = if !self.conifer {
            0.62
        } else if variant & 2 == 0 || self.radius > self.height {
            0.39
        } else {
            0.53
        };
        let rise = (self.radius * 0.23).min(self.height * 0.10);
        let anchor = if relief {
            root
        } else {
            self.base + offset * altitude + Vec3::Y * (self.height * altitude)
        };
        let scale = if relief {
            self.radius * 1.43
        } else {
            width * if self.conifer { 0.94 } else { 1.12 }
        };
        for (j, uv) in [[1., 1.], [0., 1.], [0., 0.], [1., 0.]]
            .into_iter()
            .enumerate()
        {
            let d = radial(yaw + (j as f32 + 0.5) * FRAC_PI_2);
            let tilt = if relief {
                0.
            } else {
                rise * (hash_unit_01(variant.rotate_left(j as u32 * 7), 4) - 0.5)
            };
            let side = anchor + d * scale + Vec3::Y * tilt;
            let tint = if relief {
                p.skirt_base
            } else if j % 2 == 0 {
                p.mid_bottom
            } else {
                p.mid_top
            };
            out.push(side, Vec3::Y + d, tint, uv);
            let a = rim + j as u32;
            let b = rim + (j as u32 + 1) % 4;
            if relief {
                out.batch.indices.extend([a, b, rim + 4]);
            } else {
                out.two_sided(a, b, rim + 4);
            }
        }
        let top = if relief {
            crest
        } else {
            anchor + offset * 0.1 + Vec3::Y * rise
        };
        out.push(top, Vec3::Y, p.crown_sunlit, [0.5, 0.5]);
        debug_assert_eq!(
            out.batch.positions.len() - start as usize,
            if relief { 5 } else { MAX_VERTICES }
        );
        debug_assert_eq!(
            out.batch.indices.len() - before,
            if relief { 12 } else { MAX_INDICES }
        );
        debug_assert_eq!(out.batch.positions.len(), out.uv.0.len());
    }
}
