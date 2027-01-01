//! Render an accepted, cardinal step over its actual travel time. The
//! simulation still owns the destination, door tests and tile occupancy.
//! All offsets live in metres relative to that tile, even across a rebase.

use bevy::prelude::*;
use sandbox_world::{PlayerUsableFixture, agents::AgentId};
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Fixture(PlayerUsableFixture),
    Furniture(StoreyPosition),
    Rest,
}

/// One physical step owns at most one request. Walking away replaces
/// the passage, so a service can never follow the player to another tile.
#[derive(Clone, Copy, Debug)]
struct Request {
    actor: AgentId,
    epoch: u64,
    level: i8,
    action: Action,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Passage {
    cell: Point,
    start: Vec2,
    end: Vec2,
    duration: f32,
    accepted: f64,
    arrival: f64,
    request: Option<Request>,
}

impl Passage {
    pub fn begin(
        previous: Option<Self>,
        from: Point,
        to: Point,
        diagonal: IVec2,
        seconds: f32,
        remaining: f32,
        now: f64,
    ) -> Option<Self> {
        let delta = IVec2::new(to.x.saturating_sub(from.x), to.y.saturating_sub(from.y));
        if delta
            .x
            .unsigned_abs()
            .saturating_add(delta.y.unsigned_abs())
            != 1
            || !seconds.is_finite()
            || seconds <= 0.
        {
            return None;
        }
        // On clear diagonals the simulation alternates X and Z. Inset both
        // corners by 25 cm. Successive strides then follow the diagonal,
        // with each centre inside its accepted cell. A wall slide has no inset.
        let end = if diagonal == IVec2::ZERO {
            Vec2::ZERO
        } else {
            (diagonal - 2 * delta).as_vec2() * 0.25
        };
        let join = previous
            .filter(|p| p.cell == from && now - p.arrival < 0.12)
            .map_or(Vec2::ZERO, |p| p.end);
        Some(Self {
            cell: to,
            start: join - delta.as_vec2(),
            end,
            duration: seconds,
            accepted: now,
            arrival: now + f64::from(remaining.clamp(0., seconds)),
            request: None,
        })
    }

    /// Keep the actor on the support for the rest of the transfer.
    /// The simulation has accepted the move, but the walking stride
    /// still gets its full duration after both boots find the floor.
    pub fn wait_for_rise(&mut self, seconds: f32) {
        self.arrival = self.accepted + f64::from(seconds) + f64::from(self.duration);
    }

    pub fn rising(&self, cell: Point, now: f64) -> bool {
        cell == self.cell
            && now + 1e-6 >= self.accepted
            && now + 1e-6 < self.arrival - f64::from(self.duration)
    }

    pub fn offset(self, cell: Point, now: f64) -> Option<Vec2> {
        if cell != self.cell || now + 1e-6 < self.accepted || now > self.arrival {
            return None;
        }
        let phase = 1. + (now - self.arrival) as f32 / self.duration;
        Some(self.start.lerp(self.end, phase.max(0.)))
    }

    fn ready_at(&self) -> f64 {
        self.arrival + f64::from(crate::unified_motion::stride::STOP_SECONDS)
    }

    /// Only a support transfer, accepted step and closing boots delay a new stance.
    /// Neither camera interpolation nor rendering gates the simulation.
    pub fn approaching(&self, cell: Point, now: f64) -> bool {
        cell == self.cell && now + 1e-6 >= self.accepted && now < self.ready_at()
    }

    pub fn queue(&mut self, exp: &mut crate::Expedition, action: Action) {
        exp.path.clear();
        self.request = Some(Request {
            actor: exp.world.active_protagonist_id(),
            epoch: exp.view_restore_epoch,
            level: exp.world.player_level(),
            action,
        });
    }

