//! Contact comes from the model actually installed in an occupied room.
use super::*;
use sandbox_world::{Sandbox, agents::AgentId};
use std::f32::consts::FRAC_PI_2;
use worldgen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::assembly_view) enum Site {
    Town(u64),
    Grid(Point),
}

/// The two backrest grips, in the same room frame as the cushion.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backrest {
    pub grips: [Vec3; 2],
    pub pull: f32,
}

/// Body contact relative to the standing tile and finished floor. Use the
/// same local transform as the fitting to avoid precision loss on rebase.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BodyContact {
    pub offset: Vec3,
    pub yaw: f32,
    pub sleep: bool,
    pub backrest: Option<Backrest>,
    /// The food pad may be on a separate support in the next cell.
    pub food: Option<Vec3>,
    /// Centre of the picture relative to the standing tile, if assigned.
    pub picture: Option<(Point, Vec3)>,
    pub(in crate::assembly_view) address: Site,
    pub level: i8,
}

impl BodyContact {
    /// Fraction of the transfer spent getting both shoes into place.
    /// Dining hands can reach for the table after the final step.
    pub(crate) const SEAT_LANDING: f32 = 0.67;

    #[cfg(test)]
    pub(crate) fn washroom_seats() -> [Self; 2] {
        use worldgen::furnishing::service::WashFitting;
        let tile = Point::new(0, 0);
        let aisle = Point::new(0, 1);
        [WashFitting::Toilet, WashFitting::Combined].map(|model| {
            let mut seat = washroom::fitting(tile, aisle, model);
            seat.frame.origin += run::delta(aisle, tile);
            seat.contact(Site::Grid(tile), 1).expect("seated contact")
        })
    }

    pub fn horizontal(self) -> Vec3 {
        self.offset.with_y(0.)
    }
    /// Midpoint of the feet of a loose chair, relative to the operator.
    pub(crate) fn chair_feet(self, user: sandbox_world::routines::FixtureUse) -> Option<Vec3> {
        use super::dining::SeatTransfer;
        let travel = self.backrest?.pull * SeatTransfer::extension(SeatTransfer::phase(user));
        let forward = Quat::from_rotation_y(self.yaw) * Vec3::Z;
        Some(self.horizontal() - forward * travel)
    }

    /// The free aisle determines the operator's side of a movable chair.
    pub(crate) fn seat_side(
        self,
        world: &Sandbox,
        user: sandbox_world::routines::FixtureUse,
    ) -> f32 {
        if self.backrest.is_some() {
            let from = world.agent_position(user.actor).point;
            let across = Quat::from_rotation_y(self.yaw) * Vec3::X;
            let offset = -self.horizontal().dot(across);
            // Use the side already in the aisle. From directly behind,
            // choose the side with more passage along the installed seat.
            if offset.abs() > 0.18 {
                offset.signum()
            } else {
                let clearance = |sign: f32| {
                    let delta = across * sign;
                    let dx = delta.x.round() as i32;
                    let dy = delta.z.round() as i32;
                    [from, user.at.point]
                        .into_iter()
                        .filter(|&p| {
                            let next = worldgen::Point::new(p.x + dx, p.y + dy);
                            match world.active_non_grid_fixtures() {
                                Some(floor) => floor.allows_step(user.at.level, p, next),
                                None => world.actor_step_cost(user.actor, p, next, next).is_some(),
                            }
                        })
                        .count()
                };
                if clearance(-1.) > clearance(1.) {
                    -1.
                } else {
                    1.
                }
            }
        } else {
            1.
        }
    }

    pub fn watching(self) -> Option<(f32, f32)> {
        let d = Quat::from_rotation_y(-self.yaw)
            * (self.picture?.1 - self.horizontal() - Vec3::Y * 1.28);
        let yaw = d.x.atan2(d.z).clamp(-0.72, 0.72);
        let pitch = -d.y.atan2(d.x.hypot(d.z)).clamp(-0.22, 0.45);
        Some((yaw, pitch))
    }

