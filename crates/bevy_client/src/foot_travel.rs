//! Render an accepted, cardinal step over its actual travel time. The
//! simulation still owns the destination, door tests and tile occupancy.
//! All offsets live in metres relative to that tile, even across a rebase.

use crate::footfall_audio::Surface;
use bevy::prelude::*;
use sandbox_world::{PlayerUsableFixture, agents::AgentId};
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

// A step countdown uses f32 seconds. Frame time accumulates in nanoseconds.
// Treat sub-microsecond differences as one boundary for both strides.
const CLOCK_EPSILON: f64 = 1e-6;

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Fixture(PlayerUsableFixture),
    Furniture(StoreyPosition),
    Rest,
}

/// A loaded slot or a change of protagonist can leave a different
/// person at exactly the same coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Walker {
    actor: AgentId,
    epoch: u64,
    level: i8,
}

impl Walker {
    fn current(exp: &crate::Expedition) -> Self {
        Self {
            actor: exp.world.active_protagonist_id(),
            epoch: exp.view_restore_epoch,
            level: exp.world.player_level(),
        }
    }
}

/// A direction survives a long pause only while the same actor
/// continuously occupies the destination. Never read camera or skin state.
#[derive(Clone, Copy, Debug)]
struct Bearing {
    walker: Walker,
    floor: Surface,
    yaw: f32,
    seen: f64,
}

impl Bearing {
    fn current(self, walker: Walker, now: f64) -> bool {
        self.walker == walker && self.recent(now)
    }

    fn recent(self, now: f64) -> bool {
        (0.0..=0.250_001).contains(&(now - self.seen))
    }
}

/// One physical step owns at most one request. Walking away replaces
/// the passage, so a service can never follow the player to another tile.
#[derive(Clone, Copy, Debug)]
struct Request {
    walker: Walker,
    action: Action,
}

/// A change of support before an accepted step. The feet start at
/// rest. The first half turns on the ball and the second on the heel.
#[derive(Clone, Copy, Debug)]
struct Turn {
    from: f32,
    arc: f32,
    floor: Option<Surface>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pivot {
    pub yaw: f32,
    pub arc: f32,
    pub progress: f32,
    pub floor: Option<Surface>,
}

impl Turn {
    fn seconds(self) -> f32 {
        // A quarter smoothstep gives a peak rate just below 8 rad/s.
        self.arc.abs() / 7.1
    }

    fn at(self, time_left: f32) -> Option<Pivot> {
        let t = 1. - time_left / self.seconds();
        if t < 0. {
            return None;
        }
        let progress = t * (0.75 + 0.25 * t * (3. - 2. * t));
        Some(Pivot {
            yaw: self.from + self.arc * progress,
            arc: self.arc,
            progress,
            floor: self.floor,
        })
    }
}

/// The part of the previous stride still visible after ownership
/// crosses a tile. Relative displacements survive a render rebase.
#[derive(Clone, Copy, Debug)]
struct Runout {
    arrival: f64,
    seconds: f32,
    duration: f32,
    back: Vec2,
    incoming: Vec2,
}

impl Runout {
    // Integrate the corner terms in at_phase over the last u of a
    // stride. The new heading shares the weight of t*(1-t)^2
    // and t*(1-t)^3 to round off the peak speed. The old heading
    // trails off as t*(1-t)^6. Average both through the braking ramp.
    fn bend(self, u: f32) -> Vec2 {
        self.back * (0.5 * u.powi(3) * (1. / 3. - u * u / 5.))
            + self.incoming * (u.powi(7) * (1. / 7. - u / 8.))
    }

    fn mean(self, now: f64) -> Vec2 {
        let span = self.seconds / self.duration;
        let remaining = ((self.arrival - now) as f32 / self.duration).clamp(-span, 1.);
        let straight = if remaining <= 0. {
            0.5 * (span + remaining).powi(2) / span
        } else if remaining > 1. - span {
            1. - 0.5 * (1. - remaining).powi(2) / span
        } else {
            remaining + 0.5 * span
        };
        let offset = self.back * straight;
        if self.incoming == Vec2::ZERO {
            return offset;
        }
        let early = (remaining + span).min(1.);
        let late = remaining.max(0.);
        offset + (self.bend(early) - self.bend(late)) / span
    }

