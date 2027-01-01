//! Listen to load and rail travel, including the unclaimed part of an
//! interrupted rise. A save or a new observer may start midway through.
use super::{Cue, Expedition, SpatialInteractionCue};
use crate::assembly_view::{BedMotion, GettingUp, bed_motion};
use bevy::prelude::{Quat, Vec3};
use sandbox_world::agents::AgentId;
use worldgen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bedding {
    Sit,
    Settle,
    Rise,
    Stand,
    Extend,
    Retract,
    Stop,
}

impl Bedding {
    pub(super) const ALL: [Self; 7] = [
        Self::Sit,
        Self::Settle,
        Self::Rise,
        Self::Stand,
        Self::Extend,
        Self::Retract,
        Self::Stop,
    ];
}

struct Sample {
    actor: AgentId,
    epoch: u64,
    anchor: Point,
    bed: BedMotion,
}

impl Sample {
    fn current(exp: &Expedition) -> Option<Self> {
        let actor = exp.world.active_protagonist_id();
        let (anchor, bed) = if let Some(exit) = GettingUp::current(exp) {
            (exit.planted, exit.motion)
        } else {
            (exp.world.player(), bed_motion(&exp.world, actor)?)
        };
        Some(Self {
            actor,
            epoch: exp.view_restore_epoch,
            anchor,
            bed,
        })
    }

    fn contacts(&self, old: &Self, mut emit: impl FnMut(Bedding, Vec3)) {
        let a = old.bed;
        let b = self.bed;
        let c = b.contact;
        if self.actor != old.actor
            || self.epoch != old.epoch
            || self.anchor != old.anchor
            || c.level != a.contact.level
            || c.offset != a.contact.offset
            || c.yaw != a.contact.yaw
            || b.phase == a.phase
            || (b.phase - a.phase).abs() > 0.25
        {
            return;
        }
        let prev = a.transfer();
        let next = b.transfer();
        let load = |from: f32, to: f32, on, off| {
            if from < 0.77 && to >= 0.77 {
                Some(on)
            } else if from >= 0.77 && to < 0.77 {
                Some(off)
            } else {
                None
            }
        };
        if let Some(cue) = load(prev.sit, next.sit, Bedding::Sit, Bedding::Stand) {
            let seat = next.entry.map_or(c.offset, |e| e.seat.with_y(c.offset.y));
            emit(cue, seat);
        }
        if let Some(cue) = load(prev.lean, next.lean, Bedding::Settle, Bedding::Rise) {
            emit(cue, Quat::from_rotation_y(c.yaw) * b.pillow().0);
        }
        if let (Some((start, _)), Some((end, at))) = (a.runner(), b.runner()) {
            if start <= 0.02 && end > 0.02 {
                emit(Bedding::Extend, at);
            }
            if start >= 0.98 && end < 0.98 {
                emit(Bedding::Retract, at);
            }
            if start > 0.02 && end <= 0.02 {
                emit(Bedding::Stop, at);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Listener(Option<Sample>);

impl Listener {
    pub(super) fn listen(&mut self, exp: &Expedition, out: &mut Vec<SpatialInteractionCue>) {
        let last = std::mem::replace(&mut self.0, Sample::current(exp));
        if let (Some(old), Some(now)) = (last, &self.0) {
            now.contacts(&old, |part, offset| {
                out.push(SpatialInteractionCue {
                    cue: Cue::Bedding(part),
                    world_pos: crate::ground_rel(now.anchor, exp.render_origin) + offset,
                    enclosure: exp.world.is_indoors().then_some(0.74),
                    transmission: 1.,
                });
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Bedding::*;

    #[test]
    fn reloads_and_turnarounds_only_sound_the_support_under_load() {
        let dir = Point::new(-1, 0);
        let beds = [false, true].map(|roll| BedMotion::sample(dir, 0., roll));
        for bed in beds.into_iter().chain(BedMotion::installed_samples()) {
            let sample = |phase| Sample {
                actor: AgentId(1),
                anchor: dir,
                epoch: 2,
                bed: {
                    let mut b = bed;
                    b.phase = phase;
                    b
                },
            };
            let expected: &[_] = if bed.runner().is_some() {
                &[Sit, Extend, Settle, Rise, Retract, Stop, Stand]
            } else {
                &[Sit, Settle, Rise, Stand]
            };
            for intervals in [9, 36, 121] {
                let mut heard = Vec::new();
                let mut last = sample(0.);
                for i in (0..=intervals).chain((0..=intervals).rev()) {
                    let now = sample(i as f32 / intervals as f32);
                    now.contacts(&last, |sound, point| {
                        assert!(point.is_finite());
                        heard.push(sound);
                    });
                    now.contacts(&now, |_, _| panic!("paused"));
                    let changed = Sample {
                        epoch: 3,
                        ..sample(last.bed.phase)
                    };
                    now.contacts(&changed, |_, _| panic!("replayed a save"));
                    let other = Sample {
                        actor: AgentId(2),
                        ..sample(last.bed.phase)
                    };
                    now.contacts(&other, |_, _| panic!("borrowed another actor's cue"));
                    last = now;
                }
                assert_eq!(heard, expected);
            }
            sample(1.).contacts(&sample(0.), |_, _| panic!("fast-forward burst"));
        }
    }
}
