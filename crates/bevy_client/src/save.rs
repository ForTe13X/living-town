//! Save/restore atomic persistence and epoch advancement.
#![warn(clippy::unwrap_used)]

use crate::{CameraOnly, Expedition, streaming::StreamingState, world_fxaa};
use bevy::anti_alias::fxaa::Fxaa;
use bevy::prelude::*;

#[path = "save_slot.rs"]
mod slot;
pub use slot::{MAX_SAVE_BYTES, load_world, read_save, save_world};
pub(crate) use slot::{play_path, slot_exists};

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, _app: &mut App) {
        // Save and F9 restore run through `crate::input` using `save_expedition` and `restore`.
    }
}

pub fn save_expedition(expedition: &mut Expedition) -> bool {
    match save_world(&expedition.world, &expedition.save_path) {
        Ok(()) => {
            expedition.status = "Expedition saved.".into();
            true
        }
        Err(error) => {
            expedition.status = format!("Save failed: {error}");
            false
        }
    }
}

pub fn restore(commands: &mut Commands, expedition: &mut Expedition) -> bool {
    restore_with_streaming(commands, expedition, None)
}

pub fn restore_with_streaming(
    commands: &mut Commands,
    expedition: &mut Expedition,
    streaming: Option<&mut StreamingState>,
) -> bool {
    match slot::read_slot(&expedition.save_path, Some(&expedition.world)) {
        Ok(mut world) => {
            if expedition.ordinary_play {
                world.economy_mut().ensure_player_account(12_000);
            }
            // A warm in-shop F9 used to expose an empty chunk while the worker
            // rebuilt the same walls and floor. Keep only a fully backed view
            // of the same loaded store. The epoch still invalidates inventory,
            // cast, display bindings and all outstanding background requests.
            let keep_scenery = crate::shop_encounter::in_shop(expedition)
                && !expedition.force_exterior
                && world.player_level() == 0
                && expedition.render_origin == world.player().chunk().origin()
                && expedition.dirty.is_empty()
                && expedition.views.contains_key(&world.player().chunk())
                && expedition
                    .views
                    .keys()
                    .all(|coord| expedition.world.has_resident_chunk(*coord))
                && crate::streaming::active_building(&world).is_some_and(|id| {
                    crate::streaming::active_building(&expedition.world) == Some(id)
                })
                && world.adopt_matching_scenery(&mut expedition.world);
            if !keep_scenery {
                for (_, view) in std::mem::take(&mut expedition.views) {
                    commands.entity(view.entity).try_despawn();
                }
            }
            let previous_fxaa = expedition.uses_world_fxaa();
            expedition.world = world;
            let next_fxaa = expedition.uses_world_fxaa();
            if previous_fxaa != next_fxaa {
                commands.queue(move |world: &mut World| {
                    let Ok(camera) = world.query_filtered::<Entity, CameraOnly>().single(world)
                    else {
                        return;
                    };
                    let mut camera = world.entity_mut(camera);
                    if next_fxaa {
                        camera.insert(world_fxaa());
                    } else {
                        camera.remove::<Fxaa>();
                    }
                });
            }
            expedition.desk_draft = None;
            expedition.view_restore_epoch = expedition.view_restore_epoch.wrapping_add(1);
            if let Some(streaming) = streaming {
                streaming.advance_epoch(expedition.view_restore_epoch);
            }
            expedition.sounds.clear();
            expedition.visited.clear();
            expedition.room_camera_turn = 0;
            expedition.step_cooldown = 0.0;
            expedition.plant_motion = None;
            expedition.shelf_reach = None;
            expedition.getting_up = None;
            expedition.bread = Default::default();
            expedition.visit = Default::default();
            expedition.wall_transfer = None;
            expedition.render_origin = expedition.world.player().chunk().origin();
            expedition.dirty.clear();
            expedition.path.clear();
            expedition.camera_snap = true;
            expedition.camera_focus = None;
            expedition.stair_motion = None;
            expedition.door_transfer = None;
            expedition.status = "Expedition restored.".into();
            true
        }
        Err(error) => {
            expedition.status = format!("Load failed: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VisitedChunks;
    use sandbox_world::Sandbox;
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::fs::{self, File};
    use worldgen::ChunkCoord;

    #[test]
    fn back_to_back_save_world_succeeds_100_times_and_read_save_enforces_size_limit() {
        let dir = std::env::temp_dir().join(format!("save-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create save test dir");
        let path = dir.join("expedition.json");
        let world = Sandbox::new(11);
        for _ in 0..100 {
            save_world(&world, &path).expect("save_world should succeed");
        }
        assert!(load_world(&path).is_ok());

        let oversized = dir.join("oversized.json");
        let file = File::create(&oversized).expect("create oversized test file");
        file.set_len(MAX_SAVE_BYTES as u64 + 1)
            .expect("extend oversized test file");
        assert!(read_save(&oversized).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_resets_session_state_and_advances_view_restore_epoch() {
        let dir = std::env::temp_dir().join(format!("restore-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create restore test dir");
        let save_path = dir.join("expedition.json");
        let world = Sandbox::new(11);
        save_world(&world, &save_path).expect("save_world before restore");

        let mut app = App::new();
        app.insert_resource(Expedition {
            world,
            views: BTreeMap::new(),
            dirty: BTreeSet::from([ChunkCoord::new(1, 0)]),
            path: VecDeque::new(),
            save_path,
            capture_dir: dir.clone(),
            capture_image: None,
            status: "Before restore".into(),
            step_cooldown: 0.5,
            visited: VisitedChunks::from_iter([ChunkCoord::new(1, 0)]),
            render_origin: ChunkCoord::new(0, 0).origin(),
            camera_scale: 1.0,
            zoom: 1.0,
            camera_focus: None,
            studio_camera_offset: None,
            room_camera_turn: 3,
            camera_turn_override: None,
            camera_orbit_deg: 0.0,
            camera_orbit_elapsed: 0.0,
            camera_mode: crate::CameraMode::Orthographic,
            archviz_fov_deg: 46.0,
            archviz_eye_height_m: 1.55,
            archviz_walk_distance_m: crate::WALK_CAMERA_DISTANCE_M,
            archviz_yaw_deg: None,
            archviz_pitch_deg: 0.0,
            foreground_cutaways_enabled: true,
            force_exterior: false,
            stair_motion: None,
            door_transfer: None,
            plant_motion: None,
            shelf_reach: None,
            getting_up: None,
            bread: Default::default(),
            visit: Default::default(),
            wall_transfer: None,
            desk_draft: None,
            sounds: vec![crate::footfall_audio::Sound {
                cue: crate::footfall_audio::Cue::Open,
                enclosure: 0,
            }],
            ordinary_play: true,
            hotel_camera: false,
            archived_suite_camera: false,
            survey_label: None,
            distance_walked: 0,
            evictions: 0,
            origin_shifts: 0,
            camera_snap: false,
            proc_interior: None,
            castle_focus: None,
            view_restore_epoch: 2,
        });
        app.init_resource::<StreamingState>();
        app.add_systems(
            Update,
            |mut commands: Commands,
             mut expedition: ResMut<Expedition>,
             mut streaming: ResMut<StreamingState>| {
                assert!(restore_with_streaming(
                    &mut commands,
                    &mut expedition,
                    Some(&mut streaming)
                ));
            },
        );
        app.update();

        let expedition = app.world().resource::<Expedition>();
        let streaming = app.world().resource::<StreamingState>();
        assert_eq!(expedition.view_restore_epoch, 3);
        assert_eq!(streaming.request_epoch(), 3);
        assert!(expedition.desk_draft.is_none());
        assert!(expedition.sounds.is_empty());
        assert!(expedition.visited.is_empty());
        assert!(expedition.dirty.is_empty());
        assert_eq!(expedition.room_camera_turn, 0);
        assert_eq!(expedition.status, "Expedition restored.");

        let _ = fs::remove_dir_all(&dir);
    }
}
