//! Project the habitat of streamed ground chunks. Plants attach to the chunk
//! entity, while a moving animal keeps its identity when it crosses a seam.
use super::{
    Batch, ViewAssets, canopy, color, corner_commons, ground, terrain_y, tract, visual_sample,
    wildlife_models,
};
use crate::{
    Expedition,
    assembly_view::{Lod, WorldSource},
    site_observation::Observation,
};
use bevy::{
    ecs::system::SystemParam,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    world_serialization::WorldAsset,
};

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct GrassWindExt {
    #[uniform(100)]
    pub wind_params: Vec4,
}

impl MaterialExtension for GrassWindExt {
    fn vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/outdoors/grass_wind.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/outdoors/grass_wind.wesl".into()
    }

    fn enable_prepass() -> bool {
        // Matching wind-displaced depth, normal, and motion-vector prepass preserves
        // natural ambient occlusion and crisp TAA without swaying mismatch blotches.
        true
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub(crate) type GrassWindMaterial = ExtendedMaterial<StandardMaterial, GrassWindExt>;
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::{FRAC_PI_2, PI, TAU},
    time::Instant,
};
use worldgen::{
    ChunkCoord, Point,
    ecology::{AnimalPose, EcologyChunk, HabitatCover, PlantKind, Species},
    regional::{
        CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION, CIVIC_PLANTING_REGION_GENERATOR_VERSION,
        DISTRICT_CANOPY_REGION_GENERATOR_VERSION, HABITAT_COVER_REGION_GENERATOR_VERSION,
        MANAGED_PARK_REGION_GENERATOR_VERSION, PARK_PLANTING_FIT_REGION_GENERATOR_VERSION,
        ParkPlant, ParkPlantKind,
    },
};

#[path = "outdoors/batched_cards.rs"]
mod batched_cards;
#[path = "outdoors/habitat_cover.rs"]
mod habitat_cover;
#[path = "outdoors/highstreet_cover.rs"]
mod highstreet_cover;

pub(crate) fn tile_is_paved_hardscape(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    region.residential_drive_at(pt).is_some()
        || region.parking_pavement_at(pt)
        || region.residential_front_walk_at(pt).is_some()
        || region.residential_front_garden_at(pt).is_some()
}

pub(crate) use habitat_cover::mesh as habitat_cover_mesh;
pub(crate) use highstreet_cover::mesh as highstreet_cover_mesh;

#[derive(Component)]
pub(crate) struct OutdoorAnimal;

pub(crate) fn install(app: &mut App) {
    bevy::asset::embedded_asset!(app, "outdoors/grass_wind.wesl");
    if !app.is_plugin_added::<MaterialPlugin<GrassWindMaterial>>() {
        app.add_plugins(MaterialPlugin::<GrassWindMaterial>::default());
    }
    canopy::install(app);
    app.add_systems(Startup, load)
        .init_resource::<OutdoorScene>()
        .add_systems(
            PostUpdate,
            (sync, sway)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(resource_exists::<Expedition>),
        );
}

#[derive(Resource)]
struct FieldAssets {
    trees: canopy::TreeAssets,
    plants: [Handle<Mesh>; 4],
    botanical: Handle<GrassWindMaterial>,
    civic_flowers: Handle<WorldAsset>,
    highstreet_cover: Handle<GrassWindMaterial>,
    fauna: BTreeMap<Species, Handle<Mesh>>,
    coat: Handle<StandardMaterial>,
    ripple: Handle<Mesh>,
    water: Handle<StandardMaterial>,
}

fn load(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut wind_materials: ResMut<Assets<GrassWindMaterial>>,
) {
    let plants = std::array::from_fn(|i| meshes.add(batched_cards::prototype(i)));
    let fauna = [Species::Hare, Species::Grouse, Species::Mallard]
        .into_iter()
        .map(|species| (species, meshes.add(wildlife_models::animal_mesh(species))))
        .collect();
    let load_understory = |channel: &str, is_srgb: bool| {
        let path = format!("kits/vegetation/prairie-understory-{channel}.ktx2");
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::ClampToEdge,
                    address_mode_v: ImageAddressMode::ClampToEdge,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let has_understory_arm = super::weathering::asset_file_exists(
        std::path::Path::new("assets"),
        "kits/vegetation/prairie-understory-arm.ktx2",
    );
    let understory_arm = has_understory_arm.then(|| load_understory("arm", false));

    commands.insert_resource(FieldAssets {
        trees: canopy::TreeAssets::load(&server, &mut meshes, &mut materials),
        plants,
        fauna,
        civic_flowers: server
            .load(GltfAssetLabel::Scene(0).from_asset("kits/models/civic82-flowering-clump.glb")),
        botanical: wind_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: seasonal_foliage_base_color(sandbox_world::Season::Summer),
                base_color_texture: Some(load_understory("Diffuse", true)),
                // Crossed vertical cards carry skyward (+Y) root normals without ATTRIBUTE_TANGENT;
                // tangent-frame screen derivatives collapse when N || dP/dv, so omit normal maps here.
                normal_map_texture: None,
                metallic_roughness_texture: understory_arm,
                alpha_mode: AlphaMode::Mask(0.42),
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                cull_mode: None,
                // Keep skyward (+Y) normals unflipped on backfaces so opposite blade sides stay sunlit.
                double_sided: false,
                perceptual_roughness: if has_understory_arm { 0.95 } else { 0.86 },
                metallic: 0.0,
                diffuse_transmission: 0.0,
                ..default()
            },
            extension: GrassWindExt {
                wind_params: Vec4::new(0.0, 0.052, 2.15, 0.0),
            },
        }),
        highstreet_cover: wind_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: seasonal_foliage_base_color(sandbox_world::Season::Summer),
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                cull_mode: None,
                // Keep skyward (+Y) normals unflipped on backfaces so opposite grass blades stay sunlit.
                double_sided: false,
                perceptual_roughness: 0.88,
                reflectance: 0.22,
                diffuse_transmission: 0.0,
                ..default()
            },
            extension: GrassWindExt {
                wind_params: Vec4::new(0.0, 0.058, 2.20, 0.0),
            },
        }),
        coat: materials.add(StandardMaterial {
            perceptual_roughness: 0.93,
            ..default()
        }),
        ripple: meshes.add(wildlife_models::wake_mesh()),
        water: materials.add(StandardMaterial {
            base_color: Color::srgba(0.73, 0.89, 0.87, 0.49),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        }),
    });
}

#[derive(Component)]
struct Stem {
    yaw: f32,
    phase: f32,
    bend: f32,
}

impl Stem {
    fn rotation(&self, time: f32) -> Quat {
        let gust =
            (time * 1.41 + self.phase).sin() + 0.38 * (time * 2.27 + self.phase * 0.37).sin();
        Quat::from_rotation_z(self.bend * gust) * Quat::from_rotation_y(self.yaw)
    }
}

fn plant_index(kind: PlantKind) -> usize {
    match kind {
        PlantKind::MeadowGrass => 0,
        PlantKind::Wildflower => 1,
        PlantKind::Reed => 2,
        PlantKind::Fern => 3,
    }
}

fn plant_chunk(
    (commands, meshes): (&mut Commands, &mut Assets<Mesh>),
    assets: &FieldAssets,
    ecology: &EcologyChunk,
    managed: impl Fn(Point) -> bool,
    (coord, parent): (ChunkCoord, Entity),
    (lod, batched): (Lod, bool),
    terrain_height: impl Fn(f32, f32) -> f32,
) {
    const WIND_ACCENTS: usize = 12;
    let origin = ground(coord.origin());
    let plants: Vec<_> = ecology
        .vegetation
        .iter()
        .filter(|p| !managed(p.at) && (lod != Lod::Mid || p.variant.is_multiple_of(3)))
        .collect();
    let mut accents = BTreeSet::new();
    if batched && lod == Lod::Near {
        let mut ranks: Vec<_> = plants
            .iter()
            .map(|p| (visual_sample(u64::from(p.variant), p.at), p.at))
            .collect();
        ranks.sort_unstable();
        accents.extend(ranks.into_iter().take(WIND_ACCENTS).map(|(_, at)| at));
    }
    let mut static_cards = batched_cards::CardBatch::default();
    for p in plants {
        let variant = f32::from(p.variant) / 255.;
        let index = plant_index(p.kind);
        let height = [0.44, 0.80, 1.24, 0.58][index] * (0.82 + 0.42 * variant);
        let width = [0.78, 0.78, 0.84, 0.90][index] * (0.90 + 0.14 * f32::from(p.density));
        let yaw = variant * TAU;
        let mut base = ground(p.at) - origin + Vec3::new(0.13 * yaw.cos(), 0.009, 0.13 * yaw.sin());
        base.y += terrain_height(base.x, base.z);
        let stem = (lod == Lod::Near).then(|| Stem {
            yaw,
            phase: (p.at.x.rem_euclid(83) as f32 * 0.19 + p.at.y.rem_euclid(79) as f32 * 0.13)
                + variant * 0.7,
            bend: [0.072, 0.046, 0.034, 0.043][index],
        });
        let mut transform = Transform::from_translation(base)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::new(width, height, width));
        if batched && !accents.contains(&p.at) {
            if let Some(stem) = &stem {
                // Preserve the variety of lean without making the batch
                // depend on when the chunk was streamed.
                transform.rotation = stem.rotation(0.0);
            }
            static_cards.push(index, Some(transform));
            continue;
        }
        let mut e = commands.spawn((
            Mesh3d(assets.plants[index].clone()),
            MeshMaterial3d(assets.botanical.clone()),
            transform,
            ChildOf(parent),
            NotShadowCaster,
        ));
        if let Some(stem) = stem {
            e.insert(stem);
        }
    }
    if !static_cards.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(static_cards.into_mesh())),
            MeshMaterial3d(assets.botanical.clone()),
            Transform::IDENTITY,
            ChildOf(parent),
            NotShadowCaster,
        ));
    }
}

fn hash2_unit(ix: i32, iz: i32, seed: u64) -> f32 {
    let mut h = seed
        ^ (ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 31)) & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn value_noise2(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2_unit(ix, iz, seed);
    let b = hash2_unit(ix + 1, iz, seed);
    let c = hash2_unit(ix, iz + 1, seed);
    let d = hash2_unit(ix + 1, iz + 1, seed);
    a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz
}

