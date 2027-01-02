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
    lag: f32,
    crossing: f32,
    paused: f32,
    gather: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tracks {
    root: Option<(Point, Vec3)>,
    travel: Vec2,
    frame: Option<Frame>,
    swing_lag: f32,
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(crate) const STOP_SECONDS: f32 = 0.34;
// A loaded boot can pass under the other hip on a tight turn.
const CROSSOVER: f32 = 0.24;
// Start a shorter step before the heel exhausts the extra reach
// available while rolling over the ball of the foot.
const SHORTEN_AT: f32 = 0.45;
const BACK: f32 = 0.49;
// Let the foot roll through a small error in the surveyed grade.
const TOLERANCE: f32 = 0.012;
// Keep small adjustments inside the same soft limit as the stance.
const MARGIN: f32 = 0.024;

impl Frame {
    fn step(&mut self, old: Self, stride: Stride, travel: Vec2, dt: f32) {
        // Positive yaw turns +Z towards +X. Express both the old
        // support and the new travel vector in this frame's axes.
        let turn = Vec2::from_angle(self.yaw - old.yaw);
        let delta = Vec2::from_angle(self.yaw).rotate(travel);
        let course = delta.normalize_or_zero();
        let steer = Vec2::new(course.y, -course.x);
        let distance = travel.length();
        let landing = path::landing(stride.length, stride.run) + stride.grade.offset(1.);
        let gap = 2. * half_width(1., 1.);
        for (i, foot) in self.soles.iter_mut().enumerate() {
            let home = foot.xz();
            let phase = self.phase[i];
            let swing = transfer(phase, stride.run);
            let strike = phase < old.phase[i] && old.paused == 0.;
            // In the contact frame the stride curve has already accounted
            // for forward travel. Rotate the mark through the same turn as
            // the body and undo only the residual sliding on the floor.
            let drift = |pivot: f32| {
                let mark = old.soles[i].xz() + Vec2::Y * pivot;
                (turn.rotate(mark) - mark - delta + Vec2::Y * distance)
                    * (1. - stride.run)
                    * stride.blend
            };
            let mut wanted = if strike {
                home + old.correction[i] + drift(Rocker::HEEL)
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
                // The rear toes still bear weight as the heel lifts.
                home + prior + adjust + drift(Rocker::BALL) * (1. - ease(swing * 6.))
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
            // Ease the last few centimetres of a correction. Hitting a
            // rigid limit here would snap a loaded knee and lift the hip.
            let limit = |previous: f32, target: f32, edge: f32, margin: f32| {
                let start = edge + margin;
                if target >= previous || target >= start {
                    return target;
                }
                // Only the remaining part of a step inside the margin
                // feels the limit. A long frame can cross it in one go.
                let a = previous.min(start);
                edge + (a - edge) * ((target - a) / margin).exp()
            };
            let previous = old.soles[i];
            if wanted.y < home.y {
                wanted.y = limit(previous.z, wanted.y, -BACK, 2. * MARGIN);
            }
            wanted.y = wanted.y.clamp(home.y.min(-BACK), home.y.max(0.36));
            let across = limit(sign * previous.x, sign * wanted.x, -CROSSOVER, MARGIN);
            // An outside leg may already be wide to clear its neighbour.
            // Let it return under its own weight instead of clamping it
            // back to the limit for an unimpeded step in a single frame.
            let reach = 0.31_f32.max(sign * previous.x);
            let eased = -limit(-sign * previous.x, -across, -reach, MARGIN);
            wanted.x = sign * eased.clamp(-CROSSOVER, reach);
            self.correction[i] = wanted - home;
            *foot = Vec3::new(wanted.x, foot.y, wanted.y);
        }
        // Give clearance to the recovering shoe, leaving the loaded
        // one in place. The wardrobe soles extend 65 mm inboard.
        let missing = gap - (self.soles[0].x - self.soles[1].x);
        if missing > 0. {
            // On the strike frame the previous shoe still carries the
            // weight. Make space with the arriving heel until it lands.
            let i = usize::from(old.phase[0] < 0.5);
            let outward = if i == 0 { missing } else { -missing };
            self.soles[i].x += outward;
            self.correction[i].x += outward;
        }
        // Measure the lateral displacement of the pair, not which
        // foot carries weight. Changing the latter is discontinuous.
        let offset = (self.soles[0].x + self.soles[1].x) * 0.5;
        self.crossing = old.crossing + (offset - old.crossing) * (1. - (-dt * 16.).exp());
    }

    // If the planted foot is under the other hip at a corner, land
    // wide first. Transfer weight, then bring the wide shoe in last.
    fn close(&mut self, old: Self, dt: f32) {
        let glide = |u| super::glide(u, 0.18);
        self.paused = (old.paused + dt).min(STOP_SECONDS);
        self.phase = old.phase;
        let first = usize::from(old.phase[0] < 0.5);
        let sign = if first == 0 { 1. } else { -1. };
        let width = half_width(0., 0.);
        // The gap sets the minimum width for the first landing. Keep
        // that choice while both feet move. Only a crossing needs time
        // for the short third step back to stance width.
        let gap = 2. * half_width(1., 1.);
        self.gather = if old.paused == 0. {
            (gap + sign * old.soles[1 - first].x - width).max(0.)
        } else {
            old.gather
        };
        let reach = (self.gather / (gap + CROSSOVER - width)).sqrt().min(1.);
        // Let both boots carry weight between ordinary steps.
        // A wide crossing needs that time for the final inward step.
        let first_landing = 0.144 - 0.018 * reach;
        let release = first_landing + 0.026 * (1. - reach);
        let last = STOP_SECONDS - 0.072 * reach;
        for i in 0..2 {
            let (start, end, x, lift) = if i != first {
                (release, last, -sign * width, 0.044)
            } else if self.paused > last {
                (last, STOP_SECONDS, sign * width, 0.015 * reach)
            } else {
                (0., first_landing, sign * (width + self.gather), 0.044)
            };
            let u = (old.paused - start) / (end - start);
            let v = (self.paused - start) / (end - start);
            let keep = glide(1. - v) / glide(1. - u).max(f32::EPSILON);
            let mut foot = (Vec3::X * x).lerp(old.soles[i], keep);
            let arc = (std::f32::consts::PI * v.clamp(0., 1.)).sin();
            foot.y = foot.y.max(lift * arc * arc);
            self.correction[i] = (foot - self.soles[i]).xz();
            self.soles[i] = foot;
        }
        self.crossing = old.crossing * (1. - dt / (STOP_SECONDS - old.paused)).max(0.);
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
        self.swing_lag = 0.;
    }

    pub fn facing(&self) -> Option<f32> {
        self.frame.map(|f| f.yaw)
    }

    /// A turn can leave less room behind the loaded heel than the
    /// remaining stride needs. Bring the next landing forward in time
    /// before asking the supporting sole to slide along the floor.
    /// Distance is expressed in cycles of the current stride.
    pub fn step_phase(&mut self, stride: Stride, heading: f32, nominal: f32, dt: f32) -> f32 {
        let Some(old) = self.frame else {
            return nominal;
        };
        self.swing_lag *= (-4. * dt).exp();
        if stride.stairs || stride.blend < 0.999 || old.paused > 0. || stride.run >= 1. {
            return nominal;
        }
        let i = usize::from(old.phase[0] >= 0.5);
        let phase = old.phase[i];
        let pivot = Vec2::Y * Rocker::pivot(phase, stride.run);
        let foot = old.soles[i].xz() + pivot;
        let along = Vec2::from_angle(heading - old.yaw).rotate(foot).y - pivot.y;
        let remaining = (path::support_fraction(stride.run) - phase) * stride.length;
        let excess = (remaining - along - SHORTEN_AT - TOLERANCE).max(0.);
        // A heel near its soft limit can roll through the step at
        // normal cadence. Shorten only when that margin runs out.
        let pressure = ease((excess - MARGIN) / MARGIN);
        let advance = excess * pressure * (1. - (-dt * 12.).exp()) / stride.length;
        let extra = advance.min(0.5 * nominal) * (1. - stride.run);
        // The shoulder pendulum absorbs the short step over the next
        // few frames. Heel strikes stay on the actual landing clock.
        self.swing_lag = (self.swing_lag + extra).min(0.12);
        nominal + extra
    }

    // The feet turn at once. Carry the upper body's angular error
    // across frames. Integrate a constant turn rate over this sample
    // so the same arc at 15 and 120 Hz produces the same twist.
    fn follow(&self, yaw: f32, dt: f32) -> f32 {
        use std::f32::consts::{PI, TAU};
        let Some(f) = self.frame else { return 0. };
        if dt <= 0. || !dt.is_finite() {
            return f.lag;
        }
        const RATE: f32 = 26.;
        let angle = (yaw - f.yaw + PI).rem_euclid(TAU) - PI;
        let limit = (angle / dt).clamp(-8., 8.) / RATE;
        f.lag + (limit - f.lag) * (1. - (-dt * RATE).exp())
    }

    pub fn swing(&self, phase: f32, blend: f32, sprint: f32, speed: f32) -> super::SwingCycle {
        let (lag, crossing) = self.frame.map_or((0., 0.), |f| (f.lag, f.crossing));
        super::SwingCycle {
            progress: phase - self.swing_lag,
            w: super::swing_weight(blend, speed),
            sprint: sprint.clamp(0., 1.),
            lag,
            crossing,
        }
    }

    /// Share a turn across the belt and both legs. Flex both knees
    /// before the trailing boot runs out of reach.
    pub fn balance(&self, pelvis: &mut super::Pelvis) {
        if let Some(f) = self.frame {
            // A cross-step pulls the belt with it, with diminishing
            // response near full reach so the trunk stays over the hips.
            let shift = f.crossing * (1. - 1.5 * f.crossing * f.crossing);
            pelvis.sway += 0.20 * shift;
            pelvis.vault -= 1.125 * shift * shift;
        }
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

    /// Work in rig metres. Rotate each supporting ankle around a fixed
    /// point on its sole, passing the load to the opposite boot halfway.
    pub fn pivot(&mut self, stride: Stride, yaw: f32, arc: f32, t: f32, dt: f32) {
        self.swing_lag = 0.;
        let swivel = |foot: Vec3, angle: f32, pin: f32| {
            let joint = Vec2::Y * pin;
            let q = Vec2::from_angle(angle).rotate(foot.xz() + joint) - joint;
            Vec3::new(q.x, 0., q.y)
        };
        let lift = |a: Vec3, b: Vec3, p: f32| {
            let weight = (p * std::f32::consts::PI).sin().powi(2);
            a.lerp(b, ease(p)) + Vec3::Y * 0.042 * weight
        };
        let outside = Vec3::X * (-arc.signum() * half_width(0., 0.));
        let exchange = -outside + Vec3::Z * Rocker::HEEL;
        let mut soles = if t <= 0.5 {
            [
                swivel(outside, t * arc, Rocker::BALL),
                lift(-outside, exchange, t * 2.),
            ]
        } else {
            let back = swivel(outside, arc * 0.5, Rocker::BALL);
            [
                lift(back, outside, t * 2. - 1.),
                swivel(exchange, (t - 0.5) * arc, Rocker::HEEL),
            ]
        };
        if arc > 0. {
            soles.swap(0, 1);
        }
        let rest = stride.sample();
        self.frame = Some(Frame {
            lag: self.follow(yaw, dt),
            crossing: 0.,
            yaw,
            phase: stride.phases(),
            run: stride.run,
            soles,
            gather: 0.,
            paused: 0.,
            correction: [0, 1].map(|i| (soles[i] - rest[i]).xz()),
        });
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
            lag: self.follow(yaw, dt),
            crossing: 0.,
            yaw,
            phase: stride.phases(),
            run: stride.run,
            soles: nominal,
            correction: [Vec2::ZERO; 2],
            gather: 0.,
            paused: if moving { 0. } else { STOP_SECONDS },
        };
        if let Some(old) = self.frame {
            if moving {
                next.step(old, stride, travel, dt);
            } else if old.paused < STOP_SECONDS {
                self.swing_lag *= (-dt * 8.).exp();
                next.close(old, dt);
            } else {
                self.swing_lag = 0.;
            }
        }
        self.frame = Some(next);
    }
}
