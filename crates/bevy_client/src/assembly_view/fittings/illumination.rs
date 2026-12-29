//! Light follows the same parent, fitted coordinates, usage and electricity
//! supply as the rest of the installation.
use super::{Batch, Fitted, models::Template};
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{Point, storeys::StoreyPosition};

pub(in crate::assembly_view) mod glass;
use glass::{Mode, Source};
#[cfg(test)]
mod tests;

#[derive(Component)]
struct Lamp {
    site: Point,
    at: StoreyPosition,
    model: &'static Template,
    source: &'static Source,
}

impl Lamp {
    fn on(&self, world: &Sandbox) -> bool {
        let used = match self.source.mode {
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
        for &i in &self.source.triangles {
            let v = &self.model.vertices[usize::from(i)];
            let p = (v.xyz - self.source.centre) * 1.005;
            batch.indices.push(batch.positions.len() as u32);
            batch.positions.push(p.to_array());
            batch.normals.push(v.normal.to_array());
            batch.colors.push([1.; 4]);
        }
        batch.into_mesh()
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

    fn material(self) -> StandardMaterial {
        let color = self.color().to_linear();
        StandardMaterial {
            base_color: self.color(),
            emissive: color * if self == Self::Task { 185. } else { 105. },
            ..default()
        }
    }
}

impl Fitted {
    pub(in crate::assembly_view) fn install_lights(
        self,
        commands: &mut Commands,
        parent: Entity,
        site: Point,
        at: StoreyPosition,
    ) {
        for source in &self.model.lights {
            commands.spawn((
                Lamp {
                    site,
                    at,
                    model: self.model,
                    source,
                },
                source.mode.light(self.scale * source.size),
                Transform::from_translation(self.frame.point(self.scale * source.centre))
                    .with_rotation(self.frame.rot)
                    .with_scale(self.scale),
                Visibility::Hidden,
                ChildOf(parent),
            ));
        }
    }
}

fn illuminate(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut lamps: Query<(Entity, Ref<Lamp>, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, lamp, mut visibility) in &mut lamps {
        if lamp.is_added() {
            commands.spawn((
                Mesh3d(meshes.add(lamp.skin())),
                MeshMaterial3d(materials.add(lamp.source.mode.material())),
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
    app.add_systems(PostUpdate, illuminate.before(TransformSystems::Propagate));
}
