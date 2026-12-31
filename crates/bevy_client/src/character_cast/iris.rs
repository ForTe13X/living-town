//! The eyes and teeth share one surface and all the face targets. Vary
//! pigment and the optical normal only, retaining the exact lid clearance.
use super::{CharacterPbrTextures, VertexAttributeValues as Attr};
use bevy::prelude::*;
use std::collections::HashMap;

pub(super) type Regions = [[f32; 3]; 2];

// Linear factors for the pale iris fibres in the atlas. Each resident
// keeps the same hue across outfit changes and levels of detail.
const PIGMENTS: [Vec3; 4] = [
    Vec3::new(0.61, 0.79, 0.49),
    Vec3::new(0.47, 0.20, 0.10),
    Vec3::new(0.86, 0.54, 0.25),
    Vec3::new(0.38, 0.68, 0.94),
];

#[derive(Default)]
pub(super) struct Eyes {
    variants: HashMap<(AssetId<Mesh>, usize), Handle<Mesh>>,
}

impl Eyes {
    pub fn fit(
        &mut self,
        source: &Handle<Mesh>,
        meshes: &mut Assets<Mesh>,
        regions: Regions,
        pigment: u8,
    ) -> Option<Handle<Mesh>> {
        let tint = usize::from(pigment) * PIGMENTS.len() / 256;
        let key = (source.id(), tint);
        if let Some(existing) = self.variants.get(&key) {
            return Some(existing.clone());
        }
        let mut model = meshes.get(source)?.clone();
        shade(&mut model, regions, PIGMENTS[tint])?;
        let handle = meshes.add(model);
        self.variants.insert(key, handle.clone());
        Some(handle)
    }
}

fn shade(mesh: &mut Mesh, regions: Regions, tint: Vec3) -> Option<()> {
    let Attr::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)? else {
        return None;
    };
    let Attr::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)? else {
        return None;
    };
    let Attr::Float32x4(tangents) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT)? else {
        return None;
    };
    if mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        || normals.len() != uv.len()
        || tangents.len() != uv.len()
    {
        return None;
    }
    let mut ns = normals.clone();
    let mut ts = tangents.clone();
    let mut colors = vec![[1.; 4]; uv.len()];
    for (i, &st) in uv.iter().enumerate() {
        for [x, y, radius] in regions {
            let offset = (Vec2::from_array(st) - Vec2::new(x, y)) / radius;
            let r = offset.length();
            if r >= 1.68 {
                continue;
            }
            // The iris is recessed in the sculpt. Its tear film reflects
            // light off a convex surface. Follow the UV chart on each side
            // and fade into the authored sclera before the canthi.
            let n = Vec3::from_array(ns[i]);
            let t = Vec4::from_array(ts[i]);
            let u = t.truncate().truncate().normalize_or(Vec2::X);
            let xy = u * offset.x + u.perp() * (t.w * offset.y);
            let glass = (xy * 0.62).extend(1.).normalize();
            let dome = 1. - smoothstep(0.92, 1.68, r);
            let optical = n.lerp(glass, dome).normalize_or(n);
            ns[i] = optical.to_array();
            let tangent = t
                .truncate()
                .reject_from_normalized(optical)
                .normalize_or(u.extend(0.));
            ts[i] = tangent.extend(t.w).to_array();
            let dye = 1. - smoothstep(0.79, 1.03, r);
            colors[i] = Vec3::ONE.lerp(tint, dye).extend(1.).to_array();
            break;
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, ns);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, ts);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    Some(())
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn finish(material: &mut StandardMaterial, maps: &CharacterPbrTextures) {
    material.base_color = Color::WHITE;
    material.base_color_texture = Some(maps.diffuse.clone());
    material.normal_map_texture = Some(maps.normal.clone());
    material.metallic_roughness_texture = Some(maps.arm.clone());
    material.occlusion_texture = Some(maps.arm.clone());
    // Roughness is already calibrated per island, including the teeth.
    material.perceptual_roughness = 1.;
    material.metallic = 0.;
    material.reflectance = 0.40;
    material.clearcoat = 0.14;
    material.clearcoat_perceptual_roughness = 0.28;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{character_cast::rig_test::Rig, character_registry::CharacterManifest};

    #[test]
    fn eye_variants_share_by_pigment_and_leave_teeth_and_blinks_in_place() {
        let config = CharacterManifest::canonical_fallback();
        let regions = config
            .textures
            .char_eye
            .iris_regions_uv
            .expect("shipped eye layout");
        let mut assets = Assets::<Mesh>::default();
        let mut eyes = Eyes::default();
        for lod in 0..3 {
            let rig = Rig::load(&format!("cc0_human_v3_sculpt_lod{lod}"));
            let base = assets.add(rig.mesh(1));
            for pigment in [0, 63, 64, 127, 128, 191, 192, 255] {
                let h = eyes
                    .fit(&base, &mut assets, regions, pigment)
                    .expect("fitted eyes");
                let original = assets.get(&base).expect("base mesh");
                let fit = assets.get(&h).expect("optical normals");
                let Some(Attr::Float32x3(p)) = fit.attribute(Mesh::ATTRIBUTE_POSITION) else {
                    panic!()
                };
                let Some(Attr::Float32x3(bind)) = original.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!()
                };
                assert_eq!(p, bind);
                assert!(original.attribute(Mesh::ATTRIBUTE_COLOR).is_none());
                let Some(Attr::Float32x2(uv)) = fit.attribute(Mesh::ATTRIBUTE_UV_0) else {
                    panic!()
                };
                let Some(Attr::Float32x4(rgba)) = fit.attribute(Mesh::ATTRIBUTE_COLOR) else {
                    panic!()
                };
                let Some(Attr::Float32x3(normals)) = fit.attribute(Mesh::ATTRIBUTE_NORMAL) else {
                    panic!()
                };
                let Some(Attr::Float32x4(tangents)) = fit.attribute(Mesh::ATTRIBUTE_TANGENT) else {
                    panic!()
                };
                let mut seen = [false; 3];
                for (i, &st) in uv.iter().enumerate() {
                    if st[0] < 0.15 && st[1] < 0.11 {
                        seen[2] = true;
                        assert_eq!(rgba[i], [1.; 4]);
                    }
                    for (side, [x, y, r]) in regions.into_iter().enumerate() {
                        if (Vec2::from(st) - Vec2::new(x, y)).length() > 0.76 * r {
                            continue;
                        }
                        seen[side] = true;
                        assert_eq!(
                            rgba[i],
                            PIGMENTS[(pigment / 64) as usize].extend(1.).to_array()
                        );
                        let n = Vec3::from(normals[i]);
                        assert!(n.z > 0.85 && n.is_normalized());
                        assert!(n.dot(Vec4::from(tangents[i]).truncate()).abs() < 1e-5);
                    }
                }
                assert_eq!(seen, [true; 3]);
            }
        }
        assert_eq!(eyes.variants.len(), 3 * PIGMENTS.len());
    }
}
