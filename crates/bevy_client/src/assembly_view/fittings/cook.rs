//! A vessel sits on an authored support, the food sits in that vessel,
//! and the fingers target the two measured grips. Use the same hierarchy
//! in the resident's local frame and in the render root's frame.
use super::*;
use models::{Pad, PadKind};
use sandbox_world::{
    routines::{FixtureUse, MealTask, atomic::AtomicKind},
    stock::ItemKind,
};
use std::sync::Arc;
mod collection;
pub(in crate::assembly_view) use collection::Retrieval;
mod servings;
pub(super) use servings::morsel;
#[cfg(test)]
mod tests;

fn saucepan(item: ItemKind) -> bool {
    matches!(item, ItemKind::PastaPack | ItemKind::Beans)
}

/// An audible contact in the same motion used to place the hands and props.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MealContact {
    Opening,
    Take,
    Closing,
    Heat { deep: bool },
    Scoop,
    Chair { seated: bool, leaving: bool },
}

impl MealContact {
    pub(crate) fn at(user: FixtureUse) -> Option<Self> {
        if user.service == sandbox_world::ai::affordances::AffordanceKind::DiningChair {
            use super::dining::SeatTransfer;
            let phase = SeatTransfer::phase(user);
            let travel = SeatTransfer::extension(phase);
            if travel > 0. && travel < 1. {
                return Some(Self::Chair {
                    seated: phase >= SeatTransfer::SLIDE,
                    leaving: user.timing.elapsed > user.timing.remaining,
                });
            }
        }
        match user.activity {
            AtomicKind::Kitchen(MealTask::Collect(_)) => Retrieval::contact(user.timing.fraction()),
            AtomicKind::Kitchen(MealTask::Cook(item)) => Some(Self::Heat {
                deep: saucepan(item),
            }),
            activity
                if super::eating::serving(activity).is_some() && super::eating::loaded(user) =>
            {
                Some(Self::Scoop)
            }
            _ => None,
        }
    }
}

enum Setting {
    Cold,
    Hob,
    Place,
    Tray(Fitted),
}

pub(crate) struct Cooking {
    surface: Fitted,
    support: Setting,
    finishes: Arc<Finishes>,
}

impl Fitted {
    pub(super) fn support(&self, kind: PadKind) -> Option<Pad> {
        // Work from the front ring on the handle side, in appliance
        // space. Neither floor rotation nor the camera changes the choice.
        self.model
            .pads
            .iter()
            .copied()
            .filter(|p| p.0 == kind)
            .max_by_key(|p| (p.3, -i32::from(p.1)))
    }

    pub(super) fn on_pad(&self, pad: Pad) -> Frame {
        Frame {
            origin: self.frame.point(self.scale * pad.center()),
            rot: self.frame.rot,
        }
    }

    pub(super) fn plate_on_tray(&self) -> Option<Self> {
        let frame = self.on_pad(self.support(PadKind::PlaceSetting)?);
        Some(Fitted {
            frame,
            scale: self.scale,
            model: library().pieces[&Model::PlaceSetting].clone(),
        })
    }

    pub(super) fn food_point(&self) -> Option<Vec3> {
        Some(self.on_pad(self.support(PadKind::Food)?).origin)
    }

    fn radius(&self, pad: Pad) -> f32 {
        self.scale.x.min(self.scale.z) * f32::from(pad.4) * MM
    }
}

pub(in crate::assembly_view) struct Utensils {
    pan: Fitted,
    turner: Fitted,
}

impl Utensils {
    pub(in crate::assembly_view) fn at(stove: &Fitted, item: ItemKind, time: f32) -> Option<Self> {
        let hob = stove.support(PadKind::Hob)?;
        let seat = stove.on_pad(hob);
        let phase = time * std::f32::consts::TAU / PERIOD;
        let deep = saucepan(item);
        let vessel = if deep {
            Model::Saucepan
        } else {
            Model::Skillet
        };
        let model = &library().pieces[&vessel];
        // The inscribed disk fits the compressed ring at every angle.
        let size = (stove.radius(hob) / model.base_radius).min(1.);
        let scale = Vec3::splat(size);
        let pan = Fitted {
            model: model.clone(),
            frame: Frame {
                origin: seat.origin,
                rot: seat.rot * Quat::from_rotation_y(-0.19 + 0.053 * phase.sin()),
            },
            scale,
        };
        let bed = pan.on_pad(pan.support(PadKind::Food)?);
        // Keep the stem inside the lip of a deep pan until the shaft
        // has cleared it. The blade sweeps further in a shallow skillet.
        let reach = if deep { 0.011 } else { 0.035 };
        let lift = if deep { 0.034 } else { 0.016 };
        let travel = Vec3::new(
            reach * phase.cos(),
            lift + 0.014 * (1. - phase.sin()),
            reach * phase.sin(),
        );
        let turner = Fitted {
            model: library().pieces[&Model::Turner].clone(),
            frame: Frame {
                origin: bed.point(travel * size),
                rot: seat.rot * Quat::from_rotation_y(1.01 + 0.17 * phase.sin()),
            },
            scale,
        };
        Some(Self { pan, turner })
    }

