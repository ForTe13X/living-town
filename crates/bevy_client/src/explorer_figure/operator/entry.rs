//! Lower body support while approaching, turning and crossing a rim.
use super::super::{footing, walk::CC0_HIP_Y};
use super::{PlayerCc0Pose, StationPose, StationTask, ease, lerp_angle};
use bevy::prelude::*;

/// Accelerate and brake over the first and last part of the turn.
/// The constant angular speed in between leaves time for short foot
/// transfers, including when turning through a half circle in place.
fn pivot(progress: f32) -> f32 {
    const RAMP: f32 = 0.12;
    let u = progress.clamp(0., 1.);
    let t = u.min(1. - u);
    let area = if t < RAMP {
        t * t / (2. * RAMP)
    } else {
        t - 0.5 * RAMP
    };
    let angle = area / (1. - RAMP);
    if u < 0.5 { angle } else { 1. - angle }
}

pub(super) fn approach(pose: &mut PlayerCc0Pose, station: StationPose, progress: f32) -> [Vec3; 2] {
    let turn = if station.task == StationTask::Shower {
        // Changing and stepping over a rim have their own orientation.
        pose.root_yaw = lerp_angle(pose.root_yaw, station.yaw, ease(progress));
        0.
    } else {
        let turn = lerp_angle(pose.root_yaw, station.yaw, 1.) - pose.root_yaw;
        pose.root_yaw += turn * pivot(progress);
        turn
    };
    advance(pose, station, progress, turn)
}

/// Follow the route through the surveyed cell and working side. One boot
/// holds its station while the other passes it. Running the same path
/// backwards also reverses foot order as the operator steps away.
fn advance(pose: &mut PlayerCc0Pose, s: StationPose, progress: f32, turn: f32) -> [Vec3; 2] {
    let step = ease(progress);
    let a = s.cell.length();
    let b = s.cell.distance(s.approach);
    let c = s.approach.distance(s.feet);
    let length = a + b + c;
    let at = |progress: f32| {
        if progress >= 1. {
            return s.feet;
        }
        if s.task == StationTask::Machine && s.cell.length_squared() < 1e-5 {
            return s.feet * progress;
        }
        let distance = length * progress;
        if distance < a {
            s.cell * (distance / a)
        } else if distance < a + b {
            s.cell.lerp(s.approach, (distance - a) / b)
        } else {
            let t = (distance - a - b) / c.max(1e-5);
            s.approach.lerp(s.feet, t).with_y(s.feet.y * ease(t / 0.35))
        }
    };
    pose.root_offset = at(step);
    pose.foot_yaw = [0.; 2];
    if step >= 1. || (length < 0.001 && turn.abs() < 0.001) {
        return [Vec3::ZERO; 2];
    }

    // Centre-line travel alone gives no steps on an in-place turn.
    // Include the outer boot's arc and bound both yaw and side travel.
    let lateral = (Quat::from_rotation_y(-s.yaw) * s.feet).x.abs();
    let intervals = ((length + 0.165 * turn.abs()) / 0.31)
        .max(turn.abs() / 1.18)
        .max(lateral / 0.16)
        .ceil()
        .max(1.);
    let spread = ((0.074 * turn.abs() + 0.51 * lateral) / intervals).min(0.099);
    let turned = pivot(progress);
    // The first and last swings cover a half stride. Divide time by
    // distance, easing the root more than the transferring foot.
    let phase = 0.5 * (step + progress.clamp(0., 1.)) * intervals;
    let beat = phase.round();
    let start = (beat - 0.5).max(0.);
    let duration = (beat + 0.5).min(intervals) - start;
    // Both soles hold briefly across handover. This also preserves
    // a stationary ankle when a sample falls to either side of a beat.
    const HOLD: f32 = 0.055;
    let u = ease(((phase - start) / duration - HOLD) / (1. - 2. * HOLD));
    let to_local = Quat::from_rotation_y(-pose.root_yaw);
    // Lead with the outside foot when stepping sideways.
    let side = (Quat::from_rotation_y(turn - s.yaw) * at(1. / intervals)).x;
    let first_right = if side.abs() > 0.068 {
        side < 0.
    } else {
        turn < 0.
    };
    let swing_right = first_right ^ (beat as u32 % 2 == 1);
    let stride = |i: f32| at((i / intervals).clamp(0., 1.));
    [false, true].map(|right| {
        let (landing, bearing) = if right == swing_right {
            let from = stride(beat - 1.);
            let to = stride(beat + 1.);
            let a = (beat - 1.).max(0.);
            let b = (beat + 1.).min(intervals);
            let travel = from
                .distance(to)
                .max(0.132 * turn.abs() * (b - a) / intervals);
            let rise = (travel * 0.22).min(0.033 * duration);
            (
                from.lerp(to, u) + Vec3::Y * (4. * u * (1. - u) * rise),
                a + (b - a) * u,
            )
        } else {
            (stride(beat), beat)
        };
        // Pin each ankle about its landing, with a wider base mid-turn.
        // Allow the outside toe to open and let the inside foot swivel
        // at the heel instead of turning both knees into one another.
        let local = to_local * (landing - pose.root_offset);
        let phase = bearing / intervals;
        let twist = turn * (phase - turned);
        let sign = if right { -1. } else { 1. };
        pose.foot_yaw[usize::from(right)] = sign * (sign * twist).max(0.);
        let ankle = footing::bind_ankle(right);
        let width = spread * (5. * phase * (1. - phase)).min(1.);
        let foot = ankle + Vec3::X * sign * width;
        local + Quat::from_rotation_y(twist) * foot - ankle
    })
}

