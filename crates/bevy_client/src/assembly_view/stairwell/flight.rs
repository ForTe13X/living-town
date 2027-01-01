//! A walking line through the centres of installed treads. Positions are
//! relative to the lower landing. Use the same line in both directions.
use super::{BuildingKind, Contact, Lane, Rail, StairFlight};
use crate::{assembly_view::ground_rel, footfall_audio::Surface};
use bevy::prelude::*;

pub(in crate::assembly_view) const PER_TILE: usize = 4;

/// Fraction of total rise at the top of an installed board.
pub(in crate::assembly_view) fn tread_height(kind: BuildingKind, step: usize, count: usize) -> f32 {
    if matches!(kind, BuildingKind::Hotel | BuildingKind::Motel) {
        super::rail::rise_at(kind, (step as f32 + 0.5) / count as f32)
    } else {
        (step + 1) as f32 / count as f32
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Layout {
    Core(i8),
    Straight(StairFlight, BuildingKind),
}

struct Stop {
    point: Vec3,
    board: f32,
}

pub(crate) struct Flight {
    pub layout: Layout,
    stops: Vec<Stop>,
    pub(in crate::assembly_view) rails: Vec<Rail>,
}

#[derive(Clone, Copy)]
pub(crate) struct TreadPose {
    pub first: usize,
    pub step: usize,
    pub beat: f32,
    pub feet: [Vec3; 2],
    pub yaw: [f32; 2],
    pub roll: [f32; 2],
    pub support: f32,
    pub weight: f32,
}

fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl TreadPose {
    pub(crate) fn sweep(t: f32) -> f32 {
        smooth((t - 0.06) / 0.88)
    }

    pub(crate) fn ease_in(&self, beats: f32) -> f32 {
        smooth(self.beat / beats)
    }
}

impl Flight {
    pub(super) fn straight(stair: StairFlight, kind: BuildingKind, rise: f32, lane: Lane) -> Self {
        let end = ground_rel(stair.upper.point, stair.lower.point);
        let forward = end.normalize_or_zero();
        let first = ground_rel(stair.treads[0], stair.lower.point) - forward * 0.5;
        let count = stair.treads.len() * PER_TILE;
        let boards = (0..count).map(|i| {
            first
                + lane.shift
                + forward * ((i as f32 + 0.5) / PER_TILE as f32)
                + Vec3::Y * (rise * tread_height(kind, i, count))
        });
        let mut flight = Self::new(Layout::Straight(stair, kind), boards, end.with_y(rise));
        let left = Vec3::Y.cross(forward);
        for (i, side) in [left, -left].into_iter().enumerate() {
            if !lane.sides[i] {
                continue;
            }
            let a = first + lane.shift + side * lane.half_span + Vec3::Y * lane.top;
            let b = a + forward * (count as f32 / PER_TILE as f32) + Vec3::Y * rise;
            let stringer = super::Stringer {
                low: a,
                high: b,
                kind,
            };
            let points = std::iter::once(stringer.at(0.))
                .chain(stringer.segments().map(|(_, q)| q))
                .collect();
            flight.rails.push(Rail {
                right: i == 1,
                start: 0,
                count,
                points,
            });
        }
        flight
    }

    pub(crate) fn new(layout: Layout, boards: impl Iterator<Item = Vec3>, end: Vec3) -> Self {
        let mut stops = vec![Stop {
            point: Vec3::ZERO,
            board: -0.5,
        }];
        let mut from = Vec3::ZERO;
        for (index, to) in boards.chain([end]).enumerate() {
            let board = index as f32 + 0.5;
            // Divide long approaches and half landings into walking
            // steps. Add floor contacts only on the low side of a riser.
            let gap = from.xz().distance(to.xz());
            let intervals = (gap / 0.54).ceil().max(1.) as usize;
            for j in 1..intervals {
                let t = j as f32 / intervals as f32;
                stops.push(Stop {
                    point: from.lerp(to, t).with_y(from.y),
                    board: board - 1. + t,
                });
            }
            stops.push(Stop { point: to, board });
            from = to;
        }
        Self {
            layout,
            stops,
            rails: Vec::new(),
        }
    }

    pub(crate) fn surface(&self) -> Surface {
        match self.layout {
            Layout::Straight(_, BuildingKind::Motel) => Surface::Paved,
            _ => Surface::TimberStair,
        }
    }

    pub(crate) fn town_lower(&self) -> Option<i8> {
        match self.layout {
            Layout::Core(lower) => Some(lower),
            Layout::Straight(..) => None,
        }
    }

    pub(crate) fn seconds(&self) -> f32 {
        // One beat per support including weight transfer at the ends.
        self.stops.len() as f32 * 0.39
    }

    /// The mark under the loaded foot spans two neighbouring treads.
    /// Interpolate those bearings as weight transfers, leading the
    /// torso's turn damper by a tenth of a beat. A single frame of
    /// travel gives a sharp reversal at the mouth of a spiral.
    pub(crate) fn bearing(&self, progress: f32, up: bool) -> Option<f32> {
        let end = self.stops.len() - 1;
        let at = (progress * self.stops.len() as f32 - 0.4).clamp(0., end as f32);
        let i = (at as usize).min(end - 1);
        let a = self.shoe(i, up, 0).1;
        let b = self.shoe(i + 1, up, 0).1;
        let axis = a.lerp(b, at - i as f32);
        (axis.length_squared() > 0.0001).then(|| axis.x.atan2(axis.z))
    }
    /// Where two support changes will take the body, in world axes.
    pub(crate) fn ahead(&self, progress: f32, up: bool) -> Vec3 {
        let along = |t| self.sample(if up { t } else { 1. - t });
        along(progress + 2. / self.stops.len() as f32) - along(progress)
    }

    pub(crate) fn contact(&self, t: f32, up: bool, yaw: f32, free: [bool; 2]) -> Option<Contact> {
        let (root, board) = self.station(if up { t } else { 1. - t });
        let facing = Quat::from_rotation_y(yaw) * Vec3::Z;
        // Stay with a single free hand across the run. At a paired
        // flight or spiral there may be no rail on the preferred side.
        self.rails
            .iter()
            .filter_map(|r| r.contact(board, up, root, facing))
            .filter(|h| free[h.hand])
            .max_by_key(|h| h.hand)
    }

    pub(crate) fn sample(&self, along: f32) -> Vec3 {
        self.station(along).0
    }

    /// Change landings halfway around the turn. Use board numbers
    /// because the two flat approaches can be different lengths.
    pub(in crate::assembly_view) fn relative_to_landing(&self, along: f32) -> (bool, Vec3) {
        let (point, board) = self.station(along);
        let last = &self.stops[self.stops.len() - 1];
        if 2. * board >= last.board - 0.5 {
            (true, point - last.point)
        } else {
            (false, point)
        }
    }

    fn station(&self, along: f32) -> (Vec3, f32) {
        let count = self.stops.len() as f32;
        let beat = along.clamp(0., 1.) * count;
        let station = if beat < 1. {
            beat * beat * 0.5
        } else if beat > count - 1. {
            count - 1. - (count - beat).powi(2) * 0.5
        } else {
            beat - 0.5
        };
        let i = (station as usize).min(self.stops.len() - 2);
        let (a, b) = (&self.stops[i], &self.stops[i + 1]);
        let f = station - i as f32;
        (a.point.lerp(b.point, f), a.board + f * (b.board - a.board))
    }

    /// Where each sole would start relative to the rendered root
    /// if the actor were standing still at the start of the flight.
    pub(crate) fn entry_marks(&self, t: f32, up: bool) -> [Vec3; 2] {
        let origin = self.sample(if up { t } else { 1. - t });
        [0, 1].map(|leg| self.shoe(0, up, leg).0 - origin)
    }

    /// Orient the sole along its own step. Leave room for the toes
    /// against the next riser, or the heel when descending.
    fn shoe(&self, index: usize, ascending: bool, leg: usize) -> (Vec3, Vec3) {
        let last = self.stops.len() - 1;
        let at = |i: usize| self.stops[if ascending { i } else { last - i }].point;
        let p = at(index);
        let behind = at(index.saturating_sub(1));
        let ahead = at((index + 1).min(last));
        let dir = (ahead - behind).with_y(0.).normalize_or_zero();
        let width = if index == 0 || index == last {
            0.103
        } else {
            0.088
        };
        let lateral = Vec3::Y.cross(dir) * if leg == 0 { width } else { -width };
        let shift = if index == 0 || index == last {
            0.
        } else if ahead.y > p.y + 0.01 {
            (0.5 * ahead.xz().distance(p.xz()) - 0.222).clamp(-0.15, -0.04)
        } else if behind.y > p.y + 0.01 {
            (0.060 - 0.5 * behind.xz().distance(p.xz())).clamp(-0.045, 0.04)
        } else {
            -0.045
        };
        (p + lateral + dir * shift, dir)
    }

    /// The weighted leg stays on a board while the other clears
    /// the nosing. Keep one common clock for hands, feet and sound.
    pub(crate) fn pose(&self, progress: f32, ascending: bool, yaw: f32, first: usize) -> TreadPose {
        let last = self.stops.len() - 1;
        let beat = progress.clamp(0., 1.) * self.stops.len() as f32;
        let step = (beat as usize).min(last);
        let u = beat - step as f32;
        let load = (step + first) % 2;
        let free = 1 - load;
        let root = self.sample(if ascending { progress } else { 1. - progress });
        let local = Quat::from_rotation_y(-yaw);
        let mut feet = [Vec3::ZERO; 2];
        let mut rotation = [0.; 2];
        let mut roll = [0.; 2];
        let turn = |axis: Vec3| {
            let f = local * axis;
            // Keep the first pivot tight under the incoming stride.
            // Allow the loaded shoe a wider angle inside a hairpin.
            let limit = 0.55 + (36_f32.to_radians() - 0.55) * smooth(beat - 1.);
            f.x.atan2(f.z).clamp(-limit, limit)
        };
        let (plant, axis) = self.shoe(step, ascending, load);
        feet[load] = local * (plant - root);
        rotation[load] = turn(axis);
        let (a, from) = self.shoe(step.saturating_sub(1), ascending, free);
        let (b, to) = self.shoe((step + 1).min(last), ascending, free);
        let sweep = TreadPose::sweep(u);
        let height = if b.y > a.y {
            smooth(u / 0.58)
        } else {
            smooth((u - 0.42) / 0.58)
        };
        let arch = (std::f32::consts::PI * u).sin().powi(2);
        let swing = a
            .lerp(b, sweep)
            .with_y(a.y + (b.y - a.y) * height + 0.098 * arch);
        // The inside foot must follow the bend instead of cutting a
        // chord through the shoe on the inner half of a spiral.
        let side = if free == 0 { 1. } else { -1. };
        let mid = plant + Vec3::Y.cross(axis) * (side * 0.202);
        let bend = (mid - a.lerp(b, 0.5)).with_y(0.);
        feet[free] = local * (swing + bend * (4. * sweep * (1. - sweep)) - root);
        rotation[free] = turn(from.lerp(to, sweep)) * (1. - arch);
        let span = feet[free] - feet[load];
        let inner = |leg: usize| {
            let s = if leg == 0 { -1. } else { 1. };
            (s * rotation[leg].sin() * 0.16).max(0.)
        };
        let width = 0.17 + inner(load) + inner(free);
        // A long step has ample room before the shoes pass each
        // other. Leave the free foot on its mark through the weight
        // exchange. Only shuffle out early on a short or winding step.
        let end = if u < 0.5 { a } else { b };
        let run = (end - plant).dot(axis).abs();
        let room = smooth((run - 0.16) / 0.24);
        let weight = smooth((u.min(1. - u) - 0.03 - 0.06 * room) / (0.24 + 0.12 * room));
        // The first swing still carries the incoming walk offsets.
        // Its clearance is solved after those offsets are applied.
        if step > 0 {
            feet[free].x += side * (width - side * span.x).max(0.) * weight;
        }
        roll[free] = (u - 0.5) * 0.82 * arch;
        // Follow the lower of the two contacts through the exchange.
        // Chasing the rising knee made the hips surge at every riser.
        let low = a.y.min(plant.y);
        let high = b.y.min(plant.y);
        let support = low + (high - low) * u - root.y - 0.012;
        TreadPose {
            support,
            weight: (2. * beat.min(self.stops.len() as f32 - beat)).clamp(0., 1.),
            first,
            step,
            beat,
            feet,
            yaw: rotation,
            roll,
        }
    }
}

#[cfg(test)]
impl Flight {
    /// Exercise the installed boards rather than rebuilding the room.
    pub(crate) fn check_support(&self, up: bool) {
        let n = self.stops.len();
        let mut supported = 0;
        for step in 0..n {
            let station = if up { step } else { n - step - 1 };
            let load = step % 2;
            let mut fixed = None::<Vec3>;
            for fraction in [0.08, 0.5, 0.92] {
                let t = (step as f32 + fraction) / n as f32;
                let actor = self.sample(if up { t } else { 1. - t });
                let (_, axis) = self.shoe(step, up, load);
                let yaw = self.bearing(t, up).expect("continuous travel bearing");
                let ahead = self.ahead(t, up);
                assert!(if up {
                    ahead.y >= -0.0001
                } else {
                    ahead.y <= 0.0001
                });
                let pose = self.pose(t, up, yaw, 0);
                let grip = self.contact(t, up, yaw, [true; 2]);
                assert!(self.contact(t, up, yaw, [false; 2]).is_none());
                if let Some(h) = grip {
                    assert!((0.0..=1.0).contains(&h.weight));
                    assert!(h.forward.dot(axis) > 0.);
                    let mat = Quat::from_rotation_y(yaw);
                    let side = (mat * Vec3::X).dot(h.point);
                    assert_eq!(h.hand, usize::from(side < 0.));
                    assert!(self.rails.iter().any(|r| r.points.windows(2).any(|ends| {
                        let run = ends[1] - ends[0];
                        let rel = actor + h.point - ends[0];
                        let u = (rel.dot(run) / run.length_squared()).clamp(0., 1.);
                        rel.distance(run * u) < 0.0001
                    })));
                    if h.weight > 0.95 {
                        supported += 1;
                    }
                }
                assert_eq!(pose.step, step);
                let contact = actor + Quat::from_rotation_y(yaw) * pose.feet[load];
                assert!((contact.y - self.stops[station].point.y).abs() < 0.0001);
                assert_eq!(pose.roll[load], 0.);
                // Check the toe as well as the ankle. Rotation about a
                // stationary ankle can still drag a planted shoe sideways.
                let toe = Quat::from_rotation_y(yaw + pose.yaw[load]) * Vec3::Z;
                assert!(toe.dot(axis) > 0.9999, "foot turned on board {station}");
                if let Some(last) = fixed {
                    assert!(last.distance(contact) < 0.0001);
                }
                fixed = Some(contact);
                if fraction == 0.5 {
                    assert!(pose.feet[1 - load].y > pose.feet[load].y + 0.04);
                    assert!(pose.feet[0].x - pose.feet[1].x > 0.13);
                } else {
                    // Just before landing and just after push-off, a
                    // full-length step should still be over its mark.
                    let free = 1 - load;
                    let board = if fraction < 0.5 {
                        step.saturating_sub(1)
                    } else {
                        (step + 1).min(n - 1)
                    };
                    let mark = self.shoe(board, up, free).0;
                    if (mark - contact).dot(axis).abs() >= 0.30 {
                        let moving = actor + Quat::from_rotation_y(yaw) * pose.feet[free];
                        assert!(
                            moving.xz().distance(mark.xz()) < 0.006,
                            "early slide near board {board}"
                        );
                    }
                }
            }
        }
        if !self.rails.is_empty() {
            assert!(
                supported >= 3,
                "only {supported} steady grips over {n} steps, up={up}"
            );
        }
    }
}
