//! Distance-driven contact geometry in the bind pose of the shipped 72
//! and 38 joint rigs. X points left, Y up and Z forward. Callers convert
//! world metres into rig metres once, before solving both legs together.
use super::CC0_REST_HIP_Y as CC0_HIP_Y;
use bevy::prelude::*;
mod tracks;
pub(crate) use tracks::{STOP_SECONDS, Stride, Tracks};

pub(crate) use path::Grade;
#[cfg(test)]
pub(crate) use path::landing;
pub(crate) use path::{SPRINT_STRIDE, STRIDE, resident_cycle, support_fraction, transfer};
use sandbox_world::biomech_v12::stride as path;
/// Rest-pose `Hips` elevation in `cc0_human_v3_sculpt_lod0.glb` (metres).
pub const CC0_HIPS_REST_Y: f32 = 0.9067;
#[derive(Clone, Copy)]
pub(crate) struct Swing {
    pub upper: Vec3,
    pub lower: Vec3,
    pub lift: f32,
    pub roll: f32,
    pub wrist: f32,
    pub deviation: f32,
    pub curl: f32,
    pub gather: f32,
}
impl Swing {
    /// An unloaded arm hangs partly under gravity as the trunk banks
    /// or brakes. Open both elbows a little on harder changes of course
    /// so the trailing fingertips clear the rotating hip and coat.
    pub fn counter_lean(mut self, right: bool, pitch: f32, bank: f32) -> Self {
        let side = if right { -1. } else { 1. };
        let room = bank * bank + pitch * pitch;
        let hang =
            Quat::from_rotation_z(side * room - 0.65 * bank) * Quat::from_rotation_x(-0.4 * pitch);
        self.upper = hang * self.upper;
        self.lower = hang * self.lower;
        self
    }
}

/// Shoulder orientation in the walking frame. The chest starts to
/// rotate before the wrist changes direction, then inclines toward
/// the supporting side. The neck cancels most of that motion.
#[derive(Clone, Copy)]
pub(crate) struct Shoulders {
    pub yaw: f32,
    pub roll: f32,
}
impl Shoulders {
    pub fn head_yaw(self) -> f32 {
        -0.78 * self.yaw
    }
    pub fn head_roll(self) -> f32 {
        -0.76 * self.roll
    }
}

/// Split a frame at the change from a constant angular speed to an
/// exponential settle. Clamping a whole frame of exponential motion
/// would give different bearings at 15 Hz and 144 Hz.
pub(crate) fn turn_step(error: f32, dt: f32, speed: f32, decay: f32) -> f32 {
    let fast = ((error.abs() - speed / decay) / speed).clamp(0., dt);
    let arc = error.signum() * speed * fast;
    arc + (error - arc) * (1. - (-decay * (dt - fast)).exp())
}

/// Keep the feet distance-driven. At a shuffle the hands and shoulders
/// stay quiet, even after there has been enough travel for a full step.
/// Callers already have a filtered speed, including the stop response.
fn swing_weight(blend: f32, speed_mps: f32) -> f32 {
    let pace = (speed_mps / 1.48).clamp(0., 1.);
    blend.min(0.5 * pace * (3. - pace * pace))
}

