//! Audio cue message routing and footfall/environment sound dispatch.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;

use crate::{assembly_view, footfall_audio, native_movie};

pub use footfall_audio::SpatialInteractionCue;

#[derive(Message, Clone, Copy, Debug)]
pub struct SoundCueMessage(pub(crate) footfall_audio::Cue);

pub struct AudioPlugin {
    pub enable_sound_bank: bool,
}

impl Default for AudioPlugin {
    fn default() -> Self {
        Self {
            enable_sound_bank: true,
        }
    }
}

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<footfall_audio::LiveAcoustics3dState>()
            .add_message::<footfall_audio::ResidentFootfall>()
            .add_message::<footfall_audio::SpatialSound>()
            .add_message::<footfall_audio::SpatialInteractionCue>()
            .add_message::<SoundCueMessage>();
        if self.enable_sound_bank {
            app.add_systems(Startup, footfall_audio::setup);
        }
        app.add_systems(
            PostUpdate,
            (
                footfall_audio::dispatch,
                footfall_audio::dialogue_voice,
                footfall_audio::movie_cues,
            )
                .chain()
                .after(bevy::transform::TransformSystems::Propagate)
                .after(assembly_view::inhabited::sync)
                .run_if(crate::loading::world_ready)
                .run_if(native_movie::fixed::gameplay_step),
        );
    }
}
