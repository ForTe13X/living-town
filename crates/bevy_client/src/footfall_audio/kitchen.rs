//! The drawer, dish and pan sound where the hands meet the fitted prop.
//! Contacts follow simulation time. Heat follows the real audio clock.
use super::{Cue, Expedition, SpatialInteractionCue, foley::SectionClock};
use crate::assembly_view::{MealContact, eating_for, station_pose};
use sandbox_world::{agents::AgentId, routines::FixtureUse};
use worldgen::storeys::StoreyPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kitchen {
    Open,
    Packet,
    Close,
    FryA,
    FryB,
    FryC,
    FryD,
    SimmerA,
    SimmerB,
    SimmerC,
    SimmerD,
    SpoonA,
    SpoonB,
    SpoonC,
    SpoonD,
    DrawChair,
    SlideIn,
    SlideOut,
    TuckChair,
}

impl Kitchen {
    const FRY: [Self; 4] = [Self::FryA, Self::FryB, Self::FryC, Self::FryD];
    const SIMMER: [Self; 4] = [Self::SimmerA, Self::SimmerB, Self::SimmerC, Self::SimmerD];
    const SPOON: [Self; 4] = [Self::SpoonA, Self::SpoonB, Self::SpoonC, Self::SpoonD];
    pub(super) const ALL: [Self; 19] = [
        Self::Open,
        Self::Packet,
        Self::Close,
        Self::FryA,
        Self::FryB,
        Self::FryC,
        Self::FryD,
        Self::SimmerA,
        Self::SimmerB,
        Self::SimmerC,
        Self::SimmerD,
        Self::SpoonA,
        Self::SpoonB,
        Self::SpoonC,
        Self::SpoonD,
        Self::DrawChair,
        Self::SlideIn,
        Self::SlideOut,
        Self::TuckChair,
    ];
}

#[derive(Default)]
pub(super) struct Listener {
    owner: Option<(AgentId, u64)>,
    contact: Option<(StoreyPosition, MealContact)>,
    heat: Option<SectionClock>,
    section: usize,
    bite: usize,
}

impl Listener {
    pub(super) fn listen(
        &mut self,
        expedition: &Expedition,
        action: Option<FixtureUse>,
        now: f64,
    ) -> Option<SpatialInteractionCue> {
        let world = &expedition.world;
        let id = world.active_protagonist_id();
        let cue = self.advance((id, expedition.view_restore_epoch), action, now)?;
        let source = match self.contact?.1 {
            MealContact::Opening | MealContact::Closing => station_pose(world)?.hands[0],
            MealContact::Take => station_pose(world)?.hands[1],
            MealContact::Heat { .. } => station_pose(world)?.hob?,
            MealContact::Scoop => eating_for(world, id)?.bowl,
            MealContact::Chair { .. } => {
                crate::assembly_view::body_contact_for(world, id)?.chair_feet(action?)?
            }
        };
        Some(SpatialInteractionCue {
            cue: Cue::Kitchen(cue),
            world_pos: crate::ground_rel(world.player(), expedition.render_origin) + source,
            enclosure: Some(0.74),
            transmission: 1.,
        })
    }

