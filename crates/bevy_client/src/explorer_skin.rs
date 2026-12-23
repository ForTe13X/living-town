//! Bind a replaceable glTF skin to the explorer's existing metre-scale joints.

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState},
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    ecs::{query::QueryData, system::SystemParam},
    gltf::{GltfAssetLabel, GltfLoaderSettings, GltfMaterial},
    mesh::{
        Indices, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    pbr::gltf::standard_material_from_gltf_material,
    prelude::*,
};
use rustc_hash::FxHashMap;
use worldgen::regional::{
    EXPLORER_OUTFIT_REGION_GENERATOR_VERSION, SKINNED_EXPLORER_REGION_GENERATOR_VERSION,
};

use super::{Expedition, Joint, RoutineProp, RoutinePropEase, active_routine_props_with_variant};
use sandbox_world::{agents::AgentId, routines::atomic::ClothingState};

/// Deterministic `0.22 s` cubic smoothstep scale-in duration (`Q-018` `0` pop-in).
pub const ROUTINE_PROP_EASE_DURATION_S: f32 = 0.22;
/// Minimum initial/terminal scale (`0.001`) eliminating 1-frame full-size routine-prop pop-in.
pub const ROUTINE_PROP_MIN_SCALE: f32 = 0.001;

/// Deterministic cubic smoothstep scale-in curve mapping `progress_01` (`[0.0, 1.0]`) onto `[0.001, 1.0]`.
#[inline]
pub fn routine_prop_cubic_smoothstep_scale(progress_01: f32) -> f32 {
    let u = progress_01.clamp(0.0, 1.0);
    let smooth = u * u * (3.0 - 2.0 * u);
    ROUTINE_PROP_MIN_SCALE + (1.0 - ROUTINE_PROP_MIN_SCALE) * smooth
}

