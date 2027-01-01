//! Keep a supporting sole in the same patch of ground while the root
//! travels and turns. All positions after observation are in rig metres.
use super::{Grade, Rocker, half_width, path, transfer};
use bevy::prelude::*;
use worldgen::Point;

#[derive(Clone, Copy)]
pub(crate) struct Stride {
    pub phase: f32,
    pub length: f32,
    pub run: f32,
    pub blend: f32,
    pub grade: Grade,
    pub stairs: bool,
}

impl Stride {
    pub fn phases(self) -> [f32; 2] {
        [self.phase, (self.phase + 0.5).fract()]
    }

    fn sample(self) -> [Vec3; 2] {
        let width = half_width(self.blend, self.run);
        let phases = self.phases();
        [0, 1].map(|i| {
            let p = phases[i];
            Vec3::new(
                if i == 0 { width } else { -width },
                path::lift(p, self.run, self.stairs) * self.blend,
                (path::forward(p, self.length, self.run) + self.grade.offset(1.)) * self.blend,
            )
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    yaw: f32,
    phase: [f32; 2],
    run: f32,
    soles: [Vec3; 2],
    correction: [Vec2; 2],
    paused: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tracks {
    root: Option<(Point, Vec3)>,
    travel: Vec2,
    frame: Option<Frame>,
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(crate) const STOP_SECONDS: f32 = 0.34;
const CLOSE: f32 = STOP_SECONDS * 0.5;

impl Frame {
    fn step(&mut self, old: Self, stride: Stride, travel: Vec2, dt: f32) {
        const BACK: f32 = 0.45;
        // Leave small changes of grade alone. Absorb sub-centimetre errors
        // at toe-off instead of peeling the sole off the ground early.
        const TOLERANCE: f32 = 0.012;
        // Positive yaw turns +Z towards +X. Express both the old
        // support and the new travel vector in this frame's axes.
        let turn = Vec2::from_angle(self.yaw - old.yaw);
        let delta = Vec2::from_angle(self.yaw).rotate(travel);
        let course = delta.normalize_or_zero();
        let steer = Vec2::new(course.y, -course.x);
        let distance = travel.length();
        let landing = path::landing(stride.length, stride.run) + stride.grade.offset(1.);
        let gap = 2. * half_width(1., 1.);
        // The other foot must be able to close to its idle mark even
        // if the player lets go of the key halfway through the turn.
        let inner = gap - half_width(0., 0.);
        for (i, foot) in self.soles.iter_mut().enumerate() {
            let home = foot.xz();
            let phase = self.phase[i];
            let swing = transfer(phase, stride.run);
            let strike = phase < old.phase[i] && old.paused == 0.;
            let mut wanted = if strike {
                // Keep the final correction through heel strike.
                home + old.correction[i]
            } else if swing > 0. {
                // Lead with the free foot. Aim the next heel along
                // the path while the torso catches up.
                let heel = Vec2::new(home.x, landing + Rocker::HEEL);
                let aim = (steer.rotate(heel) - heel) * (1. - stride.run);
                let last = transfer(old.phase[i], old.run);
                let keep = ease(1. - swing) / ease(1. - last).max(f32::EPSILON);
                let gain = 1. - keep.min(1.);
                let prior = old.correction[i];
                let adjust = ((aim - prior) * gain).clamp_length_max(dt * 1.45);
                home + prior + adjust
            } else {
                let pivot = Vec2::Y * Rocker::pivot(phase, stride.run);
                let mut planted = turn.rotate(old.soles[i].xz() + pivot) - delta - pivot;
                // A sharp turn can leave the boot too far behind at
                // toe-off. Share just that excess over the remaining
                // support instead of dragging a straight knee at full speed.
                if stride.blend == 1. {
                    let remaining = (path::support_fraction(stride.run) - phase) * stride.length;
                    let excess = (remaining - planted.y - BACK - TOLERANCE).max(0.);
                    let share = (distance / remaining.max(0.21)).min(1.);
                    planted.y += (1. - stride.run) * excess * share;
                }
                planted
            };
            let sign = if i == 0 { 1. } else { -1. };
            wanted.y = wanted.y.clamp(home.y.min(-BACK), home.y.max(0.36));
            wanted.x = sign * (sign * wanted.x).clamp(inner, 0.285);
            self.correction[i] = wanted - home;
            *foot = Vec3::new(wanted.x, foot.y, wanted.y);
        }
        // Give clearance to the recovering shoe, leaving the loaded
        // one in place. The wardrobe soles extend 65 mm inboard.
        let missing = gap - (self.soles[0].x - self.soles[1].x);
        if missing > 0. {
            let i = usize::from(self.phase[0] < 0.5);
            let outward = if i == 0 { missing } else { -missing };
            self.soles[i].x += outward;
            self.correction[i].x += outward;
        }
    }
}

impl Tracks {
    /// Difference the integer origins before converting to render metres.
    /// Losing the root, a warp or changing storeys releases both anchors.
    pub fn observe(&mut self, origin: Point, at: Vec3) -> Option<Vec3> {
        let prior = self.root.replace((origin, at));
        self.travel = Vec2::ZERO;
        let (last, position) = prior?;
        let rebase = Vec3::new(
            last.x.saturating_sub(origin.x) as f32,
            0.,
            last.y.saturating_sub(origin.y) as f32,
        );
        let travel = at - (position + rebase);
        if !travel.is_finite()
            || travel.xz().length_squared() > 2.40 * 2.40
            || travel.y.abs() > 1.85
        {
            self.reset();
            return None;
        }
        self.travel = travel.xz();
        Some(travel)
    }

    pub fn moving(&self, dt: f32) -> bool {
        // Distance per second keeps shuffling visible at high refresh.
        self.travel.length() > (dt * 0.08).clamp(0.0001, 0.004)
    }

    pub fn reset(&mut self) {
        self.frame = None;
    }

    pub fn facing(&self) -> Option<f32> {
        self.frame.map(|f| f.yaw)
    }

    pub fn soles(&self, stride: Stride) -> [Vec3; 2] {
        self.frame
            .map_or_else(|| stride.sample(), |frame| frame.soles)
    }

    /// On departure the supporting ankle is already under the hip.
    /// Free the inside leg for a side step into the new heading.
    pub fn departure(&self, heading: f32, run: f32) -> f32 {
        let inside_left = self.frame.is_some_and(|f| (heading - f.yaw).sin() > 0.01);
        path::landing(1., run) + if inside_left { 0.5 } else { 0. }
    }

    pub fn place(&mut self, stride: Stride, yaw: f32, scale: f32, dt: f32) {
        let travel = self.travel / scale;
        // Stairs have their own tread samples. Never drag a foot through
        // a riser or across a skipped animation interval.
        if stride.stairs || !yaw.is_finite() || travel.length_squared() > 0.42 * 0.42 {
            self.reset();
            return;
        }
        let moving = stride.blend > 0. && self.moving(dt);
        let nominal = stride.sample();
        let mut next = Frame {
            yaw,
            phase: stride.phases(),
            run: stride.run,
            soles: nominal,
            correction: [Vec2::ZERO; 2],
            paused: if moving { 0. } else { 2. * CLOSE },
        };
        if let Some(old) = self.frame {
            if moving {
                next.step(old, stride, travel, dt);
            } else if old.paused < 2. * CLOSE {
                // Close the trailing leg first. The other heel stays
                // planted until the first sole has taken the weight.
                next.paused = (old.paused + dt).min(2. * CLOSE);
                next.phase = old.phase;
                for (i, home) in nominal.iter().enumerate() {
                    let delay = if old.phase[i] >= 0.5 { 0. } else { CLOSE };
                    let u = (old.paused - delay) / CLOSE;
                    let v = (next.paused - delay) / CLOSE;
                    let keep = ease(1. - v) / ease(1. - u).max(f32::EPSILON);
                    let rest = Vec3::X * half_width(0., 0.) * if i == 0 { 1. } else { -1. };
                    let mut foot = rest.lerp(old.soles[i], keep);
                    let arc = (std::f32::consts::PI * v.clamp(0., 1.)).sin();
                    foot.y = foot.y.max(0.044 * arc * arc);
                    next.soles[i] = foot;
                    next.correction[i] = (foot - *home).xz();
                }
            }
        }
        self.frame = Some(next);
    }
}
