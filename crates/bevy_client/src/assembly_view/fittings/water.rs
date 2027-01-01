//! The outlet and receiving surface are measured on the cooked fitting.
//! One stream mesh per running fixture follows its signed lease. Idle
//! rooms have neither mesh updates nor a separate entity per droplet.

use super::*;
use sandbox_world::routines::{FixtureUse, WashOutlet, atomic::AtomicKind};

mod garment;
mod shower;
pub(super) use garment::Garment;

#[derive(Clone, Copy)]
struct Jet {
    origin: Vec3,
    radius: f32,
    drop: f32,
}

pub(crate) struct Outlet {
    spans: Vec<Jet>,
    outlet: WashOutlet,
    front: Vec3,
}

pub(crate) type Water = live::Live<Outlet>;

impl Water {
    pub(crate) fn count(&self) -> usize {
        self.effect.spans.len()
    }
}

impl Outlet {
    pub(in crate::assembly_view) fn new(fit: &Fitted) -> Option<Self> {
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
            outlet: if matches!(
                fit.model.contact,
                Some(models::Contact(models::Purpose::Stand, ..))
            ) {
                WashOutlet::Shower
            } else {
                WashOutlet::Basin
            },
            front: fit.frame.rot * Vec3::Z,
        })
    }
}

const G: f32 = 9.81;
const SPEED: f32 = 1.1;

fn fall(t: f32) -> f32 {
    (SPEED + G * t * 0.5) * t
}

fn flight(drop: f32) -> f32 {
    2. * drop / (SPEED + (SPEED * SPEED + 2. * G * drop).sqrt())
}

impl Jet {
    fn width(self, age: f32) -> f32 {
        self.radius * (SPEED / (SPEED + G * age)).sqrt()
    }

    fn batch(self, batch: &mut Batch, t: f32, phase: f32) {
        // Free fall after leaving the aerator. Conserve flow as the
        // column accelerates. The first drops take time to hit the pan.
        let flight = flight(self.drop);
        let stop = t.min(flight);
        if stop <= 0. {
            return;
        }
        let r = self.radius;
        let top = self.origin;
        // The bright edge and passing highlights keep the stream readable
        // at the normal play camera without changing the measured endpoints.
        let mut s = 0.;
        for i in 1..=8 {
            let end = stop * i as f32 / 8.;
            let height = fall(end) - fall(s);
            let light = ((s - t) * 39. + phase).cos().max(0.).powi(4);
            let lo = self.width(end);
            batch.tapered(
                top - Vec3::Y * fall(end),
                Vec3::new(2. * lo, height, 2. * lo),
                self.width(s) / lo,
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
        WashOutlet::for_activity(activity) == Some(self.outlet)
    }

    fn active(&self, user: FixtureUse) -> bool {
        user.running_water() == Some(self.outlet)
    }

    fn frame(&self, time: f32) -> u32 {
        (time * 30.) as u32
    }

    fn material<'a>(
        &self,
        assets: &'a crate::assembly_view::ViewAssets,
    ) -> &'a Handle<StandardMaterial> {
        match self.outlet {
            WashOutlet::Shower => &assets.spray,
            WashOutlet::Basin => &assets.material,
        }
    }

    fn sample(&self, user: FixtureUse) -> f32 {
        let open = if self.outlet == WashOutlet::Shower {
            f32::from(user.total_ticks)
                * sandbox_world::WORLD_TICK.as_secs_f32()
                * sandbox_world::routines::atomic::ShowerPhase::WATER
        } else {
            0.
        };
        (live::elapsed(user) - open).max(0.)
    }

    fn draw_for(
        &self,
        batch: &mut Batch,
        user: FixtureUse,
        time: f32,
        world: &sandbox_world::Sandbox,
    ) {
        if self.outlet == WashOutlet::Shower {
            self.rain(batch, time, self.head(world, user.actor));
        } else {
            self.draw(batch, user, time);
        }
    }

    fn draw(&self, batch: &mut Batch, user: FixtureUse, time: f32) {
        if self.outlet == WashOutlet::Shower {
            self.rain(batch, time, None);
            return;
        }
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