pub(super) const JOINT_COUNT: usize = 12;
const BIND_PIVOTS: [[f32; 3]; JOINT_COUNT] = [
    [0., 0., 0.],
    [0., 1.264, 0.],
    [-0.204, 1.201, 0.],
    [-0.204, 0.954, 0.],
    [-0.095, 0.735, 0.],
    [-0.095, 0.390, 0.],
    [-0.095, 0.135, 0.],
    [0.204, 1.201, 0.],
    [0.204, 0.954, 0.],
    [0.095, 0.735, 0.],
    [0.095, 0.390, 0.],
    [0.095, 0.135, 0.],
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outfit {
    Original,
    Textured,
}

impl Outfit {
    fn at_version(version: u32) -> Self {
        if version >= EXPLORER_OUTFIT_REGION_GENERATOR_VERSION {
            Self::Textured
        } else {
            Self::Original
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::Original => "kits/models/explorer-skinned.glb",
            Self::Textured => "kits/models/explorer-skinned-v141.glb",
        }
    }

    fn geometry(self, server: &AssetServer) -> (Handle<Mesh>, Handle<SkinnedMeshInverseBindposes>) {
        let model = self.model();
        let mesh = server.load_builder().with_settings(coordinates).load(
            GltfAssetLabel::Primitive {
                mesh: 0,
                primitive: 0,
            }
            .from_asset(model),
        );
        let poses = server
            .load_builder()
            .with_settings(coordinates)
            .load(GltfAssetLabel::InverseBindMatrices(0).from_asset(model));
        (mesh, poses)
    }
}

fn coordinates(settings: &mut GltfLoaderSettings) {
    // The joint poses and bind transforms face +Z.
    settings.convert_coordinates = Some(Default::default());
}

#[derive(Component)]
pub(crate) struct ExplorerSkin {
    outfit: Outfit,
    matte: Handle<StandardMaterial>,
    cloth: Option<Handle<GltfMaterial>>,
    base_mesh: Option<Handle<Mesh>>,
    valid: Option<bool>,
    clothing_state: ClothingState,
    show_pack: bool,
    variants: FxHashMap<(ClothingState, bool), Handle<Mesh>>,
}

/// Minimum physically plausible linear RGB albedo floor for dark garments/boots (`#167` Q-019)
/// so ArchViz daylight and overcast frames never crush skinned trousers into `RGB(0,0,0)` tiles.
pub const MIN_DARK_GARMENT_ALBEDO_LINEAR: f32 = 0.045;
/// Slightly higher vertex-color floor on the denim/trouser UV chart so multiplying with the
/// fabric albedo texture and vertical AO never drops effective linear reflectance below `0.045`.
const MIN_DENIM_VERTEX_ALBEDO_LINEAR: f32 = 0.068;

#[inline]
pub(crate) fn lift_dark_garment_albedo(rgb: [f32; 3], floor: f32) -> [f32; 3] {
    let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    if luma >= floor && rgb[0] >= floor && rgb[1] >= floor && rgb[2] >= floor {
        return rgb;
    }
    let mut out = if luma < floor {
        if luma > 1e-4 {
            let scale = floor / luma;
            [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale]
        } else {
            // Pure-black fallback lifts to physically plausible dark charcoal-navy.
            [floor * 1.0, floor * 1.04, floor * 1.16]
        }
    } else {
        rgb
    };
    if luma < floor * 2.5 {
        out[0] = out[0].max(floor);
        out[1] = out[1].max(floor);
        out[2] = out[2].max(floor);
    }
    [
        out[0].clamp(0.0, 1.2),
        out[1].clamp(0.0, 1.2),
        out[2].clamp(0.0, 1.2),
    ]
}

/// Target linear RGB garment colors `(jacket, sleeve, denim)` blended via luminance
/// preservation onto garment UV charts only, so outfits are clearly distinct regardless
/// of the warm brown base parka while skin, hair, cap, and boots keep exact natural albedo.
fn garment_palette(state: ClothingState) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
    match state {
        ClothingState::Everyday => None,
        ClothingState::Sleepwear => {
            // Soft washed chambray cotton top & deep indigo loungewear pants
            Some(([0.23, 0.33, 0.52], [0.25, 0.35, 0.54], [0.16, 0.22, 0.36]))
        }
        ClothingState::WorkUniform => {
            // Deep craftsman slate-teal jacket & charcoal canvas trousers
            Some(([0.12, 0.40, 0.39], [0.14, 0.43, 0.42], [0.15, 0.17, 0.21]))
        }
        ClothingState::Athletic => {
            Some(([0.14, 0.46, 0.26], [0.54, 0.59, 0.54], [0.13, 0.15, 0.20]))
        }
        ClothingState::Formal => Some(([0.12, 0.14, 0.20], [0.12, 0.14, 0.20], [0.11, 0.13, 0.18])),
        ClothingState::ColdWeather => {
            // Tailored Nordic wool-navy winter coat & dark slate-indigo trousers
            Some(([0.16, 0.24, 0.36], [0.17, 0.25, 0.37], [0.13, 0.16, 0.23]))
        }
    }
}

fn is_pack_uv(u: f32, v: f32) -> bool {
    (u >= 0.75 && v < 0.5) || (u < 0.25 && v >= 0.5)
}

