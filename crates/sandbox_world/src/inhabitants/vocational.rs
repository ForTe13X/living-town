//! A repeatable adult ceramics class on the admitted teaching contacts.

use super::{Activity, Person, plan::Plan, pottery};
use crate::Sandbox;
use worldgen::regional::TrainingFixture;

#[derive(Clone, Copy, Debug)]
pub(super) enum Role {
    Instructor,
    Student,
}

impl Role {
    pub(super) const fn occupation(self) -> &'static str {
        match self {
            Self::Instructor => "Ceramics instructor",
            Self::Student => "Ceramics student",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Post {
    pub role: Role,
    pub station: TrainingFixture,
    pub reset: TrainingFixture,
    pub offset: u8,
}

const CLASS_CYCLE: u64 = 72;
const LESSON_TICKS: u64 = 52;

impl Post {
    pub(super) fn advance(
        self,
        world: &mut Sandbox,
        plan: &Plan,
        person: &mut Person,
        occupied: &super::OccupiedGrid,
        tick: u64,
    ) {
        let phase = (tick % CLASS_CYCLE + u64::from(self.offset)) % CLASS_CYCLE;
        let teaching = phase < LESSON_TICKS;
        let target = if teaching { self.station } else { self.reset };
        if person.point != target.contact {
            person.activity = Activity::Waiting;
            pottery::walk_to(world, plan, person, occupied, target.contact);
            if person.activity == Activity::Working {
                // While operating a threshold the participant is still en route.
                person.activity = Activity::Walking;
            }
            return;
        }
        person.facing = (target.facing + 2) % 4;
        person.activity = if teaching || matches!(self.role, Role::Student) {
            Activity::Working
        } else {
            Activity::Waiting
        };
        if phase == LESSON_TICKS - 1 {
            person.jobs = person.jobs.saturating_add(1);
        }
    }
}
