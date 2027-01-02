//! Lower body support while approaching, turning and crossing a rim.
use super::super::footing;
use super::{PlayerCc0Pose, StationPose, StationTask, ease, lerp_angle};
use bevy::prelude::*;

/// Accelerate and brake over the first and last part of the turn.
/// The constant angular speed in between leaves time for short foot
/// transfers, including when turning through a half circle in place.
pub(super) fn pivot(progress: f32) -> f32 {
    footing::glide(progress, 0.12)
}

pub(super) fn approach(pose: &mut PlayerCc0Pose, station: StationPose, progress: f32) -> [Vec3; 2] {
    let turn = if station.task == StationTask::Shower {
        // Changing and stepping over a rim have their own orientation.
        pose.root_yaw = lerp_angle(pose.root_yaw, station.yaw, ease(progress));
        0.
    } else {
        face(pose, station.yaw, progress)
    };
    advance(pose, station, progress, turn)
}

/// Follow the route through the surveyed cell and working side. One boot
/// holds its station while the other passes it. Running the same path
/// backwards also reverses foot order as the operator steps away.
fn advance(pose: &mut PlayerCc0Pose, s: StationPose, progress: f32, turn: f32) -> [Vec3; 2] {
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
    place(pose, progress, s.yaw, turn, length, at, Base::Aisle)
}

fn face(pose: &mut PlayerCc0Pose, yaw: f32, progress: f32) -> f32 {
    let turn = lerp_angle(pose.root_yaw, yaw, 1.) - pose.root_yaw;
    pose.root_yaw += turn * pivot(progress);
    turn
}

/// Approach a single point inside the standing cell.
pub(super) fn step_to(pose: &mut PlayerCc0Pose, yaw: f32, end: Vec3, progress: f32) -> [Vec3; 2] {
    let turn = face(pose, yaw, progress);
    place(
        pose,
        progress,
        yaw,
        turn,
        end.length(),
        |u| end * u,
        Base::Open,
    )
}

pub(super) fn approach_seat(
    pose: &mut PlayerCc0Pose,
    yaw: f32,
    end: Vec3,
    progress: f32,
) -> [Vec3; 2] {
    let turn = face(pose, yaw, progress);
    place(
        pose,
        progress,
        yaw,
        turn,
        end.length(),
        |u| end * u,
        Base::SeatApproach,
    )
}

/// Leave a planted stance, stepping forward into the gap before
/// turning through the narrow space between a chair and its table.
pub(super) fn step_from(pose: &mut PlayerCc0Pose, yaw: f32, end: Vec3, progress: f32) -> [Vec3; 2] {
    let turn = face(pose, yaw, progress);
    let front = Quat::from_rotation_y(yaw) * Vec3::Z;
    let depth = front * end.dot(front);
    place(
        pose,
        progress,
        yaw,
        turn,
        end.length(),
        |u| end * u + depth * (u * (1. - u)),
        Base::ChairTurn,
    )
}
/// Follow the aisle to an opening before stepping inside. An offset
/// mattress can share its footprint with a deep bedside unit.
pub(super) fn step_via(
    pose: &mut PlayerCc0Pose,
    yaw: f32,
    via: Vec3,
    end: Vec3,
    edge: f32,
    progress: f32,
) -> [Vec3; 2] {
    let turn = face(pose, yaw, progress);
    let a = via.length();
    let b = via.distance(end);
    place(
        pose,
        progress,
        yaw,
        turn,
        a + b,
        |u| {
            let at = (a + b) * u;
            if at < a {
                via * (at / a)
            } else if b > 1e-6 {
                via.lerp(end, ((at - a) / b).min(1.))
            } else {
                end
            }
        },
        Base::Edge {
            far: edge,
            near: edge.min(end.dot(Quat::from_rotation_y(yaw) * Vec3::Z) - 0.23),
        },
    )
}

#[derive(Clone, Copy)]
enum Base {
    Aisle,
    Open,
    SeatApproach,
    ChairTurn,
    Edge { near: f32, far: f32 },
    Tray,
}

