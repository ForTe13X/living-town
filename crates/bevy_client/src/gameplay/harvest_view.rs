//! Project harvestable county parcels into the ordinary regional view.
use super::*;
use worldgen::regional::{PrimaryCrop, PrimaryPlot, REFINED_GARDEN_REGION_GENERATOR_VERSION};

const ORCHARD_CENTRES: [(f32, f32); 4] = [(0.3, 0.25), (2.7, 0.25), (0.3, 1.75), (2.7, 1.75)];

#[derive(Resource)]
struct CropAssets {
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    round: Handle<Mesh>,
    wood: Handle<StandardMaterial>,
    orchard: [(Handle<Mesh>, Handle<Mesh>); 3],
    trained_orchard: assembly_view::OrchardTrees,
    bark: Handle<StandardMaterial>,
    foliage: Handle<StandardMaterial>,
    cut: Handle<StandardMaterial>,
    leaf: Handle<StandardMaterial>,
    light_leaf: Handle<StandardMaterial>,
    fruit: Handle<StandardMaterial>,
    boll: Handle<StandardMaterial>,
    soil: Handle<StandardMaterial>,
}
#[derive(Component)]
struct PlantedRows;
pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, load).add_systems(
        PostUpdate,
        sync.before(bevy::transform::TransformSystems::Propagate)
            .run_if(resource_exists::<Expedition>),
    );
}
fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    let foliage = materials.add(StandardMaterial {
        base_color: Color::srgb(0.83, 0.95, 0.73),
        base_color_texture: Some(server.load(crate::assembly_view::weathering::prefer_ktx2(
            "kits/vegetation/woodland-bough-Diffuse.ktx2",
            "kits/models/woodland-bough.png",
        ))),
        alpha_mode: AlphaMode::Mask(0.38),
        cull_mode: None,
        double_sided: true,
        perceptual_roughness: 0.85,
        diffuse_transmission: 0.30,
        thickness: 0.30,
        ..default()
    });
    let orchard = std::array::from_fn(|v| {
        let (bark, leaves) = assembly_view::orchard_model(v);
        (meshes.add(bark), meshes.add(leaves))
    });
    let trained_orchard = assembly_view::OrchardTrees::load(&server, &mut meshes, &mut materials);
    let mut mat = |r, g, b| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.91,
            ..default()
        })
    };
    commands.insert_resource(CropAssets {
        cube: meshes.add(Cuboid::default()),
        ball: meshes.add(Sphere::new(0.5).mesh().uv(10, 6)),
        round: meshes.add(Cylinder::new(0.5, 1.).mesh().resolution(12)),
        wood: mat(0.31, 0.19, 0.095),
        bark: mat(0.92, 0.82, 0.68),
        orchard,
        trained_orchard,
        foliage,
        cut: mat(0.75, 0.54, 0.30),
        leaf: mat(0.20, 0.39, 0.13),
        light_leaf: mat(0.35, 0.52, 0.20),
        fruit: mat(0.86, 0.15, 0.07),
        boll: mat(0.94, 0.91, 0.78),
        soil: mat(0.25, 0.18, 0.095),
    });
}
type CropView = (u64, u32, Point, Point, bool, u64);
fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    assets: Res<CropAssets>,
    roots: Query<Entity, With<PlantedRows>>,
    mut previous: Local<Option<CropView>>,
) {
    let w = &expedition.world;
    let origin = w.player().chunk().origin();
    let outside = w.active_building_plan().is_none() && w.player_level() == 0;
    let key = (
        w.seed(),
        w.generation_version(),
        origin,
        expedition.render_origin,
        outside,
        w.stock_revision(),
    );
    if *previous == Some(key) {
        return;
    }
    *previous = Some(key);
    for e in &roots {
        commands.entity(e).despawn();
    }
    if !outside {
        return;
    }
    for plot in w.nearby_plots(origin, (worldgen::CHUNK_SIZE + 20) as u16) {
        if let sandbox_world::WorldSource::Region(region) = w.worldgen()
            && region.features().non_grid_towns
        {
            let pc = plot.anchor.chunk();
            let roads = region.non_grid_road_edges_in_chunk(pc);
            let parcels = region.non_grid_parcels_in_chunk(pc);
            if crate::assembly_view::point_inside_non_grid(plot.anchor, &roads, &parcels) {
                continue;
            }
        }
        let remaining = w.plot_remaining(plot);
        let root = commands
            .spawn((
                PlantedRows,
                Transform::from_translation(ground(plot.anchor) - ground(expedition.render_origin)),
                Visibility::Inherited,
            ))
            .id();
        draw(
            &mut commands,
            &assets,
            root,
            plot,
            remaining,
            w.generation_version() >= REFINED_GARDEN_REGION_GENERATOR_VERSION,
        );
    }
}
fn draw(
    commands: &mut Commands,
    a: &CropAssets,
    root: Entity,
    plot: PrimaryPlot,
    remaining: u16,
    refined: bool,
) {
    let mut part = |mesh: &Handle<Mesh>,
                    material: &Handle<StandardMaterial>,
                    x: f32,
                    y: f32,
                    z: f32,
                    scale: Vec3,
                    rot: Quat| {
        commands.spawn((
            ChildOf(root),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(x, y, z)
                .with_scale(scale)
                .with_rotation(rot),
        ));
    };
    let upright = Quat::IDENTITY;
    for (x, z) in [(-0.44, -0.45), (3.45, -0.45), (-0.44, 2.45), (3.45, 2.45)] {
        part(
            &a.cube,
            &a.wood,
            x,
            0.28,
            z,
            Vec3::new(0.09, 0.56, 0.09),
            upright,
        );
    }
    match plot.crop {
        PrimaryCrop::Orchard if refined => {
            let salt =
                (i64::from(plot.anchor.x) * 41 + i64::from(plot.anchor.y) * 13).rem_euclid(193);
            let forms = &a.trained_orchard.forms;
            let surface = &a.trained_orchard.surface;
            for (i, (x, z)) in ORCHARD_CENTRES.into_iter().enumerate() {
                let tree = &forms[(i + salt as usize) % forms.len()];
                let rot = Quat::from_rotation_y(salt as f32 * 0.107 + 2.17 * i as f32);
                part(&tree.trunk, &surface.bark, x, 0., z, Vec3::ONE, rot);
                part(&tree.crown, &surface.foliage, x, 0., z, Vec3::ONE, rot);
                let fruit = remaining.saturating_sub(i as u16).div_ceil(4);
                for &socket in tree.fruit.iter().take(usize::from(fruit)) {
                    let p = rot * socket + Vec3::new(x, 0., z);
                    part(
                        &a.ball,
                        &a.fruit,
                        p.x,
                        p.y,
                        p.z,
                        Vec3::new(0.12, 0.112, 0.12),
                        upright,
                    );
                }
            }
        }
        PrimaryCrop::Orchard => {
            for (i, (x, z)) in [(0.2, 0.1), (2.7, 0.1), (0.2, 2.0), (2.7, 2.0)]
                .into_iter()
                .enumerate()
            {
                let (bark, leaf) = &a.orchard[i % a.orchard.len()];
                let scale = Vec3::splat(0.47 + 0.035 * (i % 3) as f32);
                let rotation = Quat::from_rotation_y(2.17 * i as f32);
                part(bark, &a.bark, x, 0., z, scale, rotation);
                part(leaf, &a.foliage, x, 0., z, scale, rotation);
                for n in (i as u16..remaining).step_by(4) {
                    let theta = 2.40 * n as f32;
                    part(
                        &a.ball,
                        &a.fruit,
                        x + 0.77 * theta.cos(),
                        1.25 + 0.16 * (n % 3) as f32,
                        z + 0.7 * theta.sin(),
                        Vec3::splat(0.17),
                        upright,
                    );
                }
            }
        }
        PrimaryCrop::FiberField => {
            for row in 0..3 {
                let z = row as f32;
                part(
                    &a.cube,
                    &a.soil,
                    1.50,
                    0.035,
                    z,
                    Vec3::new(3.83, 0.07, 0.55),
                    upright,
                );
                for col in 0..6 {
                    let x = -0.1 + col as f32 * 0.64;
                    part(
                        &a.round,
                        &a.leaf,
                        x,
                        0.32,
                        z,
                        Vec3::new(0.08, 0.60, 0.08),
                        upright,
                    );
                    for side in [-1., 1.] {
                        part(
                            &a.ball,
                            &a.light_leaf,
                            x + side * 0.15,
                            0.39,
                            z + side * 0.07,
                            Vec3::new(0.36, 0.12, 0.2),
                            Quat::from_rotation_z(side * 0.42),
                        );
                    }
                    let index = (row * 6 + col) as u16;
                    for n in (index..remaining).step_by(18) {
                        part(
                            &a.ball,
                            &a.boll,
                            x + if n >= 18 { 0.10 } else { -0.09 },
                            0.61,
                            z,
                            Vec3::splat(0.23),
                            upright,
                        );
                    }
                }
            }
        }
        PrimaryCrop::Woodlot => {
            let horizontal = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            for (x, z) in [(0., 0.1), (2.8, 2.)] {
                part(
                    &a.round,
                    &a.wood,
                    x,
                    0.19,
                    z,
                    Vec3::new(0.57, 0.38, 0.57),
                    upright,
                );
                part(
                    &a.round,
                    &a.cut,
                    x,
                    0.39,
                    z,
                    Vec3::new(0.50, 0.028, 0.50),
                    upright,
                );
            }
            for n in 0..remaining {
                let z = 0.27 + 0.26 * (n % 7) as f32;
                let y = 0.145 + 0.235 * (n / 7) as f32;
                part(
                    &a.round,
                    &a.wood,
                    1.50,
                    y,
                    z,
                    Vec3::new(0.25, 2.05, 0.25),
                    horizontal,
                );
                for x in [0.47, 2.53] {
                    part(
                        &a.round,
                        &a.cut,
                        x,
                        y,
                        z,
                        Vec3::new(0.21, 0.025, 0.21),
                        horizontal,
                    );
                }
            }
        }
    }
}
