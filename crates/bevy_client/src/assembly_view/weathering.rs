//! Deterministic clustered decals (`ClusteredDecal`) and procedural vertical vertex AO.

use super::{Lod, ground, quality::QualityTier, visual_sample};
use crate::Expedition;
use bevy::{
    camera::{primitives::Aabb, visibility::VisibilitySystems},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::ClusteredDecal,
    math::Vec3A,
    prelude::*,
};
use rustc_hash::FxHashMap;
use std::{
    collections::VecDeque,
    f32::consts::FRAC_PI_2,
    path::{Path, PathBuf},
};
use worldgen::{ChunkCoord, Point, Terrain};

/// Minimum vertical vertex AO multiplier at ground/floor contact (`y = 0.0`).
pub(crate) const VERTICAL_AO_MIN: f32 = 0.65;
/// Height over which vertical vertex AO recovers linearly from `0.65` to `1.0`.
pub(crate) const VERTICAL_AO_HEIGHT: f32 = 0.25;

/// Apply vertical contact AO (`0.65 -> 1.0` over `0..0.25 m` above `base_y`) directly to a `Batch`
/// before `into_mesh()`.
pub(in crate::assembly_view) fn bake_batch_vertical_ao(batch: &mut super::Batch, base_y: f32) {
    for (pos, color) in batch.positions.iter().zip(&mut batch.colors) {
        let t = ((pos[1] - base_y) / VERTICAL_AO_HEIGHT).clamp(0.0, 1.0);
        let ao = VERTICAL_AO_MIN + (1.0 - VERTICAL_AO_MIN) * t;
        color[0] *= ao;
        color[1] *= ao;
        color[2] *= ao;
    }
}

const DECAL_IDS: [&str; 20] = [
    "plinth-damp-01",
    "plinth-damp-02",
    "plinth-moss-01",
    "plinth-moss-02",
    "curb-gutter-dirt-01",
    "curb-gutter-dirt-02",
    "leaf-scatter-01",
    "leaf-scatter-02",
    "asphalt-tar-crack-01",
    "asphalt-tar-crack-02",
    "patched-tarmac-01",
    "patched-tarmac-02",
    "tire-skid-01",
    "tire-skid-02",
    "oil-drip-01",
    "oil-drip-02",
    "mud-track-01",
    "mud-track-02",
    "puddle-01",
    "crosswalk-wear-01",
];

#[derive(Clone)]
struct DecalSet {
    base_color: Handle<Image>,
    normal: Handle<Image>,
    arm: Handle<Image>,
}

#[derive(Resource)]
pub(crate) struct WeatheringDecalAssets {
    sets: FxHashMap<&'static str, DecalSet>,
}

impl WeatheringDecalAssets {
    fn load(server: &AssetServer) -> Self {
        let root = asset_root();
        let mut sets = FxHashMap::default();
        for id in DECAL_IDS {
            let rel_diffuse = format!("kits/decals/{id}-Diffuse.ktx2");
            let rel_normal = format!("kits/decals/{id}-nor_gl.ktx2");
            let rel_arm = format!("kits/decals/{id}-arm.ktx2");
            // Safe fallback when decal KTX2 files are not present on disk (e.g. headless tests).
            if !asset_file_exists(&root, &rel_diffuse) {
                continue;
            }
            let load_tex = |rel: String, is_srgb: bool| {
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
                    .load(rel)
            };
            let base_color = load_tex(rel_diffuse, true);
            let normal = load_tex(rel_normal, false);
            let arm = load_tex(rel_arm, false);
            sets.insert(
                id,
                DecalSet {
                    base_color,
                    normal,
                    arm,
                },
            );
        }
        Self { sets }
    }

    fn get(&self, id: &'static str) -> Option<&DecalSet> {
        self.sets.get(id)
    }
}

fn asset_root() -> PathBuf {
    std::env::var_os("BEVY_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets"))
}

pub(crate) fn asset_file_exists(root: &Path, rel: &str) -> bool {
    root.join(rel).is_file() || Path::new("../../assets").join(rel).is_file()
}

pub(crate) fn prefer_ktx2(ktx2_rel: &str, fallback_rel: &str) -> String {
    let root = asset_root();
    if asset_file_exists(&root, ktx2_rel) || !asset_file_exists(&root, fallback_rel) {
        ktx2_rel.to_owned()
    } else {
        fallback_rel.to_owned()
    }
}

#[derive(Clone)]
pub(crate) struct DecalSpec {
    pub id: &'static str,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub tag: u32,
}

#[derive(Resource, Default)]
struct ActiveDecalPool {
    by_chunk: FxHashMap<ChunkCoord, (Entity, Vec<Entity>)>,
    fifo: VecDeque<(ChunkCoord, Entity, Entity)>,
}

pub(crate) struct WeatheringPlugin;

impl Plugin for WeatheringPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveDecalPool>()
            .add_systems(Startup, init_decal_assets)
            .add_systems(
                PostUpdate,
                sync_chunk_decals
                    .before(bevy::transform::TransformSystems::Propagate)
                    .before(VisibilitySystems::CalculateBounds)
                    .run_if(resource_exists::<Expedition>),
            );
    }
}

