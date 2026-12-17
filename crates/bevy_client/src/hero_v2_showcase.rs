//! Report 29 / `v22` Opt-In CC0 27-Joint / 10-FACS Vivid Human Character Showcase (`--hero-v2`).
//!
//! Loads `assets/kits/models/hero_vivid_27j_10facs.glb` (authored by the Report 29 CC0 MakeHuman
//! HM08 + tailored wardrobe + 10-FACS pipeline: `27` joints, `10` facial morph targets, `8` NLA
//! clips, `0` NaN bounds) via Bevy's native glTF `WorldAssetRoot` + `AnimationGraph` /
//! `AnimationPlayer` so the upgraded full-body character can be rendered and filmed live in-world
//! on RTX 4090 alongside our existing `explorer-skinned-v141.glb` without disturbing legacy tests.
#![warn(clippy::unwrap_used)]

use bevy::{gltf::GltfAssetLabel, prelude::*};

use crate::{Expedition, explorer_position, ground};

pub const HERO_V2_MODEL: &str = "kits/models/hero_vivid_27j_10facs.glb";

#[derive(Resource, Clone, Copy, Debug)]
pub struct HeroV2ShowcaseConfig {
    pub clip_index: usize,
}

#[derive(Resource, Default)]
struct HeroV2State {
    root: Option<Entity>,
    graph: Option<Handle<AnimationGraph>>,
    node: Option<AnimationNodeIndex>,
    started: bool,
}

#[derive(Component)]
struct HeroV2Root;

pub struct HeroV2ShowcasePlugin;

impl Plugin for HeroV2ShowcasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeroV2State>().add_systems(
            PostUpdate,
            (spawn_hero_v2, drive_hero_v2_animation)
                .chain()
                .run_if(resource_exists::<HeroV2ShowcaseConfig>)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

fn spawn_hero_v2(
    mut commands: Commands,
    cfg: Res<HeroV2ShowcaseConfig>,
    expedition: Res<Expedition>,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut state: ResMut<HeroV2State>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut roots: Query<&mut Transform, With<HeroV2Root>>,
) {
    let base = explorer_position(&expedition.world) - ground(expedition.render_origin);
    let (desired_pos, desired_rot) = if expedition.is_archviz()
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
        (pos, Quat::from_rotation_y(yaw))
    } else {
        (
            base + Vec3::new(1.05, 0.0, 0.85),
            Quat::from_rotation_y(-0.55),
        )
    };

    if let Some(root) = state.root {
        if let Ok(mut tf) = roots.get_mut(root) {
            tf.translation = desired_pos;
            tf.rotation = desired_rot;
        }
        return;
    }

    let clip: Handle<AnimationClip> =
        server.load(GltfAssetLabel::Animation(cfg.clip_index.min(7)).from_asset(HERO_V2_MODEL));
    let (graph, node) = AnimationGraph::from_clip(clip);
    state.graph = Some(graphs.add(graph));
    state.node = Some(node);

    let scene = server.load(GltfAssetLabel::Scene(0).from_asset(HERO_V2_MODEL));
    let entity = commands
        .spawn((
            Name::new("HeroV2Vivid27J10FACS"),
            HeroV2Root,
            WorldAssetRoot(scene),
            Transform::from_translation(desired_pos).with_rotation(desired_rot),
            Visibility::Visible,
        ))
        .id();
    state.root = Some(entity);
}

fn drive_hero_v2_animation(
    mut commands: Commands,
    mut state: ResMut<HeroV2State>,
    mut players: Query<(Entity, &mut AnimationPlayer)>,
) {
    if state.started {
        return;
    }
    let (Some(graph), Some(node)) = (state.graph.clone(), state.node) else {
        return;
    };
    for (entity, mut player) in &mut players {
        commands
            .entity(entity)
            .insert(AnimationGraphHandle(graph.clone()));
        player.play(node).repeat();
        state.started = true;
    }
}