/// A single upper body phase shared by the player and residents.
/// A change of heading can carry the arms even during a standing pivot.
#[derive(Default, Clone, Copy)]
pub(crate) struct SwingCycle {
    progress: f32,
    w: f32,
    sprint: f32,
    lag: f32,
    crossing: f32,
}
impl SwingCycle {
    pub fn shoulders(self) -> Shoulders {
        let phase = self.progress * std::f32::consts::TAU;
        Shoulders {
            yaw: (phase + 0.175 - self.sprint * 0.53).cos()
                * (0.078 + 0.024 * self.sprint)
                * self.w
                - self.lag,
            roll: -(phase - 0.24).sin() * (0.019 + 0.008 * self.sprint) * self.w,
        }
    }
    /// An empty hand trails the upper arm. Use one continuous pendulum
    /// from standing through sprinting. Positive character X is left.
    pub fn free_arm(self, right: bool, hip_half_width: f32) -> Swing {
        let Self {
            progress,
            w,
            sprint,
            lag,
            crossing,
        } = self;
        let side = if right { -1.0 } else { 1.0 };

        let run = sprint * w;
        let phase = std::f32::consts::TAU * (progress - 0.085 * run);
        let walk = w - run;
        // The shoulder leads contact at a walk. The forearm is still
        // flexing as the elbow starts back. Running shortens that delay.
        let wave = -side * (phase + 0.14 * walk - 0.06).cos();
        let follow = -side * (phase - 0.28 * walk - 0.51).cos();
        let trail = -side * phase.sin();
        let pitch = -0.055 - 0.068 * walk - 0.293 * run + wave * (0.323 * walk + 0.64 * run);
        // Pick up the forearm as the hand passes the hip. Let it uncurl
        // gradually during the return instead of moving as one straight rod.
        let bend = 0.27
            + 0.133 * walk
            + 0.792 * run
            + (0.151 * walk + 0.232 * run) * follow
            + 0.025 * walk * (2. * phase - 0.4).sin();
        // Let the wrist pass the front of the garment before reaching across
        // the body. At the back of the swing the forearm still points forward
        // during a run, so its angle alone cannot tell when to turn inwards.
        let fore = pitch + bend;
        let reach = 0.25 * pitch.sin() + 0.242 * fore.sin();
        let weight = ((reach - 0.115) / 0.2).clamp(0., 1.);
        let cross = weight * weight * (3. - 2. * weight);

        // An extra centimetre at the hip goes mostly into the forearm's
        // carrying angle. Preserve the shoulder line and counter the inward
        // cant already sculpted into the wrist and relaxed fingertips.
        let width = (hip_half_width + 0.005).clamp(0.200, 0.280) - 0.250;
        // Open the elbow as the belt turns under the chest. On a
        // cross-step give the outside knee a little more space.
        let room = 0.105 * lag.abs() + 0.10 * (side * crossing).max(0.);
        let upper = Vec3::new(
            side * (0.120 + width * 0.65 + 0.040 * w + 0.012 * walk * (1. + wave) + room),
            -pitch.cos(),
            pitch.sin(),
        );
        let carry = 0.244 + width * 1.90 - 0.009 * w + 0.055 * run + room;
        let lower = Vec3::new(
            side * (carry - cross * (0.202 + 0.163 * run)),
            -fore.cos(),
            fore.sin(),
        );
        Swing {
            upper: upper.normalize(),
            lower: lower.normalize(),
            lift: w * (0.038 * wave + 0.032 * trail),
            roll: side
                * (0.13 + 0.143 * walk + 0.065 * follow * w + 0.13 * run + 0.023 * walk * trail),
            // The wrist falls slightly toward the little finger. The fingers
            // continue travelling after the elbow reverses at each extreme.
            deviation: walk * (-0.117 - 0.072 * wave + 0.146 * trail)
                + run * (-0.058 * wave + 0.063 * trail),
            // Let the palm open slightly as it swings behind, then gather
            // as the fingers travel forward. A small wrist extension keeps
            // the returning pads clear of the thigh without flaring the elbow.
            wrist: -0.186
                + 0.01 * walk
                + 0.045 * wave * w
                + (0.06 + 0.03 * run) * cross
                + 0.042 * walk * trail,
            curl: 0.465 + 0.047 * follow * w + (0.041 + 0.022 * trail) * walk + 0.076 * run,
            gather: 1.94 + 0.04 * follow * w - 0.08 * run,
        }
    }
}

pub(crate) struct Pelvis {
    pub yaw: f32,
    pub roll: f32,
    pub sway: f32,
    pub vault: f32,
    advance: f32,
    run: f32,
    blend: f32,
}