fn init_decal_assets(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(WeatheringDecalAssets::load(&server));
}

/// Deterministic weathering decals for one chunk (projected via Bevy `ClusteredDecal`).
pub(crate) fn chunk_decal_specs(
    world: &sandbox_world::Sandbox,
    coord: ChunkCoord,
    lod: Lod,
) -> Vec<DecalSpec> {
    if lod == Lod::Far {
        return Vec::new();
    }
    let origin = coord.origin();
    let seed = world.seed();
    let mut specs = Vec::new();

    for dy in 0..worldgen::CHUNK_SIZE {
        for dx in 0..worldgen::CHUNK_SIZE {
            let point = Point::new(origin.x + dx, origin.y + dy);
            let tile = world.tile(point);
            let sample = visual_sample(seed ^ 0x88d4_5b3e, point);
            let local_x = (point.x - origin.x) as f32 + 0.5;
            let local_z = (point.y - origin.y) as f32 + 0.5;

            if tile.terrain == Terrain::Road {
                let jitter_x = ((sample & 0xff) as f32 / 255.0 - 0.5) * 0.45;
                let jitter_z = (((sample >> 8) & 0xff) as f32 / 255.0 - 0.5) * 0.45;
                let yaw = (((sample >> 16) & 0xff) as f32 / 255.0) * std::f32::consts::TAU;
                let mod_pick = (sample >> 24) % 100;
                let near_pavement =
                    [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .any(|(ox, oz)| {
                            world.tile(Point::new(point.x + ox, point.y + oz)).terrain
                                == Terrain::Pavement
                        });
                let near_unpaved =
                    [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .any(|(ox, oz)| {
                            matches!(
                                world.tile(Point::new(point.x + ox, point.y + oz)).terrain,
                                Terrain::Grass | Terrain::Forest
                            )
                        });
                let id = if near_pavement && mod_pick < 8 {
                    "crosswalk-wear-01"
                } else if near_unpaved && (mod_pick == 11 || mod_pick == 12) {
                    if sample & 1 == 0 {
                        "mud-track-01"
                    } else {
                        "mud-track-02"
                    }
                } else if mod_pick < 6 {
                    if sample & 1 == 0 {
                        "asphalt-tar-crack-01"
                    } else {
                        "asphalt-tar-crack-02"
                    }
                } else if mod_pick == 7 {
                    if sample & 2 == 0 {
                        "patched-tarmac-01"
                    } else {
                        "patched-tarmac-02"
                    }
                } else if mod_pick == 8 {
                    if sample & 4 == 0 {
                        "oil-drip-01"
                    } else {
                        "oil-drip-02"
                    }
                } else if mod_pick == 9 {
                    if sample & 8 == 0 {
                        "tire-skid-01"
                    } else {
                        "tire-skid-02"
                    }
                } else if mod_pick == 10 {
                    "puddle-01"
                } else {
                    continue;
                };
                specs.push(DecalSpec {
                    id,
                    translation: Vec3::new(local_x + jitter_x, 0.04, local_z + jitter_z),
                    // `-Z` projects downward `-Y` onto road surface.
                    rotation: Quat::from_rotation_y(yaw) * Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(1.8, 1.8, 0.35),
                    tag: (sample & 0xffff) as u32,
                });
            } else if tile.terrain == Terrain::Pavement {
                let bldg_dir = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .find(|&(ox, oz)| {
                        world
                            .worldgen()
                            .building_id_at(Point::new(point.x + ox, point.y + oz))
                            .is_some()
                    });
                let id = if bldg_dir.is_some() && (sample % 100) < 16 {
                    match (sample >> 4) % 4 {
                        0 => "plinth-damp-01",
                        1 => "plinth-damp-02",
                        2 => "plinth-moss-01",
                        _ => "plinth-moss-02",
                    }
                } else if (sample % 100) < 4 {
                    if (sample >> 4).is_multiple_of(2) {
                        "curb-gutter-dirt-01"
                    } else {
                        "curb-gutter-dirt-02"
                    }
                } else {
                    continue;
                };
                specs.push(DecalSpec {
                    id,
                    translation: Vec3::new(local_x, 0.09, local_z),
                    rotation: Quat::from_rotation_y(((sample >> 8) % 4) as f32 * FRAC_PI_2)
                        * Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(1.3, 1.3, 0.30),
                    tag: (sample & 0xffff) as u32,
                });
            } else if tile.terrain == Terrain::Grass
                && (sample % 100) < 12
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .any(|(ox, oz)| {
                        world
                            .worldgen()
                            .building_id_at(Point::new(point.x + ox, point.y + oz))
                            .is_some()
                    })
            {
                let id = if (sample >> 4).is_multiple_of(2) {
                    "plinth-moss-01"
                } else {
                    "plinth-moss-02"
                };
                specs.push(DecalSpec {
                    id,
                    translation: Vec3::new(local_x, 0.04, local_z),
                    rotation: Quat::from_rotation_y(((sample >> 8) % 4) as f32 * FRAC_PI_2)
                        * Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(1.4, 1.4, 0.32),
                    tag: (sample & 0xffff) as u32,
                });
            } else if tile.terrain == Terrain::Forest && (sample % 100) < 5 {
                let id = if (sample >> 4).is_multiple_of(2) {
                    "leaf-scatter-01"
                } else {
                    "leaf-scatter-02"
                };
                specs.push(DecalSpec {
                    id,
                    translation: Vec3::new(local_x, 0.05, local_z),
                    rotation: Quat::from_rotation_y((sample & 0xff) as f32 * 0.03)
                        * Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(1.6, 1.6, 0.35),
                    tag: (sample & 0xffff) as u32,
                });
            }
        }
    }
    specs
}

fn sync_chunk_decals(
    mut commands: Commands,
    expedition: Res<Expedition>,
    tier: Res<QualityTier>,
    assets: Option<Res<WeatheringDecalAssets>>,
    mut pool: ResMut<ActiveDecalPool>,
) {
    let Some(assets) = assets else {
        return;
    };
    let cap = tier.decal_cap();

    // Prune decals whose parent chunk view has been unloaded or rebuilt.
    // Because decals are spawned with `ChildOf(view.entity)`, Bevy has already
    // recursively despawned them when `stream_view` / `restore` despawned `view.entity`.
    let stale: Vec<ChunkCoord> = pool
        .by_chunk
        .iter()
        .filter_map(|(&coord, &(parent, _))| {
            let live_parent = expedition.views.get(&coord).map(|v| v.entity);
            (live_parent != Some(parent)).then_some(coord)
        })
        .collect();
    for coord in stale {
        if let Some((parent, _)) = pool.by_chunk.remove(&coord) {
            pool.fifo.retain(|&(c, p, _)| c != coord || p != parent);
        }
    }

    if assets.sets.is_empty() {
        return;
    }

    // Spawn decals for newly visible Near/Mid chunks within `cap`.
    let player_chunk = expedition.world.player().chunk();
    let mut missing: Vec<_> = expedition
        .views
        .iter()
        .filter(|(coord, view)| view.lod != Lod::Far && !pool.by_chunk.contains_key(coord))
        .map(|(&coord, view)| {
            let d = (coord.x - player_chunk.x).pow(2) + (coord.y - player_chunk.y).pow(2);
            (d, coord, view.lod, view.entity)
        })
        .collect();
    missing.sort_unstable_by_key(|item| (item.0, item.1));

    for (_, coord, lod, parent) in missing {
        let specs = chunk_decal_specs(&expedition.world, coord, lod);
        let mut spawned = Vec::new();
        for spec in specs {
            let Some(set) = assets.get(spec.id) else {
                continue;
            };
            while pool.fifo.len() >= cap {
                if let Some((evict_coord, evict_parent, evict_entity)) = pool.fifo.pop_front()
                    && expedition.views.get(&evict_coord).map(|v| v.entity) == Some(evict_parent)
                {
                    commands.entity(evict_entity).try_despawn();
                    if let Some((_, list)) = pool.by_chunk.get_mut(&evict_coord) {
                        list.retain(|&e| e != evict_entity);
                    }
                }
            }
            let _ = ground(coord.origin());
            let entity = commands
                .spawn((
                    ClusteredDecal {
                        base_color_texture: Some(set.base_color.clone()),
                        normal_map_texture: Some(set.normal.clone()),
                        metallic_roughness_texture: Some(set.arm.clone()),
                        emissive_texture: None,
                        tag: spec.tag,
                    },
                    // Pre-populate the unit-cube AABB so `add_light_probe_and_decal_aabbs`
                    // cannot race with FIFO decal eviction via non-fallible `insert(Aabb)`.
                    Aabb {
                        center: Vec3A::ZERO,
                        half_extents: Vec3A::splat(0.5),
                    },
                    Transform {
                        translation: spec.translation,
                        rotation: spec.rotation,
                        scale: spec.scale,
                    },
                    ChildOf(parent),
                ))
                .id();
            pool.fifo.push_back((coord, parent, entity));
            spawned.push(entity);
        }
        pool.by_chunk.insert(coord, (parent, spawned));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_ao_ramps_from_0_65_to_1_over_quarter_metre() {
        let mut batch = super::super::Batch::default();
        batch.face(
            [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(1.0, 0.5, 0.0),
                Vec3::new(0.0, 0.5, 0.0),
            ],
            [1.0; 4],
        );
        bake_batch_vertical_ao(&mut batch, 0.0);
        let mesh = batch.into_mesh();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected COLOR_0");
        };
        assert!((colors[0][0] - 0.65).abs() < 1e-4);
        assert!((colors[1][0] - 0.65).abs() < 1e-4);
        assert!((colors[2][0] - 1.0).abs() < 1e-4);
        assert!((colors[3][0] - 1.0).abs() < 1e-4);
    }
}
