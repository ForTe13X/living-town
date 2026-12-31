//! Both casts use the same articulated hand. The thumb leaves the
//! metacarpus at an angle and must oppose the fingers across the palm.
use bevy::prelude::Quat;

/// The wrist's +X points across the palm on both hands. Unlike flexion
/// and roll, a bend toward the little finger has the same local sign.
pub(crate) fn wrist_rotation(right: bool, flex: f32, roll: f32, deviation: f32) -> Quat {
    let flex = if right { flex } else { -flex };
    (Quat::from_rotation_z(flex) * Quat::from_rotation_y(roll) * Quat::from_rotation_x(deviation))
        .normalize()
}

pub(crate) fn finger_rotation(
    right: bool,
    digit: u8,
    phalanx: u8,
    curl: f32,
    gather: f32,
    thumb: f32,
) -> Quat {
    let curl = curl.clamp(0., 1.);
    let grip =
        0.7 * ((curl - 0.35) / 0.50).clamp(0., 1.) + 0.3 * ((thumb - 0.45) / 0.23).clamp(0., 1.);
    // Beyond the authored grip use the remaining range for loose hands.
    // Gather at the knuckles only. The little finger is much shorter and
    // needs more rotation to come alongside the ring finger.
    let settle = (gather - 1.).clamp(0., 1.);
    let gather = gather.clamp(0., 1.);
    let (adduct, flex) = if digit == 0 {
        // Swing the metacarpal down the palm before closing the two
        // distal joints. Using a finger's flexion axis here sends the tip
        // backwards past the wrist when someone picks up a mug.
        match phalanx {
            1 => (
                (-0.16 - 0.44 * grip) * (0.8 + 0.2 * gather),
                -0.48 + 0.30 * grip,
            ),
            2 => (-0.075 * (0.25 + grip), 0.14 * grip),
            _ => (-0.11 * (0.25 + grip), 0.07 + 0.18 * grip),
        }
    } else {
        // The sculpt already carries an arc in the resting fingers.
        // Keep that arc, with most closing motion in the middle joint.
        let (spread, rest_turn, gain) = match digit {
            1 => (-0.15, -0.16, 0.79),
            2 => (0.035, 0.03, 0.95),
            3 => (0.159, 0.128, 1.07),
            _ => (0.215, 0.30, 1.17),
        };
        let joint = match phalanx {
            1 => 0.85,
            2 => 1.17,
            _ => 0.72,
        };
        let turn = if phalanx == 1 {
            (spread + settle * rest_turn) * (0.92 + 0.12 * grip) * gather
        } else {
            0.
        };
        // An unclenched hand folds from the little finger inward.
        // Keep tool grips and contact fingers on the authored arc.
        let cascade = match digit {
            1 => -0.022,
            2 => -0.006,
            3 => 0.024,
            _ => 0.056,
        };
        let extra = settle
            * cascade
            * match phalanx {
                1 => 0.48,
                2 => 1.,
                _ => 0.56,
            };
        (
            turn,
            (curl * (0.53 + 0.49 * grip) * gain * joint + extra).min(1.10),
        )
    };
    let mirror = if right { 1. } else { -1. };
    (Quat::from_rotation_x(adduct) * Quat::from_rotation_z(mirror * flex)).normalize()
}