fn build_outfit_variant(base: &Mesh, state: ClothingState, show_pack: bool) -> Mesh {
    let mut mesh = base.clone();
    let Some(VertexAttributeValues::Float32x2(uvs)) = base.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return mesh;
    };
    let positions = match base.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => Some(p.as_slice()),
        _ => None,
    };

    let mut remap_sock_uv = Vec::new();
    if let Some((jacket_col, sleeve_col, denim_col)) = garment_palette(state)
        && let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        let sleepwear = state == ClothingState::Sleepwear;
        for (i, (c, &[u, v])) in colors.iter_mut().zip(uvs.iter()).enumerate() {
            let is_boot_upper = sleepwear && (0.25..0.5).contains(&u) && v >= 0.5;
            let is_boot_sole = sleepwear
                && (0.5..0.75).contains(&u)
                && v >= 0.5
                && positions.is_some_and(|pos| pos[i][1] <= 0.17);
            if is_boot_upper || is_boot_sole {
                // Swap dark outdoor boots to warm heather-cream knit socks in Sleepwear (G6).
                let luma = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).clamp(0.005, 0.12);
                let relief = 0.88 + (luma / 0.12) * 0.18;
                c[0] = (0.76 * relief).clamp(0.0, 1.0);
                c[1] = (0.72 * relief).clamp(0.0, 1.0);
                c[2] = (0.66 * relief).clamp(0.0, 1.0);
                if is_boot_upper {
                    remap_sock_uv.push(i);
                }
                continue;
            }
            let chest_trim = !show_pack
                && (0.5..0.75).contains(&u)
                && v >= 0.5
                && positions.is_some_and(|pos| {
                    let [_, y, _] = pos[i];
                    (0.74..=1.22).contains(&y)
                });
            let target = if (v < 0.5 && u < 0.25) || chest_trim {
                Some(jacket_col)
            } else if v < 0.5 && u < 0.5 {
                Some(sleeve_col)
            } else if v < 0.5 && u < 0.75 {
                Some(denim_col)
            } else {
                None
            };
            if let Some([tr, tg, tb]) = target {
                let luma = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).clamp(0.14, 1.15);
                let shade = (luma / 0.36).clamp(0.55, 1.45);
                // Subtle garment vertical ambient occlusion (brighter upper shoulders, deeper hem/waist shadow).
                let ao = positions.map_or(1.0, |pos| {
                    let y = pos[i][1];
                    (0.86 + ((y - 0.30) / 1.15).clamp(0.0, 1.0) * 0.20).clamp(0.84, 1.06)
                });
                let [r, g, b] = lift_dark_garment_albedo(
                    [tr * shade * ao, tg * shade * ao, tb * shade * ao],
                    if v < 0.5 && (0.5..0.75).contains(&u) {
                        MIN_DENIM_VERTEX_ALBEDO_LINEAR
                    } else {
                        MIN_DARK_GARMENT_ALBEDO_LINEAR
                    },
                );
                c[0] = r;
                c[1] = g;
                c[2] = b;
            }
        }
    }
    // Enforce the physically plausible dark-garment albedo floor across ALL clothing states
    // (including `ClothingState::Everyday`), preventing crushed `RGB(0,0,0)` trousers/boots
    // in ArchViz daylight while leaving skin, hair, and bright highlights untouched.
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (c, &[u, v]) in colors.iter_mut().zip(uvs.iter()) {
            let is_denim = v < 0.5 && (0.5..0.75).contains(&u);
            let floor = if is_denim {
                MIN_DENIM_VERTEX_ALBEDO_LINEAR
            } else {
                MIN_DARK_GARMENT_ALBEDO_LINEAR
            };
            let [r, g, b] = lift_dark_garment_albedo([c[0], c[1], c[2]], floor);
            c[0] = r;
            c[1] = g;
            c[2] = b;
        }
    }
    if !remap_sock_uv.is_empty()
        && let Some(VertexAttributeValues::Float32x2(mut_uvs)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for i in remap_sock_uv {
            mut_uvs[i] = [0.625, 0.75];
        }
    }

    if !show_pack {
        // Detect pack Z direction dynamically so coordinate conversion cannot invert it.
        let mut pack_z_sum = 0.0_f32;
        let mut pack_z_n = 0_u32;
        if let Some(pos) = positions {
            for (p, &[u, v]) in pos.iter().zip(uvs.iter()) {
                if u >= 0.75 && v < 0.5 {
                    pack_z_sum += p[2];
                    pack_z_n += 1;
                }
            }
        }
        let pack_sign = if pack_z_n > 0 && pack_z_sum >= 0.0 {
            1.0_f32
        } else {
            -1.0_f32
        };
        let hidden: Vec<bool> = (0..uvs.len())
            .map(|i| {
                let [u, v] = uvs[i];
                if is_pack_uv(u, v) {
                    return true;
                }
                // Drop neutral-chart rear backpack straps and side bottle (staying below hair/cap).
                if let Some(pos) = positions
                    && (0.5..0.75).contains(&u)
                    && v >= 0.5
                {
                    let [_, y, z] = pos[i];
                    return (0.66..=1.24).contains(&y) && z * pack_sign > 0.095;
                }
                false
            })
            .collect();
        match mesh.indices_mut() {
            Some(Indices::U16(idx)) => {
                let mut kept = Vec::with_capacity(idx.len());
                for tri in idx.chunks_exact(3) {
                    if !hidden[usize::from(tri[0])]
                        && !hidden[usize::from(tri[1])]
                        && !hidden[usize::from(tri[2])]
                    {
                        kept.extend_from_slice(tri);
                    }
                }
                *idx = kept;
            }
            Some(Indices::U32(idx)) => {
                let mut kept = Vec::with_capacity(idx.len());
                for tri in idx.chunks_exact(3) {
                    if !hidden[tri[0] as usize]
                        && !hidden[tri[1] as usize]
                        && !hidden[tri[2] as usize]
                    {
                        kept.extend_from_slice(tri);
                    }
                }
                *idx = kept;
            }
            None => {}
        }
    }
    mesh
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct SkinView {
    mesh: &'static mut Mesh3d,
    material: &'static mut MeshMaterial3d<StandardMaterial>,
    rig: &'static mut SkinnedMesh,
    state: &'static mut ExplorerSkin,
    visibility: &'static mut Visibility,
}

