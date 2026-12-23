//! Sample the opaque surface already drawn for this pixel. A figure standing in a
//! lit room must remain visible when a neighboring unseen room projects over it.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct RoomShade {
    #[uniform(0)]
    region: Vec4,
    #[texture(1)]
    #[sampler(2)]
    mask: Handle<Image>,
    #[uniform(3)]
    transition: f32,
}

impl Material for RoomShade {
    fn fragment_shader() -> ShaderRef {
        "shaders/interior_visibility.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

pub(super) struct Mask {
    min: Point,
    width: usize,
    pixels: Vec<u8>,
    image: Handle<Image>,
    material: Handle<RoomShade>,
    transition: f32,
}

impl Mask {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn(
        floor: &FloorPlan,
        origin: Point,
        y: f32,
        height: f32,
        root: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
    ) -> Option<Self> {
        let first = floor.cells.first()?.point;
        let (mut min, mut max) = (first, first);
        for cell in &floor.cells {
            let p = cell.point;
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
        let width = (max.x - min.x + 1) as u32;
        let depth = (max.y - min.y + 1) as u32;
        let pixels = vec![0u8; (width * depth * 2) as usize];
        let mut image = Image::new(
            Extent3d {
                width,
                height: depth,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels.clone(),
            TextureFormat::Rg8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        let image = images.add(image);
        let corner = Vec2::new(
            (min.x - origin.x) as f32 - 0.5,
            (min.y - origin.y) as f32 - 0.5,
        );
        let region = Vec4::new(corner.x, corner.y, y - 0.12, y + height + 0.15);
        let material = shades.add(RoomShade {
            region,
            mask: image.clone(),
            transition: 1.,
        });
        // Inset the transparent room-fog cuboid 2.5 cm inside the exterior wall line so its
        // four outer vertical faces never sit coplanar with `facade::cutaway_wall` (`±0.500 m`)
        // and cannot produce diagonal depth-buffer Z-fighting stipple on exterior walls.
        const WALL_INSET: f32 = 0.025;
        let size = Vec3::new(
            (width as f32 - WALL_INSET * 2.0).max(0.10),
            region.w - region.z,
            (depth as f32 - WALL_INSET * 2.0).max(0.10),
        );
        let center = Vec3::new(
            corner.x + width as f32 * 0.5,
            (region.z + region.w) * 0.5,
            corner.y + depth as f32 * 0.5,
        );
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(center),
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
        Some(Self {
            min,
            width: width as usize,
            pixels,
            image,
            material,
            transition: 1.,
        })
    }

    pub(super) fn update(
        &mut self,
        floor: &FloorPlan,
        visible: &BTreeSet<Point>,
        exterior: impl Fn(Point) -> bool,
        restored: bool,
        images: &mut Assets<Image>,
        shades: &mut Assets<RoomShade>,
    ) {
        // Two channels retain the on-screen strength and target across reversals.
        let project = |cell: &worldgen::storeys::FloorCell| {
            let p = cell.point;
            let hidden = !exterior(p)
                && match cell.kind {
                    FloorCellKind::Room(_) => !visible.contains(&p),
                    FloorCellKind::Wall | FloorCellKind::Door => {
                        !neighbours(p).into_iter().any(|q| visible.contains(&q))
                    }
                    FloorCellKind::Opening => false,
                };
            let i = 2 * ((p.y - self.min.y) as usize * self.width + (p.x - self.min.x) as usize);
            (i, if hidden { 255 } else { 0 })
        };
        if !update_targets(
            &mut self.pixels,
            &mut self.transition,
            floor.cells.iter().map(project),
            restored,
        ) {
            return;
        }
        if let Some(mut image) = images.get_mut(&self.image) {
            image.data = Some(self.pixels.clone());
        }
        if let Some(mut shade) = shades.get_mut(&self.material) {
            shade.transition = self.transition;
        }
    }

    pub(super) fn fade(&mut self, dt: f32, shades: &mut Assets<RoomShade>) {
        if self.transition < 1. {
            self.transition = (self.transition + dt / 0.8).min(1.);
            if let Some(mut shade) = shades.get_mut(&self.material) {
                shade.transition = self.transition;
            }
        }
    }
}

fn update_targets(
    pixels: &mut [u8],
    transition: &mut f32,
    targets: impl Iterator<Item = (usize, u8)> + Clone,
    restored: bool,
) -> bool {
    if !restored && !targets.clone().any(|(i, target)| pixels[i + 1] != target) {
        return false;
    }
    for (i, target) in targets {
        // A restored view has no previous on-screen room to interpolate from.
        let start = if restored {
            target
        } else {
            let a = f32::from(pixels[i]);
            let b = f32::from(pixels[i + 1]);
            (a + (b - a) * *transition).round() as u8
        };
        pixels[i] = start;
        pixels[i + 1] = target;
    }
    *transition = if restored { 1. } else { 0. };
    true
}

#[cfg(test)]
mod tests {
    use super::update_targets;

    #[test]
    fn restored_visibility_starts_settled_and_subsequent_door_changes_still_fade() {
        let mut pixels = [0; 4];
        let mut t = 1.;
        let closed = [(0, 0), (2, 255)];
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            true
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 255], 1.));
        assert!(update_targets(
            &mut pixels,
            &mut t,
            [(0, 0), (2, 0)].into_iter(),
            false
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 0], 0.));
        t = 0.5;
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            false
        ));
        assert_eq!((pixels, t), ([0, 0, 128, 255], 0.));
        // An in-place F9 can restore the same tile while its old mask is mid-transition.
        assert!(update_targets(
            &mut pixels,
            &mut t,
            closed.into_iter(),
            true
        ));
        assert_eq!((pixels, t), ([0, 0, 255, 255], 1.));
    }
}
