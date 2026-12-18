//! Small working copies for the four fitted HM08 meshes. Bevy has already
//! unpacked the KTX2 container. Its CPU bytes may still be BC7 blocks, with
//! the smaller mips immediately after the top level. Keep the GPU originals
//! (including all their mip levels) intact for the rest of the cast.
use bevy::{
    prelude::*,
    render::render_resource::{TextureDimension, TextureFormat},
};
use std::borrow::Cow;

pub(super) fn pixels(
    source: &Image,
    side: usize,
    transfer: TextureFormat,
) -> Option<Cow<'_, [u8]>> {
    let desc = &source.texture_descriptor;
    let size = desc.size;
    if !matches!(side, 512 | 1024)
        || size.width as usize != side
        || size.height as usize != side
        || size.depth_or_array_layers != 1
        || desc.dimension != TextureDimension::D2
        || desc.sample_count != 1
        || !(1..=side.ilog2() + 1).contains(&desc.mip_level_count)
    {
        return None;
    }
    let packed = match transfer {
        TextureFormat::Rgba8UnormSrgb => TextureFormat::Bc7RgbaUnormSrgb,
        TextureFormat::Rgba8Unorm => TextureFormat::Bc7RgbaUnorm,
        _ => return None,
    };
    let data = source.data.as_deref()?;
    if desc.format == transfer {
        Some(Cow::Borrowed(data.get(..4 * side * side)?))
    } else if desc.format == packed {
        // Four-by-four BC7 blocks have sixteen bytes each. Skin and ARM
        // data must keep distinct transfer functions throughout the edit.
        let top = data.get(..side * side)?;
        Some(Cow::Owned(
            crate::bc7_codec::decode_bc7_image(top, size.width, size.height).ok()?,
        ))
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bevy::render::render_resource::Extent3d;

    fn surface() -> Image {
        let mut map = Image::new_uninit(
            Extent3d {
                width: 512,
                height: 512,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::Bc7RgbaUnormSrgb,
            default(),
        );
        map.texture_descriptor.mip_level_count = 2;
        let mut bytes = vec![0; 512 * 512 + 256 * 256];
        bytes[..512 * 512].fill(255);
        map.data = Some(bytes);
        map
    }

    #[test]
    fn bc7_reads_only_the_matching_top_level_and_preserves_the_source() {
        let map = surface();
        let before = map.data.clone();
        assert!(pixels(&map, 512, TextureFormat::Rgba8Unorm).is_none());
        let color = pixels(&map, 512, TextureFormat::Rgba8UnormSrgb).unwrap();
        assert_eq!(color.len(), 512 * 512 * 4);
        assert!(color.iter().all(|&x| x == 255));
        assert_eq!(map.data, before);
        assert_eq!(map.texture_descriptor.mip_level_count, 2);
    }

    #[test]
    fn incomplete_wrong_size_and_unrelated_maps_have_no_working_copy() {
        let mut map = surface();
        let check = |src: &Image| pixels(src, 512, TextureFormat::Rgba8UnormSrgb).is_none();
        assert!(pixels(&map, 1024, TextureFormat::Rgba8UnormSrgb).is_none());
        map.texture_descriptor.size.depth_or_array_layers = 2;
        assert!(check(&map));
        map.texture_descriptor.size.depth_or_array_layers = 1;
        map.texture_descriptor.format = TextureFormat::Bc5RgUnorm;
        assert!(check(&map));
        map.texture_descriptor.format = TextureFormat::Bc7RgbaUnormSrgb;
        map.data.as_mut().unwrap().truncate(512 * 512 - 1);
        assert!(check(&map));
        map.data = None;
        assert!(check(&map));
    }

    // Follow the actual appearance asset so a packing change cannot
    // quietly bypass the detail pass while the RGBA fixtures still pass.
    #[test]
    fn shipping_skin_hair_eyes_and_roughness_reach_the_fitted_material() {
        use super::super::PortraitCache;
        use bevy::image::{CompressedImageFormats, ImageType};
        use bevy::mesh::UvChannel;
        use std::{fs, path::Path};

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/kits");
        let glb = fs::read(root.join("models/char_elena_alpine.glb")).unwrap();
        let size = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + size]).unwrap();
        let load = |suffix: &str, channel: &str| {
            let mat = json["materials"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["name"].as_str().is_some_and(|n| n.ends_with(suffix)))
                .unwrap();
            let id = mat["pbrMetallicRoughness"][channel]["index"]
                .as_u64()
                .unwrap();
            let texture = &json["textures"][id as usize];
            let image = texture["source"]
                .as_u64()
                .or_else(|| texture["extensions"]["KHR_texture_basisu"]["source"].as_u64())
                .unwrap();
            let uri = json["images"][image as usize]["uri"].as_str().unwrap();
            let name = uri.strip_prefix("../shared_pbr/").unwrap();
            assert_eq!(Path::new(name).file_name().unwrap(), name);
            let packed = fs::read(root.join("shared_pbr").join(name)).unwrap();
            Image::from_buffer(
                &packed,
                ImageType::Extension("ktx2"),
                CompressedImageFormats::BC,
                channel == "baseColorTexture",
                default(),
                default(),
            )
            .unwrap()
        };
        let mut images = Assets::<Image>::default();
        let mut cache = PortraitCache::default();
        let skin = images.add(load("_SkinBaked", "baseColorTexture"));
        let arm = images.add(load("_SkinBaked", "metallicRoughnessTexture"));
        let mut actor = StandardMaterial {
            base_color_texture: Some(skin.clone()),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm.clone()),
            ..default()
        };
        cache.complexion(&mut actor, &mut images, "char_elena_alpine_Body");
        assert_eq!(actor.base_color_channel, UvChannel::Uv1);
        assert_ne!(actor.base_color_texture.as_ref(), Some(&skin));
        assert_ne!(actor.metallic_roughness_texture.as_ref(), Some(&arm));
        assert_eq!(actor.occlusion_texture, actor.metallic_roughness_texture);
        assert_eq!(
            images.get(&skin).unwrap().texture_descriptor.format,
            TextureFormat::Bc7RgbaUnormSrgb
        );
        assert_eq!(
            images.get(&arm).unwrap().texture_descriptor.format,
            TextureFormat::Bc7RgbaUnorm
        );
        for (suffix, hair) in [("_HairCardsMat", true), ("_EyeMat", false)] {
            let src = images.add(load(suffix, "baseColorTexture"));
            let mut material = StandardMaterial {
                base_color_texture: Some(src),
                double_sided: true,
                ..default()
            };
            assert!(cache.portrait_map(&mut material, &mut images, hair));
            let filtered = images
                .get(material.base_color_texture.as_ref().unwrap())
                .unwrap();
            assert_eq!(
                filtered.texture_descriptor.format,
                TextureFormat::Rgba8UnormSrgb
            );
            assert_eq!(filtered.width(), 256);
            assert_eq!(filtered.texture_descriptor.mip_level_count, 6);
            if hair {
                assert!(!material.double_sided && material.cull_mode.is_none());
                let bytes = filtered.data.as_deref().unwrap();
                let opaque = bytes[..256 * 256 * 4]
                    .chunks_exact(4)
                    .filter(|p| p[3] >= 96)
                    .count();
                assert!((2000..62000).contains(&opaque));
            }
        }
    }
}