fn fbm2(x: f32, z: f32, seed: u64) -> f32 {
    0.58 * value_noise2(x, z, seed)
        + 0.28 * value_noise2(x * 2.13 + 11.7, z * 2.13 - 5.3, seed ^ 0xA5A5_5A5A)
        + 0.14 * value_noise2(x * 4.41 - 7.1, z * 4.41 + 19.4, seed ^ 0x3C3C_C3C3)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn meadow_carpet_mesh(
    world: &sandbox_world::Sandbox,
    coord: ChunkCoord,
    lod: Lod,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> Option<Mesh> {
    use worldgen::{CHUNK_SIZE, Terrain};
    if lod == Lod::Far {
        return None;
    }
    const PAD: i32 = 7;
    const SIDE: usize = (CHUNK_SIZE + PAD * 2) as usize;
    let origin = coord.origin();
    let origin_w = ground(origin);
    let seed = world.seed() ^ 0x51A7_9E37;

    // Cache padded neighborhood terrain + feature flags once for fast organic band queries.
    let mut grid_terrain = [Terrain::Grass; SIDE * SIDE];
    let mut grid_feature = [false; SIDE * SIDE];
    let region_ref = match world.worldgen() {
        WorldSource::Region(r) => Some(r),
        _ => None,
    };
    let ng_mask = region_ref.filter(|r| r.features().non_grid_towns).map(|r| {
        (
            r.non_grid_road_edges_in_chunk(coord),
            r.non_grid_parcels_in_chunk(coord),
        )
    });
    let q011_view = region_ref
        .filter(|r| r.features().pcg_v2)
        .map(|r| r.chunk_streaming_batch_view(coord));
    for gz in 0..SIDE {
        let wz = origin.y + gz as i32 - PAD;
        for gx in 0..SIDE {
            let wx = origin.x + gx as i32 - PAD;
            let pt = Point::new(wx, wz);
            let t = world.tile(pt);
            let idx = gz * SIDE + gx;
            let blocked_overlay = ng_mask
                .as_ref()
                .is_some_and(|(r, p)| super::chunk::tile_inside_non_grid_footprint(pt, r, p))
                || q011_view
                    .as_ref()
                    .is_some_and(|v| super::non_grid::point_inside_q011_rural_footprint(pt, v))
                || region_ref.is_some_and(|r| {
                    super::non_grid::point_inside_q022_crop_or_civic_sku_footprint(pt, r, coord)
                        || tile_is_paved_hardscape(r, pt)
                        || super::chunk::point_inside_rv_pad_region(r, pt)
                        || super::chunk::point_inside_megaproject_or_nts_region(r, pt, 5.0, 2)
                });
            if blocked_overlay {
                grid_terrain[idx] = Terrain::Pavement;
                grid_feature[idx] = true;
            } else {
                grid_terrain[idx] = t.terrain;
                grid_feature[idx] = t.feature.is_some();
            }
        }
    }
    let at_grid = |lx: i32, lz: i32| -> (Terrain, bool) {
        let idx = (lz + PAD) as usize * SIDE + (lx + PAD) as usize;
        (grid_terrain[idx], grid_feature[idx])
    };

    let mut batch = Batch::default();
    let mut uv_b: Vec<[f32; 2]> = Vec::new();
    let push_blade = |batch: &mut Batch,
                      uv_b: &mut Vec<[f32; 2]>,
                      base: Vec3,
                      yaw: f32,
                      width: f32,
                      height: f32,
                      lean: f32,
                      sway_scale: f32,
                      root_rgb: [f32; 3],
                      tip_rgb: [f32; 3]| {
        let (s, c) = yaw.sin_cos();
        let fwd = Vec3::new(c, 0.0, s);
        let side = Vec3::new(-s, 0.0, c) * (width * 0.5);
        let mid = base + fwd * (lean * 0.38) + Vec3::Y * (height * 0.58);
        let tip = base + fwd * lean + Vec3::Y * height;
        let bl = base - side;
        let br = base + side;
        let ml = mid - side * 0.56;
        let mr = mid + side * 0.56;
        let mid_rgb = lerp3(root_rgb, tip_rgb, 0.58);
        // Keep normals predominantly skyward so roots melt softly into underlying ground.
        let n_root = Vec3::Y.to_array();
        let n_tip = Vec3::new(fwd.x * 0.16, 0.98, fwd.z * 0.16)
            .normalize_or(Vec3::Y)
            .to_array();
        let i = batch.positions.len() as u32;
        batch.positions.extend([
            bl.to_array(),
            br.to_array(),
            mr.to_array(),
            ml.to_array(),
            tip.to_array(),
        ]);
        batch.normals.extend([n_root, n_root, n_tip, n_tip, n_tip]);
        batch.colors.extend([
            color(root_rgb, 0.86),
            color(root_rgb, 0.86),
            color(mid_rgb, 0.94),
            color(mid_rgb, 0.94),
            color(tip_rgb, 1.00),
        ]);
        let sw_m = (0.50 * sway_scale).clamp(0.0, 1.4);
        let sw_t = sway_scale.clamp(0.0, 1.4);
        uv_b.extend([
            [0.0, 0.0],
            [0.0, 0.0],
            [sw_m, 0.0],
            [sw_m, 0.0],
            [sw_t, 0.0],
        ]);
        batch
            .indices
            .extend([i, i + 1, i + 2, i, i + 2, i + 3, i + 3, i + 2, i + 4]);
    };

    // Velvety dark-brown cattail spike perched near the top of tall wetland reeds.
    let push_cattail = |batch: &mut Batch,
                        uv_b: &mut Vec<[f32; 2]>,
                        base: Vec3,
                        yaw: f32,
                        height: f32,
                        lean: f32| {
        let (s, c) = yaw.sin_cos();
        let fwd = Vec3::new(c, 0.0, s);
        let stalk_base = base;
        let head_bot = stalk_base + fwd * (lean * 0.68) + Vec3::Y * (height * 0.68);
        let head_top = stalk_base + fwd * (lean * 0.90) + Vec3::Y * (height * 0.90);
        let dark_cattail = [0.36, 0.24, 0.16];
        let warm_cattail = [0.49, 0.34, 0.22];
        for rot in [0.0_f32, FRAC_PI_2] {
            let (rs, rc) = (yaw + rot).sin_cos();
            let side = Vec3::new(-rs, 0.0, rc) * 0.028;
            let i = batch.positions.len() as u32;
            batch.positions.extend([
                (head_bot - side).to_array(),
                (head_bot + side).to_array(),
                (head_top + side * 0.85).to_array(),
                (head_top - side * 0.85).to_array(),
            ]);
            batch.normals.extend([Vec3::Y.to_array(); 4]);
            batch.colors.extend([
                color(dark_cattail, 0.96),
                color(dark_cattail, 0.96),
                color(warm_cattail, 1.06),
                color(warm_cattail, 1.06),
            ]);
            uv_b.extend([[0.75, 0.0], [0.75, 0.0], [1.0, 0.0], [1.0, 0.0]]);
            batch.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    };

    let near = lod == Lod::Near;
    let safe_height = |bx: f32, bz: f32| -> f32 {
        let cx = bx.clamp(0.0, (CHUNK_SIZE - 1) as f32);
        let cz = bz.clamp(0.0, (CHUNK_SIZE - 1) as f32);
        terrain_height(cx, cz)
    };
    // Keep every plant root strictly clear of water AND hardscape edges (driveways, sidewalks,
    // roads, building slabs) so no grass roots or leaning tips poke through residential drives.
    let is_hard_edge = |t: Terrain| {
        matches!(
            t,
            Terrain::Water | Terrain::Pavement | Terrain::Road | Terrain::Floor
        )
    };
    let clamp_dry = |tile_c: Vec3, ox: f32, oz: f32| -> Vec3 {
        let mut bx = tile_c.x + ox;
        let mut bz = tile_c.z + oz;
        let gx = (bx.round() as i32).clamp(-PAD, CHUNK_SIZE + PAD - 1);
        let gz = (bz.round() as i32).clamp(-PAD, CHUNK_SIZE + PAD - 1);
        if is_hard_edge(at_grid(gx, gz).0) {
            bx = tile_c.x + ox.clamp(-0.24, 0.24);
            bz = tile_c.z + oz.clamp(-0.24, 0.24);
        }
        // Pull cleanly back from any cardinal Water or hardscape edge (tile extends [-0.5, +0.5]).
        let tx = tile_c.x.round() as i32;
        let tz = tile_c.z.round() as i32;
        if is_hard_edge(at_grid(tx + 1, tz).0) {
            bx = bx.min(tile_c.x + 0.24);
        }
        if is_hard_edge(at_grid(tx - 1, tz).0) {
            bx = bx.max(tile_c.x - 0.24);
        }
        if is_hard_edge(at_grid(tx, tz + 1).0) {
            bz = bz.min(tile_c.z + 0.24);
        }
        if is_hard_edge(at_grid(tx, tz - 1).0) {
            bz = bz.max(tile_c.z - 0.24);
        }
        let tile_y = safe_height(tile_c.x, tile_c.z);
        let h_y = safe_height(bx, bz).max(tile_y - 0.03);
        Vec3::new(bx, h_y, bz)
    };

    for lz in 0..CHUNK_SIZE {
        for lx in 0..CHUNK_SIZE {
            let (terrain, has_feat) = at_grid(lx, lz);
            if has_feat {
                continue;
            }
            let p = Point::new(origin.x + lx, origin.y + lz);
            let wx = p.x as f32;
            let wz = p.y as f32;
            let h = visual_sample(seed, p);
            let tile_center = ground(p) - origin_w;

            // Continuous multi-octave world-space noise (zero seams across signed chunks).
            let drift_n = fbm2(wx * 0.14, wz * 0.14, seed ^ 0x1111_2222);
            let warm_n = fbm2(wx * 0.085 + 31.4, wz * 0.085 - 14.2, seed ^ 0x3333_4444);
            let flower_n = fbm2(wx * 0.24 - 19.0, wz * 0.24 + 42.5, seed ^ 0x5555_6666);

            let season = world.season();
            match terrain {
                Terrain::Grass => {
                    // Check borders next to hardscape/trees/water for taller natural unmown edging.
                    let border_adj =
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dz)| {
                                let (nt, nf) = at_grid(lx + dx, lz + dz);
                                nf || matches!(
                                    nt,
                                    Terrain::Road | Terrain::Floor | Terrain::Water | Terrain::Sand
                                )
                            });
                    // Season-calibrated temperate turf (linear root luma >= 0.11 eliminates dawn
                    // ink-blots; blue-balanced tips hold CIE Lab b* <= 19; winter renders cool frost-sage).
                    let (cool_root, warm_root, cool_tip, warm_tip, spire_ref) = match season {
                        sandbox_world::Season::Winter => (
                            [0.43, 0.45, 0.43],
                            [0.47, 0.48, 0.44],
                            [0.54, 0.56, 0.53],
                            [0.58, 0.58, 0.53],
                            [0.62, 0.63, 0.59],
                        ),
                        sandbox_world::Season::Autumn => (
                            [0.42, 0.41, 0.33],
                            [0.47, 0.42, 0.33],
                            [0.52, 0.50, 0.39],
                            [0.57, 0.51, 0.39],
                            [0.62, 0.56, 0.43],
                        ),
                        _ => (
                            [0.37, 0.44, 0.34],
                            [0.41, 0.46, 0.35],
                            [0.45, 0.56, 0.41],
                            [0.50, 0.58, 0.43],
                            [0.56, 0.61, 0.47],
                        ),
                    };
                    let root_rgb = lerp3(cool_root, warm_root, warm_n);
                    let tip_rgb = lerp3(cool_tip, warm_tip, warm_n);

                    if near {
                        // Layer 1: Dense organic overlapping under-turf carpet with staggered roots
                        // and irregular yaws/widths (no uniform stamped 3-spoke star cutouts).
                        let clusters = 8 + ((drift_n * 3.6) as usize).min(3);
                        for t in 0..clusters {
                            let th = h.rotate_left((t as u32) * 11 + 3);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.010;
                            let base_yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = (((th >> 26) & 0x3f) as f32) / 63.0;
                            let tall = (0.10 + 0.12 * v + 0.09 * drift_n)
                                * if border_adj && t < 3 { 1.40 } else { 1.0 };
                            let tint_shift = (((th >> 32) & 0x1f) as f32 / 31.0 - 0.5) * 0.28;
                            let c_root =
                                lerp3(root_rgb, warm_root, (0.5 + tint_shift).clamp(0.0, 1.0));
                            let c_tip =
                                lerp3(tip_rgb, warm_tip, (0.5 + tint_shift).clamp(0.0, 1.0));
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 7 + 13);
                                let jitter_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.92;
                                let byaw = base_yaw + b as f32 * 2.094 + jitter_yaw;
                                let jx = (((bh_hash >> 6) & 0x1f) as f32 / 31.0 - 0.5) * 0.18;
                                let jz = (((bh_hash >> 11) & 0x1f) as f32 / 31.0 - 0.5) * 0.18;
                                let bpos = base + Vec3::new(jx, 0.0, jz);
                                let bw = 0.056 + ((bh_hash >> 16) & 0x1f) as f32 / 31.0 * 0.048;
                                let bh =
                                    tall * (0.72 + ((bh_hash >> 21) & 0x1f) as f32 / 31.0 * 0.46);
                                let blean =
                                    bh * (0.42 + ((bh_hash >> 26) & 0x1f) as f32 / 31.0 * 0.46);
                                push_blade(
                                    &mut batch, &mut uv_b, bpos, byaw, bw, bh, blean, 0.72, c_root,
                                    c_tip,
                                );
                            }
                        }
                        // Layer 2: Taller waving meadow/edge grass spires inside lush fBM drifts.
                        if drift_n > 0.44 || border_adj {
                            let tall_n = if border_adj { 3 } else { 2 };
                            for t in 0..tall_n {
                                let th = h.rotate_right((t as u32) * 13 + 7);
                                let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                                let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                                let mut base = clamp_dry(tile_center, ox, oz);
                                base.y -= 0.008;
                                let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = 0.24
                                    + 0.16 * drift_n
                                    + (((th >> 24) & 15) as f32 / 15.0) * 0.09;
                                let spire_tip = lerp3(tip_rgb, spire_ref, 0.38);
                                for b in 0..2 {
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        yaw + b as f32 * 2.35,
                                        0.072,
                                        tall * (0.88 + 0.16 * b as f32),
                                        tall * 0.58,
                                        1.15,
                                        root_rgb,
                                        spire_tip,
                                    );
                                }
                            }
                        }
                        // Layer 3: Natural clustered wildflower & clover drifts (dormant in Winter).
                        if season != sandbox_world::Season::Winter
                            && flower_n > 0.61
                            && !h.is_multiple_of(3)
                        {
                            let species = ((wx * 0.09 + wz * 0.07).sin() * 2.0 + 2.0) as usize % 4;
                            let petal = match species {
                                0 => [0.97, 0.87, 0.40], // buttercup / dandelion
                                1 => [0.96, 0.95, 0.87], // daisy / white clover
                                2 => [0.82, 0.74, 0.94], // wild lavender
                                _ => [0.76, 0.87, 0.96], // meadow forget-me-not
                            };
                            let heads = 1 + usize::from(flower_n > 0.70);
                            for f in 0..heads {
                                let fh = h.rotate_left((f as u32) * 19 + 41);
                                let ox = ((fh & 0x7f) as f32 / 127.0 - 0.5) * 0.84;
                                let oz = (((fh >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.84;
                                let base = clamp_dry(tile_center, ox, oz);
                                let stem_h = 0.21 + ((fh >> 14) & 15) as f32 * 0.011;
                                let yaw = ((fh >> 20) & 255) as f32 * TAU / 256.0;
                                for b in 0..3 {
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base + Vec3::Y * (stem_h - 0.05),
                                        yaw + b as f32 * (TAU / 3.0),
                                        0.068,
                                        0.082,
                                        0.052,
                                        0.95,
                                        [0.52, 0.68, 0.34],
                                        petal,
                                    );
                                }
                            }
                        }
                    } else {
                        // Mid LOD: broad low overlapping tufts so distance lawns stay continuously lush.
                        for t in 0..2 {
                            let th = h.rotate_left((t as u32) * 17 + 5);
                            let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.92;
                            let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.92;
                            let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                            base.y = safe_height(base.x, base.z) - 0.01;
                            let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                            for b in 0..2 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * FRAC_PI_2,
                                    0.22,
                                    0.18 + 0.08 * drift_n,
                                    0.11,
                                    0.6,
                                    root_rgb,
                                    tip_rgb,
                                );
                            }
                        }
                    }
                }
                Terrain::Forest => {
                    let (moss_root, moss_tip, fern_root, fern_tip) = match season {
                        sandbox_world::Season::Winter => (
                            lerp3([0.39, 0.42, 0.40], [0.43, 0.45, 0.41], warm_n),
                            lerp3([0.48, 0.51, 0.48], [0.53, 0.54, 0.49], warm_n),
                            [0.38, 0.42, 0.39],
                            lerp3([0.47, 0.51, 0.47], [0.52, 0.54, 0.48], warm_n),
                        ),
                        sandbox_world::Season::Autumn => (
                            lerp3([0.38, 0.39, 0.31], [0.44, 0.40, 0.31], warm_n),
                            lerp3([0.48, 0.47, 0.37], [0.54, 0.48, 0.37], warm_n),
                            [0.37, 0.39, 0.31],
                            lerp3([0.46, 0.47, 0.37], [0.52, 0.49, 0.38], warm_n),
                        ),
                        _ => (
                            lerp3([0.34, 0.42, 0.32], [0.38, 0.44, 0.33], warm_n),
                            lerp3([0.43, 0.53, 0.39], [0.48, 0.55, 0.41], warm_n),
                            [0.34, 0.43, 0.32],
                            lerp3([0.43, 0.54, 0.40], [0.48, 0.57, 0.42], warm_n),
                        ),
                    };

                    if near {
                        // Layer 1: Soft overlapping mossy wood-grass & sorrel ground carpet.
                        let tufts = 6 + ((drift_n * 3.4) as usize).min(3);
                        for t in 0..tufts {
                            let th = h.rotate_left((t as u32) * 13 + 7);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 1.06;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.010;
                            let yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = ((th >> 26) & 0x3f) as f32 / 63.0;
                            let tall = 0.13 + 0.15 * v + 0.08 * drift_n;
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 9 + 5);
                                let j_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.90;
                                let jx = (((bh_hash >> 6) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
                                let jz = (((bh_hash >> 11) & 0x1f) as f32 / 31.0 - 0.5) * 0.16;
                                let bw = 0.064 + ((bh_hash >> 16) & 0x1f) as f32 / 31.0 * 0.052;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base + Vec3::new(jx, 0.0, jz),
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    bw,
                                    tall * (0.74 + 0.36 * (b as f32 * 0.5)),
                                    tall * (0.52 + 0.26 * v),
                                    0.65,
                                    moss_root,
                                    moss_tip,
                                );
                            }
                        }
                        // Layer 2: Lush arching radial fern rosettes clustered in damp fBM glades.
                        if drift_n > 0.36 {
                            let rosettes = if drift_n > 0.64 { 2 } else { 1 };
                            for r in 0..rosettes {
                                let rh = h.rotate_right((r as u32) * 19 + 11);
                                let ox = ((rh & 0xff) as f32 / 255.0 - 0.5) * 0.90;
                                let oz = (((rh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.90;
                                let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                                base.y = safe_height(base.x, base.z) - 0.008;
                                let base_yaw = (((rh >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = 0.25
                                    + 0.24 * drift_n
                                    + (((rh >> 24) & 31) as f32 / 31.0) * 0.11;
                                for b in 0..6 {
                                    let fyaw =
                                        base_yaw + b as f32 * (TAU / 6.0) + (b & 1) as f32 * 0.14;
                                    let fh = tall * if b & 1 == 0 { 1.0 } else { 0.78 };
                                    push_blade(
                                        &mut batch,
                                        &mut uv_b,
                                        base,
                                        fyaw,
                                        0.165,
                                        fh,
                                        fh * 0.88,
                                        0.85,
                                        fern_root,
                                        fern_tip,
                                    );
                                }
                            }
                        }
                        // Layer 3: Subtle woodland anemone / wild white blossoms (dormant in Winter).
                        if season != sandbox_world::Season::Winter
                            && flower_n > 0.67
                            && h.is_multiple_of(2)
                        {
                            let ox = ((h & 0x7f) as f32 / 127.0 - 0.5) * 0.76;
                            let oz = (((h >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.76;
                            let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                            base.y = safe_height(base.x, base.z) + 0.16;
                            let petal = if (h >> 15) & 1 == 0 {
                                [0.95, 0.94, 0.86]
                            } else {
                                [0.94, 0.86, 0.48]
                            };
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    b as f32 * (TAU / 3.0),
                                    0.062,
                                    0.075,
                                    0.048,
                                    0.7,
                                    moss_tip,
                                    petal,
                                );
                            }
                        }
                    } else if (lx + lz) & 1 == 0 {
                        let base_yaw = ((h >> 16) & 0xff) as f32 / 255.0 * TAU;
                        let mut base = tile_center;
                        base.y = safe_height(base.x, base.z) - 0.01;
                        for b in 0..3 {
                            push_blade(
                                &mut batch,
                                &mut uv_b,
                                base,
                                base_yaw + b as f32 * (TAU / 3.0),
                                0.24,
                                0.28 + 0.12 * drift_n,
                                0.24,
                                0.6,
                                fern_root,
                                fern_tip,
                            );
                        }
                    }
                }
                Terrain::Sand => {
                    // Multi-band riparian & dune ecology: scan 5 m radius for water and 4 m for turf.
                    let mut water_d2 = 999_i32;
                    let mut water_dir = Vec2::ZERO;
                    let mut turf_d2 = 999_i32;
                    for dz in -PAD..=PAD {
                        for dx in -PAD..=PAD {
                            if dx == 0 && dz == 0 {
                                continue;
                            }
                            let d2 = dx * dx + dz * dz;
                            if d2 > PAD * PAD {
                                continue;
                            }
                            let (nt, _) = at_grid(lx + dx, lz + dz);
                            if nt == Terrain::Water && d2 < water_d2 {
                                water_d2 = d2;
                                water_dir = Vec2::new(dx as f32, dz as f32);
                            } else if matches!(nt, Terrain::Grass | Terrain::Forest) && d2 < turf_d2
                            {
                                turf_d2 = d2;
                            }
                        }
                    }
                    let water_dist = (water_d2 as f32).sqrt();
                    let turf_dist = (turf_d2 as f32).sqrt();
                    let in_riparian = water_d2 <= PAD * PAD;
                    let in_spillover = turf_d2 <= 25;
                    if !in_riparian && !in_spillover {
                        continue;
                    }
                    // Organic noise-warped distance dissolves straight tile-edge bands.
                    let warped_w = water_dist + (0.5 - drift_n) * 2.8;
                    let warped_t = turf_dist + (0.5 - drift_n) * 2.2;
                    let sand_root = lerp3([0.34, 0.39, 0.22], [0.43, 0.43, 0.26], warm_n);
                    let sedge_root = lerp3([0.22, 0.34, 0.16], [0.31, 0.39, 0.20], warm_n);
                    let sedge_tip = lerp3([0.46, 0.60, 0.28], [0.62, 0.64, 0.33], warm_n);
                    let reed_tip = lerp3([0.42, 0.57, 0.25], [0.61, 0.61, 0.32], warm_n);

                    if !near {
                        if warped_w < 4.5 && drift_n > 0.28 {
                            let mut base = tile_center;
                            base.y = safe_height(base.x, base.z) - 0.01;
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    b as f32 * (TAU / 3.0) + warm_n * 2.0,
                                    0.22,
                                    0.38 + 0.26 * drift_n,
                                    0.25,
                                    1.0,
                                    sedge_root,
                                    sedge_tip,
                                );
                            }
                        }
                        continue;
                    }

                    // Band 0: Dense dry-bank reed & sedge skirts whose roots stay strictly on
                    // land (never inside Water tiles) while upper tips gracefully arch over the shore.
                    if water_dist <= 1.8 && drift_n > 0.08 {
                        let toward_water = water_dir.normalize_or_zero();
                        let water_yaw = toward_water.y.atan2(toward_water.x);
                        let clusters = 12 + ((drift_n * 5.0) as usize).min(5);
                        for t in 0..clusters {
                            let th = h.rotate_left((t as u32) * 11 + 5);
                            let mut ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 0.80;
                            let mut oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 0.80;
                            if t < 6 {
                                let nudge = 0.16 + 0.16 * (((th >> 18) & 31) as f32 / 31.0);
                                ox += toward_water.x * nudge;
                                oz += toward_water.y * nudge;
                            }
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.005;
                            let base_yaw = if t < 6 {
                                water_yaw + (((th >> 23) & 31) as f32 / 31.0 - 0.5) * 1.45
                            } else {
                                (((th >> 18) & 0xff) as f32 / 255.0) * TAU
                            };
                            let v = ((th >> 28) & 0x3f) as f32 / 63.0;
                            let tall = 0.34 + 0.32 * v + 0.26 * drift_n;
                            for b in 0..3 {
                                let byaw = base_yaw
                                    + (b as f32 - 1.0) * (if t < 6 { 0.56 } else { 1.88 })
                                    + (v - 0.5) * 0.42;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    byaw,
                                    0.082 + 0.036 * v,
                                    tall * (0.80 + 0.28 * (b as f32 * 0.5)),
                                    tall * (if t < 6 { 0.92 } else { 0.54 }),
                                    1.10,
                                    sedge_root,
                                    sedge_tip,
                                );
                            }
                        }
                        // Tall swaying bullrushes & cattails rooted cleanly on the dry shoreline bank.
                        if drift_n > 0.30 {
                            let stalks = 4 + usize::from(drift_n > 0.55);
                            for s in 0..stalks {
                                let sh = h.rotate_right((s as u32) * 17 + 9);
                                let ox = ((sh & 0xff) as f32 / 255.0 - 0.5) * 0.70
                                    + toward_water.x * 0.12;
                                let oz = (((sh >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.70
                                    + toward_water.y * 0.12;
                                let mut base = clamp_dry(tile_center, ox, oz);
                                base.y -= 0.006;
                                let yaw = (((sh >> 16) & 0xff) as f32 / 255.0) * TAU;
                                let tall = 0.62
                                    + 0.38 * drift_n
                                    + (((sh >> 24) & 15) as f32 / 15.0) * 0.18;
                                let lean = tall * 0.28;
                                push_blade(
                                    &mut batch, &mut uv_b, base, yaw, 0.062, tall, lean, 1.30,
                                    sedge_root, reed_tip,
                                );
                                if s <= 1 && (sh >> 28) & 3 == 0 {
                                    push_cattail(&mut batch, &mut uv_b, base, yaw, tall, lean);
                                }
                            }
                        }
                    }

                    // Band 1: Thick organic riparian meadow bank fading smoothly across 0.4–8.2 m.
                    if in_riparian && warped_w > 0.4 && warped_w < 8.2 {
                        let bank_falloff = ((8.2 - warped_w) / 6.8).clamp(0.0, 1.0);
                        let density = (bank_falloff * (0.85 + 1.15 * drift_n) * 11.0) as usize;
                        for t in 0..density.min(13) {
                            let th = h.rotate_left((t as u32) * 13 + 21);
                            let ox = ((th & 0x1ff) as f32 / 511.0 - 0.5) * 0.96;
                            let oz = (((th >> 9) & 0x1ff) as f32 / 511.0 - 0.5) * 0.96;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let yaw = (((th >> 18) & 0xff) as f32 / 255.0) * TAU;
                            let v = ((th >> 26) & 0x3f) as f32 / 63.0;
                            let tall = (0.16 + 0.28 * v) * (0.62 + 0.60 * bank_falloff);
                            let r_col = lerp3(sand_root, sedge_root, bank_falloff);
                            let t_col = lerp3([0.62, 0.61, 0.38], sedge_tip, bank_falloff);
                            for b in 0..3 {
                                let bh_hash = th.rotate_right((b as u32) * 7 + 3);
                                let j_yaw = ((bh_hash & 0x3f) as f32 / 63.0 - 0.5) * 0.85;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    0.064 + 0.036 * v,
                                    tall * (0.76 + 0.28 * (b as f32 * 0.5)),
                                    tall * 0.56,
                                    1.02,
                                    r_col,
                                    t_col,
                                );
                            }
                        }
                        if bank_falloff > 0.25 && flower_n > 0.57 && !h.is_multiple_of(3) {
                            let petal = if (h >> 19) & 1 == 0 {
                                [0.96, 0.95, 0.86]
                            } else {
                                [0.96, 0.86, 0.40]
                            };
                            let ox = ((h & 0x7f) as f32 / 127.0 - 0.5) * 0.80;
                            let oz = (((h >> 7) & 0x7f) as f32 / 127.0 - 0.5) * 0.80;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y += 0.22;
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    b as f32 * (TAU / 3.0),
                                    0.070,
                                    0.088,
                                    0.055,
                                    1.0,
                                    sedge_tip,
                                    petal,
                                );
                            }
                        }
                    }

                    // Band 2: Organic meadow/dune grass creeping from adjacent Grass/Forest onto sand.
                    if in_spillover && warped_t < 4.5 {
                        let spill = ((4.5 - warped_t) / 3.5).clamp(0.0, 1.0);
                        let clusters = (spill * 6.5) as usize;
                        for t in 0..clusters.min(6) {
                            let th = h.rotate_right((t as u32) * 15 + 3);
                            let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                            let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.96;
                            let mut base = clamp_dry(tile_center, ox, oz);
                            base.y -= 0.008;
                            let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let tall =
                                0.13 + 0.16 * spill + (((th >> 24) & 15) as f32 / 15.0) * 0.08;
                            for b in 0..3 {
                                let j_yaw = (((th >> (b * 5)) & 0x1f) as f32 / 31.0 - 0.5) * 0.82;
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * 2.094 + j_yaw,
                                    0.068,
                                    tall,
                                    tall * 0.56,
                                    0.85,
                                    lerp3(sand_root, sedge_root, spill),
                                    lerp3([0.62, 0.61, 0.38], sedge_tip, spill),
                                );
                            }
                        }
                    }
                }
                Terrain::Field if near => {
                    let hedgerow =
                        [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .into_iter()
                            .any(|(dx, dz)| {
                                matches!(
                                    at_grid(lx + dx, lz + dz).0,
                                    Terrain::Grass | Terrain::Forest | Terrain::Road
                                )
                            });
                    if hedgerow {
                        for t in 0..4 {
                            let th = h.rotate_left((t as u32) * 11 + 2);
                            let ox = ((th & 0xff) as f32 / 255.0 - 0.5) * 1.02;
                            let oz = (((th >> 8) & 0xff) as f32 / 255.0 - 0.5) * 1.02;
                            let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                            base.y = safe_height(base.x, base.z) - 0.006;
                            let yaw = (((th >> 16) & 0xff) as f32 / 255.0) * TAU;
                            let tall = 0.18 + 0.14 * drift_n;
                            for b in 0..3 {
                                push_blade(
                                    &mut batch,
                                    &mut uv_b,
                                    base,
                                    yaw + b as f32 * (TAU / 3.0),
                                    0.105,
                                    tall,
                                    tall * 0.55,
                                    0.85,
                                    [0.52, 0.52, 0.31],
                                    [0.74, 0.71, 0.41],
                                );
                            }
                        }
                    } else if drift_n > 0.46 && h.is_multiple_of(3) {
                        // Warm golden-olive crop stubble / pasture wisps in organic streaks.
                        let ox = ((h & 0xff) as f32 / 255.0 - 0.5) * 0.88;
                        let oz = (((h >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.88;
                        let mut base = tile_center + Vec3::new(ox, 0.0, oz);
                        base.y = safe_height(base.x, base.z) - 0.005;
                        let base_yaw = ((h >> 16) & 0xff) as f32 / 255.0 * TAU;
                        for b in 0..3 {
                            push_blade(
                                &mut batch,
                                &mut uv_b,
                                base,
                                base_yaw + b as f32 * (TAU / 3.0),
                                0.095,
                                0.19 + 0.07 * warm_n,
                                0.10,
                                0.8,
                                [0.54, 0.49, 0.30],
                                [0.76, 0.69, 0.40],
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if batch.indices.is_empty() {
        return None;
    }
    Some(
        batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv_b.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv_b),
    )
}

fn tree_collar(batch: &mut Batch, plant: &ParkPlant, origin: Point) {
    const SIDES: u32 = 10;
    let center = ground(plant.at) - ground(origin) + 0.006 * Vec3::Y;
    let base = batch.positions.len() as u32;
    batch.positions.push(center.to_array());
    batch.normals.push(Vec3::Y.to_array());
    batch.colors.push(color([0.25, 0.19, 0.14], 0.88));
    let heading = TAU * f32::from(plant.yaw) / 256.0;
    for i in 0..SIDES {
        let angle = heading + TAU * i as f32 / SIDES as f32;
        let grain = f32::from(plant.variant.rotate_left(i) & 15) / 15.0;
        let offset = (0.44 + 0.14 * grain) * Vec3::new(angle.cos(), 0.0, angle.sin());
        batch.positions.push((center + offset).to_array());
        batch.normals.push(Vec3::Y.to_array());
        batch
            .colors
            .push(color([0.30, 0.234, 0.172], 0.91 + 0.14 * grain));
        batch
            .indices
            .extend([base, base + 1 + (i + 1) % SIDES, base + 1 + i]);
    }
}

fn plant_managed(
    commands: &mut Commands,
    assets: &FieldAssets,
    trees: &canopy::Catalog,
    plant: &ParkPlant,
    coord: ChunkCoord,
    parent: Entity,
    lod: Lod,
) {
    if plant.kind.is_tree() {
        trees.plant_managed(commands, plant, coord, parent, lod);
        return;
    }
    let (kind, count) = match plant.kind {
        ParkPlantKind::Shrub => (PlantKind::Fern, if lod == Lod::Near { 5 } else { 3 }),
        ParkPlantKind::Flowers if lod != Lod::Far => (PlantKind::Wildflower, 3),
        ParkPlantKind::GroundCover if lod == Lod::Near => (PlantKind::Fern, 2),
        _ => return,
    };

    let center = ground(plant.at) - ground(coord.origin());
    let radius = 0.1 * f32::from(plant.radius_dm);
    let height = 0.1 * f32::from(plant.height_dm);
    let yaw = f32::from(plant.yaw) * TAU / 256.;
    for i in 0..count {
        let angle = yaw + TAU * i as f32 / count as f32;
        let jitter = f32::from(plant.variant.rotate_left(i) % 31) / 30.0;
        let offset = Vec3::new(angle.cos(), 0.0, angle.sin()) * (0.37 * radius);
        let scale = Vec3::new(
            1.20 * radius,
            height * (0.67 + jitter * 0.30),
            1.20 * radius,
        );
        commands.spawn((
            Mesh3d(assets.plants[plant_index(kind)].clone()),
            MeshMaterial3d(assets.botanical.clone()),
            Transform::from_translation(center + offset + 0.003 * Vec3::Y)
                .with_rotation(Quat::from_rotation_y(angle))
                .with_scale(scale),
            ChildOf(parent),
            NotShadowCaster,
        ));
    }
}

fn flowering_clump(
    commands: &mut Commands,
    assets: &FieldAssets,
    plant: &ParkPlant,
    coord: ChunkCoord,
    parent: Entity,
    raised_bed: bool,
) {
    // The full-detail kit slot accepts a ground-anchored scene no taller than
    // one metre and with all vertices within half a metre of the pivot.
    let scale = (0.2 * f32::from(plant.radius_dm)).min(0.1 * f32::from(plant.height_dm));
    let base = ground(plant.at) - ground(coord.origin())
        + Vec3::Y * if raised_bed { 0.018 } else { 0.003 };
    let transform = Transform::from_translation(base)
        .with_rotation(Quat::from_rotation_y(f32::from(plant.yaw) * TAU / 256.0))
        .with_scale(Vec3::splat(scale));
    commands.spawn((
        WorldAssetRoot(assets.civic_flowers.clone()),
        transform,
        ChildOf(parent),
    ));
}

/// Season-aware linear base tint applied to both `botanical` understory and `highstreet_cover`
/// grass blades so Lab `b*` stays under `24.0` in summer and winter renders dormant frost-sage.
pub(crate) fn seasonal_foliage_base_color(season: sandbox_world::Season) -> Color {
    match season {
        sandbox_world::Season::Spring => Color::linear_rgb(0.88, 0.94, 0.94),
        sandbox_world::Season::Summer => Color::linear_rgb(0.88, 0.93, 0.94),
        sandbox_world::Season::Autumn => Color::linear_rgb(0.92, 0.86, 0.82),
        sandbox_world::Season::Winter => Color::linear_rgb(0.84, 0.85, 0.88),
    }
}

/// Lift crushed dark linear roots (preventing dawn ink-blots), balance blue relative to green/red
/// (preventing Lab `b* > 24` neon yellow-green cast), tilt normals skyward, and apply winter/autumn
/// seasonal desaturation to baked `habitat_cover` / `highstreet_cover` meshes.
pub(crate) fn polish_grass_cover_mesh(mesh: &mut Mesh, season: sandbox_world::Season) {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for rgba in colors.iter_mut() {
            let mut r = rgba[0].max(0.0);
            let mut g = rgba[1].max(0.0);
            let mut b = rgba[2].max(0.0);
            // Lift dark linear grass roots (`0.03..0.05` -> `>= 0.12`) so 07:16 dawn tufts never
            // collapse into pitch-black ink-blots.
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            if luma < 0.125 {
                let lift = if luma > 1e-4 {
                    (0.125 / luma).min(3.0)
                } else {
                    1.0
                };
                r = (r * lift).max(0.09);
                g = (g * lift).max(0.12);
                b = (b * lift).max(0.08);
            }
            // Keep blue channel balanced so warm directional sunlight never pushes CIE Lab `b* > 24`.
            b = b.max(g * 0.56).max(r * 0.62);
            match season {
                sandbox_world::Season::Winter => {
                    let y = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.12, 0.34);
                    // Cool frost-sage / dormant oat winter palette (low chroma, Lab b* ~ 1..5).
                    r = r * 0.25 + (y * 0.96) * 0.75;
                    g = g * 0.25 + (y * 1.02) * 0.75;
                    b = b * 0.25 + (y * 0.99) * 0.75;
                }
                sandbox_world::Season::Autumn => {
                    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = r * 0.65 + (y * 1.15) * 0.35;
                    g = g * 0.65 + (y * 0.96) * 0.35;
                    b = b * 0.65 + (y * 0.66) * 0.35;
                }
                _ => {}
            }
            rgba[0] = r;
            rgba[1] = g;
            rgba[2] = b;
        }
    }
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for n in normals.iter_mut() {
            let v = Vec3::from_array(*n);
            *n = (v * 0.30 + Vec3::Y * 0.70).normalize_or(Vec3::Y).to_array();
        }
    }
}

fn sway(
    expedition: Res<Expedition>,
    assets: Res<FieldAssets>,
    mut wind_materials: ResMut<Assets<GrassWindMaterial>>,
    mut stems: Query<(&Stem, &mut Transform)>,
) {
    let t = clock(&expedition);
    let seasonal_tint = seasonal_foliage_base_color(expedition.world.season());
    for handle in [&assets.botanical, &assets.highstreet_cover] {
        if let Some(mut mat) = wind_materials.get_mut(handle) {
            let prev = mat.extension.wind_params.x;
            mat.extension.wind_params.w = if prev == 0.0 && t > 1.0 { t } else { prev };
            mat.extension.wind_params.x = t;
            if mat.base.base_color != seasonal_tint {
                mat.base.base_color = seasonal_tint;
            }
        }
    }
    for (stem, mut pose) in &mut stems {
        pose.rotation = stem.rotation(t);
    }
}

fn clock(expedition: &Expedition) -> f32 {
    (expedition.world.inhabitant_tick() % 4096) as f32 * 0.65
        + expedition.world.tick_fraction() * 0.65
}

struct GroundView {
    parent: Entity,
    habitat: Option<EcologyChunk>,
    lower_cover: Option<HabitatCover>,
}
struct AnimalView {
    body: Entity,
    wake: Option<Entity>,
}
#[derive(Resource, Default)]
struct OutdoorScene {
    source: Option<(u64, u32)>,
    ground: BTreeMap<ChunkCoord, GroundView>,
    animals: BTreeMap<u64, AnimalView>,
}

#[derive(SystemParam)]
struct OutdoorCommands<'w, 's> {
    commands: Commands<'w, 's>,
    observer: Option<ResMut<'w, Observation>>,
    streaming: Option<ResMut<'w, crate::streaming::StreamingState>>,
}

fn sync(
    OutdoorCommands {
        mut commands,
        mut observer,
        mut streaming,
    }: OutdoorCommands,
    expedition: Res<Expedition>,
    assets: Res<FieldAssets>,
    view_assets: Res<ViewAssets>,
    mut scene: ResMut<OutdoorScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut transforms: Query<&mut Transform, With<OutdoorAnimal>>,
) {
    let world = &expedition.world;
    let source = (world.seed(), world.generation_version());
    let trees = assets.trees.catalog(world.generation_version());
    let batched_understory = world.generation_version() >= DISTRICT_CANOPY_REGION_GENERATOR_VERSION;
    if scene.source != Some(source) {
        scene.ground.clear();
        scene.source = Some(source);
    }
    scene
        .ground
        .retain(|coord, _| expedition.views.contains_key(coord));
    let profiling = observer.as_ref().is_some_and(|obs| obs.profiling());
    for (&coord, view) in &expedition.views {
        if scene
            .ground
            .get(&coord)
            .is_some_and(|entry| entry.parent == view.entity)
        {
            continue;
        }
        let mut prebuilt = streaming
            .as_deref_mut()
            .and_then(|s| s.take_outdoor(coord, view.lod, expedition.view_restore_epoch));
        if view.lod != Lod::Far
            && prebuilt.is_none()
            && let Some(s) = streaming.as_deref_mut()
            && s.async_world().is_some()
            && !s.is_chunk_edited(coord)
            && (s.has_outdoor_in_flight(coord, view.lod, expedition.view_restore_epoch)
                || s.try_spawn_outdoor_mesh_task(
                    world,
                    s.async_world().cloned().as_ref(),
                    false,
                    coord,
                    view.lod,
                    view_assets.kit.fixture_tier,
                )
                || s.inflight_mesh_len() > 0)
        {
            continue;
        }
        let started = profiling.then(Instant::now);
        let parks: Vec<_> = if world.generation_version() >= MANAGED_PARK_REGION_GENERATOR_VERSION {
            world
                .settlement_tracts_in_chunk(coord)
                .into_iter()
                .filter_map(|site| site.park.as_ref())
                .chain(
                    world
                        .urban_districts_in_chunk(coord)
                        .into_iter()
                        .flat_map(worldgen::regional::UrbanDistrict::parks),
                )
                .collect()
        } else {
            Vec::new()
        };
        let chunk_origin = coord.origin();
        let ng_mask_bits = super::chunk::non_grid_mask_bitset_padded(world, coord, 1.65, 0.85);
        let is_non_grid_blocked = |point: Point| {
            ng_mask_bits
                .as_ref()
                .is_some_and(|bits| super::chunk::chunk_bitset_contains(bits, chunk_origin, point))
        };
        let fitted_parks = world.generation_version() >= PARK_PLANTING_FIT_REGION_GENERATOR_VERSION;
        for (park, plant) in parks
            .iter()
            .flat_map(|&park| park.plants().map(move |plant| (park, plant)))
            .filter(|(_, plant)| plant.at.chunk() == coord)
        {
            if is_non_grid_blocked(plant.at) {
                continue;
            }
            if park.compact_birch().is_some_and(|tree| tree.at == plant.at) {
                assets.trees.plant_compact_birch(
                    &mut commands,
                    plant,
                    coord,
                    view.entity,
                    view.lod,
                );
                continue;
            }
            if fitted_parks && plant.kind == ParkPlantKind::Shrub {
                // The tract's chunk batch draws the same signed placement.
                continue;
            }
            if fitted_parks
                && view.lod == Lod::Near
                && plant.kind == ParkPlantKind::Flowers
                && plant.height_dm == 4
                && visual_sample(world.seed(), plant.at).is_multiple_of(3)
            {
                flowering_clump(&mut commands, &assets, plant, coord, view.entity, false);
            } else {
                plant_managed(
                    &mut commands,
                    &assets,
                    trees,
                    plant,
                    coord,
                    view.entity,
                    view.lod,
                );
            }
        }
        if let WorldSource::Region(region) = world.worldgen() {
            let corner_commons = corner_commons::ChunkCorners::new(world, coord);
            for plant in corner_commons
                .trees()
                .filter(|plant| plant.at.chunk() == coord)
            {
                if is_non_grid_blocked(plant.at) {
                    continue;
                }
                trees.plant_managed(&mut commands, &plant, coord, view.entity, view.lod);
            }
            for plant in region.civic_plants_in_chunk(coord) {
                if is_non_grid_blocked(plant.at) {
                    continue;
                }
                if world.generation_version() >= CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION
                    && plant.kind == ParkPlantKind::Flowers
                    && view.lod == Lod::Near
                {
                    let raised_bed = world.civic_site_at(plant.at).is_some_and(|site| {
                        site.tile(plant.at) == Some(worldgen::CivicTile::Planting)
                    });
                    flowering_clump(
                        &mut commands,
                        &assets,
                        plant,
                        coord,
                        view.entity,
                        raised_bed,
                    );
                } else if plant.kind != ParkPlantKind::Shrub {
                    plant_managed(
                        &mut commands,
                        &assets,
                        trees,
                        plant,
                        coord,
                        view.entity,
                        view.lod,
                    );
                }
            }
        }
        let (verges, new_canopy) = match world.worldgen() {
            WorldSource::Region(region) => (
                region.urban_verge_plants_in_chunk(coord),
                if batched_understory {
                    region.public_canopy_in_chunk(coord)
                } else {
                    &[]
                },
            ),
            _ => (&[][..], &[][..]),
        };
        let mut collars = Batch::default();
        for plant in new_canopy {
            if is_non_grid_blocked(plant.at)
                || super::chunk::point_inside_rv_pad_world(world, plant.at)
            {
                continue;
            }
            if view.lod == Lod::Near {
                tree_collar(&mut collars, plant, coord.origin());
            }
            if plant.kind == ParkPlantKind::Elm {
                assets
                    .trees
                    .plant_street_elm(&mut commands, plant, coord, view.entity, view.lod);
            } else {
                trees.plant_managed(&mut commands, plant, coord, view.entity, view.lod);
            }
        }
        if let WorldSource::Region(region) = world.worldgen()
            && region.features().non_grid_towns
            && view.lod != Lod::Far
        {
            spawn_non_grid_urban_canopy(
                &mut commands,
                region,
                coord,
                view.entity,
                view.lod,
                &assets.trees,
                trees,
                &assets.civic_flowers,
            );
        }
        if !collars.positions.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(collars.into_mesh())),
                MeshMaterial3d(view_assets.material.clone()),
                Transform::IDENTITY,
                ChildOf(view.entity),
                NotShadowCaster,
            ));
        }
        let prebuilt_gardens = prebuilt
            .as_mut()
            .map(|p| std::mem::take(&mut p.front_garden_cells));
        let in_front_garden = |point| {
            if is_non_grid_blocked(point) || super::chunk::point_inside_rv_pad_world(world, point) {
                return true;
            }
            if let Some(gardens) = prebuilt_gardens.as_ref() {
                return gardens.contains(&point);
            }
            matches!(world.worldgen(), WorldSource::Region(region)
                if tile_is_paved_hardscape(region, point))
        };
        let mut shrubs = Batch::default();
        let origin = ground(coord.origin());
        for plant in verges
            .iter()
            .filter(|plant| !in_front_garden(plant.at) && !is_non_grid_blocked(plant.at))
        {
            match plant.kind {
                ParkPlantKind::Shrub => {
                    let foliage = match world.season() {
                        sandbox_world::Season::Winter => {
                            [[0.40, 0.43, 0.41], [0.43, 0.46, 0.43], [0.42, 0.43, 0.42]]
                        }
                        sandbox_world::Season::Autumn => {
                            [[0.44, 0.40, 0.29], [0.48, 0.42, 0.30], [0.46, 0.38, 0.29]]
                        }
                        _ => [[0.32, 0.45, 0.31], [0.35, 0.49, 0.34], [0.36, 0.45, 0.33]],
                    }[usize::from(plant.variant % 3)];
                    tract::park_shrub(
                        &mut shrubs,
                        ground(plant.at) - origin,
                        plant,
                        color(foliage, 1.),
                        view.lod,
                        visual_sample(world.seed(), plant.at),
                    );
                }
                ParkPlantKind::Flowers
                    if view.lod == Lod::Near && plant.variant.is_multiple_of(2) =>
                {
                    flowering_clump(&mut commands, &assets, plant, coord, view.entity, false);
                }
                _ => plant_managed(
                    &mut commands,
                    &assets,
                    trees,
                    plant,
                    coord,
                    view.entity,
                    view.lod,
                ),
            }
        }
        if !shrubs.positions.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(shrubs.into_mesh())),
                MeshMaterial3d(view_assets.material.clone()),
                Transform::IDENTITY,
                ChildOf(view.entity),
            ));
        }
        let relief = match world.worldgen() {
            WorldSource::Region(region) => region.terrain_surface(coord),
            WorldSource::Expedition(_) => None,
        };
        // Owned roots stay within the chunk, so every plant can reuse the
        // same immutable heightfield instead of querying the terrain cache.
        let terrain_height = |x, z| {
            relief
                .as_ref()
                .map_or(0.0, |surface| super::terrain_surface_y(surface, x, z))
        };
        let mut previous = scene.ground.remove(&coord);
        let lower_cover = if let Some(cover) = prebuilt.as_ref().and_then(|p| p.lower_cover.clone())
        {
            Some(cover)
        } else {
            (world.generation_version() >= HABITAT_COVER_REGION_GENERATOR_VERSION).then(|| {
                previous
                    .as_mut()
                    .and_then(|entry| entry.lower_cover.take())
                    .unwrap_or_else(|| world.habitat_cover_in_chunk(coord))
            })
        };
        let lower_cover_mesh = prebuilt
            .as_ref()
            .and_then(|p| p.lower_cover_mesh.clone())
            .or_else(|| {
                lower_cover.as_ref().and_then(|cover| {
                    habitat_cover::mesh(
                        cover,
                        coord,
                        view.lod,
                        view_assets.kit.fixture_tier,
                        world.generation_version(),
                        in_front_garden,
                        terrain_height,
                    )
                })
            });
        if let Some(mut mesh) = lower_cover_mesh {
            polish_grass_cover_mesh(&mut mesh, world.season());
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.highstreet_cover.clone()),
                Transform::IDENTITY,
                ChildOf(view.entity),
                NotShadowCaster,
            ));
        }
        let mut cover_fallback = None;
        let prebuilt_habitat = prebuilt.as_mut().and_then(|p| p.habitat.take());
        let cover = prebuilt
            .as_ref()
            .and_then(|p| p.highstreet_cover.as_ref())
            .or_else(|| {
                if view.lod != Lod::Far
                    && let WorldSource::Region(region) = world.worldgen()
                {
                    cover_fallback = Some(region.highstreet_cover_in_chunk(coord));
                    cover_fallback.as_ref()
                } else {
                    None
                }
            });
        let highstreet_mesh = prebuilt
            .as_ref()
            .and_then(|p| p.highstreet_cover_mesh.clone())
            .or_else(|| {
                cover.and_then(|cover| {
                    highstreet_cover::mesh(
                        cover,
                        coord,
                        view_assets.kit.fixture_tier,
                        in_front_garden,
                    )
                })
            });
        if let Some(mut mesh) = highstreet_mesh {
            polish_grass_cover_mesh(&mut mesh, world.season());
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(assets.highstreet_cover.clone()),
                Transform::IDENTITY,
                ChildOf(view.entity),
                NotShadowCaster,
            ));
        }
        if let Some(carpet) = meadow_carpet_mesh(world, coord, view.lod, terrain_height) {
            commands.spawn((
                Mesh3d(meshes.add(carpet)),
                MeshMaterial3d(assets.highstreet_cover.clone()),
                Transform::IDENTITY,
                ChildOf(view.entity),
                NotShadowCaster,
            ));
        }
        let hits_kept_building = |pt: Point| -> bool {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let q = Point::new(pt.x + dx, pt.y + dz);
                    if world.worldgen().building_id_at(q).is_some()
                        || world.tile(q).terrain == worldgen::Terrain::Floor
                    {
                        return true;
                    }
                }
            }
            false
        };
        let habitat = if view.lod == Lod::Far {
            if view_assets.uses_native_canopy() {
                let chunk_origin = coord.origin();
                let stems: Vec<_> = world
                    .canopy_in_chunk(coord)
                    .into_iter()
                    .filter(|stem| {
                        let pose = super::canopy::placement(stem, coord);
                        let pt = Point::new(
                            chunk_origin.x + pose.translation.x.round() as i32,
                            chunk_origin.y + pose.translation.z.round() as i32,
                        );
                        !is_non_grid_blocked(pt)
                            && !hits_kept_building(pt)
                            && !super::chunk::point_inside_rv_pad_world(world, pt)
                    })
                    .collect();
                assets.trees.plant_natural(
                    &mut commands,
                    world,
                    &stems,
                    (coord, view.entity),
                    view.lod,
                    terrain_height,
                    |pt| {
                        is_non_grid_blocked(pt)
                            || hits_kept_building(pt)
                            || super::chunk::point_inside_rv_pad_world(world, pt)
                    },
                );
            }
            None
        } else {
            // Door edits can replace a chunk entity. Reattach its existing
            // immutable habitat when the full-detail chunk is still in range.
            let habitat = previous
                .and_then(|entry| entry.habitat)
                .or(prebuilt_habitat)
                .unwrap_or_else(|| world.ecology_chunk(coord));
            plant_chunk(
                (&mut commands, &mut meshes),
                &assets,
                &habitat,
                |point| {
                    is_non_grid_blocked(point)
                        || in_front_garden(point)
                        || cover.is_some_and(|cover| cover.manages(point))
                        || verges
                            .binary_search_by_key(&point, |plant| plant.at)
                            .is_ok()
                        || new_canopy.iter().any(|plant| plant.at == point)
                        || parks.iter().any(|park| park.tile(point).is_some())
                        || (world.generation_version() >= CIVIC_PLANTING_REGION_GENERATOR_VERSION
                            && world.civic_site_at(point).is_some())
                },
                (coord, view.entity),
                (view.lod, batched_understory),
                terrain_height,
            );
            if view_assets.uses_native_canopy() {
                let chunk_origin = coord.origin();
                let filtered: Vec<_> = habitat
                    .canopy
                    .iter()
                    .filter(|stem| {
                        let pose = super::canopy::placement(stem, coord);
                        let pt = Point::new(
                            chunk_origin.x + pose.translation.x.round() as i32,
                            chunk_origin.y + pose.translation.z.round() as i32,
                        );
                        !is_non_grid_blocked(pt)
                            && !hits_kept_building(pt)
                            && !super::chunk::point_inside_rv_pad_world(world, pt)
                    })
                    .copied()
                    .collect();
                assets.trees.plant_natural(
                    &mut commands,
                    world,
                    &filtered,
                    (coord, view.entity),
                    view.lod,
                    terrain_height,
                    |pt| {
                        is_non_grid_blocked(pt)
                            || hits_kept_building(pt)
                            || super::chunk::point_inside_rv_pad_world(world, pt)
                    },
                );
            }
            Some(habitat)
        };
        scene.ground.insert(
            coord,
            GroundView {
                parent: view.entity,
                habitat,
                lower_cover,
            },
        );
        if let Some(started) = started
            && let Some(observer) = observer.as_deref_mut()
        {
            observer.record_outdoor_work(started);
        }
    }
    let tick = world.inhabitant_tick();
    let phase = world.tick_fraction();
    let time = clock(&expedition);
    let above_station = !super::subway::below_street(world);
    let animals = scene
        .ground
        .values()
        .filter(|_| above_station)
        .filter_map(|entry| entry.habitat.as_ref())
        .flat_map(|h| h.animals(tick))
        .collect::<Vec<_>>();
    let mut present = BTreeSet::new();
    for animal in animals {
        present.insert(animal.id);
        let origin = expedition.render_origin;
        let (body, wake) = poses(animal, phase, time, origin, |x, z| {
            terrain_y(world, origin, x, z)
        });
        let view = scene
            .animals
            .entry(animal.id)
            .or_insert_with(|| AnimalView {
                body: commands
                    .spawn((
                        OutdoorAnimal,
                        Mesh3d(assets.fauna[&animal.species].clone()),
                        MeshMaterial3d(assets.coat.clone()),
                        body,
                    ))
                    .id(),
                wake: wake.map(|t| {
                    commands
                        .spawn((
                            OutdoorAnimal,
                            Mesh3d(assets.ripple.clone()),
                            MeshMaterial3d(assets.water.clone()),
                            t,
                            NotShadowCaster,
                        ))
                        .id()
                }),
            });
        if let Ok(mut t) = transforms.get_mut(view.body) {
            *t = body;
        }
        if let (Some(id), Some(wake)) = (view.wake, wake)
            && let Ok(mut t) = transforms.get_mut(id)
        {
            *t = wake;
        }
    }
    scene.animals.retain(|id, view| {
        if present.contains(id) {
            return true;
        }
        commands.entity(view.body).try_despawn();
        if let Some(wake) = view.wake {
            commands.entity(wake).try_despawn();
        }
        false
    });
}

