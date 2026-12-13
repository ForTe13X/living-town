//! `v35` Realistic Cycles-Baked Character Cast & Simulation-Engine Bridge (`CharacterCastPlugin`).
//!
//! Replaces static unbaked mannequins with 4 Cycles-baked, 27-joint rigged CC0 MakeHuman HM08
//! characters (`char_claire_parisian.glb`, `char_julien_parisian.glb`, `char_elena_alpine.glb`,
//! `char_marcus_engineer.glb`) driven 100% by real simulation state — ZERO random decorative spawns:
//! 1. **Showcase Simulation Bridge (`SiteCastRoot` -> `sandbox_world::site_cast_sim`):**
//!    Evaluates [`evaluate_site_cast`] every frame from live [`CircadianLightingState`],
//!    [`CityBlockStreamingState`] (`KonbiniLiveShelfState` & `--port-shock`), and
//!    [`AlpineHudState`] (`AlpinePilgrimageReport` `SpO2` / AMS), driving live walking corridors,
//!    action-grounded seated café/pavilion dining, `--port-shock` clerk shelf audits, nuclear valve
//!    inspections, and alpine switchback ascents.
//! 2. **Living-World Town Resident Plug-In (`LivingResidentCastBridge`):**
//!    Directly upgrades real simulated [`sandbox_world::inhabitants::Resident`] entities inside
//!    living-world `ArchVizPerspective` town interiors onto our `v35` Cycles-baked characters,
//!    matching `occupation`, `interior_use`, `appearance`, `activity`, `seated_at`, and `facing`.
//! 3. **Cycles PBR Preservation:** Preserves all baked `1024×1024` skin/brow/AO, tailored fabric,
//!    and alpha-feathered hair-card maps verbatim while adding wet corneal `clearcoat`, subtle
//!    subsurface skin scatter, and double-sided `AlphaMode::Mask` on hair cards in `PostUpdate`
//!    (zero `Update` schedule ambiguities!).
#![warn(clippy::unwrap_used)]

use std::collections::HashMap;

use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::site_cast_sim::{
    ActorAffordance, ActorArchetype, ActorPosture, SiteCastSite, SiteSimInputs, evaluate_site_cast,
};

use crate::{
    alpine_hud::AlpineHudState,
    city_block_indirect::CityBlockStreamingState,
    lighting_cycle::CircadianLightingState,
};

/// Attached to any showcase scene root to spawn & simulate its action-grounded `SiteCastSim` actors.
#[derive(Component, Clone, Copy, Debug)]
pub struct SiteCastRoot {
    pub site: SiteCastSite,
}

/// Tag placed on the standalone Konbini POS XPBD linen apron so it hides automatically whenever
/// `--port-shock` sends Claire out into the import aisle (`AuditingImportShelf`).
#[derive(Component, Clone, Copy, Debug)]
pub struct KonbiniPosApron;

/// One observed living-world [`sandbox_world::inhabitants::Resident`] projected into `ArchViz`.
#[derive(Clone, Debug)]
pub struct ObservedLivingResident {
    pub resident_id: u64,
    pub archetype: ActorArchetype,
    pub posture: ActorPosture,
    pub world_pos: Vec3,
    pub yaw_rad: f32,
    pub phase_offset_s: f32,
    pub visible: bool,
}

/// Live bridge written by `assembly_view::inhabited::sync` (`Update`) and consumed by
/// `CharacterCastPlugin` (`PostUpdate`) to render living-world residents with `v35` Cycles rigs.
#[derive(Resource, Default, Debug)]
pub struct LivingResidentCastBridge {
    pub active: bool,
    pub residents: Vec<ObservedLivingResident>,
}

/// Attached to every live `v35` Cycles-baked character entity (both showcase & living-world).
#[derive(Component, Clone, Debug)]
pub struct SimCastActor {
    pub actor_key: String,
    pub archetype: ActorArchetype,
    pub desired_posture: ActorPosture,
    pub active_posture: Option<ActorPosture>,
    pub phase_offset_s: f32,
}

#[derive(Component)]
struct LivingResidentActorRoot(u64);

#[derive(Component)]
struct CastMaterialPolished;

#[derive(Clone)]
struct ArchetypeAssetBundle {
    scene: Handle<WorldAsset>,
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; 5],
}

/// Pre-loaded `v35` Cycles-baked scenes and shared 5-clip [`AnimationGraph`]s (`0..=4`).
#[derive(Resource)]
struct CharacterCastAssets {
    claire: ArchetypeAssetBundle,
    julien: ArchetypeAssetBundle,
    elena: ArchetypeAssetBundle,
    marcus: ArchetypeAssetBundle,
}