    pub(in crate::assembly_view) fn center(&self) -> Vec3 {
        self.pan.frame.origin
    }

    pub(in crate::assembly_view) fn grips(&self) -> Option<[Vec3; 2]> {
        let grip = |fit: &Fitted| Some(fit.on_pad(fit.support(PadKind::Grip)?).origin);
        Some([grip(&self.pan)?, grip(&self.turner)?])
    }
}

pub(in crate::assembly_view) const PERIOD: f32 = 1.32;

impl Cooking {
    pub(in crate::assembly_view) fn new(
        surface: Fitted,
        finishes: impl FnOnce() -> Arc<Finishes>,
    ) -> Option<Self> {
        let support = if surface.model.slide.is_some() {
            Setting::Cold
        } else if surface.support(PadKind::Hob).is_some() {
            Setting::Hob
        } else if let Some(dish) = surface.plate_on_tray() {
            dish.support(PadKind::Food)?;
            Setting::Tray(dish)
        } else {
            surface.support(PadKind::Food)?;
            Setting::Place
        };
        Some(Self {
            surface,
            support,
            finishes: finishes(),
        })
    }
}

impl live::Effect for Cooking {
    fn accepts(&self, activity: AtomicKind) -> bool {
        match &self.support {
            Setting::Cold => matches!(activity, AtomicKind::Kitchen(MealTask::Collect(_))),
            Setting::Hob => matches!(activity, AtomicKind::Kitchen(MealTask::Cook(_))),
            Setting::Place | Setting::Tray(_) => eating::serving(activity).is_some(),
        }
    }

    fn draw_for(
        &self,
        batch: &mut Batch,
        user: FixtureUse,
        time: f32,
        world: &sandbox_world::Sandbox,
    ) {
        self.draw(batch, user, time);
        let plate = match &self.support {
            Setting::Place => &self.surface,
            Setting::Tray(dish) => dish,
            _ => return,
        };
        if let Some(item) = eating::serving(user.activity)
            && let Some(motion) = eating::eating_for(world, user.actor)
            && let Some(point) = plate.food_point()
        {
            motion.emit(batch, point, &self.finishes, item);
        }
    }

    fn idle(&self, batch: &mut Batch, _held: bool) {
        if let Some(panel) = Retrieval::at(&self.surface, 0.) {
            panel.draw(batch, &self.surface, &self.finishes, None);
        }
    }

    fn draw(&self, batch: &mut Batch, user: FixtureUse, time: f32) {
        let progress = live::fraction(user, time);
        let serve = |batch: &mut Batch, fit: &Fitted, item, heat, portion| {
            let pad = fit.support(PadKind::Food).expect("checked food contact");
            servings::dish(batch, fit.on_pad(pad), fit.radius(pad), item, heat, portion);
        };
        if let AtomicKind::Kitchen(MealTask::Collect(item)) = user.activity {
            let hatch = Retrieval::at(&self.surface, progress).expect("checked collection");
            hatch.draw(batch, &self.surface, &self.finishes, Some(item));
        } else if let AtomicKind::Kitchen(MealTask::Cook(item)) = user.activity {
            let tools = Utensils::at(&self.surface, item, time).expect("checked cookware");
            tools.pan.emit(batch, &self.finishes);
            tools.turner.emit(batch, &self.finishes);
            serve(batch, &tools.pan, item, progress, 1.);
        } else if let Some(item) = eating::serving(user.activity) {
            let place = if let Setting::Tray(dish) = &self.support {
                self.surface.emit(batch, &self.finishes);
                dish.emit(batch, &self.finishes);
                dish
            } else {
                &self.surface
            };
            let left = eating::portion(user);
            if left > 0. {
                serve(batch, place, item, 1., left);
            }
        }
    }
}
