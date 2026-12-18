//! Resolve the eyeline after the clip, head and torso have moved. The two
//! pupils converge on one point in the set. No look-at changes the head.
use super::super::ActorHeadGazeBound;
use super::{Exchange, window};
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Socket {
    id: Entity,
    center: Vec3,
    parent: Quat,
}

impl Socket {
    pub(super) fn sample(
        id: Entity,
        parent: GlobalTransform,
        eye: &ActorHeadGazeBound,
    ) -> Option<Self> {
        if eye.center_in_joint == Vec3::ZERO {
            return None;
        }
        let center =
            parent.transform_point(eye.base_translation + eye.base_rot * eye.center_in_joint);
        Some(Self {
            id,
            center,
            parent: parent.rotation(),
        })
    }

    pub(super) fn midpoint(&self, other: &Self, reference: Vec3) -> Option<Vec3> {
        ((0.035_f32.powi(2)..0.13_f32.powi(2))
            .contains(&self.center.distance_squared(other.center))
            && self.center.distance_squared(reference) < 0.64)
            .then(|| self.center.midpoint(other.center))
    }

    pub(super) fn attend(
        &self,
        target: Vec3,
        weight: f32,
        eyes: &mut Query<(Entity, &ChildOf, &mut ActorHeadGazeBound)>,
        transforms: &mut Query<&mut Transform>,
    ) {
        if weight <= 0. {
            return;
        }
        let Ok((_, _, mut joint)) = eyes.get_mut(self.id) else {
            return;
        };
        let Ok(mut tf) = transforms.get_mut(self.id) else {
            return;
        };
        let relative = self.parent.inverse() * (target - self.center);
        let Some(want) = direct(joint.base_rot, relative) else {
            return;
        };
        let next = tf.rotation.slerp(want, weight).normalize();
        tf.translation = crate::character_gaze::pivot_translation(
            joint.base_translation,
            joint.base_rot,
            next,
            tf.scale,
            joint.center_in_joint,
        );
        tf.rotation = next;
        // The regular overlay must still recognise its own writes on paused clips.
        joint.last_written_translation = tf.translation;
        joint.last_written_rot = next;
    }
}

fn crust(center: Vec3) -> Vec3 {
    center + Vec3::Y * 0.040
}

// A lower or off-axis approach can outrun the eye joints. The actor
// already leans towards the parcel. Give just the residual swing to the
// head, with a little room for convergence in the last part of the reach.
// The endpoints are in the head frame, in metres about the head pivot.
fn share_swing(eyes: Vec3, forward: Vec3, aim: Vec3, weight: f32) -> Option<Quat> {
    if !weight.is_finite() || weight <= 0. {
        return None;
    }
    let forward = forward.try_normalize()?;
    let mut swing = Quat::IDENTITY;
    // The first turn moves the eye centres. Reproject once around the
    // actual pivot. Each iteration measures from the uncorrected pose.
    for _ in 0..2 {
        let ray = aim - swing * eyes;
        if !(0.18_f32.powi(2)..=1.45_f32.powi(2)).contains(&ray.length_squared()) {
            return None;
        }
        let direction = ray.normalize();
        let dot = direction.dot(forward);
        if dot <= 0.08 {
            return None;
        }
        let part = (dot.min(1.).acos() - 0.30).clamp(0., 0.37);
        if part == 0. {
            return None;
        }
        let axis = forward.cross(direction).try_normalize()?;
        swing = Quat::from_axis_angle(axis, part * weight.min(1.));
    }
    Some(swing)
}

pub(super) fn follow_weight(
    resident: Entity,
    offer: &Exchange,
    loaf: Vec3,
    helper: &bevy::transform::helper::TransformHelper,
    eyes: &Query<(Entity, &ChildOf, &mut ActorHeadGazeBound)>,
) -> Option<(Entity, Quat)> {
    let weight = offer.weighing();
    if weight <= 0. {
        return None;
    }
    let mut joints = eyes
        .iter()
        .filter(|(_, _, j)| j.is_eye && j.actor_ent == resident);
    let (a, parent, left) = joints.next()?;
    let (b, other, right) = joints.next()?;
    let head = parent.parent();
    if other.parent() != head || joints.next().is_some() {
        return None;
    }
    let pose = helper.compute_global_transform(head).ok()?;
    let origin = pose.translation();
    let mid = Socket::sample(a, pose, left)?.midpoint(&Socket::sample(b, pose, right)?, origin)?;
    let inverse = pose.rotation().inverse();
    let forward = left.base_rot * Vec3::Y + right.base_rot * Vec3::Y;
    let correction = share_swing(
        inverse * (mid - origin),
        forward,
        inverse * (crust(loaf) - origin),
        weight,
    )?;
    Some((head, correction))
}