impl Pelvis {
    pub fn at(stride: Stride, side: f32, bank: f32) -> Self {
        let Stride {
            phase,
            run,
            blend,
            grade,
            length,
            stairs,
        } = stride;
        let tau = std::f32::consts::TAU;
        let (sin, cos) = (phase * tau).sin_cos();
        let lean = side.clamp(-1., 1.) * (1. - blend);
        // Carry the pelvis forward just before the lead heel lands, then
        // let the supporting knee extend. Reserve flexion for climbing and
        // braking. Fade with the same filtered slope that shortens steps.
        let level = ((grade.stride_factor() - 0.92) / 0.08).clamp(0., 1.);
        let drive = if stairs {
            0.
        } else {
            (1. - run).powi(2) * level * level * (3. - 2. * level) * (length / STRIDE).min(1.)
        };
        // An unloaded leg stays below 12 degrees of additional knee
        // bend at full weight shift on both joint layouts.
        Self {
            yaw: -cos * (0.096 - 0.010 * run) * blend,
            roll: lean * 0.038 + bank,
            sway: sin * (0.020 + 0.006 * run) * blend + 0.018 * lean,
            advance: 0.016 * drive * blend * (2. * (phase + 0.05) * tau).cos(),
            vault: (0.010 * drive
                - (2. * (phase + 0.010 * drive - 0.08 * run) * tau).cos() * (0.025 + 0.003 * run))
                * blend,
            run,
            blend,
        }
    }
}

/// Recover the knee from the same socket and leg plane as the skinner,
/// for near-arm clearance. Work in rig coordinates, not actor metres.
pub(crate) fn knee(root: Vec3, pelvis: Quat, pitch: f32, splay: f32, side: f32) -> Vec3 {
    let socket = root
        + Vec3::Y * CC0_HIPS_REST_Y
        + pelvis * Vec3::new(side * SOCKET_X, CC0_HIP_Y - CC0_HIPS_REST_Y, SOCKET_Z);
    socket
        + Quat::from_rotation_z(side * splay)
            * Quat::from_rotation_x(-pitch)
            * Vec3::new(side * 0.016_078, -0.409_535, 0.033_426)
}

pub(crate) fn half_width(blend: f32, run: f32) -> f32 {
    0.103 - blend * (0.021 + 0.014 * run)
}

/// A short step or turn with equal acceleration and braking intervals.
/// Each ramp takes a fraction of the motion, leaving a steady middle.
pub(crate) fn glide(progress: f32, ramp: f32) -> f32 {
    let u = progress.clamp(0., 1.);
    let t = u.min(1. - u);
    let area = if t < ramp {
        t * t / (2. * ramp)
    } else {
        t - 0.5 * ramp
    };
    let distance = area / (1. - ramp);
    if u < 0.5 { distance } else { 1. - distance }
}

/// Signed thigh and shin headings for a foot target in the sagittal
/// plane. The caller bounds the span for the gait or working posture.
pub(crate) fn leg_angles(axis: f32, reach: f32, upper: f32, lower: f32) -> (f32, f32) {
    let angle = |near: f32, far: f32| {
        ((reach * reach + near * near - far * far) / (2. * reach * near))
            .clamp(-1., 1.)
            .acos()
    };
    (axis - angle(upper, lower), axis + angle(lower, upper))
}

fn rocker_phase(phase: f32, run: f32) -> f32 {
    let stance = support_fraction(run);
    if phase < stance {
        0.5 * phase / stance
    } else {
        0.5 + transfer(phase, run) * 0.5
    }
}

/// The heel lowers under load, the forefoot unrolls, and the toes
/// clear the surface for the next footfall. Scale the rocker times
/// by the actual support duration, including flight during a run.
fn pitch(phase: f32, run: f32) -> f32 {
    let u = rocker_phase(phase, run);
    let smooth = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let heel = (16. - 6. * run).to_radians();
    let toe = -(37. - 6. * run).to_radians();
    let unload = 0.355 - 0.085 * run;
    let push = 0.55 - 0.035 * run;
    if u < unload {
        heel * (1. - smooth(u / 0.10))
    } else if u < push {
        // Stay on the ball of the foot through weight transfer. Roll
        // faster just before lift-off so the knee keeps folding as the
        // opposite heel lands. Both ends still have zero angular speed.
        let t = (u - unload) / (push - unload);
        let bias = t * (1. - t);
        toe * (smooth(t) - 2. * (1. - run) * bias * bias)
    } else if u < 0.74 {
        toe * (1. - smooth((u - push) / (0.74 - push)))
    } else {
        heel * smooth((u - 0.74) / 0.26)
    }
}

