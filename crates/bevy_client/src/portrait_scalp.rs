//! Bind the undercoat to the cut. The source scalp shell follows the whole
//! head down the neck and below the ears, even under a short style. Give it
//! a softer border in head space, preserving the source skin and UV seams.
use super::{Fit, PortraitCache, filter, smooth};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{UvChannel, VertexAttributeValues},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

// Eye plane, in mm. The back of the neck descends behind the ears. At
// the temple the roots rise behind the fringe and clear the moving brow.
fn margin(fit: Fit, q: Vec3) -> f32 {
    let back = -q.z;
    let temple = 13. + 38. * smooth(q.z, -54., -12.) + 20. * smooth(q.z, -18., 13.);
    let neck = if fit.closed > -2.5 {
        -3. - 37. * smooth(back, 77., 145.)
    } else if fit.count == 11783 {
        4. - 72. * smooth(back, 81., 155.)
    } else {
        7. - 86. * smooth(back, 86., 163.)
    };
    q.y - (temple + (neck - temple) * smooth(back, 50., 82.))
}

pub(super) fn dress(fit: Fit, mesh: &mut Mesh) -> bool {
    let expected = match fit.count {
        11752 => 499,
        11791 => 561,
        11783 => 566,
        11842 => 517,
        _ => return false,
    };
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    if points.len() != expected || mesh.contains_attribute(Mesh::ATTRIBUTE_UV_1) {
        return false;
    }
    let origin = Vec3::new(0., fit.eye.y, fit.eye.z);
    let mut positions = Vec::with_capacity(expected);
    let mut uv = Vec::with_capacity(expected);
    for &p in points {
        let point = Vec3::from_array(p);
        let q = point * 1000. - origin;
        if !q.is_finite() || q.abs().max_element() > 215. {
            return false;
        }
        let d = margin(fit, q);
        // A few tenths of a millimetre keep the roots out of the moving skin.
        // Equal positions on either side of a UV split get the same offset.
        let normal =
            Vec3::new(q.x * 1.10, (q.y - 22.) * 0.94, (q.z + 76.) * 0.96).normalize_or_zero();
        let rise = ((d + 6.) / 14.).clamp(0., 1.);
        positions.push((point + normal * (0.00024 + 0.00058 * rise)).to_array());
        // Follow the nape without a wrap seam. The sampler repeats along
        // the hairline and clamps to transparent skin below it.
        let u = q.x * (1. + 0.008 * (q.z + 93.));
        uv.push([u / 73., (d + 24.) / 192.]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
    true
}

const SIDE: usize = 256;

fn roots() -> Image {
    let mut texels = Vec::with_capacity(SIDE * SIDE * 4);
    let mut fibres = [(0., 0.); SIDE];
    for (i, f) in fibres.iter_mut().enumerate() {
        let s = (i as f32 + 0.5) * std::f32::consts::TAU / SIDE as f32;
        let lock = (13. * s + 0.62 * (7. * s).sin()).cos();
        let strand = (67. * s + 1.33 * (29. * s).cos()).sin();
        *f = (170. + 15. * lock + 18. * strand, 1.9 * lock + 1.6 * strand);
    }
    for y in 0..SIDE {
        let v = (y as f32 + 0.5) / SIDE as f32;
        let edge = v * 192. - 24.;
        let shift = (2.9 * (v * 21.).sin() + 4.3 * (v * 7.).sin() + v * 16.) + 8.;
        for x in 0..SIDE {
            let i = x + shift as usize;
            let (a, b) = (fibres[i % SIDE], fibres[(i + 1) % SIDE]);
            let shade = (a.0 + (b.0 - a.0) * shift.fract()) as u8;
            let tip = a.1 + (b.1 - a.1) * shift.fract();
            let alpha = (255. * smooth(edge - tip, -1.35, 2.4)) as u8;
            texels.extend_from_slice(&[shade, shade, shade, alpha]);
        }
    }
    let levels = filter::strand_levels(&mut texels, SIDE);
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(texels);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

impl PortraitCache {
    pub(in super::super) fn roots(
        &mut self,
        mat: &mut StandardMaterial,
        images: &mut Assets<Image>,
        hair: LinearRgba,
    ) {
        let base = self.roots.get_or_insert_with(|| images.add(roots()));
        mat.base_color = super::hair_tone(hair);
        mat.base_color_texture = Some(base.clone());
        mat.base_color_channel = UvChannel::Uv1;
        mat.alpha_mode = AlphaMode::Mask(filter::HAIR_CUTOFF);
        mat.normal_map_texture = None;
        mat.occlusion_texture = None;
        mat.metallic_roughness_texture = None;
        mat.metallic = 0.;
        mat.perceptual_roughness = 0.84;
        mat.reflectance = 0.17;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_undercoat_ends_above_the_ear_and_curves_down_the_nape() {
        for name in [
            "char_elena_alpine_",
            "char_claire_parisian_",
            "char_julien_parisian_",
            "char_marcus_engineer_",
        ] {
            let fit = super::super::fit(name).unwrap();
            assert!(margin(fit, Vec3::new(66., 25., -21.)) < -6.);
            assert!(margin(fit, Vec3::new(68., -42., -92.)) < -15.);
            assert!(margin(fit, Vec3::new(-15., -23., -153.)) > 8.);
            assert!(margin(fit, Vec3::new(-20., 85., -16.)) > 20.);
        }
    }

    #[test]
    fn the_mask_keeps_bare_skin_and_dense_roots_apart_at_every_mip() {
        let image = roots();
        let mut offset = 0;
        let data = image.data.unwrap();
        for i in 0..image.texture_descriptor.mip_level_count {
            let w = SIDE >> i;
            let row = |y: usize| data[offset + 4 * w * y..offset + 4 * w * (y + 1)].chunks_exact(4);
            assert!(row(0).all(|v| v[3] < filter::LOCK_THRESHOLD), "{w}");
            assert!(row(w / 2).all(|v| v[3] > 224));
            if i == 0 {
                let partial = row(32).filter(|v| v[3] >= 96).count();
                assert!((50..206).contains(&partial));
            }
            offset += w * w * 4;
        }
        assert_eq!(offset, data.len());
    }
}