fn poses(
    p: AnimalPose,
    fraction: f32,
    time: f32,
    origin: Point,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> (Transform, Option<Transform>) {
    let travel = (f32::from(p.phase) + fraction) / f32::from(p.step_ticks);
    let moving = p.at != p.next;
    let yaw = -FRAC_PI_2 * f32::from(p.facing);
    let mut base = (ground(p.at) - ground(origin)).lerp(ground(p.next) - ground(origin), travel);
    if p.species != Species::Mallard {
        base.y = terrain_height(base.x, base.z);
    }
    let wave = (travel * PI).sin();
    let idle = time * 1.9 + (p.id % 97) as f32;
    let (lift, pitch) = match (p.species, moving) {
        (Species::Hare, true) => (wave * 0.21, (travel * TAU).sin() * 0.18),
        (Species::Grouse, true) => (
            (travel * TAU).sin().abs() * 0.039,
            (travel * TAU).cos() * 0.062,
        ),
        (Species::Grouse, false) => (0., 0.14 * idle.sin().max(0.).powi(5)),
        (Species::Mallard, _) => (0.012 + 0.01 * idle.sin(), 0.022 * idle.cos()),
        _ => (0.005 * idle.sin(), 0.023 * idle.cos()),
    };
    let body = Transform::from_translation(base + Vec3::Y * lift)
        .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch));
    let wake = (p.species == Species::Mallard).then(|| {
        let pulse = 0.88 + 0.12 * idle.sin();
        Transform::from_translation(base + Vec3::Y * 0.018)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::new(pulse, 1., if moving { 1.14 } else { 0.70 }))
    });
    (body, wake)
}

