//! Light follows the same parent, fitted coordinates, usage and electricity
//! supply as the rest of the installation.
use super::{
    Batch, Mounted,
    models::{Model, Template},
};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sandbox_world::Sandbox;
use std::collections::BTreeMap;
use worldgen::{Point, storeys::StoreyPosition};

pub(in crate::assembly_view) mod glass;
use glass::{Mode, Source};
#[cfg(test)]
mod tests;

#[derive(Component)]
struct Lamp {
    site: Point,
    at: StoreyPosition,
    model: std::sync::Arc<Template>,
    slot: usize,
}

impl Lamp {
    fn source(&self) -> &Source {
        &self.model.lights[self.slot]
    }

    fn on(&self, world: &Sandbox) -> bool {
        let used = match self.source().mode {
            // The flight remains attached to its lower landing during
            // traversal. The simulation already owns the destination.
            Mode::Landing => world.player_level().abs_diff(self.at.level) <= 1,
            _ if world.player_level() != self.at.level => false,
            Mode::Reading => world.bed_occupied(self.at),
            Mode::Task => {
                world.fixture_users(self.site, self.at).next().is_some()
                    || world
                        .player_home_activity()
                        .is_some_and(|a| a.fixture == self.at)
            }
        };
        used && world.district_utilities_at(self.site).power_on
    }

    /// Keep the opaque glass in the ordinary room batch when the circuit
    /// is open. The luminous skin uses the very same faces, lifted by
    /// a fraction of a millimetre so it clears the opaque surface.
    fn skin(&self) -> Mesh {
        let mut batch = Batch::default();
        let source = self.source();
        let mut uv = Vec::with_capacity(source.triangles.len());
        for face in source.triangles.chunks_exact(3) {
            // Project one complete triangle on its dominant plane so even
            // bevels remain attached to the bounds measured in the cook.
            let corner = |i: u16| &self.model.vertices[usize::from(i)];
            let a = corner(face[0]).xyz;
            let n = (corner(face[1]).xyz - a)
                .cross(corner(face[2]).xyz - a)
                .abs();
            for &i in face {
                let v = corner(i);
                let p = v.xyz - source.centre;
                let q = p / source.size + Vec3::splat(0.5);
                let st = if n.x >= n.y.max(n.z) {
                    q.yz()
                } else if n.y >= n.z {
                    q.xz()
                } else {
                    q.xy()
                };
                uv.push(st.to_array());
                batch.indices.push(batch.positions.len() as u32);
                batch.positions.push((p * 1.005).to_array());
                batch.normals.push(v.normal.to_array());
                batch.colors.push([1.; 4]);
            }
        }
        let mut mesh = batch.into_mesh();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.compress_indices();
        mesh
    }
}

impl Mode {
    fn color(self) -> Color {
        match self {
            Self::Reading => Color::srgb(1., 0.813, 0.572),
            Self::Task => Color::srgb(1., 0.942, 0.834),
            Self::Landing => Color::srgb(1., 0.904, 0.770),
        }
    }

    fn light(self, size: Vec3) -> PointLight {
        let radius = (size.max_element() * 0.43).clamp(0.035, 0.22);
        let (intensity, range) = match self {
            Self::Reading => (3200. * radius, 1.72),
            Self::Task => (850., 2.05),
            Self::Landing => (4800., 4.25),
        };
        PointLight {
            color: self.color(),
            intensity,
            radius,
            range,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        }
    }

    fn material(self, diffuser: Handle<Image>) -> StandardMaterial {
        let color = self.color().to_linear();
        let emittance = if self == Self::Task { 185. } else { 105. };
        StandardMaterial {
            base_color: self.color(),
            emissive_texture: Some(diffuser),
            // The diffuser transmits a mean of 0.85 across a flat face.
            emissive: color * (emittance / 0.85),
            ..default()
        }
    }
}

impl Mounted {
    pub(in crate::assembly_view) fn lights(&self) -> &[Source] {
        if self.cutoff.is_none() {
            &self.fit.model.lights
        } else {
            &[]
        }
    }

    pub(in crate::assembly_view) fn install_lights(
        &self,
        commands: &mut Commands,
        parent: Entity,
        site: Point,
        at: StoreyPosition,
    ) {
        let fit = &self.fit;
        for source in self.lights() {
            commands.spawn((
                Lamp {
                    site,
                    at,
                    model: fit.model.clone(),
                    slot: source.slot,
                },
                source.mode.light(fit.scale * source.size),
                Transform::from_translation(fit.frame.point(fit.scale * source.centre))
                    .with_rotation(fit.frame.rot)
                    .with_scale(fit.scale),
                Visibility::Hidden,
                ChildOf(parent),
            ));
        }
    }
}

/// One softly lit centre per panel, with light falling off at the frame.
/// Linear values keep the electrical lighting independent of texture gamma.
fn diffuser() -> Image {
    const SIDE: u32 = 32;
    let rim = |i: u32| {
        let x = (2 * i + 1) as f32 / SIDE as f32 - 1.;
        (1. - x * x).sqrt()
    };
    let mut pixels = Vec::with_capacity((4 * SIDE * SIDE) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let value = (255. * (0.61 + 0.39 * rim(x) * rim(y))).round() as u8;
            pixels.extend([value, value, value, 255]);
        }
    }
    Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

// The shipped library bounds this cache. Reopening a room or streaming a
// duplicate fitting only changes the transform and the electrical circuit.
#[derive(Default)]
struct GlassAssets {
    revision: u64,
    panes: BTreeMap<(Model, usize), Handle<Mesh>>,
    materials: BTreeMap<Mode, Handle<StandardMaterial>>,
    diffuser: Option<Handle<Image>>,
}

fn illuminate(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut lamps: Query<(Entity, Ref<Lamp>, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut glass: Local<GlassAssets>,
) {
    let revision = super::models::revision();
    if glass.revision != revision {
        // The glass skin is built from the edited vertices. The shared
        // diffuser and electrical modes do not depend on the export.
        glass.panes.clear();
        glass.revision = revision;
    }
    for (entity, lamp, mut visibility) in &mut lamps {
        if lamp.is_added() {
            let source = lamp.source();
            let glass = &mut *glass;
            let pane = glass
                .panes
                .entry((lamp.model.name, source.slot))
                .or_insert_with(|| meshes.add(lamp.skin()));
            let material = glass.materials.entry(source.mode).or_insert_with(|| {
                let map = glass.diffuser.get_or_insert_with(|| images.add(diffuser()));
                materials.add(source.mode.material(map.clone()))
            });
            commands.spawn((
                Mesh3d(pane.clone()),
                MeshMaterial3d(material.clone()),
                bevy::light::NotShadowCaster,
                ChildOf(entity),
            ));
        }
        visibility.set_if_neq(
            if !expedition.force_exterior && lamp.on(&expedition.world) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
}

pub(in crate::assembly_view) fn install(app: &mut App) {
    app.init_resource::<Assets<Image>>().add_systems(
        PostUpdate,
        illuminate
            .before(TransformSystems::Propagate)
            .run_if(resource_exists::<crate::Expedition>),
    );
}
