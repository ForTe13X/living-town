//! A stair core reserves one hole on every landing. +Z is the open arrival
//! side of both flight types. A section cut hides the upper part of the rise.
use super::*;
use worldgen::regional::town_interior::StairCore;
mod profile;
use profile::Profile;
pub(crate) use profile::TownFlight;

struct Flight<'a> {
    batch: &'a mut Batch,
    frame: Frame,
    finish: &'a Finish,
    profile: Profile,
    cut: f32,
}

impl Flight<'_> {
    fn member(&mut self, mut a: Vec3, mut b: Vec3, thickness: f32, material: Material) {
        // Clip the whole square section, including the upper corners of an
        // inclined stringer. Vertical posts need no reduction in length.
        let diff = b - a;
        if diff.length_squared() < 1e-6 {
            return;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, diff.normalize());
        let vertical = rot.inverse() * Vec3::Y;
        let limit = self.cut - thickness * 0.5 * (vertical.x.abs() + vertical.z.abs());
        if a.y > limit && b.y > limit {
            return;
        }
        if a.y > limit {
            a = b.lerp(a, (limit - b.y) / (a.y - b.y));
        } else if b.y > limit {
            b = a.lerp(b, (limit - a.y) / (b.y - a.y));
        }
        let diff = b - a;
        if diff.length_squared() < 1e-6 {
            return;
        }
        self.batch.surface_oriented_box(
            self.frame.point((a + b) * 0.5),
            Vec3::new(thickness, diff.length(), thickness),
            self.frame.rot * rot,
            material.1,
            material.0,
        );
    }

    fn tread(&mut self, outline: [Vec3; 4]) {
        if outline[0].y > self.cut {
            return;
        }
        let top = outline.map(|p| self.frame.point(p));
        self.batch.surface_prism(
            top.map(|p| p - Vec3::Y * 0.066),
            top,
            color([0.65, 0.47, 0.31], 1.),
            Surface::Oak,
        );
    }

    fn board(&mut self, x: f32, y: f32, z: f32, width: f32, depth: f32) {
        let mid = Vec3::new(x, y, z);
        let dx = Vec3::X * (0.5 * width);
        let dz = Vec3::Z * (0.5 * depth);
        self.tread([mid - dx - dz, mid - dx + dz, mid + dx + dz, mid + dx - dz]);
    }

    fn switchback(&mut self) {
        let profile = self.profile;
        let steps = profile.count() / 2;
        let landing = Profile::LANDING;
        let run = self.profile.depth - landing;
        let step = run / steps as f32;
        let half = self.profile.rise * 0.5;
        let front = self.profile.depth * 0.5;
        let back = front - run;
        let width = self.profile.width * 0.5 - 0.04;
        let lift = Vec3::Y * 0.86;
        // Members are centred on their axes. Inset their ends by the
        // half-section plus a fitting tolerance at the landing edges.
        let stringer = 0.112;
        let cross_beam = 0.12;
        let end_inset = stringer * 0.5 + 0.004;
        let trim = self.finish.trim;
        let accent = self.finish.accent;
        self.board(
            0.,
            half,
            back - landing * 0.5,
            self.profile.width - 0.02,
            landing,
        );
        for side in [-1., 1.] {
            let run_at = |t: f32| profile.run(side, t);
            for i in 0..steps {
                let t = (i + 1) as f32 / steps as f32;
                let q = run_at(t);
                self.board(q.x, q.y, q.z - side * step * 0.5, width, step);
            }
            for edge in [-1., 1.] {
                let shift = Vec3::X * (edge * (width * 0.5 - 0.058));
                let a = run_at(0.) + shift + Vec3::Z * side * end_inset;
                let b = run_at(1.) + shift - Vec3::Z * side * end_inset;
                self.member(a - Vec3::Y * 0.038, b - Vec3::Y * 0.038, stringer, trim);
                self.member(a + lift, b + lift, 0.049, accent);
                for i in 0..=steps {
                    let q = a.lerp(b, i as f32 / steps as f32);
                    self.member(q, q + lift, 0.026, trim);
                }
            }
        }
        let x = 0.5 * self.profile.width - 0.084;
        let rear = -front + cross_beam * 0.5 + 0.004;
        let left = Vec3::new(-x, half, rear);
        let right = Vec3::new(x, half, rear);
        self.member(left + lift, right + lift, 0.05, accent);
        self.member(left - Vec3::Y * 0.11, right - Vec3::Y * 0.11, cross_beam, trim);
        for i in 0..=8 {
            let q = left.lerp(right, i as f32 / 8.);
            self.member(q, q + lift, 0.026, trim);
        }
        for p in [left, right] {
            let q = Vec3::new(p.x, p.y, back);
            self.member(p + lift, q + lift, 0.05, accent);
            self.member(p - Vec3::Y * 0.11, q - Vec3::Y * 0.11, cross_beam, trim);
        }
    }

    fn spiral(&mut self) {
        let steps = self.profile.count();
        let radius = self.profile.radius();
        let rise = self.profile.rise;
        let pos = Profile::arc;
        self.member(Vec3::ZERO, Vec3::Y * (rise + 0.80), 0.159, self.finish.trim);
        for i in 0..steps {
            let a = i as f32 / steps as f32;
            let b = (i + 1) as f32 / steps as f32;
            let y = rise * b;
            self.tread([
                pos(a, 0.073, y),
                pos(a, radius, y),
                pos(b, radius, y),
                pos(b, 0.073, y),
            ]);
            let outer = radius - 0.038;
            let hand_a = pos(a, outer, rise * a + 0.89);
            let hand_b = pos(b, outer, y + 0.89);
            // The rail returns before each landing, leaving access from +Z.
            if a >= 0.065 && b <= 0.935 {
                self.member(pos(a, outer, y), hand_a, 0.026, self.finish.trim);
                self.member(hand_a, hand_b, 0.050, self.finish.accent);
                self.member(pos(b, outer, y), hand_b, 0.026, self.finish.trim);
            }
            self.member(
                pos(a, outer, rise * a - 0.032),
                pos(b, outer, y - 0.032),
                0.064,
                self.finish.trim,
            );
        }
    }

    fn guard(&mut self) {
        let x = self.profile.width * 0.5 - 0.026;
        let z = self.profile.depth * 0.5 - 0.026;
        let points = [
            Vec3::new(-x, 0., z),
            Vec3::new(-x, 0., -z),
            Vec3::new(x, 0., -z),
            Vec3::new(x, 0., z),
        ];
        let h = Vec3::Y * 0.94;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            self.member(a + h, b + h, 0.044, self.finish.accent);
            self.member(a + h * 0.48, b + h * 0.48, 0.028, self.finish.trim);
            for i in 0..4 {
                let q = a.lerp(b, i as f32 / 4.);
                self.member(q, q + h, 0.032, self.finish.trim);
            }
        }
        let p = points[3];
        self.member(p, p + h, 0.032, self.finish.trim);
    }
}

pub(super) fn emit(
    batch: &mut Batch,
    frame: Frame,
    finish: &Finish,
    core: StairCore,
    down: bool,
    up: bool,
) {
    let frame = frame.aligned(core.bounds, core.quarter_turns);
    let rise = finish.height + SLAB;
    let mut f = Flight {
        batch,
        frame,
        finish,
        profile: Profile::new(core, rise),
        cut: f32::INFINITY,
    };
    if down {
        f.guard();
    }
    for offset in [-1, 0] {
        if (offset == -1 && !down) || (offset == 0 && !up) {
            continue;
        }
        f.frame.origin = frame.origin + Vec3::Y * (offset as f32 * rise);
        f.cut = if finish.archviz || finish.travelling {
            rise + 0.94
        } else {
            1.12 - offset as f32 * rise
        };
        if core.spiral {
            f.spiral();
        } else {
            f.switchback();
        }
    }
}
