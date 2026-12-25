//! Non-blocking startup loading screen backed by `AsyncComputeTaskPool`.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use std::time::Instant;

use crate::{Expedition, INK, PANEL, streaming::StreamingState};
use worldgen::ChunkCoord;

/// Safety bound so an unexpected off-bounds test fixture can never hang `LoadingOverlay` forever.
const MAX_CHUNK_SETTLE_WAIT: std::time::Duration = std::time::Duration::from_secs(12);

#[derive(Component)]
pub struct LoadingOverlay;

#[derive(Component)]
struct LoadingOverlayText;

#[derive(Resource)]
pub struct LoadingState {
    pub ready: bool,
    pub world_built: bool,
    pub world_built_at: Option<Instant>,
    pub error: Option<String>,
    pub started: Instant,
}

impl Default for LoadingState {
    fn default() -> Self {
        Self {
            ready: false,
            world_built: false,
            world_built_at: None,
            error: None,
            started: Instant::now(),
        }
    }
}

#[derive(Resource)]
pub struct PendingWorldBuild {
    task: Option<Task<Result<Expedition, String>>>,
}

impl PendingWorldBuild {
    pub fn spawn<F>(builder: F) -> Self
    where
        F: FnOnce() -> Result<Expedition, String> + Send + 'static,
    {
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let task = pool.spawn(async move { builder() });
        Self { task: Some(task) }
    }
}

pub fn world_ready(
    loading: Option<Res<LoadingState>>,
    expedition: Option<Res<Expedition>>,
) -> bool {
    loading.is_none_or(|state| state.ready || state.world_built) && expedition.is_some()
}

/// Returns `true` once the initial `3x3` Near chunk ring (`-1..=1` around the live stream point)
/// has spawned `ChunkView` entities in `expedition.views`, eliminating post-overlay void pop-in.
pub fn initial_3x3_near_chunks_ready(expedition: &Expedition) -> bool {
    if expedition.proc_interior.is_some() {
        return true;
    }
    let center =
        crate::streaming::live_stream_point(&expedition.world, expedition.render_origin).chunk();
    if !expedition.views.contains_key(&center) {
        return false;
    }
    let is_regional = expedition.world.atlas().is_some();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let coord = ChunkCoord::new(center.x + dx, center.y + dy);
            if is_regional {
                if coord.origin().in_bounds() && !expedition.views.contains_key(&coord) {
                    return false;
                }
            } else if expedition.world.resident().contains_key(&coord)
                && !expedition.views.contains_key(&coord)
            {
                return false;
            }
        }
    }
    true
}

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadingState>()
            .add_systems(Startup, spawn_loading_overlay)
            .add_systems(Update, poll_loading_task.after(crate::SimSet::Hud));
    }
}

