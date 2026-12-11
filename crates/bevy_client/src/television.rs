//! Receiver controls and original station audio for an occupied room.
use super::{
    Expedition,
    footfall_audio::{Cue, RATE, Sound},
    sound,
};
use bevy::prelude::*;
use sandbox_world::television::{TelevisionChannel, TelevisionControl, TelevisionState};

pub(super) fn hint(state: TelevisionState) -> String {
    if state.powered {
        format!(
            "{}   {:.0}%   /   V Power   Y Tune   - / + Volume",
            state.channel.label(),
            state.volume * 100.
        )
    } else {
        "Television off   /   V Power".into()
    }
}

pub(super) fn keyboard(keys: &ButtonInput<KeyCode>, exp: &mut Expedition) {
    for (key, control) in [
        (KeyCode::KeyV, TelevisionControl::Power),
        (KeyCode::KeyY, TelevisionControl::NextChannel),
        (KeyCode::Minus, TelevisionControl::Quieter),
        (KeyCode::Equal, TelevisionControl::Louder),
    ] {
        if keys.just_pressed(key) {
            operate(exp, control);
        }
    }
}

pub(super) fn operate(exp: &mut Expedition, control: TelevisionControl) -> Option<TelevisionState> {
    let state = exp.world.control_television(control)?;
    let cue = match control {
        TelevisionControl::Power if state.powered => Some(Cue::TelevisionOn),
        TelevisionControl::Power => Some(Cue::TelevisionOff),
        TelevisionControl::NextChannel => Some(Cue::TelevisionTune),
        _ => None,
    };
    if let Some(cue) = cue {
        sound(exp, cue);
    }
    exp.status = hint(state);
    Some(state)
}

pub(super) fn broadcast(exp: &mut Expedition, previous: &mut Option<u64>) {
    let tick = exp.world.inhabitant_tick();
    if previous.replace(tick) == Some(tick) || !tick.is_multiple_of(2) {
        return;
    }
    if let Some((station, volume)) = exp.world.audible_television() {
        exp.sounds
            .push(Sound::new(Cue::Broadcast(station, volume), None));
    }
}

/// Short original analogue station identifiers. Integer envelopes keep the native recorder
/// and ordinary playback on the same PCM, including the listener's distance attenuation.
pub(super) fn station_audio(station: TelevisionChannel, gain: u8) -> Vec<i16> {
    let melody = match station {
        TelevisionChannel::Weather => [660, 825, 0, 0],
        TelevisionChannel::Local => [330, 0, 440, 495],
        TelevisionChannel::Music => [220, 277, 330, 294],
    };
    let beat = RATE as usize / 11;
    let mut pcm = vec![0; melody.len() * beat];
    for (note, &hz) in melody.iter().enumerate().filter(|(_, hz)| **hz > 0) {
        for (i, out) in pcm[note * beat..(note + 1) * beat].iter_mut().enumerate() {
            let phase = ((i as u32 * hz) % RATE) as i32;
            let shape = (phase - RATE as i32 / 2).abs() * 4 - RATE as i32;
            let envelope = i.min(120).min((beat - i) / 3) as i32;
            *out = (shape * envelope / 120 * i32::from(gain) / 56) as i16;
        }
    }
    pcm
}