    pub fn hips_y(self) -> f32 {
        self.offset.y + if self.sleep { 0.113 } else { 0.095 }
    }
    pub fn current_floor(self, world: &Sandbox) -> bool {
        self.level == world.player_level()
            && match self.address {
                Site::Town(address) => world
                    .active_non_grid_building()
                    .is_some_and(|b| b.id == address),
                Site::Grid(site) => world.active_building_plan().is_some_and(|b| b.id == site),
            }
    }
}

impl Fitted {
    pub(in crate::assembly_view) fn contact(
        &self,
        address: Site,
        level: i8,
    ) -> Option<BodyContact> {
        let models::Contact(purpose, x, y, z, turns) = self.model.contact?;
        if purpose == models::Purpose::Stand {
            return None;
        }
        let local = Vec3::new(f32::from(x), f32::from(y), f32::from(z)) * MM;
        let forward =
            self.frame.rot * Quat::from_rotation_y(f32::from(turns) * FRAC_PI_2) * Vec3::Z;
        Some(BodyContact {
            offset: self.frame.point(self.scale * local),
            yaw: forward.x.atan2(forward.z),
            sleep: purpose == models::Purpose::Sleep,
            food: self.food_point(),
            backrest: self.model.chair.map(|c| Backrest {
                grips: c.fitted_grips(self),
                pull: f32::from(c.pull) * MM,
            }),
            picture: None,
            address,
            level,
        })
    }
}

pub(crate) fn body_contact(world: &Sandbox) -> Option<BodyContact> {
    body_contact_for(world, world.active_protagonist_id())
}

pub(crate) fn body_contact_for(world: &Sandbox, id: AgentId) -> Option<BodyContact> {
    if let Some(span) = world.agent_bedroll(id) {
        let site = bedroll::site(world, id)?;
        return bedroll::fitted(span.end, span.anchor.point).contact(site, span.anchor.level);
    }
    if world.active_non_grid_fixtures().is_some() {
        crate::assembly_view::non_grid::town_contact_for(world, id)
    } else {
        use sandbox_world::ai::affordances::AffordanceKind;
        if let sandbox_world::PlayerActivity::BedRest(rest) = world.actor_activity_of(id)
            && world.agent_position(id) == rest.head
        {
            let plan = world.active_building_plan()?;
            let side = world
                .ai_affordances()
                .at_position(rest.head)
                .find(|a| a.building == plan.id && a.kind == AffordanceKind::Bed)
                .and_then(|a| a.standing().map(|s| s.point))
                .or_else(|| {
                    let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
                        return None;
                    };
                    region
                        .floor_fixtures(plan, rest.head.level)
                        .bed_at(rest.head.point)
                        .map(|b| b.side.approach)
                })?;
            return trundle::head(rest.head.point, side)
                .contact(Site::Grid(plan.id), rest.head.level);
        }
        let (session, ad) = world.agent_fixture_binding(id)?;
        let feet = ad.standing()?;
        if feet != world.agent_position(id) || world.active_building_plan()?.id != ad.building {
            return None;
        }
        if ad.uses_lap_tray() {
            return dining::Lounge::at(ad.at.point, feet.point)
                .contact(Site::Grid(ad.building), ad.at.level);
        }
        let mut seat = match session.service {
            AffordanceKind::DiningChair => {
                return dining::contact(
                    ad.at.point,
                    feet.point,
                    ad.support?,
                    Site::Grid(ad.building),
                    ad.at.level,
                );
            }
            AffordanceKind::Bed
                if session.activity == sandbox_world::routines::atomic::AtomicKind::Sleep =>
            {
                trundle::head(ad.at.point, feet.point)
            }
            AffordanceKind::Toilet => {
                washroom::fitting(ad.at.point, feet.point, ad.wash_fitting()?)
            }
            _ => return None,
        };
        seat.frame.origin += run::delta(feet.point, ad.at.point);
        seat.contact(Site::Grid(ad.building), ad.at.level)
    }
}
