//! HM08 has a single finger group plus an independent thumb. Set their
//! local rotations against the bind pose. Adding curl to the idle clip
//! folds the fingertips through the crust.
use super::{ArmLayer, Limb, palm_basis};
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Digits {
    fingers: Quat,
    thumb: Quat,
}

impl Digits {
    fn local(fingers: [f32; 4], thumb: [f32; 4]) -> Self {
        Self {
            fingers: Quat::from_array(fingers).normalize(),
            thumb: Quat::from_array(thumb).normalize(),
        }
    }

    // Measured from the finger and thumb clusters in hand space. The larger
    // loaf needs a wider span than a half-width unit on a crowded tray.
    pub(super) fn pinch(wide: f32) -> Self {
        let small = Self::local([-0.134, 0.173, 0.236, 0.947], [-0.018, 0.494, 0.577, 0.650]);
        let large = Self::local([-0.113, 0.188, 0.123, 0.968], [-0.011, 0.409, 0.682, 0.607]);
        Self {
            fingers: small.fingers.slerp(large.fingers, wide),
            thumb: small.thumb.slerp(large.thumb, wide),
        }
    }

    pub(in super::super) fn handle_basis() -> Quat {
        Self::handle().fingers
    }

    pub(in super::super) fn opening_basis() -> Quat {
        Self::open().fingers
    }

    pub(super) fn open() -> Self {
        Self::local(
            [-0.093, -0.178, 0.050, 0.978],
            [0.067, -0.470, -0.416, 0.776],
        )
    }

    /// A courteous refusal keeps the thumb closer to the index while
    /// the last two fingers fold in. Do not change the grasp or clasp.
    pub(super) fn decline(soften: f32) -> Self {
        let mut pose = Self::open();
        pose.thumb = Quat::from_rotation_z(0.119 + 0.034 * soften)
            * Quat::from_rotation_x(-0.166 - 0.074 * soften)
            * pose.thumb;
        pose
    }

    /// Bring the pads slightly in and both thumbs around the outside.
    /// The left and right chains have opposite local palm normals.
    pub(super) fn clasp(self, partner: bool) -> Self {
        let side = if partner { -1. } else { 1. };
        Self {
            fingers: Quat::from_rotation_z(0.069 * side) * self.fingers,
            thumb: Quat::from_rotation_x(0.42) * Quat::from_rotation_z(-0.50 * side) * self.thumb,
        }
    }

    pub(super) fn handle() -> Self {
        Self::local(
            [-0.192, -0.104, -0.600, 0.770],
            [-0.088, -0.604, -0.330, 0.720],
        )
    }

    pub(super) fn apply(
        self,
        arm: &Limb,
        weight: f32,
        layer: &mut ArmLayer,
        transforms: &mut Query<&mut Transform>,
    ) {
        if weight <= 0. {
            return;
        }
        for (entity, rotation) in [(arm.bones[3], self.fingers), (arm.bones[4], self.thumb)] {
            if let Some(e) = entity {
                layer.overlay(e, rotation, weight, transforms);
            }
        }
    }
}

// One rigid orientation and anchor per actual wrist. The two hands touch
// opposite ends of the loaf. They agree on one centre before weight changes.
#[derive(Clone, Copy)]
pub(super) struct Support {
    pub palm: Quat,
    pub digits: Digits,
    // Wrist to centre, in the loaf's frame, in metres.
    offset: Vec3,
}

impl Support {
    pub(super) fn new(receiver: bool, long: bool, scale: f32) -> Option<Self> {
        let sign = if receiver { -1. } else { 1. };
        let palm = palm_basis(-sign * Vec3::Y, sign * (Vec3::Z - Vec3::X * 0.11))?;
        let digits = if !receiver {
            Digits::local(
                [-0.083, 0.202, -0.025, 0.975],
                [-0.019, 0.564, 0.414, 0.714],
            )
        } else if long {
            Digits::local(
                [-0.093, -0.198, -0.026, 0.975],
                [0.031, -0.530, -0.462, 0.711],
            )
        } else {
            Digits::local(
                [-0.103, -0.171, -0.006, 0.980],
                [0.229, -0.423, -0.364, 0.798],
            )
        };
        // Depth of the underside, pad thickness, and hand length. Scale
        // the skeleton measurements, never the bread the other person holds.
        let depth = 0.046 + scale * if long { 0.019 } else { 0.016 };
        let along = scale * if long { 0.126 } else { 0.107 };
        let anchor = Vec3::new(-sign * depth, along, 0.);
        // Opposed thumbs touch the same side of the crust. The last
        // 1.7 mm of clearance belongs to the finger pads on both rigs.
        let seat = Vec3::new(-0.006, 0., -0.082) * sign + Vec3::new(-0.0017, -0.0016, 0.);
        Some(Self {
            palm,
            digits,
            offset: palm * anchor - seat,
        })
    }

    pub(super) fn wrist(self, center: Vec3, basis: Quat) -> Vec3 {
        center - basis * self.offset
    }

    pub(super) fn loaf(self, hand: GlobalTransform) -> Transform {
        let rot = (hand.rotation() * self.palm.inverse()).normalize();
        Transform::from_translation(hand.translation() + rot * self.offset).with_rotation(rot)
    }
}

#[test]
fn the_declining_thumb_eases_in_and_stays_clear_of_the_fingers() {
    let angle = |d: Digits| (d.thumb * Vec3::Y).angle_between(d.fingers * Vec3::Y);
    let start = angle(Digits::open());
    let shake = angle(Digits::decline(0.));
    let release = angle(Digits::decline(1.));
    assert!(release > 0.54 && release < shake && shake < start - 0.17);
}

#[test]
fn supports_agree_before_the_giver_lets_go() {
    for turn in 0..4 {
        let q = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        let target = Vec3::new(11., 42.4, 7.2);
        let mut last = None;
        for (receiver, long, scale) in [(false, true, 1.), (true, false, 0.96), (true, true, 1.05)]
        {
            let s = Support::new(receiver, long, scale)
                .expect("supported palm and loaf axes are independent");
            let wrist = s.wrist(target, q);
            if let Some(giver) = last {
                assert!(wrist.distance(giver) > 0.38);
            } else {
                last = Some(wrist);
            }
            let hand = Transform::from_translation(wrist)
                .with_rotation(q * s.palm)
                .with_scale(Vec3::splat(scale));
            let pose = s.loaf(GlobalTransform::from(hand));
            assert!(pose.translation.distance(target) < 0.00001);
            assert!(pose.rotation.angle_between(q) < 0.002);
            assert!(s.digits.fingers.is_normalized() && s.digits.thumb.is_normalized());
        }
    }
}