impl CharacterCastAssets {
    fn load(server: &AssetServer, graphs: &mut Assets<AnimationGraph>) -> Self {
        let build_one = |arch: ActorArchetype, graphs: &mut Assets<AnimationGraph>| {
            let path = arch.asset_path();
            let scene = server.load(GltfAssetLabel::Scene(0).from_asset(path));
            let mut graph = AnimationGraph::new();
            let mut nodes = [AnimationNodeIndex::default(); 5];
            for (idx, slot) in nodes.iter_mut().enumerate() {
                let clip: Handle<AnimationClip> =
                    server.load(GltfAssetLabel::Animation(idx).from_asset(path));
                *slot = graph.add_clip(clip, 1.0, graph.root);
            }
            ArchetypeAssetBundle {
                scene,
                graph: graphs.add(graph),
                nodes,
            }
        };
        Self {
            claire: build_one(ActorArchetype::ClaireParisian, graphs),
            julien: build_one(ActorArchetype::JulienParisian, graphs),
            elena: build_one(ActorArchetype::ElenaAlpine, graphs),
            marcus: build_one(ActorArchetype::MarcusEngineer, graphs),
        }
    }

    fn get(&self, arch: ActorArchetype) -> &ArchetypeAssetBundle {
        match arch {
            ActorArchetype::ClaireParisian => &self.claire,
            ActorArchetype::JulienParisian => &self.julien,
            ActorArchetype::ElenaAlpine => &self.elena,
            ActorArchetype::MarcusEngineer => &self.marcus,
        }
    }
}

