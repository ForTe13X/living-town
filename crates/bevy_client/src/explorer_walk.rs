//! A distance-driven walk layer for the explorer's existing contact rig.
use bevy::prelude::*;
use worldgen::Point;

const STRIDE: f32 = 1.20;
const HIP_Y: f32 = 0.735;
const ANKLE_Y: f32 = 0.135;
const THIGH: f32 = 0.345;
const SHIN: f32 = 0.255;

#[derive(Default)]
pub(super) struct WalkCycle {
    last: Option<(Point, Vec3)>,
    phase: f32,
    blend: f32,
    heading: f32,
}

pub(super) struct WalkPose {
    pub(super) chest_height: f32,
    pub(super) arm_swing: f32,
    pub(super) heading: f32,
    pub(super) legs: [[f32; 3]; 2],
}

impl WalkCycle {
    pub(super) fn advance(&mut self, origin: Point, at: Vec3, dt: f32, walking: bool) {
        let last = self.last.replace((origin, at));
        let Some((_, last)) = last.filter(|(prior, _)| *prior == origin && walking) else {
            self.phase = 0.;
            self.blend = 0.;
            return;
        };
        let travel = at - last;
        let movement = Vec2::new(travel.x, travel.z);
        let distance = movement.length();
        if distance > 1.85 || travel.y.abs() > 0.12 {
            self.phase = 0.;
            self.blend = 0.;
            return;
        }
        if distance < 0.001 {
            self.blend = (self.blend - dt * 6.).max(0.);
            return;
        }
        let heading = movement.x.atan2(movement.y);
        let align = (heading - self.heading).cos();
        if align < -0.5 {
            // Reversing direction: gently re-anchor stride without snapping stiffly.
            self.blend *= 0.35;
        } else if align < 0.45 {
            // 90-degree corner turn: keep natural stride flow while damping briefly.
            self.blend *= 0.82;
        }
        self.heading = heading;
        self.phase = (self.phase + distance / STRIDE).fract();
        self.blend = (self.blend + distance / 0.22).min(1.);
    }

    pub(super) fn pose(&self, idle_heading: f32) -> WalkPose {
        let [left, right] =
            [0., 0.5].map(|offset| foot_path((self.phase + offset).fract()) * self.blend);
        // Let the shin and thigh reach either target without extending the
        // skin. Lower the body only as far as the more extended leg needs.
        let height = [left, right].into_iter().fold(HIP_Y, |upper, target| {
            let span = (THIGH + SHIN - 0.006 * self.blend).powi(2);
            upper.min(ANKLE_Y + target.y + (span - target.x * target.x).sqrt())
        });
        WalkPose {
            chest_height: height - HIP_Y,
            arm_swing: (self.phase * std::f32::consts::TAU).cos() * self.blend,
            heading: if self.blend > 0. {
                self.heading
            } else {
                idle_heading
            },
            legs: [left, right].map(|target| {
                let down = height - ANKLE_Y - target.y;
                let reach = target.x.hypot(down);
                let axis = -target.x.atan2(down);
                let thigh = axis
                    - ((reach * reach + THIGH * THIGH - SHIN * SHIN) / (2. * reach * THIGH))
                        .clamp(-1., 1.)
                        .acos();
                let shin = axis
                    + ((reach * reach + SHIN * SHIN - THIGH * THIGH) / (2. * reach * SHIN))
                        .clamp(-1., 1.)
                        .acos();
                [thigh, shin - thigh, -shin]
            }),
        }
    }
}

fn foot_path(phase: f32) -> Vec2 {
    let reach = STRIDE * 0.25;
    if phase < 0.5 {
        // During single support, the forward coordinate cancels the exact
        // amount the rendered root moves.
        return Vec2::new(reach - STRIDE * phase, 0.);
    }
    let transfer = 2. * phase - 1.;
    let return_arc = transfer * transfer * (3. - 2. * transfer);
    let forward = -reach - STRIDE * 0.5 * transfer + STRIDE * return_arc;
    let lift = (std::f32::consts::PI * transfer).sin().powi(2) * 0.115;
    Vec2::new(forward, lift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_layer_keeps_a_support_boot_flat_and_in_place() {
        let mut walk = WalkCycle {
            blend: 1.,
            ..default()
        };
        for (leg, start) in [(0, 0.), (1, 0.5)] {
            for sample in 0..50 {
                let phase = sample as f32 / 100.;
                walk.phase = phase + start;
                let pose = walk.pose(0.);
                let [hip, knee, boot] = pose.legs[leg];
                let ankle = Vec3::Y * (HIP_Y + pose.chest_height)
                    - Quat::from_rotation_x(hip) * Vec3::Y * THIGH
                    - Quat::from_rotation_x(hip + knee) * Vec3::Y * SHIN;
                assert!((ankle.y - ANKLE_Y).abs() < 0.0001);
                assert!((ankle.z + phase * STRIDE - STRIDE * 0.25).abs() < 0.0001);
                assert!((hip + knee + boot).abs() < 0.0001);
            }
        }
        assert!(foot_path(0.75).y > 0.10);
    }

    #[test]
    fn walk_layer_resets_after_a_rebase_or_while_on_stairs() {
        let origin = Point::new(-110000, 110000);
        let mut walk = WalkCycle::default();
        walk.advance(origin, Vec3::ZERO, 0.02, true);
        walk.advance(origin, Vec3::Z, 0.02, true);
        assert_eq!(walk.blend, 1.);
        walk.advance(Point::new(-110048, 110000), Vec3::Z, 0.02, true);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
        walk.advance(origin, Vec3::Z, 0.02, true);
        walk.advance(origin, Vec3::Z * 2., 0.02, true);
        walk.advance(origin, Vec3::new(0., 0.16, 2.2), 0.02, false);
        assert_eq!((walk.phase, walk.blend), (0., 0.));
    }
}