    fn at(self, now: f64) -> Option<Vec2> {
        let elapsed = (now - self.arrival) as f32;
        (-(CLOCK_EPSILON as f32)..=self.seconds)
            .contains(&elapsed)
            .then(|| self.mean(now))
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Passage {
    cell: Point,
    start: Vec2,
    end: Vec2,
    duration: f32,
    accepted: f64,
    arrival: f64,
    turn: Option<Turn>,
    incoming: Vec2,
    previous: Option<Runout>,
    bearing: Option<Bearing>,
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
        let linked = previous.filter(|p| p.cell == from && now - p.arrival < 0.12);
        let join = linked.map_or(Vec2::ZERO, |p| p.end);
        Some(Self {
            cell: to,
            start: join - delta.as_vec2(),
            end,
            duration: seconds,
            accepted: now,
            arrival: now + f64::from(remaining.clamp(0., seconds)),
            turn: None,
            incoming: Vec2::ZERO,
            previous: linked.map(Self::runout),
            bearing: None,
            request: None,
        })
    }

    fn heading(&self) -> f32 {
        let leg = self.end - self.start;
        leg.x.atan2(leg.y)
    }

    pub fn track(&mut self, exp: &crate::Expedition) {
        self.bearing = Some(Bearing {
            walker: Walker::current(exp),
            // The next accepted step may already be across a threshold
            // when the actor turns on this floor.
            floor: Surface::under(&exp.world),
            yaw: self.heading(),
            seen: self.accepted,
        });
    }

    pub fn observe(&mut self, exp: &crate::Expedition, now: f64) {
        let Some(mut b) = self.bearing.take() else {
            return;
        };
        if self.cell != exp.world.player()
            || !b.current(Walker::current(exp), now)
            || exp.stair_motion.is_some()
            || exp.door_transfer.is_some()
            || exp.world.held_stretcher().is_some()
            || exp.world.driving_vehicle().is_some()
        {
            return;
        }
        if now >= self.ready_at() {
            if crate::assembly_view::body_contact(&exp.world).is_some() {
                return;
            }
            if let Some(station) =
                crate::assembly_view::station_pose_for(&exp.world, b.walker.actor)
            {
                b.yaw = station.approach_yaw();
            }
        }
        b.seen = now;
        self.bearing = Some(b);
    }

    /// A recent stride still has momentum. After settling, use the
    /// standing direction, including any turn to use a fitting.
    pub fn join_turn(&mut self, previous: Option<Self>, from: Point) -> Option<f32> {
        use std::f32::consts::{PI, TAU};
        let last = previous?;
        let pause = self.accepted - last.arrival;
        if last.cell != from || pause < -CLOCK_EPSILON {
            return None;
        }
        let pause = pause.max(0.) as f32;
        let settled = last
            .bearing
            .filter(|b| self.accepted >= last.ready_at() && b.recent(self.accepted));
        let from = if let Some(b) = settled {
            b.yaw
        } else if pause <= 2. * crate::STEP_SECONDS {
            last.heading()
        } else {
            return None;
        };
        let arc = (self.heading() - from + PI).rem_euclid(TAU) - PI;
        if arc.abs() < PI * (2. / 3.) {
            // Carry an uninterrupted square corner a little past the
            // centre before transferring weight. Diagonal passages
            // already have their own shared, inset endpoints.
            let gap = self.arrival - f64::from(self.duration) - last.arrival;
            if gap.abs() < 0.04
                && last.end == Vec2::ZERO
                && self.end == Vec2::ZERO
                && last.start.length_squared() == 1.
                && last.start.dot(self.start) == 0.
            {
                self.incoming = -last.start * (self.duration / last.duration).min(1.);
            }
            return None;
        }
        // Don't ask a trailing foot to carry weight before it arrives.
        let settle = (crate::unified_motion::stride::STOP_SECONDS - pause).max(0.);
        let turn = Turn {
            from,
            arc,
            floor: last.bearing.map(|b| b.floor),
        };
        let delay = settle + turn.seconds();
        self.wait_for_support(delay);
        self.turn = Some(turn);
        Some(delay)
    }

    pub fn pivot(&self, cell: Point, now: f64) -> Option<Pivot> {
        let turn = self.turn?;
        if !self.preparing(cell, now) {
            return None;
        }
        turn.at((self.arrival - now) as f32 - self.duration)
    }

    /// Keep the actor on the support for the rest of the transfer.
    /// The simulation has accepted the move, but the walking stride
    /// still gets its full duration after both boots find the floor.
    pub fn wait_for_support(&mut self, seconds: f32) {
        self.arrival = self.accepted + f64::from(seconds) + f64::from(self.duration);
    }

    pub fn preparing(&self, cell: Point, now: f64) -> bool {
        cell == self.cell
            && now + CLOCK_EPSILON >= self.accepted
            && now + CLOCK_EPSILON < self.arrival - f64::from(self.duration)
    }

    pub fn offset(self, cell: Point, now: f64) -> Option<Vec2> {
        if cell != self.cell || now + CLOCK_EPSILON < self.accepted || now > self.arrival {
            return None;
        }
        let phase = 1. + (now - self.arrival) as f32 / self.duration;
        Some(self.at_phase(phase.max(0.)))
    }

    fn at_phase(self, t: f32) -> Vec2 {
        if self.incoming != Vec2::ZERO {
            // The incoming tangent dies away faster than the new step
            // gathers speed. The lateral term t(1-t)^6 never exceeds
            // 5.7 cm. Both corrections and their slopes vanish at arrival.
            let u = 1. - t;
            let coast = 0.5 * u * u * (1. + u);
            return self.start * (1. - t * (1. - coast)) + self.incoming * (t * u.powi(6));
        }
        self.start.lerp(self.end, t)
    }

    // Half the response interval is the visual lag at cruising speed.
    // Shorten it for running so the root follows by at most a sixth of a step.
    fn response(self) -> f32 {
        0.110_f32.min(self.duration / 3.)
    }

    fn runout(self) -> Runout {
        let seconds = self.response();
        Runout {
            arrival: self.arrival,
            seconds,
            duration: self.duration,
            back: self.start - self.end,
            incoming: self.incoming,
        }
    }

    /// Accelerate into a step and coast out of it. On a continuous walk
    /// the two ramps add to the original velocity. On a stop the last
    /// ramp dies out during the existing support transfer. Never predict
    /// a successful move from a pressed key or a queued waypoint.
    pub fn visual_offset(self, cell: Point, now: f64) -> Option<Vec2> {
        if cell != self.cell || now + CLOCK_EPSILON < self.accepted {
            return None;
        }
        if now >= self.arrival {
            return self.runout().at(now).map(|offset| self.end + offset);
        }
        let tail = self.previous.and_then(|r| r.at(now)).unwrap_or_default();
        Some(self.end + self.runout().mean(now) + tail)
    }

    fn ready_at(&self) -> f64 {
        self.arrival + f64::from(crate::unified_motion::stride::STOP_SECONDS)
    }

    /// Only a support transfer, accepted step and closing boots delay a new stance.
    /// Neither camera interpolation nor rendering gates the simulation.
    pub fn approaching(&self, cell: Point, now: f64) -> bool {
        cell == self.cell && now + CLOCK_EPSILON >= self.accepted && now < self.ready_at()
    }

    pub fn queue(&mut self, exp: &mut crate::Expedition, action: Action) {
        exp.path.clear();
        self.request = Some(Request {
            walker: Walker::current(exp),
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
        if request.walker != Walker::current(exp)
            || self.cell != w.player()
            || now + CLOCK_EPSILON < self.accepted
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
        (now < self.arrival && !self.preparing(cell, now)).then(|| {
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
    fn a_continuous_walk_keeps_its_speed_and_the_last_stride_brakes_once() {
        for axis in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            let p = Point::new(-1, -210_000);
            let q = Point::new(p.x + axis.x, p.y + axis.y);
            let r = Point::new(q.x + axis.x, q.y + axis.y);
            let d = axis.as_vec2();
            for seconds in [SPRINT_STEP_SECONDS, STEP_SECONDS, 0.70] {
                let a = Passage::begin(None, p, q, IVec2::ZERO, seconds, seconds, 80.)
                    .expect("first stride");
                // Accept on the frame clock, even when the countdown
                // places the crossing a few nanoseconds later.
                let at = (a.arrival * 1e6).round() / 1e6;
                let b = Passage::begin(Some(a), q, r, IVec2::ZERO, seconds, seconds, at)
                    .expect("second stride");
                let ramp = a.response();
                assert_eq!(a.visual_offset(q, 80.), Some(-d));
                assert!(a.visual_offset(p, a.arrival).is_none());
                let mut rest = -1.;
                assert!(
                    (b.visual_offset(r, at).unwrap() + d).distance(a.visual_offset(q, at).unwrap())
                        < 1e-5
                );
                for j in 0..=64 {
                    let t = ramp * j as f32 / 64.;
                    let now = a.arrival + f64::from(t);
                    let x = b.visual_offset(r, now).expect("moving offset") + d;
                    let coast = a.visual_offset(q, now).expect("braking offset");
                    assert!(x.distance(d * ((t - ramp * 0.5) / seconds)) < 1e-5);
                    let remaining = coast.dot(d);
                    assert!((rest..=0.).contains(&remaining));
                    rest = remaining;
                    assert_eq!(a.velocity(q, now), None);
                }
                assert!(rest.abs() < 1e-6);
                assert!(b.visual_offset(r, b.ready_at()).is_none());
            }
        }
    }

    #[test]
    fn reversal_uses_the_stationary_part_of_the_step_and_one_full_stride() {
        let from = Point::new(-20, 63);
        for delta in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            let to = Point::new(from.x + delta.x, from.y + delta.y);
            let dt = STEP_SECONDS;
            let old = Passage::begin(None, from, to, IVec2::ZERO, dt, dt, 0.).unwrap();
            for gap in [0., 0.17, 0.45, 2.] {
                let now = old.arrival + gap;
                let mut step =
                    Passage::begin(Some(old), to, from, IVec2::ZERO, dt, dt, now).unwrap();
                let delay = step.join_turn(Some(old), to);
                if gap > 1.5 {
                    assert!(delay.is_none());
                    continue;
                }
                let resume = now + f64::from(delay.unwrap());
                assert!(step.approaching(from, now));
                assert_eq!(step.velocity(from, now), None);
                let mid = resume - f64::from(step.turn.unwrap().seconds()) / 2.;
                let pivot = step.pivot(from, mid).unwrap();
                assert!((pivot.arc.abs() - std::f32::consts::PI).abs() < 1e-5);
                assert!((pivot.progress - 0.5).abs() < 1e-5);
                assert_eq!(step.offset(from, mid), Some(delta.as_vec2()));
                assert!(step.pivot(to, mid).is_none());
                assert!(step.pivot(from, resume).is_none());
                assert!(step.velocity(from, resume).is_some());
                assert!(
                    step.offset(from, resume + f64::from(dt) * 0.5)
                        .unwrap()
                        .distance(delta.as_vec2() * 0.5)
                        < 1e-5
                );
                assert!(!step.approaching(from, step.ready_at()));
            }
            let side = Point::new(to.x - delta.y, to.y + delta.x);
            let mut next =
                Passage::begin(Some(old), to, side, IVec2::ZERO, dt, dt, old.arrival).unwrap();
            assert!(next.join_turn(Some(old), to).is_none());
        }
    }

    #[test]
    fn standing_turns_follow_the_actor_and_room_instead_of_an_expired_path() {
        let from = Point::new(80, -30);
        let to = Point::new(from.x, from.y + 1);
        let old = Point::new(from.x - 1, from.y);
        let dt = STEP_SECONDS;
        let now = 12.;
        let mut last = Passage::begin(None, old, from, IVec2::ZERO, dt, dt, 0.).expect("arrival");
        // Walk east, then spend a while facing north at a counter.
        for level in [-1, 0, 3] {
            let walker = Walker {
                actor: AgentId(2),
                level,
                epoch: 6,
            };
            let face = Bearing {
                walker,
                floor: Surface::Carpet,
                yaw: std::f32::consts::PI,
                seen: now,
            };
            last.bearing = Some(face);
            let mut next =
                Passage::begin(Some(last), from, to, IVec2::ZERO, dt, dt, now).expect("departure");
            let delay = next
                .join_turn(Some(last), from)
                .expect("turn before leaving");
            assert_eq!(next.velocity(to, now + 0.1), None);
            let mid = next
                .pivot(to, now + f64::from(delay) / 2.)
                .expect("planted turn");
            assert_eq!(mid.floor, Some(Surface::Carpet));
            assert!(next.velocity(to, now + f64::from(delay)).is_some());
            assert!(!face.current(
                Walker {
                    level: level + 1,
                    ..walker
                },
                now
            ));
            assert!(!face.current(
                Walker {
                    actor: AgentId(3),
                    ..walker
                },
                now
            ));
            assert!(!face.current(Walker { epoch: 7, ..walker }, now));
            assert!(!face.current(walker, now - 0.1));
            let mut late =
                Passage::begin(Some(last), from, to, IVec2::ZERO, dt, dt, now + 1.).expect("gap");
            assert_eq!(late.join_turn(Some(last), from), None);
        }
    }

    #[test]
    fn corners_carry_the_incoming_tangent_but_keep_both_reserved_centres() {
        let via = Point::new(217_400, -81_023);
        for dir in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
            let at = |d: IVec2| Point::new(via.x + d.x, via.y + d.y);
            let dt = STEP_SECONDS;
            let old = Passage::begin(None, at(-dir), via, IVec2::ZERO, dt, dt, 0.).unwrap();
            for across in [IVec2::new(-dir.y, dir.x), IVec2::new(dir.y, -dir.x)] {
                let cell = at(across);
                let leg = |pause: f64| {
                    let mut p = Passage::begin(
                        Some(old),
                        via,
                        cell,
                        IVec2::ZERO,
                        dt,
                        dt,
                        old.arrival + pause,
                    )
                    .unwrap();
                    assert_eq!(p.join_turn(Some(old), via), None);
                    p
                };
                let p = leg(0.);
                let offset = |t: f64| {
                    p.offset(cell, old.arrival + t * f64::from(dt)).unwrap() + across.as_vec2()
                };
                assert_eq!(offset(0.), Vec2::ZERO);
                assert_eq!(offset(1.), across.as_vec2());
                assert!((offset(0.001) * 1000.).distance(dir.as_vec2()) < 0.012);
                assert!(((offset(1.) - offset(0.999)) * 1000.).distance(across.as_vec2()) < 0.012);
                let mut last = 0.;
                for tick in 1..=100 {
                    let r = offset(f64::from(tick) / 100.);
                    let along = r.dot(across.as_vec2());
                    assert!((last..=1.).contains(&along));
                    assert!((0.0..0.057).contains(&r.dot(dir.as_vec2())));
                    last = along;
                }
                // Compare the analytic time average to independent
                // samples of the two accepted strides across both joins.
                let width = f64::from(p.response());
                for t in [0., 0.05, 0.11, 0.25, 0.7, 1., 1.05, 1.11] {
                    let now = old.arrival + t * f64::from(dt);
                    let actual = p.visual_offset(cell, now).unwrap_or_default() + across.as_vec2();
                    let mut sum = Vec2::ZERO;
                    for n in 0..128 {
                        let time = now - (f64::from(n) + 0.5) * width / 128.;
                        sum += if time < old.arrival {
                            old.offset(via, time).unwrap()
                        } else {
                            p.offset(cell, time).unwrap_or_default() + across.as_vec2()
                        };
                    }
                    assert!(
                        actual.distance(sum / 128.) < 2e-5,
                        "phase {t}: {actual:?} vs {:?}",
                        sum / 128.
                    );
                }
                assert_eq!(
                    p.velocity(cell, p.accepted),
                    Some((across.as_vec2() / dt).to_array())
                );
                assert_eq!(leg(0.3).incoming, Vec2::ZERO);
            }
        }
    }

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
