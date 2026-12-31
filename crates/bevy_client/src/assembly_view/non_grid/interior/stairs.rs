//! A stair core reserves one hole on every landing. +Z is the open arrival
//! side of both flight types. A section cut hides the upper part of the rise.
use super::*;
use worldgen::regional::town_interior::StairCore;
mod profile;
use profile::Profile;
pub(crate) use profile::TownFlight;

const LINING: f32 = 0.008;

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
        self.member(
            left - Vec3::Y * 0.11,
            right - Vec3::Y * 0.11,
            cross_beam,
            trim,
        );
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

    // The circulation solver reserves a solid core on three sides.
    // Keep the skin just inside this reservation, including at setbacks.
    fn enclosure(&mut self, up: bool) {
        let (w, d) = (self.profile.width, self.profile.depth);
        let h = if self.finish.archviz {
            if up {
                self.profile.rise
            } else {
                self.finish.height
            }
        } else {
            0.86
        };
        let mut wrap = |low: f32, high: f32, material: Material| {
            let y = (low + high) * 0.5;
            for side in [-1., 1.] {
                self.frame.block(
                    self.batch,
                    Vec3::new(side * (w - LINING) * 0.5, y, 0.),
                    Vec3::new(LINING, high - low, d),
                    material.1,
                    material.0,
                );
            }
            self.frame.block(
                self.batch,
                Vec3::new(0., y, (LINING - d) * 0.5),
                Vec3::new(w - 2. * LINING, high - low, LINING),
                material.1,
                material.0,
            );
        };
        wrap(0., 0.11, self.finish.trim);
        wrap(0.11, 0.74, self.finish.wall);
        wrap(0.74, 0.78, self.finish.accent);
        wrap(0.78, h, self.finish.wall);
        if !self.finish.archviz {
            wrap(
                h,
                h + 0.036,
                (LINDEN_POCHE_SURFACE, color(LINDEN_POCHE_RGB, 1.)),
            );
        }
    }
}

pub(super) fn emit(batch: &mut Batch, frame: Frame, finish: &Finish, core: StairCore, up: bool) {
    let frame = frame.aligned(core.bounds, core.quarter_turns);
    let rise = finish.height + SLAB;
    let mut f = Flight {
        batch,
        frame,
        finish,
        profile: Profile::new(core, rise),
        cut: if finish.archviz || finish.travelling {
            rise + 0.94
        } else {
            1.12
        },
    };
    f.enclosure(up);
    if !up {
        return;
    }
    if core.spiral {
        f.spiral();
    } else {
        f.switchback();
    }
}

/// Light the mouth of the stair and the turn in the open shaft. The
/// rear housing is above the half-landing and its handrail. At a through
/// view the far landing also contributes its normal entry lamp.
pub(super) fn lights(
    frame: Frame,
    core: StairCore,
    rise: f32,
    up: bool,
    travelling: bool,
) -> impl Iterator<Item = kit::Fitted> {
    use crate::assembly_view::fittings::models::{Model, library};

    let frame = frame.aligned(core.bounds, core.quarter_turns);
    let profile = Profile::new(core, rise);
    let model = &library().pieces[&Model::StairLight];
    let seat = LINING + f32::from(model.footprint[1]) * MM * 0.5;
    let mounted = |local, yaw| kit::Fitted {
        frame: Frame {
            origin: frame.point(local),
            rot: frame.rot * Quat::from_rotation_y(yaw),
        },
        model: model.clone(),
        scale: Vec3::ONE,
    };
    let side = if core.spiral { 1. } else { -1. };
    // Centre the turn light over a rectangular landing. A curved
    // flight reaches the middle of the back wall, so use the opposite
    // corner instead. Keep a gap for the plate beside each corner.
    let inset = 0.15 + f32::from(model.footprint[0]) * MM * 0.5;
    let entrance = Vec3::new(
        side * (profile.width * 0.5 - seat),
        1.84,
        profile.depth * 0.5 - inset,
    );
    let across = if core.spiral {
        inset - profile.width * 0.5
    } else {
        0.
    };
    let rear = Vec3::new(across, 0.5 * rise + 1.72, seat - profile.depth * 0.5);
    let inward = -side * std::f32::consts::FRAC_PI_2;
    [
        Some(mounted(entrance, inward)),
        up.then(|| mounted(rear, 0.)),
        (up && travelling).then(|| mounted(entrance + Vec3::Y * rise, inward)),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::town_interior::FloorRect;

    #[test]
    fn every_spiral_lamp_clears_the_swept_circle_between_treads() {
        let frame = Frame {
            origin: Vec3::ZERO,
            rot: Quat::IDENTITY,
        };
        for width in [1540, 1760] {
            let half = width / 2;
            for turn in 0..4 {
                let core = StairCore {
                    bounds: FloorRect {
                        min: [-half; 2],
                        max: [half; 2],
                    },
                    quarter_turns: turn,
                    spiral: true,
                };
                let radius = Profile::new(core, 3.45).walk_radius();
                let lamps: Vec<_> = lights(frame, core, 3.45, true, true).collect();
                assert_eq!(lamps.len(), 3);
                for lamp in lamps {
                    // Closest point of the entire case, including the flat
                    // edges between vertices, against a complete circle.
                    let center = lamp.frame.rot.inverse() * -lamp.frame.origin;
                    let [x, z] = lamp.model.footprint.map(|v| 0.5 * f32::from(v) * MM);
                    let near = (center.x.abs() - x)
                        .max(0.)
                        .hypot((center.z.abs() - z).max(0.));
                    assert!(near > radius + 0.25, "{core:?} gap {} m", near - radius);
                }
            }
        }
    }
}
