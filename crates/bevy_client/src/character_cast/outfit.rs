//! One cache entry owns the rendered mesh and its simulation topology.
//! Fit depends on the neighbours in a layered outfit. Colour and the
//! actor's wind seed are applied later and never affect mesh identity.
use super::{
    AssembledWardrobeSpec, CLOSED_OUTER_BOTTOM_CULL_Y_M, LONG_COAT_BOTTOM_CULL_Y_M, Mesh,
    OgcClothMeshData, SEATED_OUTER_LUMBAR_INFLATE_M, bake_garment_tailoring_ao_colors,
    build_ogc_cloth_data_from_mesh, clip_and_tuck_wardrobe_bottom_mesh, ensure_character_tangents,
    inflate_wardrobe_mesh_positions, is_closed_outer_torso_mesh_idx, is_flowing_ogc_mesh_idx,
    is_long_coat_mesh_idx, is_skirt_mesh_idx, physique::Build, sanitize_ogc_long_coat_hem_pins,
    tailoring,
};
use bevy::prelude::{Color, Handle};

pub(super) struct Prepared {
    pub pack: Option<Handle<Mesh>>,
    pub surface: Handle<Mesh>,
    pub cloth: Option<OgcClothMeshData>,
    pub hip_half_width: f32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Cover {
    Open,
    Hip,
    Long,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Layer {
    Shirt,
    Bottom {
        cover: Cover,
        shoe: Option<usize>,
        seated: bool,
    },
    Hair {
        collar: bool,
    },
    Shoe,
    Coat {
        seated: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Pattern {
    pub index: usize,
    near: bool,
    layer: Layer,
    build: Build,
}

pub(super) fn layers(
    spec: &AssembledWardrobeSpec,
    near: bool,
    seated: bool,
) -> impl Iterator<Item = (Pattern, Color)> {
    let coat = spec.outer_layer_mesh_idx;
    let cover = match coat {
        Some(i) if is_long_coat_mesh_idx(i) => Cover::Long,
        Some(i) if is_closed_outer_torso_mesh_idx(i) => Cover::Hip,
        _ => Cover::Open,
    };
    let bottom = spec.bottom_mesh_idx;
    let skirt = is_skirt_mesh_idx(bottom);
    let shoe = (!skirt && bottom != 18).then_some(spec.footwear_mesh_idx);
    let build = Build::from_soma(spec.soma_weights);
    let piece = |index, layer, color| {
        let build = match layer {
            Layer::Shoe | Layer::Hair { .. } => Build::Regular,
            _ => build,
        };
        (
            Pattern {
                index,
                near,
                layer,
                build,
            },
            color,
        )
    };
    [
        (cover == Cover::Open).then_some(piece(
            spec.inner_top_mesh_idx,
            Layer::Shirt,
            spec.inner_color,
        )),
        // A knee-length coat hides short bottoms completely.
        (!(cover == Cover::Long && (skirt || bottom == 18))).then_some(piece(
            bottom,
            Layer::Bottom {
                cover,
                shoe,
                seated: seated && (cover != Cover::Open || skirt),
            },
            spec.bottom_color,
        )),
        Some(piece(
            spec.hair_mesh_idx,
            Layer::Hair {
                collar: cover != Cover::Open,
            },
            spec.hair_color,
        )),
        Some(piece(
            spec.footwear_mesh_idx,
            Layer::Shoe,
            spec.footwear_color,
        )),
        coat.map(|i| piece(i, Layer::Coat { seated }, spec.outer_color)),
    ]
    .into_iter()
    .flatten()
}

impl Pattern {
    // Measure only the draped hip panels. The hands and sleeve cuffs
    // sit out to the sides in the original A-pose. Ignore unused points
    // from the waist cut. The result shares the mesh cache lifetime.
    pub fn hip_half_width(self, mesh: &Mesh) -> f32 {
        if !matches!(self.layer, Layer::Bottom { .. } | Layer::Coat { .. }) {
            return 0.;
        }
        let Some(super::VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return 0.;
        };
        let Some(indices) = mesh.indices() else {
            return 0.;
        };
        indices
            .iter()
            .map(|i| points[i])
            .filter(|[x, y, _]| (0.60..=1.03).contains(y) && x.abs() < 0.310)
            .map(|[x, _, _]| x.abs())
            .fold(0., f32::max)
    }

    pub fn outer(self) -> bool {
        matches!(self.layer, Layer::Coat { .. })
    }

    pub fn attachment(self) -> super::WardrobeAttachedGarment {
        use super::WardrobeAttachedGarment as Piece;
        match self.layer {
            Layer::Hair { .. } => Piece::Hair(self.index),
            Layer::Shoe => Piece::Footwear,
            Layer::Shirt | Layer::Coat { .. } | Layer::Bottom { .. } => Piece::Street,
        }
    }

    pub fn label(self) -> &'static str {
        match self.layer {
            Layer::Shirt => "WardrobeInnerTop",
            Layer::Bottom { .. } => "WardrobeBottom",
            Layer::Hair { .. } => "WardrobeHair",
            Layer::Shoe => "WardrobeFootwear",
            Layer::Coat { .. } => "WardrobeOuterLayer",
        }
    }

    pub fn shoe(self) -> Option<usize> {
        if let Layer::Bottom { shoe, .. } = self.layer {
            shoe
        } else {
            None
        }
    }

    // The waistband and pockets stay hidden under a closed coat.
    pub fn panel(self) -> Option<crate::character_registry::Panel> {
        if matches!(
            self.layer,
            Layer::Bottom {
                cover: Cover::Hip | Cover::Long,
                ..
            }
        ) {
            return None;
        }
        crate::character_registry::Panel::for_slot(self.index)
    }

    fn flowing(self) -> bool {
        self.near
            && is_flowing_ogc_mesh_idx(self.index)
            && matches!(
                self.layer,
                Layer::Coat { seated: false } | Layer::Bottom { seated: false, .. }
            )
    }

    fn clearance(self) -> (f32, (f32, f32), f32, f32) {
        let lod = |near, far| if self.near { near } else { far };
        match self.layer {
            Layer::Hair { collar } => (0., (1.10, 1.80), if collar { 0.016 } else { 0.008 }, 0.),
            Layer::Shoe => (0., (0., 0.35), 0., 0.),
            Layer::Shirt => (lod(0.0045, 0.007), (0.96, 1.52), 0., 0.),
            Layer::Coat { seated } => {
                let lumbar = if seated && is_closed_outer_torso_mesh_idx(self.index) {
                    SEATED_OUTER_LUMBAR_INFLATE_M
                } else {
                    0.
                };
                (lod(0.016, 0.0185), (0.44, 1.54), 0., lumbar)
            }
            Layer::Bottom { cover, .. } => {
                let inflate = match cover {
                    Cover::Long => lod(0.002, 0.003),
                    Cover::Hip => lod(0.0035, 0.0055),
                    Cover::Open if self.index == 23 => lod(0.0095, 0.0115),
                    Cover::Open if is_skirt_mesh_idx(self.index) => lod(0.0065, 0.0085),
                    Cover::Open => lod(0.0055, 0.0075),
                };
                (
                    inflate,
                    (0.06, if self.index == 23 { 1.34 } else { 1.03 }),
                    0.,
                    0.,
                )
            }
        }
    }

    pub fn prepare(self, raw: &Mesh, footwear: Option<&Mesh>) -> (Mesh, Option<OgcClothMeshData>) {
        let (inflate, band, collar, lumbar) = self.clearance();
        let mut cloth = raw.clone();
        // Mark the uncut pattern. Fitting the cuff adds vertices and
        // interpolates both the weave and the stitching along each cut.
        let panel = self.panel();
        if let Some(panel) = panel {
            panel.bind(self.index, &mut cloth);
        }
        let flowing = self.flowing();
        if !flowing {
            cloth.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        } else if is_long_coat_mesh_idx(self.index) {
            sanitize_ogc_long_coat_hem_pins(&mut cloth);
        }
        inflate_wardrobe_mesh_positions(&mut cloth, inflate, band, collar, lumbar);
        // Correct shell clearance and sleeve normals before joining
        // seams. Moving split UV vertices afterwards opens the armholes.
        if self.outer() {
            tailoring::coat::finish(&mut cloth);
        }
        if !matches!(self.layer, Layer::Hair { .. } | Layer::Shoe) {
            tailoring::fit(raw, &mut cloth, self.layer == Layer::Shirt);
        }
        match self.layer {
            Layer::Coat { seated } => {
                if !seated
                    && is_closed_outer_torso_mesh_idx(self.index)
                    && !is_long_coat_mesh_idx(self.index)
                {
                    tailoring::short_jacket(&mut cloth, self.near);
                }
            }
            Layer::Bottom {
                cover,
                seated,
                shoe,
            } => {
                if shoe.is_some() {
                    tailoring::cuffs(&mut cloth, footwear);
                }
                // Leave the waistband inside the jacket as the knees lift.
                // Seated torsos need the shorter, open-backed cut.
                let plane = match cover {
                    Cover::Open => None,
                    Cover::Hip => Some((
                        if seated { 0.788 } else { 0.924 },
                        CLOSED_OUTER_BOTTOM_CULL_Y_M,
                    )),
                    Cover::Long => Some((
                        if seated { 0.542 } else { 0.632 },
                        LONG_COAT_BOTTOM_CULL_Y_M,
                    )),
                };
                if let Some((height, tuck)) = plane {
                    clip_and_tuck_wardrobe_bottom_mesh(
                        &mut cloth,
                        height,
                        tuck,
                        if seated { 0.010 } else { 0.016 },
                        seated.then_some(tuck),
                        !is_skirt_mesh_idx(self.index),
                    );
                }
            }
            _ => {}
        }
        self.build.fit(&mut cloth);
        // Read pin weights only after the last cut and before replacing
        // the source vertex colours with fabric shading.
        let dynamics = if flowing {
            build_ogc_cloth_data_from_mesh(&cloth, 0)
        } else {
            None
        };
        if self.layer == Layer::Shoe {
            sole_and_cuff(raw, &mut cloth);
        } else if !matches!(self.layer, Layer::Hair { .. }) {
            bake_garment_tailoring_ao_colors(&mut cloth, self.index);
        }
        if let Some(panel) = panel {
            panel.tint(self.index, raw, &mut cloth);
        }
        if self.layer != Layer::Shoe {
            cloth.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        }
        ensure_character_tangents(&mut cloth);
        if let Err(e) = cloth.generate_skinned_mesh_bounds() {
            bevy::log::warn_once!("Wardrobe slot {} lacks skin bounds: {e:?}", self.index);
        }
        (cloth, dynamics)
    }
}

// Work in the same bind space used to tuck trouser cuffs. Replace the
// source cloth constraints with an opaque welt, toe guard and shaft rim.
fn sole_and_cuff(raw: &Mesh, shoe: &mut Mesh) {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let Some(Float32x3(rest)) = raw.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return;
    };
    let top = rest.iter().map(|p| p[1]).fold(0., f32::max);
    let trim: Vec<_> = rest
        .iter()
        .map(|&[_, y, z]| {
            let sole = ((0.040 - y) / 0.022).clamp(0., 1.);
            let (toe, rim) = if top > 0.15 {
                (
                    ((z - 0.142) / 0.035).clamp(0., 1.),
                    ((y - top + 0.022) / 0.012).clamp(0., 1.),
                )
            } else {
                (0., 0.)
            };
            let dark = (0.73 * sole).max(0.44 * toe).max(0.52 * rim);
            [1. - dark, 1. - 0.94 * dark, 1. - 0.88 * dark, 1.]
        })
        .collect();
    shoe.insert_attribute(Mesh::ATTRIBUTE_COLOR, trim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character_cast::{
        Cc0BoneRole as Bone, PrecipitationState, ResidentDNA, ResidentMeshAssembler, Temperament,
        VertexAttributeValues as Stream,
        rig_test::{Rig, deform},
    };
    use bevy::prelude::{Quat, Vec3};

    fn everyday() -> AssembledWardrobeSpec {
        let dna = ResidentDNA::from_stable_id(70219, 34, Temperament::Steady);
        let mut spec = ResidentMeshAssembler::resolve_wardrobe_spec(
            dna,
            12.,
            PrecipitationState::None,
            16.,
            false,
        );
        spec.bottom_mesh_idx = 14;
        spec.outer_layer_mesh_idx = Some(31);
        spec.footwear_mesh_idx = 99;
        spec
    }

    fn positions(mesh: &Mesh) -> &[[f32; 3]] {
        let Some(Stream::Float32x3(v)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("positions")
        };
        v
    }

    fn layer(spec: &AssembledWardrobeSpec, near: bool, seated: bool, index: usize) -> Pattern {
        layers(spec, near, seated)
            .map(|(part, _)| part)
            .find(|p| p.index == index)
            .expect("visible garment")
    }

    fn load(near: bool) -> Rig {
        Rig::load(if near {
            "modular_wardrobe_v3_sculpt"
        } else {
            "modular_wardrobe_v3_lod1"
        })
    }

    // Project the visible panel into the requested view. Interpolate the
    // surface under the samples, sorted vertically in the same view.
    fn surface_gap(
        samples: &[Vec3],
        covered: &Mesh,
        skin: &[bevy::math::Mat4],
        view: impl Fn(Vec3) -> Vec3,
        include: impl Fn([f32; 3]) -> bool,
    ) -> f32 {
        use bevy::math::{Mat2, Vec3Swizzles};
        let points = deform(covered, skin);
        let bind = positions(covered);
        let mut gap = f32::INFINITY;
        let indices = covered
            .indices()
            .expect("indexed clothing")
            .iter()
            .collect::<Vec<_>>();
        for tri in indices.chunks_exact(3) {
            if tri.iter().any(|&i| !include(bind[i])) {
                continue;
            }
            let [a, b, c] = [0, 1, 2].map(|j| view(points[tri[j]]));
            let edges = Mat2::from_cols((b - a).yz(), (c - a).yz());
            if edges.determinant().abs() < 1e-9 {
                continue;
            }
            let mat = edges.inverse();
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let first = samples.partition_point(|p| p.y < lo.y);
            for &h in &samples[first..] {
                if h.y > hi.y {
                    break;
                }
                if h.z < lo.z
                    || h.z > hi.z
                    || (h.x < 0. && lo.x - h.x >= gap)
                    || (h.x >= 0. && h.x - hi.x >= gap)
                {
                    continue;
                }
                let uv = mat * (h - a).yz();
                if uv.min_element() < 0. || uv.x + uv.y > 1. {
                    continue;
                }
                let x = a.x + (b.x - a.x) * uv.x + (c.x - a.x) * uv.y;
                gap = gap.min(h.x.signum() * (h.x - x));
            }
        }
        gap
    }

    #[test]
    fn wardrobes_share_the_body_profile_without_duplicating_head_and_shoes() {
        let mut spec = everyday();
        let mut heads = std::collections::HashSet::new();
        let mut shoes = std::collections::HashSet::new();
        let mut bodies = std::collections::HashSet::new();
        for i in 0..96 {
            let dna = ResidentDNA::from_stable_id(i, 34, Temperament::Steady);
            spec.soma_weights = dna.somatotype.map(|a| f32::from(a) / 127. * 0.85);
            let build = Build::from_soma(spec.soma_weights);
            let coat = layer(&spec, true, false, 31);
            let trousers = layer(&spec, true, false, 14);
            assert_eq!(coat.build, build);
            assert_eq!(trousers.build, build);
            heads.insert(layer(&spec, true, false, spec.hair_mesh_idx));
            shoes.insert(layer(&spec, true, false, spec.footwear_mesh_idx));
            bodies.insert(coat);
        }
        assert_eq!((heads.len(), shoes.len(), bodies.len()), (1, 1, 5));
    }

    #[test]
    fn both_straps_ride_the_moving_shoulders_in_each_outdoor_layer() {
        use crate::explorer_figure::{PlayerCc0Pose, evaluate_player_cc0_bone_char_rot};
        use bevy::math::Vec3Swizzles;
        for near in [true, false] {
            let suits = load(near);
            let rig = Rig::load(if near {
                "cc0_human_v3_sculpt_lod0"
            } else {
                "cc0_human_v3_sculpt_lod1"
            });
            let mut spec = everyday();
            for index in [25, 27, 30, 31, 33] {
                spec.outer_layer_mesh_idx = Some(index);
                let raw = suits.mesh(index);
                for build in [
                    Build::Regular,
                    Build::Slender,
                    Build::Full,
                    Build::BroadShoulders,
                    Build::BroadHips,
                ] {
                    let part = Pattern {
                        build,
                        ..layer(&spec, near, false, index)
                    };
                    let coat = part.prepare(&raw, None).0;
                    let pack = super::super::pack::fit(&coat)
                        .unwrap_or_else(|| panic!("no fit for {index}/{build:?}/{near}"));
                    let Some(Stream::Float32x3(n)) = pack.attribute(Mesh::ATTRIBUTE_NORMAL) else {
                        panic!("normals")
                    };
                    assert!(n.iter().all(|&n| Vec3::from(n).is_normalized()));
                    assert!(pack.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
                    for (phase, sprint) in [(0., 0.), (0.5, 0.), (0.625, 1.)] {
                        let pose = PlayerCc0Pose::stride_sample(
                            phase,
                            1.,
                            sprint,
                            part.hip_half_width(&coat),
                        );
                        let skin =
                            rig.evaluate(|role| evaluate_player_cc0_bone_char_rot(role, &pose, 0.));
                        let fitted = deform(&pack, &skin);
                        for side in [-1., 1.] {
                            // Look down on the crown of each shoulder.
                            let mut strap: Vec<_> = fitted
                                .iter()
                                .zip(positions(&pack))
                                .filter(|(_, r)| {
                                    r[1] > 1.395
                                        && side * r[0] > 0.05
                                        && (r[2] - 0.012).abs() < 0.014
                                })
                                .map(|(p, _)| p.yxz())
                                .collect();
                            assert!(strap.len() >= 5);
                            strap.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
                            let gap =
                                surface_gap(&strap, &coat, &skin, |p| p.yxz(), |p| p[1] > 1.22);
                            assert!(
                                (0.0001..0.017).contains(&gap),
                                "{gap} m over shoulder {side} near={near} {build:?} slot {index} phase={phase}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn seams_stay_on_their_own_side_on_both_exports() {
        for near in [true, false] {
            let rig = load(near);
            for slot in [
                2, 3, 7, 8, 9, 11, 12, 14, 15, 17, 18, 19, 20, 23, 24, 25, 26, 27, 28, 29, 30, 31,
                32, 33, 35,
            ] {
                let trousers = (12..24).contains(&slot);
                let mut spec = everyday();
                spec.outer_layer_mesh_idx = (slot >= 24).then_some(slot);
                if slot < 12 {
                    spec.inner_top_mesh_idx = slot;
                } else if trousers {
                    spec.bottom_mesh_idx = slot;
                    spec.outer_layer_mesh_idx = Some(31);
                    assert!(layer(&spec, near, false, slot).panel().is_none());
                    spec.outer_layer_mesh_idx = None;
                }
                let raw = rig.mesh(slot);
                let footwear = trousers.then(|| rig.mesh(spec.footwear_mesh_idx));
                let (part, _) = layer(&spec, near, false, slot).prepare(&raw, footwear.as_ref());
                let point = positions(&raw);
                if slot >= 24 {
                    let mut seam = std::collections::HashMap::new();
                    for (&p, &fit) in point.iter().zip(positions(&part)) {
                        let rest = p.map(|v| (v * 100_000.).round() as i32);
                        let joined = seam.entry(rest).or_insert(fit);
                        assert_eq!(*joined, fit, "slot={slot} near={near} cracked at {p:?}");
                    }
                }
                let Some(Stream::Float32x2(uv)) = part.attribute(Mesh::ATTRIBUTE_UV_1) else {
                    panic!("missing garment panel on slot {slot}, near={near}")
                };
                let point = positions(&part);
                assert_eq!(
                    uv.len(),
                    point.len(),
                    "incomplete panel on slot {slot}, near={near}"
                );
                let scale =
                    crate::character_registry::fabric_weave_for_garment_slot(slot).repetitions();
                let indices = part
                    .indices()
                    .expect("triangles")
                    .iter()
                    .collect::<Vec<_>>();
                let mut hit = [0; 2];
                let mut hips = [0; 2];
                // Check the actual raster interpolation. The coarse model
                // spans the centre of the back in a single triangle.
                for tri in indices.chunks_exact(3) {
                    let triangle = [tri[0], tri[1], tri[2]];
                    let blend =
                        |p: [f32; 3], q: [f32; 3]| Vec3::from_array(p).dot(Vec3::from_array(q));
                    for w in [
                        [0.5, 0.5, 0.],
                        [0., 0.5, 0.5],
                        [0.5, 0., 0.5],
                        [0.33333334; 3],
                    ] {
                        let at = |axis: usize| blend(triangle.map(|i| uv[i][axis]), w) * scale;
                        let u = at(0);
                        let v = at(1);
                        let x = blend(triangle.map(|i| point[i][0]), w);
                        let z = blend(triangle.map(|i| point[i][2]), w);
                        let (front, rear) = if trousers {
                            let y = blend(triangle.map(|i| point[i][1]), w);
                            if (0.94..1.015).contains(&y)
                                && x.abs() > 0.11
                                && (z - 0.018).abs() < 0.042
                            {
                                assert!(
                                    (0.76 + 0.32 * v - y).abs() < 0.016,
                                    "side seam dropped the belt on {slot} at {x} {y} {z}"
                                );
                                hips[usize::from(x > 0.)] += 1;
                            }
                            (u > 0.945 && v > 0.24, u < 0.089 && v > 0.24)
                        } else {
                            let centre = (u - 0.5).abs();
                            (
                                centre < 0.04 && v > 0.43,
                                centre < 0.10 && v > 0.070 && v < 0.20,
                            )
                        };
                        if front || rear {
                            assert!(
                                if front {
                                    x.abs() < 0.032 && z > 0.04
                                } else {
                                    x.abs() < 0.064 && z < -0.04
                                },
                                "slot {slot} near {near} x={x} z={z} v={v}"
                            );
                            hit[usize::from(rear)] += 1;
                        }
                    }
                }
                assert!(
                    hit.into_iter().all(|n| n > 0),
                    "slot {slot} near {near} missing panel {hit:?}"
                );
                if trousers {
                    assert!(
                        hips.into_iter().all(|n| n > 0),
                        "missing hip on slot {slot} near {near} {hips:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn relaxed_palms_clear_the_moving_coat_and_thigh() {
        use crate::explorer_figure::{PlayerCc0Pose, evaluate_player_cc0_bone_char_rot};
        for near in [true, false] {
            let rig = Rig::load(if near {
                "cc0_human_v3_sculpt_lod0"
            } else {
                "cc0_human_v3_sculpt_lod1"
            });
            let body = rig.mesh(0);
            let suits = load(near);
            let mut spec = everyday();
            for (index, weight) in [(14, 0.), (16, -0.8), (25, 0.8), (28, 0.), (31, 0.)] {
                spec.soma_weights = [
                    0.,
                    weight,
                    0.,
                    if index == 28 { 0.8 } else { 0. },
                    if index == 31 { 0.8 } else { 0. },
                    0.,
                ];
                spec.bottom_mesh_idx = if index < 24 { index } else { 14 };
                spec.outer_layer_mesh_idx = (index >= 24).then_some(index);
                let pattern = layer(&spec, near, false, index);
                let piece = pattern.prepare(&suits.mesh(index), None).0;
                let width = pattern.hip_half_width(&piece);
                assert!((0.18..0.29).contains(&width));
                let mut closest = f32::INFINITY;
                for (blend, sprint, turn, pitch, bank) in [
                    (0., 0., 0., 0., 0.),
                    (0.5, 0.5, 0., 0., 0.),
                    (1., 0., 0., 0., 0.),
                    (1., 1., 0., 0., 0.),
                    (1., 0., 1., 0., 0.),
                    (1., 0., -1., 0., 0.),
                    // Check the bank at speed, a turning start, and the
                    // residual lean when braking out of the turn.
                    (1., 0., 0.75, 0., -0.15),
                    (0.3, 0., -0.6, 0.13, 0.05),
                    (0.7, 0., 0., -0.12, 0.10),
                ] {
                    for i in 0..if blend > 0. { 32 } else { 1 } {
                        let pose = PlayerCc0Pose::turn_sample(
                            i as f32 / 32.,
                            blend,
                            sprint,
                            width,
                            turn,
                            pitch,
                            bank,
                        );
                        let skin =
                            rig.evaluate(|role| evaluate_player_cc0_bone_char_rot(role, &pose, 0.));
                        let mut hands = deform(&body, &skin)
                            .into_iter()
                            .zip(positions(&body))
                            .filter_map(|(p, rest)| (rest[0].abs() > 0.515).then_some(p))
                            .collect::<Vec<_>>();
                        assert!(hands.len() > 64);
                        hands.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
                        let gap = surface_gap(
                            &hands,
                            &piece,
                            &skin,
                            |p| p,
                            |p| p[0].abs() <= 0.31 && p[1] <= 1.18,
                        );
                        assert!(
                            gap > 0.001,
                            "near={near} layer={index} width={width} blend={blend} sprint={sprint} turn={turn} pitch={pitch} bank={bank} phase={i}/32 gap={gap}"
                        );
                        closest = closest.min(gap);
                    }
                }
                assert!(
                    closest < 0.08,
                    "hand flares away from layer {index} by {closest}"
                );
            }
        }
    }

    #[test]
    fn loading_a_hairstyle_keeps_the_fitted_shell_and_taper_on_both_rigs() {
        let mut spec = everyday();
        for near in [true, false] {
            let source = load(near);
            for index in 36..84 {
                spec.hair_mesh_idx = index;
                let raw = source.mesh(index);
                let pattern = layer(&spec, near, false, index);
                assert!(
                    matches!(pattern.attachment(), super::super::WardrobeAttachedGarment::Hair(i) if i == index)
                );
                let (prepared, job) = pattern.prepare(&raw, None);
                assert!(job.is_none());
                let Some(Stream::Float32x2(uv)) = prepared.attribute(Mesh::ATTRIBUTE_UV_0) else {
                    panic!("missing hair atlas");
                };
                let mut roots = 0;
                for ((a, b), p) in positions(&raw).iter().zip(positions(&prepared)).zip(uv) {
                    if p[1] < 0.1 {
                        assert!((0.016..0.043).contains(&p[1]));
                        roots += 1;
                    }
                    if a[1] >= 1.49 {
                        assert_eq!(a, b);
                    }
                }
                assert!(roots > 0);
                assert!(prepared.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
            }
        }
    }

    #[test]
    fn raised_thigh_keeps_the_waist_inside_the_moving_jacket_on_both_rigs() {
        for near in [true, false] {
            let rig = load(near);
            assert_eq!(
                (rig.id("Hips"), rig.id("L_Thigh"), rig.id("R_Thigh")),
                (0, 1, if near { 8 } else { 6 })
            );
            let mut spec = everyday();
            let (jeans, _) =
                layer(&spec, near, false, 14).prepare(&rig.mesh(14), Some(&rig.mesh(99)));
            for jacket in [26, 27, 28, 29, 31, 33] {
                spec.outer_layer_mesh_idx = Some(jacket);
                let (coat, _) = layer(&spec, near, false, jacket).prepare(&rig.mesh(jacket), None);
                // A wide hem sits outside the narrow upper arm on a
                // parka. Every side panel still faces away from the hips.
                let Some(Stream::Float32x3(normals)) = coat.attribute(Mesh::ATTRIBUTE_NORMAL)
                else {
                    panic!("coat normals")
                };
                let p = positions(&coat);
                let mut panels = [0; 2];
                for tri in coat
                    .indices()
                    .expect("jacket triangles")
                    .iter()
                    .collect::<Vec<_>>()
                    .chunks_exact(3)
                {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|j| Vec3::from_array(p[j]));
                    let center = (a + b + c) / 3.;
                    if !(0.815..0.95).contains(&center.y) || center.x.abs() < 0.12 {
                        continue;
                    }
                    let out = Vec3::new(center.x, 0., center.z - 0.015).normalize();
                    let n = tri
                        .iter()
                        .map(|&j| Vec3::from_array(normals[j]))
                        .sum::<Vec3>()
                        / 3.;
                    let face = (b - a).cross(c - a).normalize_or_zero();
                    assert!(
                        n.dot(out) > 0.2 && face.dot(out) > 0.,
                        "inverted hem on {jacket} near={near} at {center} face {face} n {n}"
                    );
                    panels[usize::from(center.x > 0.)] += 1;
                }
                assert!(panels.iter().all(|&n| n > 0));
                for side in [false, true] {
                    let pose = rig.evaluate(|r| {
                        let theta = match r {
                            Bone::LThigh if !side => -0.64,
                            Bone::RThigh if side => -0.64,
                            Bone::RThigh | Bone::LThigh => 0.34,
                            Bone::LShin | Bone::RShin => 0.33,
                            _ => 0.,
                        };
                        (Vec3::ZERO, Quat::from_rotation_x(theta), true)
                    });
                    let edge = |mesh: &Mesh, hem: bool| {
                        let at = deform(mesh, &pose);
                        let y = positions(mesh);
                        let ring = mesh
                            .indices()
                            .expect("triangles")
                            .iter()
                            .filter(|&i| {
                                if hem {
                                    y[i][1] < 0.822
                                } else {
                                    y[i][1] > 0.923
                                }
                            })
                            .map(|i| at[i].y);
                        if hem {
                            ring.reduce(f32::max)
                        } else {
                            ring.reduce(f32::min)
                        }
                        .expect("covered rim")
                    };
                    let underlap = edge(&jeans, false) - edge(&coat, true);
                    assert!(
                        underlap > 0.003,
                        "slot {jacket} near={near} right={side}: overlap {underlap}"
                    );
                }
            }
        }
    }

    #[test]
    fn cuffs_track_the_shoe_and_simulation_uses_the_finished_panels() {
        for near in [true, false] {
            let rig = load(near);
            let mut spec = everyday();
            for slot in 84..100 {
                spec.footwear_mesh_idx = slot;
                let boot = rig.mesh(slot);
                let rim = positions(&boot).iter().map(|p| p[1]).fold(0., f32::max);
                let part = layer(&spec, near, false, 14);
                let (jeans, _) = part.prepare(&rig.mesh(14), Some(&boot));
                let low = jeans
                    .indices()
                    .expect("denim")
                    .iter()
                    .map(|i| positions(&jeans)[i][1])
                    .fold(f32::INFINITY, f32::min);
                if rim >= 0.13 {
                    assert!(
                        (0.020..0.034).contains(&(rim - low)),
                        "boot {slot} rim {rim} cuff {low}"
                    );
                } else {
                    assert!((low - 0.085).abs() < 0.001, "shoe {slot}: {low}");
                }
                let (shoe, _) = layer(&spec, near, false, slot).prepare(&boot, None);
                let Some(Stream::Float32x4(trim)) = shoe.attribute(Mesh::ATTRIBUTE_COLOR) else {
                    panic!("missing sole for {slot}")
                };
                assert!(trim.iter().all(|p| p[3] == 1.) && trim.iter().any(|p| p[0] < 0.56));
                if matches!(slot, 88 | 99) {
                    let Some(Stream::Float32x2(uv)) = shoe.attribute(Mesh::ATTRIBUTE_UV_1) else {
                        panic!("missing laces")
                    };
                    for side in [-1., 1.] {
                        let mut front = false;
                        for (&[x, _, z], &[u, v]) in positions(&shoe).iter().zip(uv) {
                            if side * x <= 0. {
                                continue;
                            }
                            if z <= 0. {
                                assert_eq!(v, 0.);
                            }
                            front |=
                                z > 0.045 && (u - 0.5).abs() < 0.17 && (0.22..0.52).contains(&v);
                        }
                        assert!(front, "misplaced laces on {slot} side {side} near={near}");
                    }
                }
                assert!(shoe.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
            }
            // A skirt can be free, cut under a jacket, or seated. Each
            // surface must keep its own topology and joint palette.
            spec.bottom_mesh_idx = 13;
            for seated in [false, true] {
                for outer in [None, Some(31)] {
                    spec.outer_layer_mesh_idx = outer;
                    let part = layer(&spec, near, seated, 13);
                    let (skirt, data) = part.prepare(&rig.mesh(13), None);
                    let n = positions(&skirt).len();
                    assert_eq!(n, skirt.count_vertices());
                    let rest = rig.evaluate(|_| (Vec3::ZERO, Quat::IDENTITY, true));
                    assert_eq!(deform(&skirt, &rest).len(), n);
                    assert_eq!(data.is_some(), near && !seated);
                    if let Some(data) = data {
                        assert!(data.has_free_cloth && !data.edges.is_empty());
                        assert_eq!(n, data.vertices.len());
                        for (v, p) in data.vertices.iter().zip(positions(&skirt)) {
                            assert_eq!(v.rest_pos[..3], p[..]);
                        }
                    }
                }
            }
        }
    }
}