fn place(
    pose: &mut PlayerCc0Pose,
    progress: f32,
    yaw: f32,
    turn: f32,
    length: f32,
    at: impl Fn(f32) -> Vec3,
    base: Base,
) -> [Vec3; 2] {
    let step = ease(progress);
    pose.root_offset = at(step);
    pose.foot_yaw = [0.; 2];
    if step >= 1. {
        return [Vec3::ZERO; 2];
    }

    // Centre-line travel alone gives no steps on an in-place turn.
    // Include the outer boot's arc and bound both yaw and side travel.
    let lateral = (Quat::from_rotation_y(-yaw) * at(1.)).x.abs();
    // A quarter turn into an open seat already advances the outer
    // shoe. Counting both arcs here would add a shuffle between
    // opening the inside foot and stepping through.
    let intervals = if matches!(base, Base::ChairTurn) {
        (length / 0.40)
            .max(lateral / 0.30)
            .max(turn.abs() / 1.18)
            .ceil()
            .max(1.)
    } else {
        intervals(length, turn, lateral)
    };
    let in_place = matches!(base, Base::Open) && length <= f32::EPSILON;
    // The start and end tangent both matter on a turn into a seat.
    // Leave room for the planted foot through the middle of the arc.
    let lateral = if matches!(base, Base::SeatApproach) {
        let end = at(1.);
        let across = |angle| (Quat::from_rotation_y(angle - yaw) * end).x.abs();
        lateral.max(across(turn)).max(across(0.5 * turn))
    } else {
        lateral
    };
    let spread = if in_place {
        0.012 * (turn.abs() / intervals).min(1.)
    } else {
        let limit = if matches!(base, Base::SeatApproach) {
            0.115
        } else {
            0.099
        };
        ((0.074 * turn.abs() + 0.51 * lateral) / intervals).min(limit)
    };
    let turned = pivot(progress);
    // The first and last swings cover a half stride. Divide time by
    // distance, easing the root more than the transferring foot.
    let (phase, hold) = match base {
        Base::ChairTurn => (progress * intervals, 0.15),
        Base::SeatApproach => (progress * intervals, 0.20),
        _ => (beats(progress, intervals), 0.055),
    };
    let beat = phase.round();
    let start = (beat - 0.5).max(0.);
    let duration = (beat + 0.5).min(intervals) - start;
    // Keep double support between steps. At a fixed seat the first
    // lift and the last landing already border a stationary stance.
    let edge = if matches!(base, Base::SeatApproach) {
        0.
    } else {
        hold
    };
    let before = if beat == 0. { edge } else { hold };
    let after = if beat == intervals { edge } else { hold };
    let swing = ((phase - start) / duration - before) / (1. - before - after);
    let u = if matches!(base, Base::ChairTurn | Base::SeatApproach) {
        pivot(swing)
    } else {
        ease(swing)
    };
    let to_local = Quat::from_rotation_y(-pose.root_yaw);
    // Lead with the outside foot when stepping sideways.
    let side = (Quat::from_rotation_y(turn - yaw) * at(1. / intervals)).x;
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
            let rise = (travel.max(0.03) * 0.22).min(0.033 * duration);
            (
                from.lerp(to, u) + Vec3::Y * (4. * u * (1. - u) * rise),
                a + (b - a) * u,
            )
        } else {
            (stride(beat), beat)
        };
        // Keep the outside shoe facing the landing. The inside shoe
        // swivels out to leave space between the two knees.
        let local = to_local * (landing - pose.root_offset);
        let phase = bearing / intervals;
        let twist = turn * (phase - turned);
        let sign = if right { -1. } else { 1. };
        pose.foot_yaw[usize::from(right)] = sign * (sign * twist).max(0.);
        let ankle = footing::bind_ankle(right);
        // Arrive from the walking stance and widen only the shoe being
        // transferred. A confined turn starts and ends on the tray.
        let foot = |phase: f32| {
            let width = match base {
                Base::Tray => 0.,
                // Open a little space beside the planted shoe. Both
                // feet finish at the bind width before the squat.
                Base::ChairTurn => 0.022 * (4. * phase * (1. - phase)),
                Base::Aisle | Base::Open | Base::SeatApproach | Base::Edge { .. } => {
                    (footing::half_width(0., 0.) - ankle.x.abs()) * (1. - phase)
                        + spread * (5. * phase * (1. - phase)).min(1.)
                }
            };
            ankle + Vec3::X * sign * width
        };
        // Transfer between two heel marks in the room. On the way
        // round a fixed seat, sweeping the changing stance width in
        // an arc can take the inside shoe through the planted one.
        let heel = if matches!(base, Base::Open | Base::SeatApproach | Base::ChairTurn) {
            footing::Rocker::contact_marks()[0]
        } else {
            Vec3::ZERO
        };
        let mark = |t: f32| Quat::from_rotation_y(turn * (t - turned)) * (foot(t) + heel);
        let pivot = if matches!(base, Base::SeatApproach) && right == swing_right {
            let a = (beat - 1.).max(0.) / intervals;
            let b = (beat + 1.).min(intervals) / intervals;
            mark(a).lerp(mark(b), u)
        } else {
            mark(phase)
        };
        let mut local =
            local + pivot - ankle - Quat::from_rotation_y(pose.foot_yaw[usize::from(right)]) * heel;
        if let Base::Edge { near, far } = base {
            // Both the ankle and its landing are fixed in room space. Test
            // against the edge at the landing time, not the moving pelvis.
            let q = Quat::from_rotation_y(yaw - pose.root_yaw);
            let z = (Quat::from_rotation_y(-yaw) * landing
                + Quat::from_rotation_y(turn * (phase - 1.)) * foot(phase))
            .z;
            let inside = ease((phase - 0.40) / 0.35);
            let edge = far + (near - far) * inside;
            let pad = 0.220;
            local += q * Vec3::Z * (edge + pad - z).max(0.);
        }
        local
    })
}