#[derive(SystemParam)]
pub(crate) struct OutfitMaterials<'w> {
    cloth: Res<'w, Assets<GltfMaterial>>,
    images: Res<'w, Assets<Image>>,
    rendered: ResMut<'w, Assets<StandardMaterial>>,
}

pub(super) fn spawn(
    commands: &mut Commands,
    server: &AssetServer,
    explorer: Entity,
    material: Handle<StandardMaterial>,
    joints: [Entity; JOINT_COUNT],
) {
    let outfit = Outfit::Original;
    let (mesh, inverse_bindposes) = outfit.geometry(server);
    commands.spawn((
        ExplorerSkin {
            outfit,
            matte: material.clone(),
            cloth: None,
            base_mesh: None,
            valid: None,
            clothing_state: ClothingState::Everyday,
            show_pack: true,
            variants: FxHashMap::default(),
        },
        Mesh3d(mesh),
        MeshMaterial3d(material),
        SkinnedMesh {
            inverse_bindposes,
            joints: joints.into(),
        },
        // Conservative capsule bounds keep extended arms and seated knees inside the culled volume.
        Aabb::from_min_max(Vec3::new(-0.6, 0.0, -0.6), Vec3::new(0.6, 2.1, 0.6)),
        NoAutoAabb,
        Transform::IDENTITY,
        Visibility::Hidden,
        ChildOf(explorer),
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    time: Res<Time>,
    expedition: Res<Expedition>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
    mut materials: OutfitMaterials,
    mut skins: Query<SkinView>,
    mut rigid: Query<&mut Visibility, (With<Joint>, Without<ExplorerSkin>, Without<RoutineProp>)>,
    mut props: Query<
        (
            &RoutineProp,
            &mut RoutinePropEase,
            &mut Transform,
            &mut Visibility,
        ),
        (Without<Joint>, Without<ExplorerSkin>),
    >,
    mut last_breakfast: Local<Option<sandbox_world::routines::atomic::BreakfastVariant>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let clothing = expedition
        .world
        .agent_routine(AgentId(0))
        .map_or(ClothingState::Everyday, |r| r.clothing);
    if let Some(sandbox_world::routines::atomic::AtomicKind::PrepareBreakfastVariant(v)) =
        expedition
            .world
            .agent_routine(AgentId(0))
            .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind))
    {
        *last_breakfast = Some(v);
    }
    let show_pack = expedition.world.active_building_plan().is_none();
    let active_props = active_routine_props_with_variant(&expedition.world, *last_breakfast);
    let moving = !expedition.path.is_empty()
        || expedition.stair_motion.is_some()
        || expedition.door_transfer.is_some();
    let hide_indoor_exterior =
        expedition.force_exterior && expedition.world.active_building_plan().is_some();
    for (prop, mut ease, mut tf, mut vis) in &mut props {
        let hide_fx =
            hide_indoor_exterior || (moving && prop.0 == super::RoutinePropKind::ShowerMist);
        let should_show = !hide_fx && active_props.contains(&Some(prop.0));
        if should_show {
            if !ease.active {
                ease.active = true;
                ease.progress_01 = 0.0;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            } else {
                ease.progress_01 =
                    (ease.progress_01 + dt / ROUTINE_PROP_EASE_DURATION_S).clamp(0.0, 1.0);
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(ease.progress_01));
            }
            vis.set_if_neq(Visibility::Visible);
        } else if ease.progress_01 > 0.0 {
            ease.progress_01 = (ease.progress_01 - dt / ROUTINE_PROP_EASE_DURATION_S).max(0.0);
            if ease.progress_01 > 0.0 {
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(ease.progress_01));
                vis.set_if_neq(Visibility::Visible);
            } else {
                ease.active = false;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
                vis.set_if_neq(Visibility::Hidden);
            }
        } else {
            ease.active = false;
            tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            vis.set_if_neq(Visibility::Hidden);
        }
    }
    let version = expedition.world.generation_version();
    let wanted = version >= SKINNED_EXPLORER_REGION_GENERATOR_VERSION;
    let outfit = Outfit::at_version(version);
    for mut view in &mut skins {
        if view.state.outfit != outfit {
            let (mesh, inverse_bindposes) = outfit.geometry(&server);
            view.mesh.0 = mesh;
            view.rig.inverse_bindposes = inverse_bindposes;
            view.material.0 = view.state.matte.clone();
            view.state.outfit = outfit;
            view.state.base_mesh = None;
            view.state.variants.clear();
            view.state.valid = None;
            view.state.cloth = (outfit == Outfit::Textured).then(|| {
                server.load_builder().with_settings(coordinates).load(
                    GltfAssetLabel::Material {
                        index: 0,
                        is_scale_inverted: false,
                    }
                    .from_asset(outfit.model()),
                )
            });
        }
        if view.state.valid.is_none() {
            let cloth = view.state.cloth.as_ref().and_then(|handle| {
                server
                    .is_loaded_with_dependencies(handle.id())
                    .then(|| materials.cloth.get(handle))
                    .flatten()
            });
            let maps = cloth.and_then(|material| {
                Some([
                    material.base_color_texture.as_ref()?,
                    material.metallic_roughness_texture.as_ref()?,
                ])
            });
            let cloth_ready = view.state.cloth.is_none()
                || maps.is_some_and(|maps| {
                    maps.iter()
                        .all(|handle| materials.images.contains(handle.id()))
                });
            if cloth_ready
                && let Some((mesh, poses)) = meshes
                    .get(&view.mesh.0)
                    .zip(poses.get(&view.rig.inverse_bindposes))
            {
                let valid = valid_binding(mesh, poses)
                    && (cloth.is_none() || mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
                view.state.valid = Some(valid);
                if valid {
                    view.state.base_mesh = Some(view.mesh.0.clone());
                    if let Some(cloth) = cloth {
                        let mut outfit_mat = standard_material_from_gltf_material(cloth);
                        // Give the hero's fabric/leather/skin atlas crisp micro-specular depth
                        // instead of flat chalky 0.89 matte.
                        outfit_mat.perceptual_roughness = 0.72;
                        outfit_mat.reflectance = 0.36;
                        outfit_mat.metallic = 0.0;
                        // Keep base_color white; garment colors are tinted per UV chart on cloned meshes
                        // so skin, hair, cap, and boots never shift tint.
                        outfit_mat.base_color = Color::WHITE;
                        if dx12_compat.as_deref().is_some_and(|c| c.0)
                            && crate::adapter::active_dx12_compiler_is_fxc()
                        {
                            // Fallback guard when DXC is absent and legacy FXC (SM 5.1) runs on
                            // AMD RDNA 3.5 DX12; under DXC (SM 6.x) keep full normal/AO/MR PBR maps
                            // for 1:1 visual parity with RTX 4090 Vulkan.
                            outfit_mat.normal_map_texture = None;
                            outfit_mat.occlusion_texture = None;
                            outfit_mat.metallic_roughness_texture = None;
                        }
                        view.material.0 = materials.rendered.add(outfit_mat);
                        let variant = build_outfit_variant(mesh, clothing, show_pack);
                        let handle = meshes.add(variant);
                        view.state
                            .variants
                            .insert((clothing, show_pack), handle.clone());
                        view.mesh.0 = handle;
                        view.state.clothing_state = clothing;
                        view.state.show_pack = show_pack;
                        info!("Textured explorer skin bound to {} joints", JOINT_COUNT);
                    } else {
                        info!("Explorer skin bound to {} joints", JOINT_COUNT);
                    }
                } else {
                    warn!("Explorer skin bind did not match the explorer rig");
                }
            } else if (cloth.is_some() && maps.is_none())
                || matches!(server.load_state(view.mesh.0.id()), LoadState::Failed(_))
                || matches!(
                    server.load_state(view.rig.inverse_bindposes.id()),
                    LoadState::Failed(_)
                )
                || view.state.cloth.as_ref().is_some_and(|handle| {
                    matches!(server.load_state(handle.id()), LoadState::Failed(_))
                        || matches!(
                            server.recursive_dependency_load_state(handle.id()),
                            RecursiveDependencyLoadState::Failed(_)
                        )
                })
            {
                warn!("Explorer skin asset failed to load");
                view.state.valid = Some(false);
            }
        }
        if view.state.outfit == Outfit::Textured
            && view.state.valid == Some(true)
            && (view.state.clothing_state != clothing || view.state.show_pack != show_pack)
        {
            let key = (clothing, show_pack);
            let handle = if let Some(cached) = view.state.variants.get(&key) {
                Some(cached.clone())
            } else if let Some(base) = view
                .state
                .base_mesh
                .as_ref()
                .and_then(|h| meshes.get(h))
                .cloned()
            {
                let h = meshes.add(build_outfit_variant(&base, clothing, show_pack));
                view.state.variants.insert(key, h.clone());
                Some(h)
            } else {
                None
            };
            if let Some(h) = handle {
                view.mesh.0 = h;
                view.state.clothing_state = clothing;
                view.state.show_pack = show_pack;
            }
        }
        let fxc_skinned_blocked = dx12_compat.as_deref().is_some_and(|c| c.0)
            && crate::adapter::active_dx12_compiler_is_fxc();
        let show_skin = wanted && view.state.valid == Some(true) && !fxc_skinned_blocked;
        let Ok(mut fallback) = rigid.get_mut(view.rig.joints[0]) else {
            continue;
        };
        if hide_indoor_exterior {
            view.visibility.set_if_neq(Visibility::Hidden);
            fallback.set_if_neq(Visibility::Hidden);
        } else if show_skin {
            view.visibility.set_if_neq(Visibility::Inherited);
            fallback.set_if_neq(Visibility::Hidden);
        } else {
            view.visibility.set_if_neq(Visibility::Hidden);
            fallback.set_if_neq(Visibility::Inherited);
        }
    }
}