// The loaf passes close to the chin. Limit vergence by extending
// the sight line from the midpoint, keeping both eyes on one axis.
pub(super) fn purchase(
    p: super::pickup::Pickup,
    helper: &bevy::transform::helper::TransformHelper,
    eyes: &Query<(Entity, &ChildOf, &mut ActorHeadGazeBound)>,
) -> Option<([Socket; 2], Vec3, f32)> {
    let mut sockets = eyes.iter().filter_map(|(id, parent, j)| {
        if !j.is_eye || j.actor_ent != p.player {
            return None;
        }
        let head = helper.compute_global_transform(parent.parent()).ok()?;
        Some((Socket::sample(id, head, j)?, head.translation()))
    });
    let (a, head) = sockets.next()?;
    let (b, _) = sockets.next()?;
    let mid = a.midpoint(&b, head)?;
    let delta = p.attention() - mid;
    let ray = delta.try_normalize()?;
    let visible = super::smooth((a.parent * Vec3::Z).dot(ray), 0.14, 0.5);
    let target = mid + ray * delta.length().max(0.29);
    Some(([a, b], target, p.watching(true) * visible))
}

fn direct(base: Quat, target: Vec3) -> Option<Quat> {
    // +Y in the two HM08 eye bones points along the optical axis. Limit
    // the swing relative to bind and preserve the twist authored on it.
    let length = target.length_squared();
    if !(0.18_f32.powi(2)..=3.0_f32.powi(2)).contains(&length) || target.z <= 0.0 {
        return None;
    }
    let forward = base * Vec3::Y;
    let desired = target / length.sqrt();
    let swing = Quat::from_rotation_arc(forward, desired);
    let angle = swing.to_axis_angle().1;
    let allowed = if desired.y < forward.y {
        0.40_f32
    } else {
        0.32_f32
    };
    let part = (allowed / angle.max(1e-6)).min(1.);
    Some((Quat::IDENTITY.slerp(swing, part) * base).normalize())
}

pub(super) fn fixation(
    b: &Exchange,
    turn: f32,
    receiving: bool,
    face: Vec3,
    loaf: Option<Vec3>,
    across: Vec3,
) -> (Vec3, f32) {
    let t = b.elapsed;
    // Look down before the head follows. The giver checks the reply first.
    // When declining, keep a little eye movement in the head shake.
    let down = b.glance(receiving);
    let check = loaf.map_or(face, crust);
    let weight = b.eye_contact(turn);
    let shake = if receiving && !b.accepted() {
        window(t, 1.26, 1.48, 2.12, 2.43)
    } else {
        0.
    };
    // Both eyes settle on the same eye of the partner. The downbeat
    // and blink are over before the glance shifts back toward centre.
    let offset = if !receiving {
        -0.013 * window(t, 1.12, 1.27, 1.75, 1.93)
    } else if b.accepted() {
        0.021 * window(t, 1.91, 2.04, 2.27, 2.45)
    } else {
        0.018 * window(t, 1.34, 1.49, 1.81, 2.01)
    };
    let target = face + offset * across;
    (target.lerp(check, down), weight * (0.96 - 0.13 * shake))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn head_and_eyes_share_close_targets_on_both_approaches() {
        let origin = Vec3::new(0., 0.038, 0.073);
        for side in [-1., 1.] {
            let aim = origin + Vec3::new(side * 0.226, -0.225, 0.48);
            let next = share_swing(origin, Vec3::Z, aim, 1.).unwrap();
            let eye = next * origin;
            assert!((next * Vec3::Z).angle_between(aim - eye) < 0.325);
            let partial = share_swing(origin, Vec3::Z, aim, 0.4).unwrap();
            assert!(partial.angle_between(Quat::IDENTITY) < next.angle_between(Quat::IDENTITY));
        }
        let low = origin + Vec3::new(0.31, -0.62, 0.22);
        let limit = share_swing(origin, Vec3::Z, low, 1.).unwrap();
        assert!(limit.angle_between(Quat::IDENTITY) < 0.371);
        assert!(share_swing(origin, Vec3::Z, low, 0.).is_none());
        for to in [Vec3::ZERO, Vec3::Z, Vec3::NEG_Z, Vec3::splat(f32::NAN)] {
            assert!(share_swing(origin, Vec3::Z, origin + to, 1.).is_none());
        }
    }

    #[test]
    fn converges_when_the_head_turns_and_rejects_invalid_targets() {
        let base = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let target = Vec3::new(0.05, 0.09, 0.86);
        let head = Quat::from_rotation_y(-0.16);
        for x in [-0.03, 0.03] {
            let ray = target - Vec3::X * x;
            let eye = direct(base, head.inverse() * ray)
                .expect("forward eye target is within the angular solve");
            assert!((head * eye * Vec3::Y).distance(ray.normalize()) < 0.00001);
        }
        for p in [Vec3::ZERO, -Vec3::Z, Vec3::splat(f32::NAN), Vec3::splat(5.)] {
            assert!(direct(base, p).is_none())
        }
        let far = direct(base, Vec3::new(-1., 0., 0.2))
            .expect("forward eye target is within the angular solve");
        assert!(far.angle_between(base) <= 0.321);
    }
}
