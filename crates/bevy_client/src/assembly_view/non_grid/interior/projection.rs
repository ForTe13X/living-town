//! A case belongs to the building. Only the illuminated opening changes.
//! Every screen on this storey shares one texture and one draw call.
mod reel;
#[cfg(test)]
mod tests;

use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use worldgen::regional::town_interior::Auditorium;

pub(super) fn cases(
    batch: &mut Batch,
    frame: Frame,
    finish: &Finish,
    palette: &kit::Finishes,
    hall: &Auditorium,
) {
    for &panel in &hall.screens {
        let fit = kit::Fitted::projection(frame, panel);
        fit.emit(batch, palette);
        // Permanent panels can back onto a glazed bay or the low end of
        // a partition. Keep both feet within the surveyed panel volume.
        let (y, length, width) = if panel.suspended {
            let drop = finish.height - panel.top_mm as f32 * MM;
            (fit.scale.y + drop * 0.5, drop, 0.036)
        } else {
            let height = panel.bottom_mm as f32 * MM;
            (-height * 0.5, height, 0.054)
        };
        for side in [-1., 1.] {
            fit.frame.block(
                batch,
                Vec3::new(side * fit.scale.x * 0.67, y, 0.),
                Vec3::new(width, length, width),
                color([0.28, 0.27, 0.25], 1.),
                finish.trim.0,
            );
        }
    }
}

fn screens(frame: Frame, hall: &Auditorium) -> Mesh {
    let n = hall.screens.len();
    let mut vertices = Vec::with_capacity(4 * n);
    let mut normals = Vec::with_capacity(4 * n);
    let mut uvs = Vec::with_capacity(4 * n);
    let mut indices = Vec::with_capacity(6 * n);
    for &screen in &hall.screens {
        let start = vertices.len() as u32;
        let fit = kit::Fitted::projection(frame, screen);
        vertices.extend(fit.aperture().map(|v| v.to_array()));
        normals.extend([(fit.frame.rot * Vec3::Z).to_array(); 4]);
        uvs.extend([[0f32, 1.], [1., 1.], [1., 0.], [0., 0.]]);
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + start));
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

#[derive(Component)]
pub(crate) struct Projection {
    pub panels: usize,
    pub running: bool,
    pub frame: u32,
}

struct Installed {
    root: Entity,
    child: Entity,
    image: Handle<Image>,
    film: reel::Film,
    frame: Option<u32>,
}

#[derive(Default)]
pub(in crate::assembly_view) struct Playback {
    active: Option<Installed>,
}

fn picture() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: reel::WIDTH as u32,
            height: reel::HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; reel::WIDTH * reel::HEIGHT * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

fn current(
    exp: &crate::Expedition,
    active: &ActiveNonGridInterior,
) -> Option<(Entity, Point, Point, i8)> {
    let fx = exp.world.active_non_grid_fixtures()?;
    let key = active.key?;
    if key.building_id != fx.building_id
        || fx.floor(key.level)?.auditorium.as_ref()?.screens.is_empty()
    {
        return None;
    }
    Some((active.entity?, active.anchor_origin?, fx.door, key.level))
}

#[derive(bevy::ecs::system::SystemParam)]
pub(in crate::assembly_view) struct ScreenAssets<'w> {
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

/// The virtual clock also drives fixed-frame movie recording. Do not spend
/// frames, advance the world or allocate materials on the intervening draws.
pub(in crate::assembly_view) fn play(
    mut commands: Commands,
    mut player: Local<Playback>,
    exp: Res<crate::Expedition>,
    active: Res<ActiveNonGridInterior>,
    time: Res<Time>,
    mut assets: ScreenAssets,
) {
    let Some((root, origin, door, level)) = current(&exp, &active) else {
        // The previous floor despawns its children. Drop the final strong
        // image handle here and let Bevy reclaim the render assets together.
        player.active = None;
        return;
    };
    let world = &exp.world;
    let running = world.venue_equipment_running(door);
    let number =
        ((time.elapsed_secs_f64() * reel::FPS as f64) as u64 % u64::from(reel::FRAMES)) as u32;
    let frame = running.then_some(number);
    let fx = world.active_non_grid_fixtures().expect("active cinema");
    let hall = fx
        .floor(level)
        .and_then(|p| p.auditorium.as_ref())
        .expect("auditorium");
    let panels = hall.screens.len();
    let installed = if let Some(ref mut current) = player.active
        && current.root == root
    {
        if current.frame == frame {
            return;
        }
        current
    } else {
        let Some(b) = world.active_non_grid_building() else {
            return;
        };
        let floor = Frame::storey(&b, section(world, &b).finish(level), origin);
        let image = assets.images.add(picture());
        let surface = assets.materials.add(StandardMaterial {
            base_color_texture: Some(image.clone()),
            unlit: true,
            ..default()
        });
        let mesh = assets.meshes.add(screens(floor, hall));
        let child = commands
            .spawn((
                Name::new("Town cinema"),
                Mesh3d(mesh),
                MeshMaterial3d(surface),
                NotShadowCaster,
                ChildOf(root),
            ))
            .id();
        player.active.insert(Installed {
            root,
            child,
            image,
            frame,
            film: reel::Film::new(),
        })
    };
    installed.frame = frame;
    if let Some(mut image) = assets.images.get_mut(&installed.image)
        && let Some(data) = image.data.as_mut()
    {
        installed.film.draw(data, frame);
    }
    commands.entity(installed.child).insert(Projection {
        panels,
        running,
        frame: frame.unwrap_or(0),
    });
}
