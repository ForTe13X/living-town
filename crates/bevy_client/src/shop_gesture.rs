//! A shoulder and hand beat for the current speaker. The wrist never
//! targets the other person. Keep the original clip underneath it, with
//! the elbow leading and the wrist unwinding a little later.
use super::{arm_frames, palm_basis, smooth, window};
use bevy::prelude::*;
use sandbox_world::inhabitants::bonds::{Answer, SocialAction};

#[derive(Default)]
pub(in super::super) struct Response {
    last: Option<(u64, Entity)>,
    elbow: f32,
    hand: f32,
    settled: f32,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Gesture {
    pub weight: f32,
    elbow: f32,
    hand: f32,
}

impl Response {
    // Read the actual reply. Highlighting a row, a preview and a passing
    // greeting never initiate this gesture.
    pub(super) fn sample(
        &mut self,
        e: &crate::Expedition,
        partner: Entity,
        dt: f32,
        occupied: bool,
    ) -> Option<Gesture> {
        if !e.visit.open() || self.last != Some((e.view_restore_epoch, partner)) {
            *self = Self::default();
            if !e.visit.open() {
                return None;
            }
            self.last = Some((e.view_restore_epoch, partner));
        }
        // A new controller choice can interrupt a line on any frame.
        // Carry only the motion into the cut. At contact the dedicated
        // grasp owns this arm completely.
        let (mut elbow, mut hand) = (0., 0.);
        if !occupied && let Some((t, news)) = e.visit.reply() {
            let amount = match e.visit.personal_line().map(|(p, _)| p) {
                Some(r) if r.answer != Answer::Welcome || r.action == SocialAction::StepBack => 0.,
                Some(r) if r.action.romantic() => 0.44,
                Some(_) => 0.89,
                None if news => 1.,
                None => 0.90,
            };
            elbow = amount * window(t, 0.165, 0.631, 0.91, 1.54);
            hand = amount * window(t, 0.221, 0.70, 0.98, 1.61);
        }
        let speed = if occupied { 16. } else { 19. };
        let amount = 1. - (-speed * dt.clamp(0., 0.25)).exp();
        self.elbow += (elbow - self.elbow) * amount;
        self.hand += (hand - self.hand) * amount;
        self.settled = (self.settled + dt).min(1.);
        Some(Gesture {
            weight: 0.89 * smooth(self.settled, 0.11, 0.54),
            elbow: self.elbow,
            hand: self.hand,
        })
    }
}

impl Gesture {
    // Angles are solved in the speaker's own frame. Construct a flexed
    // resting elbow first, then open the palm during the spoken phrase.
    // Using directions preserves the two measured bone lengths.
    fn directions(self) -> [Vec3; 4] {
        let blend = |a: Vec3, b: Vec3, w: f32| a.normalize().lerp(b.normalize(), w).normalize();
        let u = self.elbow;
        let v = self.hand;
        [
            Vec3::new(-0.195 - 0.105 * u, -1., 0.118 - 0.285 * u).normalize(),
            blend(
                Vec3::new(0.012, -0.90, -0.38),
                Vec3::new(0.285, 0.802, -0.855),
                u,
            ),
            blend(
                Vec3::new(0.89, 0.067, -0.305),
                Vec3::new(0.39, 0.95, 0.22),
                v,
            ),
            blend(
                Vec3::new(0.066, -0.81, -0.247),
                Vec3::new(0.56, 0.444, -0.804),
                v,
            ),
        ]
    }

    pub(super) fn rotations(self, parent: Quat, visitor_direction: Vec3) -> Option<[Quat; 3]> {
        let yaw = Quat::from_rotation_y(visitor_direction.x.atan2(visitor_direction.z));
        let [upper, fore, normal, along] = self.directions().map(|v| yaw * v);
        let hand = palm_basis(normal, along)?;
        let (arm, wrist) = arm_frames(upper, fore, hand)?;
        Some([
            parent.inverse() * arm,
            arm.inverse() * wrist,
            wrist.inverse() * hand,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaker_opens_one_hand_without_reaching_the_visitor() {
        for axis in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z] {
            let mut previous: Option<[Quat; 3]> = None;
            for i in 0..=50 {
                let t = i as f32 / 50.;
                let pose = Gesture {
                    weight: 1.,
                    elbow: t,
                    hand: t * t * (2. - t),
                };
                let joints = pose
                    .rotations(Quat::IDENTITY, axis)
                    .expect("the reply keeps a finite, flexed arm");
                assert!(joints.iter().all(|q| q.is_normalized()));
                if let Some(before) = previous {
                    for (a, b) in before.iter().zip(joints) {
                        assert!(a.angle_between(b) < 0.125);
                    }
                }
                previous = Some(joints);
                let [a, b, c] = joints;
                let shoulder = axis.cross(Vec3::Y) * 0.18;
                let elbow = shoulder + a * Vec3::Y * 0.248;
                let wrist = elbow + a * b * Vec3::Y * 0.227;
                let tip = wrist + a * b * c * Vec3::Y * 0.16;
                assert!(tip.dot(axis) > -0.45 && tip.dot(axis) < 0.);
                assert!(wrist.with_y(0.).length() > 0.197);
                if i == 50 {
                    assert!((a * b * c * Vec3::X).y > 0.61);
                    assert!(tip.y > -0.14);
                }
            }
        }
    }
}
