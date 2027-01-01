//! Keep the route into a fitting, the person's stance and hand targets
//! relative to the actor's signed cell. The camera and render origin
//! never participate in deciding where a person can stand.
use super::*;
use sandbox_world::{
    Sandbox,
    agents::AgentId,
    ai::affordances::AffordanceKind,
    routines::{FixtureUse, MealTask, atomic::AtomicKind},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StationTask {
    Machine,
    Basin,
    Laundry,
    Shower,
    Cook,
    Collect,
}

impl StationTask {
    fn phase(self, elapsed: f32) -> f32 {
        let seconds = match self {
            StationTask::Machine => 4.3,
            StationTask::Basin => 0.69,
            StationTask::Laundry => water::Garment::PERIOD,
            StationTask::Shower => 1.74,
            StationTask::Cook => cook::PERIOD,
            StationTask::Collect => 2.1,
        };
        elapsed * std::f32::consts::TAU / seconds
    }

    /// Index pads sweep from the hairline across the brow. The trailing
    /// hand can descend while the other one is still in contact.
    fn rinse(elapsed: f32) -> [Vec3; 2] {
        let stroke = Self::Shower.phase(elapsed).cos();
        [1., -1.].map(|side| {
            let pass = side * stroke;
            Vec3::new(
                side * (0.078 - 0.016 * pass),
                1.659 + 0.052 * pass,
                0.138 - 0.004 * pass,
            )
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StationPose {
    pub task: StationTask,
    pub cell: Vec3,
    pub approach: Vec3,
    pub feet: Vec3,
    pub hands: [Vec3; 2],
    pub spray_center: Option<Vec3>,
    pub hob: Option<Vec3>,
    /// Dry edge band and height of a rim or tray, measured from
    /// the final heel line, forward along the user's facing direction.
    pub sill: Option<Vec3>,
    pub yaw: f32,
    pub elapsed: f32,
    pub remaining: f32,
}

impl StationPose {
    /// Which way the operator faces on the accessible side of the
    /// fixture. A raised rim is crossed facing inwards, even when the
    /// entry is offset and the shower itself is used facing outwards.
    pub fn approach_yaw(self) -> f32 {
        if self.sill.is_some() {
            let run = (self.feet - self.approach).with_y(0.);
            if run.length_squared() > 1e-8 {
                return run.x.atan2(run.z);
            }
            return self.yaw + std::f32::consts::PI;
        }
        self.yaw
    }

    pub fn phase(self) -> f32 {
        self.task.phase(self.elapsed)
    }
    /// Change on the dry side before approaching a shower. A full
    /// fraction of the actual claim is reserved at each end.
    pub fn change_time(self) -> f32 {
        if self.task == StationTask::Shower {
            self.span() * sandbox_world::routines::atomic::ShowerPhase::CHANGE
        } else {
            0.
        }
    }

    fn span(self) -> f32 {
        (self.elapsed + self.remaining).max(0.001)
    }

    /// On some floors the user reaches a dry, offset landing before
    /// stepping up. Keep this leg on the same clock for every rig.
    pub fn approach_time(self) -> f32 {
        if self.sill.is_none() {
            return 0.;
        }
        let walk = self.cell.length() + self.cell.distance(self.approach);
        if self.task == StationTask::Shower {
            self.change_time() + (walk / 1.48).min(self.span() * 0.065)
        } else {
            (walk / 1.48).min(0.68)
        }
    }

    pub fn entry_time(self) -> f32 {
        if let Some(band) = self.sill {
            let lift = (band.z - self.feet.y).max(0.);
            if self.task == StationTask::Shower {
                let water = self.span() * sandbox_world::routines::atomic::ShowerPhase::WATER;
                return (self.approach_time() + 1.04 + lift.min(0.32)).min(water);
            }
            return self.approach_time() + 1.24 + (lift * 1.03).min(0.38);
        }
        match self.task {
            StationTask::Machine => 0.54,
            StationTask::Basin | StationTask::Laundry => 0.34,
            StationTask::Shower => self.change_time() + 0.84,
            StationTask::Cook => 0.43,
            StationTask::Collect => self.span() * cook::Retrieval::START,
        }
    }

    /// Begin extending the arms and specify when both hands are
    /// ready to follow the controls. Crossing a raised rim takes longer.
    pub fn reach_window(self) -> (f32, f32) {
        match self.task {
            StationTask::Machine => (0.14, 0.51),
            StationTask::Basin | StationTask::Laundry => (0.08, 0.32),
            StationTask::Shower => (self.entry_time() - 0.36, 0.53),
            StationTask::Cook => (0.12, 0.47),
            StationTask::Collect => (0., self.entry_time()),
        }
    }

    pub fn settled(self) -> bool {
        let (start, span) = self.reach_window();
        self.elapsed.min(self.remaining) >= (start + span).max(self.entry_time())
    }

    /// Keep observation inside the flat part of the contact curve.
    pub fn pressing(self, arm: usize) -> bool {
        if !self.settled() {
            return false;
        }
        let side = if arm == 0 { 1. } else { -1. };
        if self.task == StationTask::Collect {
            let f = self.elapsed / (self.remaining + self.elapsed);
            let start = if arm == 0 {
                cook::Retrieval::START
            } else {
                cook::Retrieval::GRIP
            };
            return (start..=1. - cook::Retrieval::START).contains(&f);
        }
        matches!(self.task, StationTask::Cook | StationTask::Laundry)
            || self.phase().sin() * side > 0.8
    }
}

/// A plan supplies the walk to the object in actor-relative metres.
/// Rotated interiors can constrain the exact last stance. On rectilinear
/// plans the last step within the square depends on the mounted load.
pub(in crate::assembly_view) struct Installation {
    pub fit: Fitted,
    pub cell: Vec3,
    pub approach: Vec3,
    pub stance: Option<Vec3>,
}

fn grid_installation(
    world: &Sandbox,
    user: FixtureUse,
    ad: &sandbox_world::ai::affordances::AdvertisedAffordance,
) -> Option<Installation> {
    use counter::Cabinet;
    if world.active_building_plan()?.id != user.site {
        return None;
    }
    let at = user.at.point;
    let work = ad.working?;
    let front = run::delta(at, work);
    let fit = match user.activity {
        AtomicKind::Kitchen(MealTask::Cook(_)) => {
            let cold = world.ai_affordances().at_position(user.at).any(|s| {
                s.building == user.site
                    && s.kind == AffordanceKind::Fridge
                    && s.working == Some(work)
            });
            Cabinet::cooktop(front, cold)
        }
        AtomicKind::Kitchen(MealTask::Collect(_)) => Cabinet::case(-front, front, true),
        AtomicKind::WashHands
        | AtomicKind::WashGarment
        | AtomicKind::BrushTeeth
        | AtomicKind::DrinkWater
        | AtomicKind::TakeShower => {
            let mut wet = washroom::fitting(at, work, ad.wash_fitting()?);
            wet.frame.origin -= front;
            wet
        }
        _ => return None,
    };
    Some(Installation {
        fit,
        cell: Vec3::ZERO,
        approach: Vec3::ZERO,
        stance: None,
    })
}

pub(crate) fn station_pose(world: &Sandbox) -> Option<StationPose> {
    station_pose_for(world, world.active_protagonist_id())
}

pub(crate) fn station_pose_for(world: &Sandbox, id: AgentId) -> Option<StationPose> {
    let (session, ad) = world.agent_fixture_binding(id)?;
    let installation = if world.active_non_grid_fixtures().is_some() {
        crate::assembly_view::non_grid::interior::town_installation(world, session)?
    } else {
        grid_installation(world, session, ad)?
    };
    installation.pose(
        session.activity,
        live::elapsed(session),
        f32::from(session.total_ticks) * sandbox_world::WORLD_TICK.as_secs_f32(),
    )
}

impl Installation {
    pub(super) fn pose(
        self,
        activity: AtomicKind,
        elapsed: f32,
        total: f32,
    ) -> Option<StationPose> {
        let Self {
            fit,
            cell,
            approach,
            stance,
        } = self;
        let front = fit.frame.rot * Vec3::Z;
        let mut spray_center = None;
        let mut hob = None;
        let mut sill = None;
        let (task, feet, forward, hands) = match activity {
            AtomicKind::WorkShift => {
                let hands = fit.model.controls?.map(|mm| {
                    fit.frame
                        .point(Vec3::from_array(mm.map(f32::from)) * MM * fit.scale)
                });
                (StationTask::Machine, stance?, -front, hands)
            }
            AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::BrushTeeth
            | AtomicKind::DrinkWater => {
                let (top, drop, _) = fit.jets().next()?;
                let target = top - Vec3::Y * (0.30 * drop).min(0.09);
                let feet = stance.unwrap_or_else(|| (target + front * 0.50).with_y(0.));
                let forward = (target - feet).with_y(0.).try_normalize()?;
                if activity == AtomicKind::WashGarment {
                    let cloth = water::Garment::at(top, drop, front, elapsed);
                    (StationTask::Laundry, feet, forward, cloth.grips())
                } else {
                    (StationTask::Basin, feet, forward, [target; 2])
                }
            }
            AtomicKind::TakeShower => {
                let models::Contact(models::Purpose::Stand, x, y, z, _) = fit.model.contact? else {
                    return None;
                };
                let mark = Vec3::new(f32::from(x), f32::from(y), f32::from(z)) * MM;
                let at = fit.frame.point(fit.scale * mark);
                let feet = stance.map_or(at, |s| s.with_y(at.y));
                let [near, far, high] = fit.model.sill?.map(|v| f32::from(v) * MM);
                let heel = (feet - fit.frame.origin).dot(front);
                // The shoe starts on the panel when the approach doubles
                // as the drained floor. Only a rim between the two poses
                // needs a step across it.
                let outside = (approach - fit.frame.origin).dot(front);
                sill = (outside > near * fit.scale.z).then_some(Vec3::new(
                    near * fit.scale.z - heel,
                    far * fit.scale.z - heel,
                    high * fit.scale.y,
                ));
                spray_center = Some(
                    fit.jets().map(|(jet, _, _)| jet).sum::<Vec3>() / fit.model.jets.len() as f32,
                );
                let hands = StationTask::rinse(elapsed).map(|p| feet + fit.frame.rot * p);
                (StationTask::Shower, feet, front, hands)
            }
            AtomicKind::Kitchen(MealTask::Collect(_)) => {
                let pickup = cook::Retrieval::at(&fit, (elapsed / total).clamp(0., 1.))?;
                let feet = if let Some(standing) = stance {
                    standing
                } else {
                    let travel = fit.model.slide?;
                    fit.frame.origin
                        + front * (f32::from(travel.grip[2] + travel.extension) * MM + 0.23)
                };
                let forward = (fit.frame.origin - feet).with_y(0.).try_normalize()?;
                (StationTask::Collect, feet, forward, pickup.hands)
            }
            AtomicKind::Kitchen(MealTask::Cook(item)) => {
                let tools = cook::Utensils::at(&fit, item, elapsed)?;
                let center = tools.center();
                hob = Some(center);
                let feet = stance.unwrap_or_else(|| (center + front * 0.67).with_y(0.));
                let forward = (center - feet).with_y(0.).try_normalize()?;
                (StationTask::Cook, feet, forward, tools.grips()?)
            }
            _ => return None,
        };
        Some(StationPose {
            task,
            cell,
            approach,
            feet,
            hands,
            spray_center,
            hob,
            sill,
            yaw: forward.x.atan2(forward.z),
            elapsed,
            remaining: (total - elapsed).max(0.),
        })
    }
}