/// `v11b` (Velora Axioms `P1`/`P2`): spawn GPU-instanced full-scale deciduous street elms,
/// compact birches, and managed shade oaks along non-grid boulevards, inside open courtyard
/// central parks (strictly avoiding gravel cross-paths, fountains, roads & buildings), and inside
/// sheltered `PerimeterL` / `PerimeterU` private garden nooks.
fn spawn_non_grid_urban_canopy(
    commands: &mut Commands,
    region: &worldgen::regional::RegionalWorld,
    coord: ChunkCoord,
    parent: Entity,
    lod: Lod,
    tree_assets: &canopy::TreeAssets,
    catalog: &canopy::Catalog,
    civic_flowers: &Handle<WorldAsset>,
) {
    use worldgen::regional::{NonGridTypology, ParcelUse, ParkPlant, ParkPlantKind, RoadTier};

    let edges = region.non_grid_road_edges_in_chunk(coord);
    let mut nearby_buildings = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            nearby_buildings.extend(
                region.non_grid_buildings_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy)),
            );
        }
    }
    let origin = coord.origin();
    let cmin_x = origin.x - 40;
    let cmax_x = origin.x + worldgen::CHUNK_SIZE + 40;
    let cmin_z = origin.y - 40;
    let cmax_z = origin.y + worldgen::CHUNK_SIZE + 40;
    let f = region.features();
    let mut nearby_sites: Vec<(f64, f64, f64, f64)> = Vec::new();
    let push_site = |out: &mut Vec<(f64, f64, f64, f64)>, min: Point, max: Point| {
        if max.x >= cmin_x && min.x <= cmax_x && max.y >= cmin_z && min.y <= cmax_z {
            out.push((
                f64::from(min.x),
                f64::from(min.y),
                f64::from(max.x),
                f64::from(max.y),
            ));
        }
    };
    if f.urban_planning_v1 {
        for s in region.third_places() {
            push_site(&mut nearby_sites, s.min, s.max);
        }
    }
    if f.modular_variants_v1 {
        for s in region.modular_variants() {
            push_site(&mut nearby_sites, s.min, s.max);
        }
    }
    if f.nts_micro {
        for u in region.nts_micro_units() {
            push_site(&mut nearby_sites, u.min, u.max);
        }
    }
    let hits_site = |wx: f64, wz: f64, pad: f64| {
        nearby_sites.iter().any(|&(x0, z0, x1, z1)| {
            wx >= x0 - pad && wx <= x1 + pad && wz >= z0 - pad && wz <= z1 + pad
        })
    };
    let hits_bldg = |wx: f64, wz: f64, pad: f64| {
        hits_site(wx, wz, pad)
            || nearby_buildings
                .iter()
                .any(|b| b.contains_padded(wx, wz, pad))
    };
    let mut road_segs: Vec<(usize, [f64; 2], [f64; 2], f64)> = Vec::new();
    for (ei, edge) in edges.iter().enumerate() {
        let ehw = f64::from(edge.tier.half_width_m());
        for seg in edge.points.windows(2) {
            road_segs.push((ei, seg[0], seg[1], ehw));
        }
    }
    let seg_dist_lt = |a: [f64; 2], b: [f64; 2], wx: f64, wz: f64, lim: f64| {
        let vx = b[0] - a[0];
        let vz = b[1] - a[1];
        let l2 = vx * vx + vz * vz;
        let t = if l2 > 1e-6 {
            (((wx - a[0]) * vx + (wz - a[1]) * vz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let px = a[0] + vx * t;
        let pz = a[1] + vz * t;
        (wx - px) * (wx - px) + (wz - pz) * (wz - pz) < lim * lim
    };
    let inside_other_road = |self_edge: usize, wx: f64, wz: f64, pad: f64| {
        road_segs
            .iter()
            .any(|&(ei, a, b, ehw)| ei != self_edge && seg_dist_lt(a, b, wx, wz, ehw + pad))
    };
    let hits_any_road = |wx: f64, wz: f64, pad: f64| {
        road_segs
            .iter()
            .any(|&(_, a, b, ehw)| seg_dist_lt(a, b, wx, wz, ehw + pad))
    };
    let mut planted_pts: Vec<Point> = Vec::new();
    let mut flower_poses: Vec<Transform> = Vec::new();
    let mut try_plant = |wx: f64, wz: f64, hash: usize, is_elm: bool, compact: bool| {
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        if pt.chunk() != coord {
            return;
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                if region
                    .building_id_at(Point::new(pt.x + dx, pt.y + dz))
                    .is_some()
                {
                    return;
                }
            }
        }
        let min_sep = if compact { 3 } else { 5 };
        if planted_pts
            .iter()
            .any(|p| (p.x - pt.x).abs() < min_sep && (p.y - pt.y).abs() < min_sep)
        {
            return;
        }
        planted_pts.push(pt);
        let (kind, radius_dm, height_dm) = if is_elm {
            (
                ParkPlantKind::Elm,
                22 + (hash % 9) as u8,
                64 + ((hash >> 3) % 21) as u8,
            )
        } else if compact {
            (
                ParkPlantKind::Birch,
                22 + (hash % 9) as u8,
                56 + ((hash >> 3) % 18) as u8,
            )
        } else {
            let k = match hash % 3 {
                0 => ParkPlantKind::Elm,
                1 => ParkPlantKind::Oak,
                _ => ParkPlantKind::Birch,
            };
            (k, 34 + (hash % 15) as u8, 78 + ((hash >> 3) % 34) as u8)
        };
        let plant = ParkPlant {
            at: pt,
            kind,
            variant: (hash % 8) as u8,
            yaw: ((hash.wrapping_mul(53)) & 0xff) as u8,
            radius_dm,
            height_dm,
        };
        if compact {
            tree_assets.plant_compact_birch(commands, &plant, coord, parent, lod);
        } else if plant.kind == ParkPlantKind::Elm {
            tree_assets.plant_street_elm(commands, &plant, coord, parent, lod);
        } else {
            catalog.plant_managed(commands, &plant, coord, parent, lod);
        }
    };

    // 1. Rhythmic curbside avenue street elms aligned with `chunk.rs` dark tree-pit grates.
    for (ei, edge) in edges.iter().enumerate() {
        if edge.tier == RoadTier::Alley {
            continue;
        }
        let hw = f64::from(edge.tier.half_width_m());
        let stride = if edge.tier == RoadTier::Local {
            18.0_f64
        } else {
            15.0
        };
        for seg in edge.points.windows(2) {
            let dx = seg[1][0] - seg[0][0];
            let dz = seg[1][1] - seg[0][1];
            let len = dx.hypot(dz);
            if len < 10.0 {
                continue;
            }
            let tx = dx / len;
            let tz = dz / len;
            let nx = tz;
            let nz = -tx;
            let mut ts = 7.5_f64;
            let mut step_i = 0usize;
            while ts < len - 6.5 {
                let bx = seg[0][0] + tx * ts;
                let bz = seg[0][1] + tz * ts;
                for (si, side) in [-1.0_f64, 1.0].into_iter().enumerate() {
                    let wx = bx + nx * side * (hw + 0.68);
                    let wz = bz + nz * side * (hw + 0.68);
                    if !inside_other_road(ei, wx, wz, 4.6)
                        && !hits_bldg(wx, wz, 0.92)
                        && !hits_site(wx, wz, 2.4)
                    {
                        try_plant(wx, wz, edge.id * 31 + step_i * 7 + si, true, false);
                    }
                }
                ts += stride;
                step_i += 1;
            }
        }
    }

    // 2. Lush broad-leaf elm/oak/birch park groves placed cleanly inside the 4 vegetated quadrants
    // framing each open interior courtyard park's gravel cross-paths (Velora Ep. 9 P1/P2).
    for parcel in region.non_grid_parcels_in_chunk(coord) {
        let hw = parcel.obb.half_extents[0];
        let hd = parcel.obb.half_extents[1];
        if hw < 4.4 || hd < 4.4 {
            continue;
        }
        let ca = parcel.obb.angle_rad.cos();
        let sa = parcel.obb.angle_rad.sin();
        let is_park = parcel.use_kind == ParcelUse::PocketPark;
        let quads: &[(f64, f64)] = if is_park {
            &[
                (-0.56, -0.54),
                (0.56, -0.52),
                (-0.54, 0.56),
                (0.54, 0.54),
                (-0.34, -0.68),
                (0.68, 0.30),
                (-0.68, 0.28),
                (0.32, 0.68),
            ]
        } else {
            &[
                (-0.55, -0.52),
                (0.54, -0.54),
                (-0.52, 0.55),
                (0.56, 0.52),
                (0.0, -0.66),
                (0.0, 0.66),
            ]
        };
        for (qi, &(fx, fz)) in quads.iter().enumerate() {
            let h = parcel.id.wrapping_mul(29) ^ qi.wrapping_mul(17);
            if !is_park && qi >= 4 && !h.is_multiple_of(2) {
                continue;
            }
            let jx = ((h % 11) as f64 / 10.0 - 0.5) * 1.6;
            let jz = (((h >> 4) % 11) as f64 / 10.0 - 0.5) * 1.6;
            let lx = hw * fx + jx;
            let lz = hd * fz + jz;
            // Stay clear of the 1.85 m cruciform gravel cross-paths on open courtyard parks.
            if lx.abs() < 2.2 || lz.abs() < 2.2 {
                continue;
            }
            let wx = parcel.obb.center[0] + lx * ca - lz * sa;
            let wz = parcel.obb.center[1] + lx * sa + lz * ca;
            if !hits_bldg(wx, wz, 2.85) && !hits_any_road(wx, wz, 2.85) {
                try_plant(wx, wz, h, false, false);
            }
        }
        // `v12b`: replace blocky courtyard cuboid shrubs with sculpted GLB flowering botanical clumps.
        for (fi, &(fx, fz)) in [
            (-0.30_f64, -0.28_f64),
            (0.30, 0.28),
            (-0.56, 0.50),
            (0.56, -0.50),
        ]
        .iter()
        .enumerate()
        {
            if !(parcel.id + fi).is_multiple_of(2) {
                continue;
            }
            let lx = hw * fx;
            let lz = hd * fz;
            if lx.abs() < 1.85 || lz.abs() < 1.85 {
                continue;
            }
            let wx = parcel.obb.center[0] + lx * ca - lz * sa;
            let wz = parcel.obb.center[1] + lx * sa + lz * ca;
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if pt.chunk() != coord || hits_bldg(wx, wz, 2.15) || hits_any_road(wx, wz, 2.35) {
                continue;
            }
            let h = parcel.id.wrapping_mul(43) ^ fi.wrapping_mul(23);
            let scale = 0.82 + ((h % 10) as f32) * 0.04;
            let yaw = ((h >> 4) & 0xff) as f32 * (std::f32::consts::TAU / 256.0);
            flower_poses.push(
                Transform::from_translation(Vec3::new(
                    (wx - f64::from(origin.x)) as f32,
                    0.032,
                    (wz - f64::from(origin.y)) as f32,
                ))
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(scale)),
            );
        }
    }

    // 3. Graceful compact silver birch inside sheltered `PerimeterL` & `PerimeterU` private courts.
    for b in region.non_grid_buildings_in_chunk(coord) {
        let (lx, lz) = match b.typology {
            NonGridTypology::PerimeterU if b.front_side == 3 && b.obb.half_extents[0] >= 5.8 => {
                (0.0, b.obb.half_extents[1] * 0.48)
            }
            NonGridTypology::PerimeterL if b.front_side == 3 && b.obb.half_extents[0] >= 4.8 => {
                let s = if (b.style_hash >> 17).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                (
                    s * b.obb.half_extents[0] * 0.46,
                    b.obb.half_extents[1] * 0.54,
                )
            }
            _ => continue,
        };
        let ca = b.obb.angle_rad.cos();
        let sa = b.obb.angle_rad.sin();
        let wx = b.obb.center[0] + lx * ca - lz * sa;
        let wz = b.obb.center[1] + lx * sa + lz * ca;
        if !hits_any_road(wx, wz, 2.0) && !hits_site(wx, wz, 2.2) {
            try_plant(wx, wz, (b.style_hash & 0xffff) as usize, false, true);
        }
    }
    for pose in flower_poses {
        commands.spawn((
            WorldAssetRoot(civic_flowers.clone()),
            pose,
            Visibility::Inherited,
            ChildOf(parent),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};

    #[test]
    fn grass_cover_polish_lifts_dawn_roots_bounds_yellow_drift_and_tints_winter() {
        let make_sample = || {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                bevy::asset::RenderAssetUsages::default(),
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.05, 0.25, 0.0]],
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_NORMAL,
                vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            );
            // Crushed dark root (dawn ink-blot) + neon yellow-green tip (`b` crushed).
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![
                    [0.025, 0.050, 0.014, 1.0],
                    [0.030, 0.055, 0.015, 1.0],
                    [0.340, 0.420, 0.070, 1.0],
                ],
            );
            mesh
        };

        let mut summer = make_sample();
        polish_grass_cover_mesh(&mut summer, sandbox_world::Season::Summer);
        let Some(VertexAttributeValues::Float32x4(sc)) = summer.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 vertex colors");
        };
        let root_luma = 0.2126 * sc[0][0] + 0.7152 * sc[0][1] + 0.0722 * sc[0][2];
        assert!(
            root_luma >= 0.12,
            "dawn root luma must be lifted >= 0.12, got {root_luma}"
        );
        assert!(
            sc[2][2] >= sc[2][1] * 0.55,
            "summer tip blue channel must stay balanced against yellow Lab b* drift"
        );
        let Some(VertexAttributeValues::Float32x3(sn)) = summer.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("expected Float32x3 normals");
        };
        assert!(
            sn[0][1] > 0.65,
            "grass normals must tilt skyward to prevent grazing silhouettes"
        );

        let mut winter = make_sample();
        polish_grass_cover_mesh(&mut winter, sandbox_world::Season::Winter);
        let Some(VertexAttributeValues::Float32x4(wc)) = winter.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 winter vertex colors");
        };
        let summer_chroma = (sc[2][1] - sc[2][2]).abs();
        let winter_chroma = (wc[2][1] - wc[2][2]).abs();
        assert!(
            winter_chroma < summer_chroma * 0.45,
            "winter grass must desaturate into frost-sage rather than bright summer green"
        );
    }
}