fn spawn_loading_overlay(
    mut commands: Commands,
    loading: Res<LoadingState>,
    existing: Option<Res<Expedition>>,
) {
    if loading.ready || existing.is_some() {
        return;
    }
    commands
        .spawn((
            LoadingOverlay,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                margin: UiRect {
                    left: px(-160.0),
                    top: px(-36.0),
                    ..default()
                },
                width: px(320.0),
                padding: UiRect::all(px(18.0)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(12)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(crate::PANEL_BORDER),
            crate::hud::card_shadow(),
        ))
        .with_child((
            LoadingOverlayText,
            Text::new("Preparing regional world..."),
            TextFont::from_font_size(18.0),
            TextColor(INK),
        ));
}

#[allow(clippy::too_many_arguments)]
fn poll_loading_task(
    mut commands: Commands,
    mut loading: ResMut<LoadingState>,
    mut pending: Option<ResMut<PendingWorldBuild>>,
    mut streaming: Option<ResMut<StreamingState>>,
    existing: Option<Res<Expedition>>,
    overlays: Query<Entity, With<LoadingOverlay>>,
    mut overlay_texts: Query<&mut Text, With<LoadingOverlayText>>,
    mut exit: MessageWriter<AppExit>,
) {
    if loading.ready {
        return;
    }
    if loading.world_built {
        let can_clear = streaming.is_none()
            || existing
                .as_deref()
                .is_some_and(initial_3x3_near_chunks_ready)
            || loading
                .world_built_at
                .is_some_and(|t| t.elapsed() >= MAX_CHUNK_SETTLE_WAIT);
        if can_clear {
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
            loading.ready = true;
            let chunks = existing.as_deref().map_or(0, |e| e.views.len());
            info!(
                target: "startup",
                "Loading overlay cleared in {:.3} s ({chunks} chunks ready)",
                loading.started.elapsed().as_secs_f32()
            );
        }
        return;
    }
    if let Some(exp) = existing.as_deref()
        && pending.as_ref().is_none_or(|p| p.task.is_none())
    {
        loading.world_built = true;
        loading.world_built_at = Some(Instant::now());
        if streaming.is_none() || initial_3x3_near_chunks_ready(exp) {
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
            loading.ready = true;
        }
        return;
    }
    let Some(pending) = pending.as_deref_mut() else {
        loading.world_built = true;
        loading.ready = true;
        return;
    };
    let Some(task) = pending.task.as_mut() else {
        return;
    };
    let Some(result) = block_on(future::poll_once(task)) else {
        return;
    };
    pending.task = None;
    match result {
        Ok(expedition) => {
            let has_streaming = streaming.is_some();
            if let Some(streaming) = streaming.as_deref_mut() {
                streaming.advance_epoch(expedition.view_restore_epoch);
            }
            let immediate_ready = !has_streaming || initial_3x3_near_chunks_ready(&expedition);
            commands.insert_resource(expedition);
            commands.run_system_cached(crate::setup);
            commands.run_system_cached(crate::assembly_view::inhabited::enable);
            commands.run_system_cached(crate::hud::setup_hud);
            loading.world_built = true;
            loading.world_built_at = Some(Instant::now());
            if immediate_ready {
                for entity in &overlays {
                    commands.entity(entity).despawn();
                }
                loading.ready = true;
                info!(
                    target: "startup",
                    "Loading overlay cleared in {:.3} s",
                    loading.started.elapsed().as_secs_f32()
                );
            } else {
                for mut txt in &mut overlay_texts {
                    txt.0 = "Streaming initial 3x3 chunks...".into();
                }
            }
        }
        Err(err) => {
            for entity in &overlays {
                commands.entity(entity).despawn();
            }
            eprintln!("World initialization failed: {err}");
            loading.error = Some(err);
            exit.write(AppExit::error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChunkView, assembly_view::Lod};
    use sandbox_world::Sandbox;

    #[test]
    fn loading_overlay_gates_clear_on_initial_3x3_near_chunks() {
        let world = Sandbox::new_region(42).expect("regional sandbox");
        let mut exp = Expedition::test_instance(world);
        let center = exp.world.player().chunk();
        assert!(!initial_3x3_near_chunks_ready(&exp));

        // Partial 1x1 center chunk is NOT enough — must wait for all 9 (3x3) Near chunks.
        exp.views.insert(
            center,
            ChunkView {
                entity: Entity::PLACEHOLDER,
                lod: Lod::Near,
            },
        );
        assert!(!initial_3x3_near_chunks_ready(&exp));

        for dy in -1..=1 {
            for dx in -1..=1 {
                let coord = ChunkCoord::new(center.x + dx, center.y + dy);
                if (dx, dy) != (1, 1) {
                    exp.views.insert(
                        coord,
                        ChunkView {
                            entity: Entity::PLACEHOLDER,
                            lod: Lod::Near,
                        },
                    );
                }
            }
        }
        assert!(
            !initial_3x3_near_chunks_ready(&exp),
            "8/9 chunks must keep LoadingOverlay visible to prevent void pop-in"
        );

        exp.views.insert(
            ChunkCoord::new(center.x + 1, center.y + 1),
            ChunkView {
                entity: Entity::PLACEHOLDER,
                lod: Lod::Near,
            },
        );
        assert!(initial_3x3_near_chunks_ready(&exp));
    }
}