    pub fn finish(
        &mut self,
        exp: &mut crate::Expedition,
        now: f64,
        recoil: Option<&mut crate::CameraTrauma>,
    ) -> Option<crate::Interaction> {
        let request = self.request?;
        let w = &exp.world;
        if request.actor != w.active_protagonist_id()
            || request.epoch != exp.view_restore_epoch
            || request.level != w.player_level()
            || self.cell != w.player()
            || now + 1e-6 < self.accepted
            || now > self.ready_at() + 0.25
        {
            self.request = None;
            return None;
        }
        if self.approaching(w.player(), now) {
            return None;
        }
        self.request = None;
        match request.action {
            Action::Fixture(offer) => {
                // A different resident may have taken this station, or
                // the player may have changed the selected service.
                if w.player_usable_fixture_at(self.cell) != Some(offer) {
                    exp.status = "The offer changed. Check the fixture again.".into();
                    return Some(crate::Interaction::Other);
                }
                return Some(crate::Interaction::Fixture(crate::start_fixture(
                    exp, offer, recoil,
                )));
            }
            Action::Furniture(at) => {
                crate::home_activity::use_at(exp, at, None);
            }
            Action::Rest => {
                crate::toggle_rest(exp);
            }
        }
        Some(crate::Interaction::Other)
    }

    /// Speed for nearby pedestrians, including a tap whose key is already up.
    pub fn velocity(self, cell: Point, now: f64) -> Option<[f32; 2]> {
        self.offset(cell, now)?;
        (now < self.arrival && !self.rising(cell, now)).then(|| {
            ((self.end - self.start) / self.duration)
                .clamp_length_max(5.5)
                .to_array()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SPRINT_STEP_SECONDS, STEP_SECONDS};

    #[test]
    fn irregular_frames_and_signed_tile_crossings_preserve_the_same_pace() {
        for dt in [1. / 30., 1. / 60., 1. / 144., 0.073] {
            for seconds in [STEP_SECONDS, SPRINT_STEP_SECONDS, 0.7] {
                let mut prev = None;
                let mut relative = Vec2::ZERO;
                for i in 1..=8 {
                    let cell = Point::new(-4 + i, -209_831);
                    let from = Point::new(cell.x - 1, cell.y);
                    let start = f64::from((i - 1) as f32 * seconds);
                    let leg = Passage::begin(
                        prev,
                        from,
                        cell,
                        IVec2::ZERO,
                        seconds,
                        seconds - dt,
                        start + f64::from(dt),
                    )
                    .unwrap();
                    let mut elapsed = dt;
                    while elapsed < seconds {
                        let xz = leg.offset(cell, start + f64::from(elapsed)).unwrap();
                        let expected = (i - 1) as f32 + elapsed / seconds;
                        relative = xz + Vec2::X * i as f32;
                        assert!(relative.distance(Vec2::X * expected) < 2e-5);
                        elapsed += dt;
                    }
                    assert_eq!(
                        leg.velocity(cell, start + f64::from(seconds) * 0.5),
                        Some([1. / seconds, 0.])
                    );
                    assert_eq!(leg.velocity(cell, leg.arrival), None);
                    assert_eq!(leg.velocity(from, start + 0.1), None);
                    assert!(leg.offset(from, start + 0.1).is_none());
                    assert!(leg.offset(cell, leg.arrival + 0.1).is_none());
                    prev = Some(leg);
                }
                assert!(relative.x > 7.);
            }
        }
    }

    #[test]
    fn alternating_open_steps_join_on_one_heading_and_slides_return_to_centre() {
        for x in [-1, 1] {
            for z in [-1, 1] {
                let diagonal = IVec2::new(x, z);
                let mut prev = None;
                let mut cell = Point::new(-1, -1);
                for i in 0..6 {
                    let d = if i % 2 == 0 {
                        IVec2::new(x, 0)
                    } else {
                        IVec2::new(0, z)
                    };
                    let next = Point::new(cell.x + d.x, cell.y + d.y);
                    let step = Passage::begin(prev, cell, next, diagonal, 0.5, 0.5, i as f64 * 0.5)
                        .unwrap();
                    if let Some(before) = prev {
                        assert_eq!(step.start + d.as_vec2(), before.end);
                        assert_eq!(step.end - step.start, diagonal.as_vec2() * 0.5);
                    }
                    assert!(step.end.abs().max_element() <= 0.25);
                    prev = Some(step);
                    cell = next;
                }
                let slide = Passage::begin(
                    prev,
                    cell,
                    Point::new(cell.x + x, cell.y),
                    IVec2::ZERO,
                    0.5,
                    0.5,
                    3.,
                )
                .unwrap();
                assert_eq!(slide.end, Vec2::ZERO);
                assert!(
                    Passage::begin(
                        prev,
                        cell,
                        Point::new(cell.x + 3, cell.y),
                        IVec2::ZERO,
                        0.5,
                        0.5,
                        3.
                    )
                    .is_none()
                );
            }
        }
    }
}