// The second foot clears the rim after the first is bearing weight.
// Both the solver and contact sounds read this interval in either direction.
const UP: f32 = 0.18;
const DOWN: f32 = 0.49;
const DELAY: f32 = DOWN - UP;

/// Finish the turn as the hands rise to the hairline. Body motion,
/// clearance and the second footfall use the same turn and step count.
const PIVOT_START: f32 = 0.74;
fn turn_time(crossing: f32) -> f32 {
    crossing * (1. - PIVOT_START) + 0.15
}

fn intervals(length: f32, turn: f32, lateral: f32) -> f32 {
    ((length + 0.165 * turn.abs()) / 0.31)
        .max(turn.abs() / 1.18)
        .max(lateral / 0.16)
        .ceil()
        .max(1.)
}

fn beats(progress: f32, n: f32) -> f32 {
    0.5 * (ease(progress) + progress.clamp(0., 1.)) * n
}

struct Crossing {
    inward: f32,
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
        let outside = (outer + 0.335).min(start);
        // Keep the toes on the dry side even at a tight diagonal entrance.
        let shoe = outside.max(outer + 0.32);
        // Face the dry approach. Lead with the foot on the open
        // side so the trailing leg can start the shorter turn.
        let skew = normal.cross(out).y.atan2(normal.dot(out));
        let inward = skew
            + if skew > 1e-4 {
                -std::f32::consts::PI
            } else {
                std::f32::consts::PI
            };
        Self {
            inward,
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
    let Crossing {
        out, shoe, inward, ..
    } = Crossing::new(s, s.sill?);
    let lead = s.approach_time();
    let span = s.entry_time() - lead;
    let time = |phase: f32| lead + span * phase;
    let total = s.elapsed + s.remaining;
    let right = inward < 0.;
    let at = |right, yaw| (Quat::from_rotation_y(yaw) * footing::bind_ankle(right)).with_y(0.);
    let dry = (s.feet + out * shoe).with_y(0.);
    // The second boot takes the first half stride of the turn while
    // still in the air. Invert the stride clock at its weight transfer.
    let n = intervals(0., -inward, 0.);
    let (mut a, mut b) = (0., 1.);
    for _ in 0..10 {
        let mid = 0.5 * (a + b);
        if beats(mid, n) < 0.5 {
            a = mid;
        } else {
            b = mid;
        }
    }
    let second = time(PIVOT_START) + turn_time(span) * b;
    let entry = s.yaw + inward;
    Some([
        (time(DOWN), s.feet + at(right, entry)),
        (
            second.max(time(DOWN + DELAY)),
            s.feet + at(!right, entry - inward / n),
        ),
        (total - time(UP + DELAY), dry + at(!right, entry)),
        (total - time(UP), dry + at(right, entry)),
    ])
}

/// Follow the dry leg around intervening fittings before placing either
/// boot on the step. Return the leading foot for arm counterbalance.
pub(super) fn cross(
    pose: &mut PlayerCc0Pose,
    s: StationPose,
    sill: Vec3,
    phase: f32,
    approach: f32,
    span: f32,
) -> bool {
    let u = |a: f32, b: f32| ease((phase - a) / (b - a));
    let Crossing {
        inward,
        out,
        start,
        outer,
        outside,
        shoe,
    } = Crossing::new(s, sill);
    let right_first = inward < 0.;
    pose.root_yaw = lerp_angle(
        pose.root_yaw,
        s.yaw + inward,
        ease(approach).max(u(0., 0.12)),
    );
    if phase < 0. {
        // At a narrow entrance the toes need a little more room
        // than the standing point. Put the feet there on the dry leg.
        let back = out * (shoe - start).max(0.);
        let dry = s.approach + back;
        let mut boots = advance(
            pose,
            StationPose {
                feet: dry,
                approach: dry,
                ..s
            },
            approach,
            0.,
        );
        let shift = back * ease(approach);
        pose.root_offset -= shift;
        let ankle = Quat::from_rotation_y(-pose.root_yaw) * shift;
        for boot in &mut boots {
            *boot += ankle;
        }
        super::support(pose, boots);
        return right_first;
    }
    let raised = ease((sill.z - s.feet.y) / 0.35);
    // A high bath edge needs more vertical clearance and a later
    // sweep. Move the hips over the first foot before the other lifts.
    let transfer = 0.485 - 0.055 * raised;
    let depth = start
        + (outside - start) * u(0., UP)
        + (outer - outside) * u(0.20 + 0.045 * raised, transfer)
        - outer * u(transfer, PIVOT_START);
    let boots = [false, true].map(|right| {
        let trailing = right != right_first;
        let delay = if trailing { DELAY } else { 0. };
        let lift = sill.z
            + if trailing {
                0.080 + 0.064 * raised
            } else {
                0.075
            };
        let stride = if trailing { u(0.09, UP) } else { u(0., 0.09) };
        let rise = u(UP + delay, 0.26 + 0.04 * raised + delay);
        let over = u(0.23 + 0.02 * raised + delay, 0.43 + delay);
        let land = u(0.38 - 0.03 * raised + delay, DOWN + delay);
        let mut foot = shoe * (1. - over) + (start - shoe).max(0.) * (1. - stride);
        if trailing {
            // Dorsiflexion is limited. Fold the trailing leg behind
            // the body to lift the toe clear of a high rim.
            foot += raised * 0.11 * (u(DOWN, 0.55) - u(0.55, 0.66));
        }
        let y =
            lift * (rise - land) + s.feet.y * land + 0.052 * (std::f32::consts::PI * stride).sin();
        Vec2::new(depth - foot, y)
    });
    let base = s.feet.y * u(DOWN, PIVOT_START);
    pose.root_offset = (s.feet + out * depth).with_y(base);
    pose.hips_delta_rot = Quat::IDENTITY;
    pose.hips_delta_pos = Vec3::Y * (s.feet.y - base);
    let mut soles = boots.map(|boot| Vec3::new(0., boot.y - base, boot.x));
    if phase >= PIVOT_START {
        let t = ((phase - PIVOT_START) * span / turn_time(span)).clamp(0., 1.);
        pose.root_yaw = s.yaw + inward * (1. - pivot(t));
        let pivot = place(pose, t, s.yaw, -inward, 0., |_| Vec3::ZERO, Base::Tray);
        pose.root_offset = s.feet;
        for i in 0..2 {
            soles[i] += pivot[i];
        }
    }
    super::support(pose, soles);
    right_first
}

/// Keep the hands low and apart until the turn. Lead with the arm
/// opposite the stepping leg, then draw both elbows in to clear the wall.
pub(super) fn balance(hips: Vec3, phase: f32, sign: f32, right_first: bool) -> Vec3 {
    let loading = ease((phase - 0.06) / 0.22) * (1. - ease((phase - 0.67) / 0.15));
    let direction = if right_first { sign } else { -sign };
    let counter = direction * (phase * std::f32::consts::TAU).sin() * loading;
    hips + Vec3::new(
        sign * (0.211 + 0.034 * loading),
        0.770 + 0.116 * loading + 0.034 * counter,
        0.146 + 0.105 * loading + 0.048 * counter,
    )
}
