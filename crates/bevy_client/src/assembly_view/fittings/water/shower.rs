//! Thin water sheets, then separate beads. All samples are analytic
//! functions of valve time, including after an interruption or restore.
use super::{Batch, G, Jet, Outlet, color, fall, flight, live};
use crate::assembly_view::{Tint, station_pose_for};
use bevy::prelude::*;
use sandbox_world::{Sandbox, agents::AgentId};

#[derive(Clone, Copy)]
pub(super) struct Head {
    center: Vec3,
    radii: Vec3,
}

impl Head {
    // Intersect a downwards ray with the upper half of the moving crown.
    pub(super) fn contact(self, jet: Jet) -> Option<Vec3> {
        let q = (jet.origin - self.center) / self.radii;
        let rise = 1. - q.x * q.x - q.z * q.z;
        if rise < 0. {
            return None;
        }
        let y = self.center.y + self.radii.y * rise.sqrt();
        (0.0..jet.drop)
            .contains(&(jet.origin.y - y))
            .then(|| jet.origin.with_y(y))
    }
}

impl Outlet {
    pub(super) fn head(&self, world: &Sandbox, actor: AgentId) -> Option<Head> {
        let height = live::operator_scale(world, actor)?;
        let pose = station_pose_for(world, actor)?;
        let offset = crate::explorer_figure::rinse_center(pose, height)?;
        let rose = self.spans.iter().map(|j| j.origin).sum::<Vec3>() / self.spans.len() as f32;
        // Bounds of the skinned head and close-fitting hair in metres.
        Some(Head {
            center: rose + offset,
            radii: Vec3::new(0.084, 0.104, 0.100) * height,
        })
    }

    pub(super) fn rain(&self, batch: &mut Batch, elapsed: f32, head: Option<Head>) {
        use live::Effect;
        let t = (self.frame(elapsed) as f32 + 0.5) / 30.;
        for (i, &jet) in self.spans.iter().enumerate() {
            let phase = i as f32 * 2.39996;
            let tap = head.and_then(|h| h.contact(jet).map(|point| (point, h.center)));
            let stop = tap.map_or(jet.drop, |(p, _)| jet.origin.y - p.y);
            let hit = flight(stop);
            let breakup = 0.186 + 0.026 * phase.sin();
            jet.sheet(batch, t, phase, t.min(hit).min(breakup));

            // The free tail accelerates on the same trajectory as the
            // sheet. Cut it off at the *first* receiving surface.
            if hit > breakup {
                let spacing = 0.046;
                let r = jet.radius;
                let mut age = breakup + (t + 0.13 * phase).rem_euclid(spacing);
                while age < hit.min(t) {
                    let pulse = 0.5 + 0.5 * (phase + 57. * (t - age)).sin();
                    let y = fall(age);
                    let len = (0.007 + pulse * 0.017).min((stop - y) * 0.5);
                    if len > r {
                        bead(
                            batch,
                            jet.origin - Vec3::Y * y,
                            Vec3::Y * len,
                            r * (0.75 + 0.42 * pulse),
                        );
                    }
                    age += spacing;
                }
            }
            if t <= hit {
                continue;
            }
            if let Some((point, center)) = tap {
                let out = (point - center).with_y(0.).normalize_or(Vec3::Z);
                let floor = jet.origin.y - jet.drop;
                scatter(batch, point, out, t - hit, phase, jet.radius, floor);
            } else {
                let base = jet.origin - Vec3::Y * jet.drop;
                for k in 0..3 {
                    let a = k as f32 * 2.4 + phase;
                    let age = (t - hit + 0.017 * a).rem_euclid(0.14);
                    if age > t - hit {
                        continue;
                    }
                    let speed = Vec3::new(0.29 * a.sin(), 0.70, 0.29 * a.cos());
                    let offset = age * (speed - Vec3::Y * (0.5 * G * age));
                    bead(
                        batch,
                        base + offset + Vec3::Y * jet.radius,
                        Vec3::Y * jet.radius,
                        0.9 * jet.radius,
                    );
                }
            }
        }
    }
}

impl Jet {
    /// Open tube with shared vertices. The highlight moves with water,
    /// while the narrower lower rings conserve the flow through each jet.
    fn sheet(self, batch: &mut Batch, t: f32, phase: f32, stop: f32) {
        const SIDES: u32 = 5;
        const BANDS: u32 = 5;
        let mut tint = color([0.69, 0.88, 0.95], 1.);
        for k in 0..=BANDS {
            let age = stop * k as f32 / BANDS as f32;
            let r = self.width(age);
            let middle = self.origin - Vec3::Y * fall(age);
            let base = batch.positions.len() as u32;
            for j in 0..SIDES {
                let a = phase + std::f32::consts::TAU * j as f32 / SIDES as f32;
                let radial = Vec3::new(a.cos(), 0., a.sin());
                let glint = ((age - t) * 42. + phase + 0.52 * a.sin()).cos().max(0.);
                tint[3] = 0.32 + 0.50 * glint.powi(3);
                batch.positions.push((middle + radial * r).to_array());
                batch.normals.push(radial.to_array());
                batch.colors.push(tint);
                if k != 0 {
                    let x = base + j;
                    let y = base + (j + 1) % SIDES;
                    batch
                        .indices
                        .extend([x - SIDES, y - SIDES, x, x, y - SIDES, y]);
                }
            }
        }
    }
}

fn scatter(
    batch: &mut Batch,
    origin: Vec3,
    out: Vec3,
    t: f32,
    phase: f32,
    radius: f32,
    floor: f32,
) {
    // Water leaves the crown tangentially. The vertical cap on its
    // travel is the measured tray, including on raised installations.
    for k in 0..8 {
        let a = phase + k as f32 * 2.4;
        let age = (t + 0.075 * (k as f32 + 0.19 * a.cos())).rem_euclid(0.6);
        if age > t {
            continue;
        }
        let speed = out * (0.35 + 0.085 * a.sin())
            + Vec3::Y * (0.24 + 0.14 * a.cos())
            + out.cross(Vec3::Y) * (0.10 * (3. * a).sin());
        let p = origin + age * (speed - Vec3::Y * (0.5 * G * age));
        let streak = (speed - Vec3::Y * (G * age)) * 0.004;
        if p.y - streak.y.abs() > floor + radius {
            bead(batch, p, streak, radius * (1.1 - age));
        }
    }
}

// Six vertices per moving drop, irrespective of viewing direction.
fn bead(batch: &mut Batch, p: Vec3, half: Vec3, r: f32) {
    let axis = half.normalize_or(Vec3::Y);
    let x = axis.any_orthonormal_vector();
    let z = axis.cross(x);
    let base = batch.positions.len() as u32;
    let mut tint: Tint = color([0.86, 0.95, 0.99], 1.);
    tint[3] = 0.83;
    for (i, n) in [axis, -axis, x, z, -x, -z].into_iter().enumerate() {
        let span = if i < 2 { half.length().max(r) } else { r };
        batch.positions.push((p + n * span).to_array());
        batch.normals.push(n.to_array());
        batch.colors.push(tint);
    }
    for k in 0..4 {
        let a = base + 2 + k;
        let b = base + 2 + (k + 1) % 4;
        batch.indices.extend([base, a, b, base + 1, b, a]);
    }
}
