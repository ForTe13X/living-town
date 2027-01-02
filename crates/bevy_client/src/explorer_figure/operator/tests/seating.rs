use super::*;
use crate::{
    assembly_view::{BodyContact, Eating, SeatTransfer},
    explorer_figure::footing,
};
use std::f32::consts::{FRAC_PI_2, PI};

// Test the tapered outlines in the floor plane. A distance between
// ankles alone misses a crossing toe when the inside shoe swivels.
fn separated(a: &[Vec3; 5], b: &[Vec3; 5]) -> bool {
    [a, b].into_iter().any(|outline| {
        (0..outline.len()).any(|i| {
            let edge = outline[(i + 1) % outline.len()] - outline[i];
            let axis = Vec3::Y.cross(edge);
            let span = |foot: &[Vec3; 5]| {
                let d = foot.map(|p| p.dot(axis));
                (
                    d.into_iter().fold(f32::INFINITY, f32::min),
                    d.into_iter().fold(f32::NEG_INFINITY, f32::max),
                )
            };
            let (lo, hi) = span(a);
            let (left, right) = span(b);
            hi < left || right < lo
        })
    })
}

#[test]
fn seated_transfers_ground_both_shoes_before_lowering_the_hips() {
    let mut peak = 0_f32;
    let mut grip_error = 0_f32;
    let chairs = Eating::places()
        .into_iter()
        .map(|seat| (seat, ActorPosture::SitTable));
    let fixtures = BodyContact::washroom_seats().map(|seat| (seat, ActorPosture::UseToilet));
    for (seat, posture) in chairs.chain(fixtures) {
        for height in [0.89, 1., 1.13] {
            for turn in [0., FRAC_PI_2, -FRAC_PI_2, PI] {
                let across = Quat::from_rotation_y(seat.yaw) * Vec3::X;
                let offset = -seat.horizontal().dot(across);
                let side = if offset.abs() > 0.18 {
                    offset.signum()
                } else if turn < 0. {
                    -1.
                } else {
                    1.
                };
                let mut loaded: Option<[Vec3; 2]> = None;
                let mut previous: Option<(Vec3, [Vec3; 2])> = None;
                for i in 0..=80 {
                    let phase = i as f32 / 80.;
                    let mut pose = PlayerCc0Pose {
                        root_yaw: seat.yaw + turn,
                        ..default()
                    };
                    Seating {
                        contact: seat,
                        phase,
                        side,
                        posture,
                        meal: None,
                        media: false,
                    }
                    .apply(&mut pose, height);

                    let rotation = Quat::from_rotation_y(pose.root_yaw);
                    let mut supported = false;
                    let feet = [false, true].map(|right| {
                        let ([hip, knee, ankle], axes) = leg_chain(&pose, right);
                        // Check both hands. The hand away from the grip
                        // can cut straight through the rising thigh.
                        let hand = rotation.inverse() * (pad(&pose, right) - pose.root_offset);
                        let thigh = knee - hip;
                        let t = ((hand - hip).dot(thigh) / thigh.length_squared()).clamp(0., 1.);
                        let gap = hand.distance(hip.lerp(knee, t));
                        assert!(gap > 0.07, "hand inside thigh at {seat:?}, {phase}: {gap}");
                        if i == 80 {
                            assert!(hand.distance(knee) < 0.18, "hand missed lap at {seat:?}");
                        }
                        let sole = footing::sole(ankle * height, axes, right, height);
                        let bottom = sole
                            .into_iter()
                            .map(|p| p.y + pose.root_offset.y)
                            .reduce(f32::min)
                            .unwrap();
                        assert!(bottom > -0.001, "buried {bottom} at {seat:?}, {phase}");
                        supported |= bottom < 0.001;
                        (pose.root_offset + rotation * ankle * height, sole)
                    });
                    assert!(
                        separated(&feet[0].1, &feet[1].1),
                        "overlapping shoes at {phase}, {seat:?}, height={height}, turn={turn}"
                    );
                    let boots = feet.map(|(ankle, _)| ankle);
                    assert!(supported, "floating at {seat:?}, {phase}");
                    if let Some(rail) = seat.backrest {
                        let facing = Quat::from_rotation_y(seat.yaw);
                        let shift = facing * Vec3::Z * rail.pull * SeatTransfer::extension(phase);
                        let right = side > 0.;
                        let actual =
                            pose.root_offset + (pad(&pose, right) - pose.root_offset) * height;
                        if (SeatTransfer::GRASP..=SeatTransfer::RELEASE).contains(&phase) {
                            let target = rail.grips[usize::from(!right)] - shift;
                            grip_error = grip_error.max(actual.distance(target));
                        }
                        // A released hand travels with the turning body.
                        // A flip at the elbow used to send it back across
                        // the chair in one sample (1/80 of the transfer).
                        if let Some((hand, feet)) = previous.replace((actual, boots))
                            && (SeatTransfer::RELEASE..BodyContact::SEAT_LANDING).contains(&phase)
                        {
                            assert!(
                                actual.distance(hand) < 0.15,
                                "hand jumped after release at {phase}, {seat:?}"
                            );
                            for (boot, last) in boots.into_iter().zip(feet) {
                                assert!(
                                    boot.distance(last) < 0.17,
                                    "shoe jumped in turn at {phase}, {seat:?}"
                                );
                            }
                        }
                        // The pelvis cannot cross the back on the way
                        // into or out of a dining chair.
                        let center = (rail.grips[0] + rail.grips[1]) * 0.5 - shift;
                        let rel = facing.inverse() * (pose.root_offset - center);
                        assert!(
                            rel.x.abs() > 0.31 || rel.z.abs() > 0.13,
                            "backrest {rel:?} {seat:?} {phase}"
                        );
                        if phase >= SeatTransfer::SLIDE {
                            let hips = pose.root_offset
                                + rotation * (SPINE[0] + pose.hips_delta_pos) * height;
                            let target = seat.horizontal().with_y(seat.hips_y()) - shift;
                            assert!(
                                hips.distance(target) < 0.001,
                                "slip off cushion {hips:?}, {target:?}"
                            );
                        }
                    }
                    if phase >= BodyContact::SEAT_LANDING
                        && (seat.backrest.is_none() || phase <= SeatTransfer::SLIDE)
                    {
                        let planted = loaded.get_or_insert(boots);
                        for (here, first) in boots.into_iter().zip(planted.iter()) {
                            peak = peak.max(here.distance(*first));
                        }
                    }
                    if i == 0 {
                        assert!(pose.root_offset.length() < 0.001);
                        assert!(!pose.is_seated);
                    }
                    if i == 80 {
                        let hips =
                            pose.root_offset + rotation * (SPINE[0] + pose.hips_delta_pos) * height;
                        let target = seat.horizontal().with_y(seat.hips_y());
                        assert!((hips - target).length() < 0.001, "{hips:?} != {target:?}");
                        assert!(pose.is_seated);
                    }
                }
            }
        }
    }
    assert!(grip_error < 0.002, "fingertip missed by {grip_error} m");
    assert!(peak < 0.001, "shoes slid {peak} m during the squat");
}
