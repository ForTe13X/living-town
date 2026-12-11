//! Sample the already-rendered opaque surface, including objects through the
//! expanded steel. From the concrete room a ray must pass its true stair well.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct MillShade {
    #[uniform(0)]
    grid: Vec4,
    #[uniform(1)]
    eye: Vec4,
    #[uniform(2)]
    upper_entry: Vec4,
    #[uniform(3)]
    street_entry: Vec4,
    #[uniform(4)]
    loading_entry: Vec4,
    #[uniform(5)]
    open: Vec2,
    #[texture(6)]
    floors: Handle<Image>,
}

impl Material for MillShade {
    fn vertex_shader() -> ShaderRef {
        "shaders/mill_gallery_sight.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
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
        201.
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<MillShade>::default())
        .add_systems(
            PostUpdate,
            sync.before(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<crate::Expedition>),
        );
}

#[derive(Default)]
struct State {
    address: Option<(u64, Point, Point, i8)>,
    sample: Option<(Point, bool, bool)>,
    mesh: Option<Handle<Mesh>>,
    entity: Option<(Entity, Handle<MillShade>)>,
}

fn sync(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    mut state: Local<State>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut shades: ResMut<Assets<MillShade>>,
) {
    let w = &expedition.world;
    let level = w.player_level();
    let origin = expedition.render_origin;
    let site = if level > 0 {
        w.active_mill_gallery_site()
    } else {
        None
    };
    let address = site.map(|s| (w.seed(), s.id, origin, level));
    let sample = site.map(|s| (w.player(), w.door_open(s.id), w.door_open(s.loading_door)));
    if state.address == address && state.sample == sample {
        return;
    }
    if state.address != address {
        if let Some((e, _)) = state.entity.take() {
            commands.entity(e).despawn();
        }
        state.address = address;
    }
    state.sample = sample;
    let (Some(site), Some((eye, street_open, loading_open))) = (site, sample) else {
        return;
    };
    let Some(storeys) = w.active_storeys() else {
        return;
    };
    let Some(grade) = storeys.floor(0) else {
        return;
    };
    let Some(top) = storeys.floor(2) else { return };
    let local = |p: Point| Vec2::new((p.x - origin.x) as f32, (p.y - origin.y) as f32);
    let eye = Vec4::new(
        local(eye).x,
        FLOOR + storey_elevation(BuildingKind::Workshop, level) + 1.58,
        local(eye).y,
        f32::from(level),
    );
    let open = Vec2::new(u8::from(street_open) as f32, u8::from(loading_open) as f32);
    if let Some((_, h)) = &state.entity
        && let Some(mut m) = shades.get_mut(h)
    {
        m.eye = eye;
        m.open = open;
        return;
    }
    let first = grade.cells[0].point;
    let (mut lo, mut hi) = (first, first);
    for c in &grade.cells {
        lo = Point::new(lo.x.min(c.point.x), lo.y.min(c.point.y));
        hi = Point::new(hi.x.max(c.point.x), hi.y.max(c.point.y));
    }
    let width = (hi.x - lo.x + 1) as u32;
    let height = (hi.y - lo.y + 1) as u32;
    let mut tex = vec![0; (width * height * 2) as usize];
    for c in &grade.cells {
        let at = 2 * ((c.point.x - lo.x) as usize + width as usize * (c.point.y - lo.y) as usize);
        tex[at] = 255;
        tex[at + 1] = match top.cell(c.point) {
            Some(FloorCellKind::Opening) => 127,
            Some(_) => 255,
            None => 0,
        };
    }
    let image = images.add(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        tex,
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::default(),
    ));
    let flight = site.mill_gallery().unwrap().stairs()[1];
    let a = local(flight.treads[0]);
    let b = local(flight.lower.point);
    let center = a.midpoint(b);
    let normal = (b - a).normalize();
    let outside = Vec2::new(-site.forward[0] as f32, -site.forward[1] as f32);
    let door = |p| {
        let q = local(p) + outside * 0.46;
        Vec4::new(q.x, q.y, outside.x, outside.y)
    };
    let upper_y = FLOOR + storey_elevation(BuildingKind::Workshop, 2);
    let grid = Vec4::new(local(lo).x - 0.5, local(lo).y - 0.5, FLOOR, upper_y);
    let mat = shades.add(MillShade {
        grid,
        eye,
        open,
        upper_entry: Vec4::new(center.x, center.y, normal.x, normal.y),
        street_entry: door(site.id),
        loading_entry: door(site.loading_door),
        floors: image,
    });
    let mesh = state
        .mesh
        .get_or_insert_with(|| meshes.add(Rectangle::new(2., 2.)))
        .clone();
    let id = commands
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat.clone()),
            NoFrustumCulling,
            bevy::light::NotShadowCaster,
        ))
        .id();
    state.entity = Some((id, mat));
}
