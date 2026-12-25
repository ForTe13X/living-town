//! Opt-In Canonical CC0 v3 `LOD0` (`72`-joint / `42`-morph) Hero Character Showcase (`--hero-v2`).
//!
//! Routes the historical `--hero-v2` CLI showcase flag directly onto the canonical sculpted CC0 v3
//! `LOD0` rig (`kits/characters/cc0_human_v3_sculpt_lod0.glb` + modular wardrobe + 42 PCA/FACS
//! morphs + VOR gaze + WGPU OGC cloth) via [`crate::character_registry::CharacterAssetRegistry`],
//! completely retiring the legacy HM08/vivid GLB without breaking CLI parsers or existing tests.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use sandbox_world::{
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};

use crate::{
    Expedition,
    character_cast::SimCastActor,
    character_registry::{
        Cc0ActorSpawnSpec, Cc0BodyLod, CharacterAssetRegistry, CharacterCastPostSet,
        spawn_canonical_cc0_actor, update_canonical_cc0_actor,
    },
    explorer_position, ground,
};

pub const HERO_V2_MODEL: &str = "kits/characters/cc0_human_v3_sculpt_lod0.glb";

#[derive(Resource, Clone, Copy, Debug)]
pub struct HeroV2ShowcaseConfig {
    pub clip_index: usize,
}

#[derive(Resource, Default)]
struct HeroV2State {
    root: Option<Entity>,
}

#[derive(Component)]
struct HeroV2Root;

pub struct HeroV2ShowcasePlugin;

impl Plugin for HeroV2ShowcasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeroV2State>().add_systems(
            PostUpdate,
            sync_hero_v2_canonical_cc0
                .before(CharacterCastPostSet)
                .run_if(resource_exists::<HeroV2ShowcaseConfig>)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

/// Map legacy `--hero-v2 <clip_index>` (`0..=7`) cleanly onto canonical CC0 v3 `ActorPosture`s.
pub const fn hero_v2_posture_for_clip(clip_index: usize) -> ActorPosture {
    match clip_index {
        0 => ActorPosture::IdleRelaxed,
        1 => ActorPosture::WalkNatural,
        2 => ActorPosture::StrutBrisk,
        3 => ActorPosture::SitTable,
        4 => ActorPosture::WorkTending,
        5 => ActorPosture::ConverseNatural,
        6 => ActorPosture::WarmWave,
        _ => ActorPosture::CarryBag,
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_hero_v2_canonical_cc0(
    mut commands: Commands,
    time: Res<Time>,
    cfg: Res<HeroV2ShowcaseConfig>,
    expedition: Res<Expedition>,
    registry: Option<Res<CharacterAssetRegistry>>,
    mut state: ResMut<HeroV2State>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut roots: Query<(&mut SimCastActor, &mut Transform), With<HeroV2Root>>,
) {
    let base = explorer_position(&expedition.world) - ground(expedition.render_origin);
    let (desired_pos, desired_yaw) = if expedition.is_archviz()
        && let Ok(cam_gt) = cameras.single()
    {
        let cam_pos = cam_gt.translation();
        let fwd_raw = cam_gt.forward().as_vec3();
        let fwd_xz = Vec3::new(fwd_raw.x, 0.0, fwd_raw.z).normalize_or(Vec3::NEG_Z);
        let pos = Vec3::new(
            cam_pos.x + fwd_xz.x * 2.25,
            base.y,
            cam_pos.z + fwd_xz.z * 2.25,
        );
        // Face cleanly toward the ArchViz lens (+Z forward in glTF character space).
        let to_cam = Vec3::new(cam_pos.x - pos.x, 0.0, cam_pos.z - pos.z);
        let yaw = to_cam.x.atan2(to_cam.z);
        (pos, yaw)
    } else {
        (base + Vec3::new(1.05, 0.0, 0.85), -0.55)
    };

    let posture = hero_v2_posture_for_clip(cfg.clip_index);
    let speed_mps = if posture.is_locomotion() { 1.15 } else { 0.0 };

    if let Some(root) = state.root {
        if let Ok((mut actor, mut tf)) = roots.get_mut(root) {
            update_canonical_cc0_actor(
                &mut actor,
                &mut tf,
                desired_pos,
                desired_yaw,
                posture,
                speed_mps,
                ActorHeldProp::None,
                time.delta_secs(),
                time.elapsed_secs(),
            );
            return;
        }
        state.root = None;
    }

    let Some(reg) = registry.as_deref() else {
        return;
    };
    let dna = ResidentDNA::from_stable_id(
        expedition.world.seed() ^ 0x4845_524F_5633_0001,
        32,
        Temperament::Steady,
    );
    let spec = Cc0ActorSpawnSpec::new(
        "hero_v2_showcase",
        dna,
        Cc0BodyLod::Lod0,
        desired_pos,
        desired_yaw,
    )
    .with_name("HeroV3CanonicalCC0LOD0")
    .with_posture(posture)
    .with_move_speed_mps(speed_mps);
    let entity = spawn_canonical_cc0_actor(&mut commands, reg, spec);
    commands.entity(entity).insert(HeroV2Root);
    state.root = Some(entity);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_v2_showcase_routes_strictly_to_canonical_cc0_v3_lod0() {
        assert_eq!(
            HERO_V2_MODEL,
            "kits/characters/cc0_human_v3_sculpt_lod0.glb"
        );
        assert!(!HERO_V2_MODEL.contains("hero_vivid"));
        assert_eq!(hero_v2_posture_for_clip(0), ActorPosture::IdleRelaxed);
        assert_eq!(hero_v2_posture_for_clip(1), ActorPosture::WalkNatural);
        assert_eq!(hero_v2_posture_for_clip(7), ActorPosture::CarryBag);
    }
}
