//! Non-blocking startup loading screen backed by `AsyncComputeTaskPool`.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use std::time::Instant;

use crate::{Expedition, INK, PANEL, streaming::StreamingState};

#[derive(Component)]
pub struct LoadingOverlay;

#[derive(Resource)]
pub struct LoadingState {
    pub ready: bool,
    pub error: Option<String>,
    pub started: Instant,
}

impl Default for LoadingState {
    fn default() -> Self {
        Self {
            ready: false,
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
    loading.is_none_or(|state| state.ready) && expedition.is_some()
}

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadingState>()
            .add_systems(Startup, spawn_loading_overlay)
            .add_systems(Update, poll_loading_task);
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
            Text::new("Preparing regional world..."),
            TextFont::from_font_size(18.0),
            TextColor(INK),
        ));
}

fn poll_loading_task(
    mut commands: Commands,
    mut loading: ResMut<LoadingState>,
    mut pending: Option<ResMut<PendingWorldBuild>>,
    mut streaming: Option<ResMut<StreamingState>>,
    existing: Option<Res<Expedition>>,
    overlays: Query<Entity, With<LoadingOverlay>>,
    mut exit: MessageWriter<AppExit>,
) {
    if loading.ready {
        return;
    }
    if existing.is_some() && pending.is_none() {
        loading.ready = true;
        return;
    }
    let Some(pending) = pending.as_deref_mut() else {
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
    for entity in &overlays {
        commands.entity(entity).despawn();
    }
    match result {
        Ok(expedition) => {
            if let Some(streaming) = streaming.as_deref_mut() {
                streaming.advance_epoch(expedition.view_restore_epoch);
            }
            commands.insert_resource(expedition);
            commands.run_system_cached(crate::setup);
            commands.run_system_cached(crate::assembly_view::inhabited::enable);
            commands.run_system_cached(crate::hud::setup_hud);
            loading.ready = true;
            info!(
                target: "startup",
                "Loading overlay cleared in {:.3} s",
                loading.started.elapsed().as_secs_f32()
            );
        }
        Err(err) => {
            eprintln!("World initialization failed: {err}");
            loading.error = Some(err);
            exit.write(AppExit::error());
        }
    }
}
