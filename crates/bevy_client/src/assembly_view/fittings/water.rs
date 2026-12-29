//! The outlet and receiving surface are measured on the cooked fitting.
//! One stream mesh per running fixture follows its signed lease. Idle
//! rooms have neither mesh updates nor a separate entity per droplet.

use super::*;
use sandbox_world::routines::{FixtureUse, atomic::AtomicKind};

mod garment;
pub(super) use garment::Garment;

#[derive(Clone, Copy)]
struct Jet {
    origin: Vec3,
    radius: f32,
    drop: f32,
}

pub(crate) struct Outlet {
    spans: Vec<Jet>,
    overhead: bool,
    front: Vec3,
}

pub(crate) type Water = live::Live<Outlet>;

impl Water {
    pub(crate) fn count(&self) -> usize {
        self.effect.spans.len()
    }
}

impl Outlet {
    pub(in crate::assembly_view) fn new(fit: Fitted) -> Option<Self> {
        let spans: Vec<_> = fit
            .jets()
            .map(|(origin, drop, radius)| Jet {
                origin,
                drop,
                radius,
            })
            .collect();
        (!spans.is_empty()).then_some(Self {
            spans,
            overhead: matches!(
                fit.model.contact,
                Some(models::Contact(models::Purpose::Stand, ..))
            ),
            front: fit.frame.rot * Vec3::Z,
        })
    }
}

impl Jet {
    fn batch(self, batch: &mut Batch, t: f32, phase: f32) {
        // Free fall after leaving the aerator. Conserve flow as the
        // column accelerates. The first drops take time to hit the pan.
        const G: f32 = 9.81;
        const V: f32 = 1.1;
        let flight = ((V * V + 2. * G * self.drop).sqrt() - V) / G;
        let stop = t.min(flight);
        if stop <= 0. {
            return;
        }
        let r = self.radius;
        let fall = |s: f32| ((V + 0.5 * G * s) * s).min(self.drop);
        let width = |s: f32| r * (V / (V + G * s)).sqrt();
        let top = self.origin;
        // The bright edge and passing highlights keep the stream readable
        // at the normal play camera without changing the measured endpoints.
        let mut s = 0.;
        for i in 1..=8 {
            let end = stop * i as f32 / 8.;
            let height = fall(end) - fall(s);
            let light = ((s - t) * 39. + phase).cos().max(0.).powi(4);
            let lo = width(end);
            batch.tapered(
                top - Vec3::Y * fall(end),
                Vec3::new(2. * lo, height, 2. * lo),
                width(s) / lo,
                color([0.42 + 0.34 * light, 0.78 + 0.2 * light, 0.94], 1.),
            );
            s = end;
        }
        if t <= flight {
            return;
        }
        let foot = top - Vec3::Y * self.drop;
        for n in 0..4 {
            let wave = ((t - flight) * 9. + phase + n as f32 * 0.25).fract();
            let a = phase + n as f32 * 2.4;
            let diameter = 1.5 * r * (1.2 - wave * 0.8);
            let ripple = Vec3::new(a.sin(), 0., a.cos()) * (r * (2. + 7. * wave));
            batch.box_at(
                foot + ripple + Vec3::Y * (diameter * 0.5 + 12. * r * wave * (1. - wave)),
                Vec3::splat(diameter),
                color([0.86, 0.97, 1.], 1.),
            );
        }
    }
}

impl live::Effect for Outlet {
    fn accepts(&self, activity: AtomicKind) -> bool {
        if self.overhead {
            return activity == AtomicKind::TakeShower;
        }
        matches!(
            activity,
            AtomicKind::WashHands
                | AtomicKind::WashGarment
                | AtomicKind::DrinkWater
                | AtomicKind::BrushTeeth
        )
    }

    fn frame(&self, time: f32) -> u32 {
        (time * 30.) as u32
    }

    fn draw(&self, batch: &mut Batch, user: FixtureUse, time: f32) {
        let t = (self.frame(time) as f32 + 0.5) / 30.;
        for (i, mut jet) in self.spans.iter().copied().enumerate() {
            if i == 0 && user.activity == AtomicKind::WashGarment {
                let cloth = Garment::at(jet.origin, jet.drop, self.front, time);
                let total = f32::from(user.total_ticks) * sandbox_world::WORLD_TICK.as_secs_f32();
                if time.min(total - time) >= 0.30 {
                    cloth.draw(batch);
                    jet.drop = cloth.depth();
                }
            }
            jet.batch(batch, t, i as f32 * 2.39996);
        }
    }
}

#[cfg(test)]
mod tests;