fn valid_binding(mesh: &Mesh, poses: &[Mat4]) -> bool {
    if poses.len() != JOINT_COUNT || mesh.count_vertices() == 0 {
        return false;
    }
    let pivots_match = poses.iter().zip(BIND_PIVOTS).all(|(matrix, pivot)| {
        let expected = Mat4::from_translation(-Vec3::from_array(pivot));
        matrix
            .to_cols_array()
            .into_iter()
            .zip(expected.to_cols_array())
            .all(|(given, expected)| (given - expected).abs() < 0.0001)
    });
    let Some(VertexAttributeValues::Uint16x4(indices)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        return false;
    };
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        return false;
    };
    pivots_match
        && indices.len() == mesh.count_vertices()
        && weights.len() == indices.len()
        && indices
            .iter()
            .flatten()
            .all(|&j| usize::from(j) < JOINT_COUNT)
        && weights.iter().all(|weights| {
            weights.iter().all(|&w| w.is_finite() && w >= 0.0)
                && (weights.iter().sum::<f32>() - 1.0).abs() < 0.001
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

    #[test]
    fn binding_checks_joint_order_and_rejects_invalid_skin_indices() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]])
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 3]]),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[0.7, 0.1, 0.2, 0.0]]);
        let mut binds = BIND_PIVOTS.map(|p| Mat4::from_translation(-Vec3::from_array(p)));
        assert!(valid_binding(&mesh, &binds));
        binds.swap(6, 11);
        assert!(!valid_binding(&mesh, &binds));
        binds.swap(6, 11);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 12]]),
        );
        assert!(!valid_binding(&mesh, &binds));
    }

    #[test]
    fn outfit_variant_preserves_skin_and_hides_pack_indoors() {
        // 3 triangles: jacket, neutral skin face (+z), and backpack (-z).
        let base = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 1.0, 0.05],
                [0.1, 1.0, 0.05],
                [0.0, 1.1, 0.05],
                [0.0, 1.4, 0.12],
                [0.1, 1.4, 0.12],
                [0.0, 1.5, 0.12],
                [0.0, 0.9, -0.20],
                [0.1, 0.9, -0.20],
                [0.0, 1.1, -0.20],
            ],
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![
                [0.1, 0.1],
                [0.1, 0.2],
                [0.2, 0.1],
                [0.6, 0.6],
                [0.6, 0.7],
                [0.7, 0.6],
                [0.85, 0.1],
                [0.85, 0.2],
                [0.9, 0.1],
            ],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.8, 0.7, 0.6, 1.0]; 9])
        .with_inserted_indices(Indices::U16(vec![0, 1, 2, 3, 4, 5, 6, 7, 8]));

        let indoors = build_outfit_variant(&base, ClothingState::Sleepwear, false);
        let Some(VertexAttributeValues::Float32x4(colors)) =
            indoors.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing colors");
        };
        assert_ne!(colors[0], [0.8, 0.7, 0.6, 1.0], "jacket should be tinted");
        assert_eq!(colors[3], [0.8, 0.7, 0.6, 1.0], "skin must keep base color");
        assert_eq!(
            indoors.indices().unwrap().len(),
            6,
            "pack triangle dropped indoors"
        );
        let outdoors = build_outfit_variant(&base, ClothingState::WorkUniform, true);
        assert_eq!(outdoors.indices().unwrap().len(), 9, "pack kept outdoors");
    }

    #[test]
    fn q018_routine_prop_cubic_smoothstep_eases_0001_to_1_over_220ms_without_pop_in() {
        assert!((ROUTINE_PROP_EASE_DURATION_S - 0.22).abs() < 1e-6);
        assert!((routine_prop_cubic_smoothstep_scale(0.0) - 0.001).abs() < 1e-6);
        assert!((routine_prop_cubic_smoothstep_scale(0.5) - 0.5005).abs() < 1e-5);
        assert!((routine_prop_cubic_smoothstep_scale(1.0) - 1.0).abs() < 1e-6);
        let mut prev = routine_prop_cubic_smoothstep_scale(0.0);
        for step in 1..=22 {
            let t_s = step as f32 * 0.01;
            let s = routine_prop_cubic_smoothstep_scale(t_s / ROUTINE_PROP_EASE_DURATION_S);
            assert!(s > prev && s <= 1.0, "non-monotonic scale {prev} -> {s}");
            prev = s;
        }
    }

    #[test]
    fn dark_garment_albedo_floor_lifts_crushed_black_trousers_across_all_outfits() {
        let base = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 0.45, 0.0],
                [0.1, 0.45, 0.0],
                [0.0, 0.55, 0.0],
                [0.0, 1.45, 0.1],
                [0.1, 1.45, 0.1],
                [0.0, 1.55, 0.1],
            ],
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![
                // Denim trouser UV chart (`v < 0.5, u in 0.5..0.75`)
                [0.60, 0.20],
                [0.62, 0.25],
                [0.64, 0.20],
                // Bright skin UV chart (`u in 0.5..0.75, v >= 0.5`)
                [0.60, 0.65],
                [0.62, 0.70],
                [0.64, 0.65],
            ],
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![
                [0.0, 0.0, 0.0, 1.0],
                [0.011, 0.019, 0.021, 1.0],
                [0.008, 0.010, 0.012, 1.0],
                [0.82, 0.68, 0.58, 1.0],
                [0.82, 0.68, 0.58, 1.0],
                [0.82, 0.68, 0.58, 1.0],
            ],
        )
        .with_inserted_indices(Indices::U16(vec![0, 1, 2, 3, 4, 5]));

        for state in [
            ClothingState::Everyday,
            ClothingState::Sleepwear,
            ClothingState::WorkUniform,
            ClothingState::Athletic,
            ClothingState::Formal,
            ClothingState::ColdWeather,
        ] {
            let out = build_outfit_variant(&base, state, true);
            let Some(VertexAttributeValues::Float32x4(colors)) =
                out.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("missing colors for {state:?}");
            };
            for (idx, c) in colors.iter().take(3).enumerate() {
                let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                assert!(
                    luma >= MIN_DARK_GARMENT_ALBEDO_LINEAR
                        && c[0] >= MIN_DARK_GARMENT_ALBEDO_LINEAR
                        && c[1] >= MIN_DARK_GARMENT_ALBEDO_LINEAR
                        && c[2] >= MIN_DARK_GARMENT_ALBEDO_LINEAR,
                    "trouser vertex {idx} in {state:?} crushed below 0.045 linear: {c:?} (luma={luma})"
                );
            }
            assert_eq!(
                colors[3],
                [0.82, 0.68, 0.58, 1.0],
                "skin vertex must stay unmodified in {state:?}"
            );
        }
    }
}