/// Ensure character mesh has MikkTSpace tangents so baked tangent-space normals shade cleanly.
pub fn ensure_character_tangents(mesh: &mut Mesh) -> bool {
    if mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none() && mesh.generate_tangents().is_ok() {
        return true;
    }
    false
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum V35MaterialSlot {
    Skin,
    Eye,
    HairCards,
    ScalpCap,
    Boots,
    Garment,
}

pub(crate) fn classify_v35_mesh_slot(name: &str) -> V35MaterialSlot {
    if name.contains("Body") {
        V35MaterialSlot::Skin
    } else if name.contains("Eyes") {
        V35MaterialSlot::Eye
    } else if name.contains("HairCards") {
        V35MaterialSlot::HairCards
    } else if name.contains("ScalpCap") {
        V35MaterialSlot::ScalpCap
    } else if name.contains("Boots") || name.contains("Belt") {
        V35MaterialSlot::Boots
    } else {
        V35MaterialSlot::Garment
    }
}

fn find_actor_ancestor(
    start: Entity,
    parents: &Query<&ChildOf>,
    actors: &Query<&SimCastActor>,
) -> Option<Entity> {
    let mut cur = start;
    for _ in 0..10 {
        if actors.contains(cur) {
            return Some(cur);
        }
        if let Ok(child_of) = parents.get(cur) {
            cur = child_of.parent();
        } else {
            break;
        }
    }
    None
}

fn init_character_cast_assets(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let bundle = CharacterCastAssets::load(&server, &mut graphs);
    commands.insert_resource(bundle);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_site_cast_actors(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    circadian: Option<Res<CircadianLightingState>>,
    city_block: Option<Res<CityBlockStreamingState>>,
    alpine_hud: Option<Res<AlpineHudState>>,
    site_roots: Query<(Entity, &SiteCastRoot)>,
    mut existing_actors: Query<(Entity, &ChildOf, &mut SimCastActor, &mut Transform)>,
    mut aprons: Query<&mut Visibility, With<KonbiniPosApron>>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };
    if site_roots.is_empty() {
        return;
    }

    let hour_of_day = circadian
        .as_deref()
        .map_or(20.2, |c| f32::from(c.minute_of_day) / 60.0);
    let (shelves, port_shock) = city_block
        .as_deref()
        .map_or((None, false), |cb| {
            (Some(&cb.block.konbini_shelves), cb.port_shock_active)
        });
    let alpine_rep = alpine_hud.as_deref().map(|a| &a.report);
    let inputs = SiteSimInputs::from_live_state(
        hour_of_day,
        time.elapsed_secs(),
        shelves,
        port_shock,
        alpine_rep,
    );

    // Index already-spawned actors by `(parent_root, actor_key)` so updates are O(1) & flicker-free!
    let mut existing_map: HashMap<(Entity, String), Entity> = HashMap::new();
    for (ent, child_of, actor, _) in &existing_actors {
        existing_map.insert((child_of.parent(), actor.actor_key.clone()), ent);
    }

    let mut clerk_at_pos = true;

    for (root_ent, site_root) in &site_roots {
        let evaluated = evaluate_site_cast(site_root.site, inputs);
        for spec in evaluated {
            if spec.actor_id == "paris_konbini_clerk" {
                clerk_at_pos = spec.affordance == ActorAffordance::TendingPosCounter;
            }
            let target_pos = Vec3::from_array(spec.local_pos);
            let target_rot = Quat::from_rotation_y(spec.yaw_rad);
            let key = (root_ent, spec.actor_id.to_string());
            if let Some(&actor_ent) = existing_map.get(&key) {
                if let Ok((_, _, mut actor, mut tf)) = existing_actors.get_mut(actor_ent) {
                    tf.translation = target_pos;
                    tf.rotation = target_rot;
                    actor.desired_posture = spec.posture;
                }
            } else {
                let arch_bundle = assets.get(spec.archetype);
                commands.spawn((
                    Name::new(format!("SimCast_{}", spec.actor_id)),
                    SimCastActor {
                        actor_key: spec.actor_id.to_string(),
                        archetype: spec.archetype,
                        desired_posture: spec.posture,
                        active_posture: None,
                        phase_offset_s: spec.anim_phase_s,
                    },
                    WorldAssetRoot(arch_bundle.scene.clone()),
                    Transform::from_translation(target_pos).with_rotation(target_rot),
                    Visibility::Visible,
                    ChildOf(root_ent),
                ));
            }
        }
    }

    // Keep Konbini's standalone XPBD linen apron aligned ONLY while Claire tends the POS counter!
    let apron_vis = if clerk_at_pos {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut aprons {
        vis.set_if_neq(apron_vis);
    }
}

#[allow(clippy::type_complexity)]
fn sync_living_resident_actors(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    bridge: Res<LivingResidentCastBridge>,
    mut spawned: Query<(
        Entity,
        &LivingResidentActorRoot,
        &mut SimCastActor,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    if !bridge.active || bridge.residents.is_empty() {
        for (ent, _, _, _, _) in &spawned {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let mut by_id: HashMap<u64, Entity> = HashMap::new();
    for (ent, tag, _, _, _) in &spawned {
        by_id.insert(tag.0, ent);
    }

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let lerp_t = (dt * 10.0).min(1.0);

    for obs in &bridge.residents {
        let vis = if obs.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(ent) = by_id.remove(&obs.resident_id) {
            if let Ok((_, _, mut actor, mut tf, mut cur_vis)) = spawned.get_mut(ent) {
                if tf.translation.distance_squared(obs.world_pos) > 9.0 {
                    tf.translation = obs.world_pos;
                    tf.rotation = Quat::from_rotation_y(obs.yaw_rad);
                } else {
                    tf.translation = tf.translation.lerp(obs.world_pos, lerp_t);
                    tf.rotation = tf
                        .rotation
                        .slerp(Quat::from_rotation_y(obs.yaw_rad), lerp_t);
                }
                actor.desired_posture = obs.posture;
                cur_vis.set_if_neq(vis);
            }
        } else {
            let arch_bundle = assets.get(obs.archetype);
            commands.spawn((
                Name::new(format!("LivingResidentV35_{}", obs.resident_id)),
                LivingResidentActorRoot(obs.resident_id),
                SimCastActor {
                    actor_key: format!("resident_{}", obs.resident_id),
                    archetype: obs.archetype,
                    desired_posture: obs.posture,
                    active_posture: None,
                    phase_offset_s: obs.phase_offset_s,
                },
                WorldAssetRoot(arch_bundle.scene.clone()),
                Transform::from_translation(obs.world_pos)
                    .with_rotation(Quat::from_rotation_y(obs.yaw_rad)),
                vis,
            ));
        }
    }

    // Despawn any resident rig no longer in the observed room!
    for (_, stale_ent) in by_id {
        commands.entity(stale_ent).try_despawn();
    }
}

fn polish_v35_character_materials(
    mut commands: Commands,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut candidates: Query<
        (
            Entity,
            Option<&Name>,
            &Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<CastMaterialPolished>,
    >,
) {
    for (entity, name_opt, mesh_h, mut mat_h) in &mut candidates {
        if find_actor_ancestor(entity, &parents, &actors).is_none() {
            continue;
        }
        let Some(orig_mat) = materials.get(&mat_h.0).cloned() else {
            continue;
        };
        if let Some(mut mesh) = meshes.get_mut(&mesh_h.0) {
            let _ = ensure_character_tangents(&mut mesh);
        }

        let mesh_name = name_opt.map_or("", Name::as_str);
        let mut polished = orig_mat;
        match classify_v35_mesh_slot(mesh_name) {
            V35MaterialSlot::Skin => {
                // Keep Cycles-baked 1K skin + pixel brows + soft AO verbatim; satin skin + warm SSS!
                polished.perceptual_roughness = 0.64;
                polished.reflectance = 0.30;
                polished.diffuse_transmission = 0.10;
                polished.thickness = 0.015;
            }
            V35MaterialSlot::Eye => {
                // Keep Cycles-baked iris + sclera verbatim; add crisp wet corneal catchlights!
                polished.perceptual_roughness = 0.05;
                polished.reflectance = 0.62;
                polished.clearcoat = 0.96;
                polished.clearcoat_perceptual_roughness = 0.03;
            }
            V35MaterialSlot::HairCards => {
                // Enforce silky double-sided alpha-feathered hair card cutout!
                polished.alpha_mode = AlphaMode::Mask(0.32);
                polished.double_sided = true;
                polished.cull_mode = None;
                polished.perceptual_roughness = 0.44;
                polished.reflectance = 0.44;
            }
            V35MaterialSlot::ScalpCap => {
                polished.perceptual_roughness = 0.92;
                polished.reflectance = 0.12;
            }
            V35MaterialSlot::Boots => {
                // Supple full-grain leather ankle boots & horn coat buttons
                polished.perceptual_roughness = 0.44;
                polished.reflectance = 0.44;
                polished.metallic = 0.04;
            }
            V35MaterialSlot::Garment => {
                // Calibrated matte tailored wool/herringbone/twill (eliminates shiny plastic glare!)
                polished.perceptual_roughness = 0.88;
                polished.reflectance = 0.22;
                polished.metallic = 0.0;
            }
        }

        mat_h.0 = materials.add(polished);
        commands.entity(entity).insert(CastMaterialPolished);
    }
}

fn drive_sim_cast_animations(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    mut actors: Query<&mut SimCastActor>,
    mut players: Query<(Entity, &mut AnimationPlayer, Option<&AnimationGraphHandle>)>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    for (player_ent, mut player, graph_opt) in &mut players {
        let mut cur = player_ent;
        let mut found = None;
        for _ in 0..8 {
            if actors.contains(cur) {
                found = Some(cur);
                break;
            }
            if let Ok(c) = parents.get(cur) {
                cur = c.parent();
            } else {
                break;
            }
        }
        let Some(actor_ent) = found else {
            continue;
        };
        let Ok(mut actor) = actors.get_mut(actor_ent) else {
            continue;
        };
        let bundle = assets.get(actor.archetype);

        if graph_opt.is_none() {
            commands
                .entity(player_ent)
                .insert(AnimationGraphHandle(bundle.graph.clone()));
            let node = bundle.nodes[actor.desired_posture.clip_index()];
            let active = player.play(node).repeat();
            if actor.phase_offset_s > 0.0 {
                active.seek_to(actor.phase_offset_s);
            }
            actor.active_posture = Some(actor.desired_posture);
        } else if actor.active_posture != Some(actor.desired_posture) {
            let node = bundle.nodes[actor.desired_posture.clip_index()];
            player.stop_all();
            player.play(node).repeat();
            actor.active_posture = Some(actor.desired_posture);
        }
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct CharacterCastPlugin;

impl Plugin for CharacterCastPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LivingResidentCastBridge>()
            .add_systems(Startup, init_character_cast_assets)
            .add_systems(
                PostUpdate,
                (
                    sync_site_cast_actors,
                    sync_living_resident_actors,
                    polish_v35_character_materials,
                    drive_sim_cast_animations,
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    #[test]
    fn tangent_synthesis_populates_missing_character_tangents() {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-0.2, 0.8, 0.15],
                [0.2, 0.8, 0.15],
                [0.2, 1.3, 0.15],
                [-0.2, 1.3, 0.15],
            ],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());

        assert!(ensure_character_tangents(&mut mesh));
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
    }

    #[test]
    fn v35_mesh_slot_classifier_matches_all_cycles_baked_parts() {
        assert_eq!(
            classify_v35_mesh_slot("char_claire_parisian_BodyMesh"),
            V35MaterialSlot::Skin
        );
        assert_eq!(
            classify_v35_mesh_slot("char_julien_parisian_EyesMesh"),
            V35MaterialSlot::Eye
        );
        assert_eq!(
            classify_v35_mesh_slot("char_elena_alpine_HairCardsMesh"),
            V35MaterialSlot::HairCards
        );
        assert_eq!(
            classify_v35_mesh_slot("char_marcus_engineer_ScalpCapMesh"),
            V35MaterialSlot::ScalpCap
        );
        assert_eq!(
            classify_v35_mesh_slot("char_claire_parisian_CoatMesh"),
            V35MaterialSlot::Garment
        );
    }
}
