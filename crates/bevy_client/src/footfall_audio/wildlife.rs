//! Use the animals already selected for rendering. Tracked habitat animals and
//! simulated agents have separate identities, even when a pooled mesh changes hands.
use super::{Cue, Expedition, SpatialInteractionCue, StoreyPosition};
use bevy::prelude::*;
use sandbox_world::fauna::{AnimalActivity, AnimalAgent, AnimalSpecies};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    ecology::{AnimalPose, Species},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wildlife {
    Brush,
    Wings,
    Hooves,
    Paddle,
    Mallard,
    Crow,
}

impl Wildlife {
    pub(super) const ALL: [Self; 6] = [
        Self::Brush,
        Self::Wings,
        Self::Hooves,
        Self::Paddle,
        Self::Mallard,
        Self::Crow,
    ];

    fn range(self) -> f32 {
        match self {
            Self::Brush => 10.,
            Self::Paddle => 12.,
            Self::Hooves | Self::Wings => 16.,
            Self::Crow | Self::Mallard => 24.,
        }
    }
}

/// Only the body carries the observation. Reused slots and water ripples are silent.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Silent,
    Track(AnimalPose),
    Agent(AnimalAgent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Id {
    Track(u64),
    Agent(u32),
}

impl Source {
    fn address(self) -> Option<(Id, Point)> {
        match self {
            Self::Track(p) => Some((Id::Track(p.id), p.at)),
            Self::Agent(a) => Some((Id::Agent(a.id), a.pos)),
            Self::Silent => None,
        }
    }

    fn contact(self, previous: Self, tick: u64, day: bool) -> Option<Wildlife> {
        use AnimalActivity::{Fleeing, Sleeping};
        use Wildlife::*;
        // Offset the calls by identity without advancing the simulation RNG.
        let calls = |id: u64| {
            let period = 17 + id % 11;
            day && tick % period == id.rotate_left(13) % period
        };
        match (self, previous) {
            (Self::Track(p), Self::Track(was)) if p.species == was.species && p.at == was.next => {
                if p.at != was.at {
                    // A hop or a swimming stroke just ended at this point.
                    return Some(match p.species {
                        Species::Mallard => Paddle,
                        Species::Hare | Species::Grouse => Brush,
                    });
                }
                (p.species == Species::Mallard && p.at == p.next && calls(p.id)).then_some(Mallard)
            }
            (Self::Agent(a), Self::Agent(was))
                if a.species == was.species && a.activity != Sleeping =>
            {
                let moved = a.pos != was.pos;
                match a.species {
                    AnimalSpecies::Crow if calls(a.id.into()) => Some(Crow),
                    AnimalSpecies::Mallard if calls(a.id.into()) => Some(Mallard),
                    AnimalSpecies::Deer if moved && a.activity == Fleeing => Some(Hooves),
                    AnimalSpecies::Grouse | AnimalSpecies::Turkey
                        if moved && a.activity == Fleeing && was.activity != Fleeing =>
                    {
                        Some(Wings)
                    }
                    AnimalSpecies::Hare | AnimalSpecies::Fox | AnimalSpecies::Raccoon if moved => {
                        Some(Brush)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Listener {
    seen: BTreeMap<Id, (u64, Source)>,
    clock: Option<(u64, u64)>,
    next: f64,
    alternate: [bool; Wildlife::ALL.len()],
}

impl Listener {
    pub(super) fn listen(
        &mut self,
        exp: &Expedition,
        now: f64,
        player: Vec3,
        animals: &Query<(&Source, &Transform)>,
    ) -> Option<SpatialInteractionCue> {
        let world = &exp.world;
        let stamp = (exp.view_restore_epoch, world.inhabitant_tick());
        if self.clock == Some(stamp) {
            return None;
        }
        if world.player_level() != 0 || world.is_indoors() {
            self.seen.clear();
            self.clock = Some(stamp);
            return None;
        }
        let day = !world.world_clock().is_night();
        let ear = StoreyPosition {
            point: world.player(),
            level: 0,
        };
        let (sound, at, mut pos) = self.observe(
            stamp,
            now,
            day,
            player,
            animals.iter().map(|(&source, t)| (source, t.translation)),
        )?;
        let loss = world.sound_barrier_db(
            StoreyPosition {
                point: at,
                level: 0,
            },
            ear,
        );
        if loss >= 46. {
            return None;
        }
        pos.y -= crate::assembly_view::terrain_y(world, exp.render_origin, player.x, player.z);
        let alternate = &mut self.alternate[sound as usize];
        let cue = Cue::Wildlife(sound, *alternate);
        *alternate = !*alternate;
        // Share a single foreground voice even at accelerated simulation rates.
        self.next = now + 0.60;
        Some(SpatialInteractionCue {
            cue,
            world_pos: pos,
            enclosure: None,
            transmission: 10f32.powf(-loss / 20.),
        })
    }

    fn observe(
        &mut self,
        stamp: (u64, u64),
        now: f64,
        day: bool,
        player: Vec3,
        animals: impl Iterator<Item = (Source, Vec3)>,
    ) -> Option<(Wildlife, Point, Vec3)> {
        let (epoch, tick) = stamp;
        let previous = self.clock.replace(stamp);
        if previous == Some(stamp) {
            return None;
        }
        if previous != tick.checked_sub(1).map(|last| (epoch, last)) {
            self.seen.clear();
            self.next = 0.;
            self.alternate.fill(false);
        }
        let mut best = None;
        for (source, pos) in animals {
            let Some((id, at)) = source.address() else {
                continue;
            };
            let d = pos.xz().distance_squared(player.xz());
            if !d.is_finite() || d > 24. * 24. {
                continue;
            }
            let Some((_, old)) = self.seen.insert(id, (tick, source)) else {
                continue;
            };
            if now < self.next {
                continue;
            }
            let Some(sound) = source.contact(old, tick, day) else {
                continue;
            };
            let range = sound.range();
            if d > range * range {
                continue;
            }
            // Projected audibility, independent of ECS iteration and pool slot order.
            let key = ((d / (range * range)).to_bits(), id);
            if best.as_ref().is_none_or(|&(rank, _)| key < rank) {
                best = Some((key, (sound, at, pos)));
            }
        }
        self.seen.retain(|_, (last, _)| *last == tick);
        best.map(|(_, contact)| contact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hop(id: u64, x: i32) -> (Source, Vec3) {
        (
            Source::Track(AnimalPose {
                id,
                species: Species::Hare,
                at: Point::new(x, 0),
                next: Point::new(x + 1, 0),
                facing: 1,
                phase: 0,
                step_ticks: 1,
            }),
            Vec3::X * x as f32,
        )
    }

    #[test]
    fn nearest_landing_survives_reordering_without_replaying_on_load() {
        let mut ears = Listener::default();
        let mut listen = |epoch, tick, animals: [(Source, Vec3); 2]| {
            ears.observe(
                (epoch, tick),
                tick as f64,
                true,
                Vec3::ZERO,
                animals.into_iter(),
            )
        };
        assert_eq!(listen(1, 5, [hop(9, -6), hop(2, 0)]), None);
        assert_eq!(
            listen(1, 6, [hop(2, 1), hop(9, -5)]),
            Some((Wildlife::Brush, Point::new(1, 0), Vec3::X))
        );
        assert_eq!(listen(1, 6, [hop(9, -5), hop(2, 1)]), None);
        assert_eq!(listen(2, 7, [hop(9, -4), hop(2, 2)]), None);
        assert_eq!(listen(2, 9, [hop(2, 3), hop(9, -3)]), None);
        assert_eq!(listen(2, 10, [hop(2, 3), hop(9, -3)]), None);
        // Recycling a pool slot, leaving earshot or omitting an animal for a
        // tick cannot produce a landing the player never saw.
        assert_eq!(listen(2, 11, [hop(4, 4), hop(5, 20)]), None);
        assert_eq!(listen(2, 12, [hop(2, 4), hop(5, 21)]), None);
    }

    #[test]
    fn behavior_selects_the_contact_and_every_performance_reaches_the_mixer() {
        use AnimalActivity::{Fleeing, Idle, Sleeping};
        let agent = |species, activity, x| {
            Source::Agent(AnimalAgent {
                id: 8,
                species,
                activity,
                pos: Point::new(x, 0),
                home_anchor: Point::new(0, 0),
                needs: Default::default(),
                target: None,
                facing: 0,
            })
        };
        for (species, sound) in [
            (AnimalSpecies::Grouse, Wildlife::Wings),
            (AnimalSpecies::Deer, Wildlife::Hooves),
        ] {
            let idle = agent(species, Idle, 6);
            assert_eq!(agent(species, Fleeing, 6).contact(idle, 12, true), None);
            assert_eq!(
                agent(species, Fleeing, 7).contact(idle, 12, true),
                Some(sound)
            );
        }
        let crow = agent(AnimalSpecies::Crow, Idle, 0);
        let sleeping = agent(AnimalSpecies::Crow, Sleeping, 0);
        let mut calls = 0;
        for t in 0..64 {
            assert_eq!(crow.contact(crow, t, false), None);
            assert_eq!(sleeping.contact(crow, t, true), None);
            calls += usize::from(crow.contact(crow, t, true) == Some(Wildlife::Crow));
        }
        assert!((2..=4).contains(&calls));
        for sound in Wildlife::ALL {
            let takes = [false, true].map(|other| Cue::Wildlife(sound, other).samples());
            assert_ne!(takes[0], takes[1]);
            for take in takes {
                assert!(take.iter().any(|x| x.unsigned_abs() > 1500));
                assert_eq!(take[0], 0);
                assert!(take.last().is_some_and(|x| x.unsigned_abs() < 8));
            }
        }
    }
}