// YZ projections of thigh -> shin and shin -> foot in CC0Human72.
// Preserve the lateral separation. The toe follows the ankle rotation.
const UPPER: f32 = 0.410_897;
const LOWER: f32 = 0.417_782;
const UPPER_PITCH: f32 = 0.081_439;
const LOWER_PITCH: f32 = -0.036_242;
const FORWARD: f32 = 0.018_288;
const ANKLE_Y: f32 = 0.071_267;

// L_Thigh and L_Foot bind offset in the lateral plane. The forefoot is
// blended between Foot and ToeBase, just ahead of the joint at z=0.131.
const SOCKET_X: f32 = 0.104_787;
const LATERAL: f32 = 0.131_848 - SOCKET_X;
const SOCKET_Z: f32 = -0.008_626;

pub(crate) fn surface_pitch(heel: f32, toe: f32) -> f32 {
    ((toe - heel) / 0.22).atan().clamp(-0.34, 0.34)
}

/// Separate the tilt of the path from the heel and toe roll. Only the
/// latter changes the support point or bends the toe joint.
#[derive(Clone, Copy)]
pub(crate) struct Rocker {
    slope: [f32; 2],
    pub roll: [f32; 2],
    yaw: [f32; 2],
}

impl Rocker {
    pub fn new(phases: [f32; 2], run: f32, blend: f32, slope: [f32; 2]) -> Self {
        Self {
            slope: slope.map(|p| p.clamp(-0.34, 0.34)),
            roll: phases.map(|p| pitch(p, run) * blend),
            yaw: [0.; 2],
        }
    }
    pub fn on_steps(yaw: [f32; 2], roll: [f32; 2]) -> Self {
        Self {
            slope: [0.; 2],
            yaw,
            roll,
        }
    }

    pub fn angles(self) -> [f32; 2] {
        [0, 1].map(|i| self.slope[i] + self.roll[i])
    }

    fn downhill_drop(self) -> f32 {
        // Reserve 12 mm for braking before the lower heel makes contact.
        let x = (-(self.slope[0] + self.slope[1]) / 0.22).clamp(0., 1.);
        0.012 * x * x * (3. - 2. * x)
    }

    /// The point touching the floor at a heel strike or planted turn.
    pub fn contact(heel: bool, slope: f32) -> Vec3 {
        let pin = if heel { Self::HEEL } else { Self::BALL };
        Quat::from_rotation_x(-slope.clamp(-0.34, 0.34)) * Vec3::Z * pin
    }

    const HEEL: f32 = -0.054;
    const ANKLE: Vec3 = Vec3::new(0., ANKLE_Y, 0.009_663);

    /// Bind offsets for tracking the same two points through heel rise.
    pub(crate) fn contact_marks() -> [Vec3; 2] {
        [Self::HEEL, Self::BALL].map(|z| Vec3::Z * z - Self::ANKLE)
    }
    const BALL: f32 = 0.143;

    fn pivot(phase: f32, run: f32) -> f32 {
        Self::pivot_point(pitch(phase, run)).z
    }

    pub(crate) fn pivot_point(roll: f32) -> Vec3 {
        Vec3::Z * if roll < 0. { Self::BALL } else { Self::HEEL }
    }

    fn ankle_target(self, i: usize, step: Vec3) -> Vec3 {
        let pivot = Self::pivot_point(self.roll[i]);
        step + Quat::from_rotation_y(self.yaw[i])
            * (Quat::from_rotation_x(-self.slope[i]) * pivot
                + Quat::from_rotation_x(-self.angles()[i]) * (Self::ANKLE - pivot))
    }
}

impl Pelvis {
    /// Keep the incoming weight shift on the landing. The first tread
    /// takes over height and forward drive together.
    pub fn on_tread(&mut self, support: f32, weight: f32) {
        self.vault += (support * self.blend - self.vault) * weight;
        self.advance *= 1. - weight;
    }