    fn advance(
        &mut self,
        owner: (AgentId, u64),
        action: Option<FixtureUse>,
        now: f64,
    ) -> Option<Kitchen> {
        let restored = self.owner.replace(owner) != Some(owner);
        let contact = action.and_then(|u| Some((u.at, MealContact::at(u)?)));
        let previous = std::mem::replace(&mut self.contact, contact);
        if restored || previous != contact {
            self.heat = None;
        }
        match contact?.1 {
            MealContact::Heat { deep } => {
                if let Some(clock) = &mut self.heat {
                    if !clock.due(now) {
                        return None;
                    }
                } else {
                    self.heat = Some(SectionClock::started(now));
                }
                // Each ordered pair occurs once before a transition repeats.
                const ORDER: [usize; 12] = [0, 1, 2, 3, 2, 0, 3, 1, 3, 0, 2, 1];
                let index = ORDER[self.section];
                self.section = (self.section + 1) % ORDER.len();
                Some(if deep {
                    Kitchen::SIMMER[index]
                } else {
                    Kitchen::FRY[index]
                })
            }
            // Restoring a held packet or a loaded spoon isn't another pickup.
            _ if restored || previous == contact => None,
            MealContact::Opening => Some(Kitchen::Open),
            MealContact::Take => Some(Kitchen::Packet),
            MealContact::Closing => Some(Kitchen::Close),
            MealContact::Chair { seated, leaving } => Some(match (seated, leaving) {
                (false, false) => Kitchen::DrawChair,
                (true, false) => Kitchen::SlideIn,
                (true, true) => Kitchen::SlideOut,
                (false, true) => Kitchen::TuckChair,
            }),
            MealContact::Scoop => {
                let cue = Kitchen::SPOON[self.bite];
                self.bite = (self.bite + 1) % Kitchen::SPOON.len();
                Some(cue)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::{
        routines::{
            MealTask,
            atomic::{ActionTime, AtomicKind},
        },
        stock::ItemKind,
    };
    use std::time::Duration;
    use worldgen::Point;

    fn lease(task: MealTask, elapsed: f64) -> FixtureUse {
        timed(
            task,
            elapsed,
            if matches!(task, MealTask::Collect(_)) {
                3
            } else {
                8
            },
        )
    }

    fn timed(task: MealTask, elapsed: f64, total_ticks: u16) -> FixtureUse {
        let site = Point::new(-23, 45);
        let duration = sandbox_world::WORLD_TICK * u32::from(total_ticks);
        let elapsed = Duration::from_secs_f64(elapsed);
        FixtureUse {
            actor: AgentId(3),
            at: StoreyPosition {
                point: site,
                level: 6,
            },
            site,
            service: task.service(),
            activity: AtomicKind::Kitchen(task),
            total_ticks,
            remaining_ticks: 1,
            timing: ActionTime {
                elapsed,
                remaining: duration.saturating_sub(elapsed),
            },
        }
    }

    #[test]
    fn one_pickup_and_one_sound_per_spoon_lift_at_every_refresh_rate() {
        let owner = (AgentId(3), 0);
        for hz in [15, 30, 60, 144, 240] {
            let mut listener = Listener::default();
            assert_eq!(listener.advance(owner, None, 0.), None);
            let mut play = |task, offset| {
                (0..hz * 6)
                    .filter_map(|i| {
                        let now = f64::from(i) / f64::from(hz);
                        let user = lease(task, now);
                        let held = (!user.timing.remaining.is_zero()).then_some(user);
                        listener.advance(owner, held, offset + now)
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                play(MealTask::Collect(ItemKind::Egg), 0.),
                [Kitchen::Open, Kitchen::Packet, Kitchen::Close]
            );
            for (item, takes) in [
                (ItemKind::Egg, Kitchen::FRY),
                (ItemKind::Beans, Kitchen::SIMMER),
                (ItemKind::PastaPack, Kitchen::SIMMER),
            ] {
                let cooked = play(MealTask::Cook(item), 6.);
                assert_eq!(cooked.len(), 13, "{hz} Hz");
                assert!(cooked.iter().all(|cue| takes.contains(cue)));
                assert!(cooked.windows(2).all(|p| p[0] != p[1]));
            }
            // The short breakfast includes both chair transfers. Longer
            // services have room for more bites. Never replay a scoop.
            for (ticks, bites) in [(8, 1), (12, 3), (18, 5)] {
                let mut table = Listener::default();
                let sounds = (0..hz * 12)
                    .filter_map(|i| {
                        let now = f64::from(i) / f64::from(hz);
                        let task = MealTask::Eat(ItemKind::PreparedBreakfast);
                        let user = timed(task, now, ticks);
                        let held = (!user.timing.remaining.is_zero()).then_some(user);
                        table.advance(owner, held, now)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    sounds,
                    [Kitchen::DrawChair, Kitchen::SlideIn]
                        .into_iter()
                        .chain(Kitchen::SPOON.into_iter().cycle().take(bites))
                        .chain([Kitchen::SlideOut, Kitchen::TuckChair])
                        .collect::<Vec<_>>(),
                    "{ticks} ticks at {hz} Hz"
                );
            }
        }
    }

    #[test]
    fn only_a_loose_chair_moves_and_a_held_pull_is_not_a_second_drag() {
        use crate::assembly_view::{Eating, SeatTransfer};
        let owner = (AgentId(3), 0);
        let task = MealTask::Eat(ItemKind::PreparedBreakfast);
        let held = lease(task, 0.706);
        let mut listener = Listener::default();
        assert_eq!(listener.advance(owner, None, 0.), None);
        assert_eq!(
            listener.advance(owner, Some(held), 1.),
            Some(Kitchen::DrawChair)
        );
        assert_eq!(listener.advance(owner, Some(held), 4.), None);
        assert_eq!(listener.advance((owner.0, 1), Some(held), 5.), None);
        assert_eq!(listener.advance((AgentId(9), 1), Some(held), 6.), None);
        let fraction = SeatTransfer::extension(SeatTransfer::phase(held));
        assert!(fraction > 0. && fraction < 1.);
        let mut moving = 0;
        let mut fixed = 0;
        for seat in Eating::places() {
            match seat.backrest {
                Some(rail) => {
                    let feet = seat.chair_feet(held).expect("moving chair");
                    assert_eq!(feet.y, 0.);
                    assert!((feet.distance(seat.horizontal()) - rail.pull * fraction).abs() < 1e-5);
                    moving += 1;
                }
                None => {
                    assert!(seat.chair_feet(held).is_none());
                    fixed += 1;
                }
            }
        }
        assert!(moving > 0 && fixed > 0);
    }

    #[test]
    fn restore_resumes_heat_without_replaying_contacts_or_missed_sections() {
        let mut audio = Listener::default();
        let held = Some(lease(MealTask::Collect(ItemKind::Beans), 1.05));
        let heat = Some(lease(MealTask::Cook(ItemKind::Beans), 1.));
        let owner = (AgentId(3), 0);
        assert_eq!(audio.advance(owner, held, 0.), None);
        assert_eq!(audio.advance(owner, heat, 1.), Some(Kitchen::SimmerA));
        assert_eq!(audio.advance(owner, heat, 9.), Some(Kitchen::SimmerB));
        assert_eq!(audio.advance(owner, heat, 9.), None);
        assert_eq!(audio.advance(owner, None, 9.42), None);
        assert_eq!(audio.advance((owner.0, 1), held, 11.), None);
        assert_eq!(
            audio.advance((owner.0, 2), heat, 11.1),
            Some(Kitchen::SimmerC)
        );
    }
}
