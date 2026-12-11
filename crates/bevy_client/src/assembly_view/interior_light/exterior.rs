use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use clinical_sight::{BINS, EYE_HEIGHT, FloorSight};
use worldgen::regional::HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct ExteriorShade {
    #[uniform(0)]
    eye: Vec4,
    #[uniform(1)]
    grid_corner: Vec2,
    #[texture(2)]
    floor: Handle<Image>,
    #[texture(3, filterable = false)]
    bearings: Handle<Image>,
    #[uniform(4)]
    ground_context: u32,
}

impl Material for ExteriorShade {
    fn vertex_shader() -> ShaderRef {
        "shaders/clinical_exterior.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/clinical_exterior.wesl".into()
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
    fn depth_bias(&self) -> f32 {
        200.
    }
}

pub(super) struct Exterior {
    material: Handle<ExteriorShade>,
    bearings: Handle<Image>,
    ground_context: bool,
}

fn ground_section_context(version: u32, level: i8) -> bool {
    version >= HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION && level == 0
}

fn image(width: u32, height: u32, format: TextureFormat, bytes: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::default(),
    )
}

impl Exterior {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        floor: &FloorPlan,
        version: u32,
        origin: Point,
        y: f32,
        root: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        shades: &mut Assets<ExteriorShade>,
    ) -> Option<Self> {
        let first = floor.cells.first()?.point;
        let (mut min, mut max) = (first, first);
        for cell in &floor.cells {
            let p = cell.point;
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
        let (w, h) = ((max.x - min.x + 1) as u32, (max.y - min.y + 1) as u32);
        let mut pixels = vec![0; (w * h) as usize];
        for c in &floor.cells {
            pixels[(c.point.x - min.x) as usize + (c.point.y - min.y) as usize * w as usize] =
                if c.kind == FloorCellKind::Opening {
                    127
                } else {
                    255
                };
        }
        let footprint = images.add(image(w, h, TextureFormat::R8Unorm, pixels));
        let bearings = images.add(image(
            BINS as u32,
            1,
            TextureFormat::Rg32Float,
            vec![0; BINS * 8],
        ));
        let ground_context = ground_section_context(version, floor.level);
        let material = shades.add(ExteriorShade {
            eye: Vec4::new(0., y + EYE_HEIGHT, 0., y),
            grid_corner: Vec2::new(
                (min.x - origin.x) as f32 - 0.5,
                (min.y - origin.y) as f32 - 0.5,
            ),
            floor: footprint,
            bearings: bearings.clone(),
            ground_context: u32::from(ground_context),
        });
        commands.spawn((
            Mesh3d(meshes.add(Rectangle::new(2., 2.))),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ));
        Some(Self {
            material,
            bearings,
            ground_context,
        })
    }

    pub fn update(
        &self,
        sight: FloorSight,
        eye: Point,
        origin: Point,
        open: impl Fn(Point) -> bool,
        images: &mut Assets<Image>,
        shades: &mut Assets<ExteriorShade>,
    ) {
        if self.ground_context {
            return;
        }
        if let Some(mut image) = images.get_mut(&self.bearings) {
            image.data = Some(sight.bearings(eye, open));
        }
        if let Some(mut m) = shades.get_mut(&self.material) {
            m.eye.x = (eye.x - origin.x) as f32;
            m.eye.z = (eye.y - origin.y) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_context_applies_only_to_modern_ground_floors() {
        let version = HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION;
        assert!(ground_section_context(version, 0));
        assert!(!ground_section_context(version - 1, 0));
        for level in [-1, 1, 2, 5] {
            assert!(!ground_section_context(version, level));
        }
    }
}