    /// Reach both sole targets with one pelvis. Remove the bind's lateral
    /// offset before the two-link solve, then tilt the leg plane to recover
    /// the requested stance width. A planted boot does not inherit hip sway.
    pub fn plant(&self, targets: [Vec3; 2], rocker: Rocker) -> (Vec3, [[f32; 5]; 2]) {
        let pelvis = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_z(self.roll);
        let ceiling = self.vault - (0.034 + 0.034 * self.run + rocker.downhill_drop()) * self.blend;
        let bend = 0.002 + (0.001 + 0.002 * self.run) * self.blend;
        let steps = [0, 1].map(|i| rocker.ankle_target(i, targets[i]));
        let offset = Vec3::new(self.sway, ceiling, self.advance);
        let (dy, legs) = support(
            offset,
            pelvis,
            steps,
            UPPER + LOWER - bend,
            // Broaden the transition between leg limits as a boot
            // gathers under the body. The running and standing limits
            // are unchanged at either end of the weight transfer.
            self.blend * (0.016 + 0.128 * (1. - self.blend)),
            rocker.roll.map(|angle| (-angle).max(0.) * 1.04),
            rocker.yaw,
        );
        (offset.with_y(dy), legs)
    }
}

const STANCE_SPAN: f32 = UPPER + LOWER - 0.002;
const STANCE_BLEND: f32 = 0.010;

/// How far a flat boot can advance from bind with a level pelvis at
/// a known height. Leave room for the same soft knee limit as stance.
pub(crate) fn seated_reach(hip_offset: f32) -> f32 {
    let down = CC0_HIP_Y + hip_offset - ANKLE_Y + STANCE_BLEND;
    (STANCE_SPAN * STANCE_SPAN - down * down).max(0.).sqrt() - FORWARD
}

/// Support an actor shifting weight over a fitting. Boots are translations
/// from bind in actor space. A planted foot can pivot independently of
/// the pelvis. Solve each knee in the plane of its own shoe.
pub(crate) fn stance(
    shift: Vec3,
    pelvis: Quat,
    boots: [Vec3; 2],
    yaw: [f32; 2],
) -> (f32, [[f32; 5]; 2]) {
    let ankles = std::array::from_fn(|i| bind_ankle(i == 1) + boots[i]);
    support(
        shift,
        pelvis,
        ankles,
        STANCE_SPAN,
        STANCE_BLEND,
        [0.; 2],
        yaw,
    )
}

fn support(
    shift: Vec3,
    pelvis: Quat,
    ankles: [Vec3; 2],
    max_plane: f32,
    cushion: f32,
    toes: [f32; 2],
    yaw: [f32; 2],
) -> (f32, [[f32; 5]; 2]) {
    let root = shift.with_y(CC0_HIPS_REST_Y);
    let reaches = [1., -1.].map(|sign| {
        let i = usize::from(sign < 0.);
        let hip = root + pelvis * Vec3::new(sign * SOCKET_X, CC0_HIP_Y - root.y, SOCKET_Z);
        Quat::from_rotation_y(-yaw[i]) * (ankles[i] - hip)
    });
    let [left, right] = reaches.map(|d| {
        let h2 = max_plane * max_plane + LATERAL * LATERAL - d.x * d.x - d.z * d.z;
        d.y + h2.max(0.015).sqrt()
    });
    // A hard minimum changes velocity abruptly when the limiting leg
    // switches. The small blend stays below both limits so neither
    // contact has to slip.
    let smooth_min = |a: f32, b: f32| {
        let overlap = (cushion - (a - b).abs()).max(0.);
        a.min(b) - overlap * overlap / (4. * cushion.max(f32::EPSILON))
    };
    let dy = smooth_min(shift.y, smooth_min(left, right));
    let legs = std::array::from_fn(|i| {
        let offset = reaches[i];
        let down = dy - offset.y;
        let lateral = if i == 0 { LATERAL } else { -LATERAL };
        let vertical = (down * down + offset.x * offset.x - lateral * lateral)
            .max(0.001)
            .sqrt();
        let incline = offset.x.atan2(down) - lateral.atan2(vertical);
        let length = vertical.hypot(offset.z).clamp(0.04, max_plane);
        let (thigh, shin) = leg_angles((-offset.z).atan2(vertical), length, UPPER, LOWER);
        let a = -thigh - UPPER_PITCH;
        let b = -shin - LOWER_PITCH;
        [
            a,
            a - b,
            -b,
            toes[i],
            if i == 0 { incline } else { -incline },
        ]
    });
    (dy, legs)
}

