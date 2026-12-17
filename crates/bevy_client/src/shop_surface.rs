//! Bounded mip generation for the small opaque maps used by the shop
//! props and clothes. Both paths use the same filter and sampling policy.
//! Hair cards need a separate coverage-preserving alpha filter.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::Image,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(super) fn opaque_map(
    width: u32,
    height: u32,
    mut bytes: Vec<u8>,
    normal: bool,
    address: ImageAddressMode,
) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        if normal {
            TextureFormat::Rgba8Unorm
        } else {
            TextureFormat::Rgba8UnormSrgb
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    let (mut w, mut h, mut start) = (width as usize, height as usize, 0);
    assert!(w > 0 && h > 0 && w <= 256 && h <= 256 && bytes.len() == w * h * 4);
    bytes.reserve(bytes.len() / 3);
    // Stop before either dimension becomes odd. The 192x128 crust finishes
    // at 3x2 while the 64x64 weave reduces all the way to one texel.
    while w.is_multiple_of(2) && h.is_multiple_of(2) {
        let stop = bytes.len();
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let p = start + (y * w + x) * 8;
                for c in 0..3 {
                    let sum = [p, p + 4, p + w * 4, p + w * 4 + 4]
                        .into_iter()
                        .map(|i| u16::from(bytes[i + c]))
                        .sum::<u16>();
                    bytes.push(((sum + 2) / 4) as u8);
                }
                bytes.push(255);
            }
        }
        image.texture_descriptor.mip_level_count += 1;
        start = stop;
        w /= 2;
        h /= 2;
    }
    image.data = Some(bytes);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    image
}