// The second foot clears the rim after the first is bearing weight.
// Both the solver and contact sounds read this interval in either direction.
const UP: f32 = 0.18;
const DOWN: f32 = 0.49;
const DELAY: f32 = DOWN - UP;

struct Crossing {
    normal: Vec3,
    out: Vec3,
    start: f32,
    outer: f32,
    outside: f32,
    shoe: f32,
}

impl Crossing {
    fn new(s: StationPose, sill: Vec3) -> Self {
        let normal = Quat::from_rotation_y(s.yaw) * Vec3::Z;
        let run = (s.approach - s.feet).with_y(0.);
        let start = run.length();
        let out = run.normalize_or(normal);
        let outer = sill.y / normal.dot(out).max(0.01);
        let outside = (outer + 0.38).min(start);
        // Keep the toes on the dry side even at a tight diagonal entrance.
        let shoe = outside.max(outer + 0.30);
        Self {
            normal,
            out,
            start,
            outer,
            outside,
            shoe,
        }
    }
}

/// Heel contacts relative to the actor's cell. A flush rail has no crossing.
pub(crate) fn tray_contacts(s: StationPose) -> Option<[(f32, Vec3); 4]> {
    let Crossing { out, shoe, .. } = Crossing::new(s, s.sill?);
    let lead = s.approach_time();
    let time = |phase: f32| lead + (s.entry_time() - lead) * phase;
    let total = s.elapsed + s.remaining;
    let side = out.cross(Vec3::Y) * 0.087;
    let dry = (s.feet + out * shoe).with_y(0.);
    Some([
        (time(DOWN), s.feet + side),
        (time(DOWN + DELAY), s.feet - side),
        (total - time(UP + DELAY), dry - side),
        (total - time(UP), dry + side),
    ])
}

/// Follow the dry leg around intervening fittings before placing either
/// boot on the step. The last segment can be oblique to the entrance.
pub(super) fn cross(
    pose: &mut PlayerCc0Pose,
    s: StationPose,
    sill: Vec3,
    phase: f32,
    approach: f32,
) {
    let u = |a: f32, b: f32| ease((phase - a) / (b - a));
    let Crossing {
        normal,
        out,
        start,
        outer,
        outside,
        shoe,
    } = Crossing::new(s, sill);
    let skew = normal.cross(out).y.atan2(normal.dot(out));
    let inward = (std::f32::consts::PI + skew) * (1. - u(0.80, 1.0));
    pose.root_yaw = lerp_angle(
        pose.root_yaw,
        s.yaw + inward,
        ease(approach).max(u(0., 0.12)),
    );
    if phase < 0. {
        let boots = advance(
            pose,
            StationPose {
                feet: s.approach,
                ..s
            },
            approach,
            0.,
        );
        super::support(pose, boots);
        return;
    }
    let depth = start + (outside - start) * u(0., UP) + (outer - outside) * u(0.24, 0.45)
        - outer * u(0.45, 0.74);
    let raised = ease((sill.z - s.feet.y) / 0.35);
    let boots = [false, true].map(|trailing| {
        let delay = if trailing { DELAY } else { 0. };
        let lift = sill.z
            + if trailing {
                0.080 + 0.064 * raised
            } else {
                0.064
            };
        let stride = if trailing { u(0.09, UP) } else { u(0., 0.09) };
        let rise = u(UP + delay, 0.27 + delay);
        let over = u(0.27 + delay, 0.40 + delay);
        let land = u(0.40 + delay, DOWN + delay);
        let mut foot = shoe * (1. - over) + (start - shoe).max(0.) * (1. - stride);
        if trailing {
            // Dorsiflexion is limited. Fold the trailing leg behind
            // the body to lift the toe clear of a high rim.
            foot += raised * 0.18 * (u(DOWN, 0.55) - u(0.55, 0.64));
        }
        let y =
            lift * (rise - land) + s.feet.y * land + 0.052 * (std::f32::consts::PI * stride).sin();
        Vec2::new(depth - foot, y)
    });
    let height = footing::pelvis(boots, CC0_HIP_Y + s.feet.y);
    let base = s.feet.y * u(DOWN, 0.74);
    pose.root_offset = (s.feet + out * depth).with_y(base);
    pose.hips_delta_rot = Quat::IDENTITY;
    pose.hips_delta_pos = Vec3::Y * (height - CC0_HIP_Y - base);
    pose.legs =
        boots.map(|boot| footing::plant(Vec3::new(0., height - CC0_HIP_Y - boot.y, -boot.x)));
    pose.world_ankle_dorsi = [0.; 2];
}

/// Keep the hands low and apart until the turn. Lead with the arm
/// opposite the stepping leg, then draw both elbows in to clear the wall.
pub(super) fn balance(hips: Vec3, phase: f32, sign: f32) -> Vec3 {
    let loading = ease((phase - 0.06) / 0.22) * (1. - ease((phase - 0.67) / 0.15));
    let counter = -sign * (phase * std::f32::consts::TAU).sin() * loading;
    hips + Vec3::new(
        sign * (0.211 + 0.034 * loading),
        0.770 + 0.116 * loading + 0.034 * counter,
        0.146 + 0.105 * loading + 0.048 * counter,
    )
}