// The thigh rotates in a plane perpendicular to the floor. Undo the
// parent's hip turn and bank and then remove the plane tilt at the ankle.
pub(crate) fn thigh(pelvis: Quat, pitch: f32, incline: f32) -> Quat {
    (pelvis.inverse() * Quat::from_rotation_z(incline) * Quat::from_rotation_x(-pitch)).normalize()
}

pub(crate) fn foot(pitch: f32, knee: f32, incline: f32, dorsi: f32) -> Quat {
    (Quat::from_rotation_x(pitch - knee)
        * Quat::from_rotation_z(-incline)
        * Quat::from_rotation_x(-dorsi))
    .normalize()
}

/// A planted foot when crouching, or a sole target during a step.
/// Return deltas from the bind pose, not absolute segment angles.
pub(crate) fn plant(shift: Vec3) -> [f32; 5] {
    let down = CC0_HIP_Y + shift.y - ANKLE_Y;
    let back = shift.z - FORWARD;
    let reach = down
        .hypot(back)
        .clamp((UPPER - LOWER).abs() + 0.001, UPPER + LOWER);
    let (thigh, shin) = leg_angles(back.atan2(down), reach, UPPER, LOWER);
    let a = -thigh - UPPER_PITCH;
    let b = -shin - LOWER_PITCH;
    [a, a - b, -b, 0., 0.]
}

/// Flat shoe at a planted ankle, relative to the moving root.
/// Use the same bind offset as the measured shoe envelope.
pub(crate) fn planted_sole(yaw: Quat, right: bool, forward: f32, scale: f32) -> [Vec3; 5] {
    let ankle = bind_ankle(right) + Vec3::Z * forward;
    sole(yaw * ankle * scale, yaw, right, scale)
}

pub(crate) fn bind_ankle(right: bool) -> Vec3 {
    Vec3::new(
        if right { -0.131_848 } else { 0.131_848 },
        ANKLE_Y,
        0.009_662,
    )
}

/// Sole envelope of the sixteen wardrobe shoes up to ankle height,
/// relative to the foot joint. Keep the tapered toe during a pivot.
pub(crate) fn sole(ankle: Vec3, rotation: Quat, right: bool, scale: f32) -> [Vec3; 5] {
    let sign = if right { -1. } else { 1. };
    [
        (0.067, -0.056),
        (0.211, -0.056),
        (0.211, 0.156),
        (0.148, 0.219),
        (0.067, 0.219),
    ]
    .map(|(x, z)| ankle + rotation * (Vec3::new(sign * x, 0., z) - bind_ankle(right)) * scale)
}

/// Clip the outline to the depths occupied by the rim before measuring
/// the lowest point. A pointed toe and a raised heel differ in height.
pub(crate) fn clearance(sole: &[Vec3; 5], depth: impl Fn(Vec3) -> f32, rim: Vec3) -> Option<f32> {
    let mut lowest = f32::INFINITY;
    let mut prev = sole[4];
    let mut start = depth(prev);
    for &end in sole {
        let d = depth(end);
        if (rim.x..=rim.y).contains(&d) {
            lowest = lowest.min(end.y);
        }
        for limit in [rim.x, rim.y] {
            if start.min(d) < limit && limit < start.max(d) {
                let at = (limit - start) / (d - start);
                lowest = lowest.min(prev.y + at * (end.y - prev.y));
            }
        }
        prev = end;
        start = d;
    }
    lowest.is_finite().then_some(lowest - rim.z)
}
