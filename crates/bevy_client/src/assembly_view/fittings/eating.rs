//! Move the same spoon between the food pad and the seated diner.
//! Points are relative to the actor's standing cell. Only the last step
//! moves the geometry into the table's (possibly different) parent.
use super::{contact::BodyContact, models::PadKind, *};
use sandbox_world::{
    Sandbox,
    agents::AgentId,
    routines::{FixtureUse, MealTask, atomic::AtomicKind},
    stock::ItemKind,
};

pub(super) fn serving(activity: AtomicKind) -> Option<ItemKind> {
    match activity {
        AtomicKind::Kitchen(MealTask::Eat(item)) => Some(item),
        AtomicKind::EatMeal | AtomicKind::LunchBreak => Some(ItemKind::PreparedBreakfast),
        _ => None,
    }
}

fn ease(value: f32) -> f32 {
    let x = value.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

struct Bite {
    jaw: f32,
    lift: f32,
    reach: f32,
    remaining: f32,
    loaded: bool,
}

impl Bite {
    fn at(time: f32, duration: f32) -> Self {
        // Get seated, then serve between one and five mouthfuls. A clock
        // jump, pause or reload evaluates the same point on the same arc.
        let edge = dining::SeatTransfer::meal_edge(duration);
        let transfer = (time.min(duration - time) / edge.max(f32::EPSILON)).clamp(0., 1.);
        let working = (duration - edge * 2.).max(f32::EPSILON);
        let count = (working / 1.44).round().clamp(1., 5.);
        let course = ((time - edge) / working).clamp(0., 1.) * count;
        let finished = (course - 0.22).ceil().clamp(0., count);
        let phase = course.fract();
        Self {
            jaw: 0.49 * ease((phase - 0.36) / 0.11) * ease((0.62 - phase) / 0.075),
            lift: ease((phase - 0.18) / 0.29) * ease((0.94 - phase) / 0.32),
            // Let go of the chair and settle before taking the spoon.
            reach: ease(
                (transfer - dining::SeatTransfer::SLIDE) / (1. - dining::SeatTransfer::SLIDE),
            ),
            remaining: (count - finished) / count,
            loaded: (0.22..0.56).contains(&phase),
        }
    }

    fn during(user: FixtureUse) -> Self {
        Self::at(
            live::elapsed(user),
            f32::from(user.total_ticks) * sandbox_world::WORLD_TICK.as_secs_f32(),
        )
    }
}

pub(super) fn loaded(user: FixtureUse) -> bool {
    Bite::during(user).loaded
}

pub(super) fn portion(user: FixtureUse) -> f32 {
    Bite::during(user).remaining
}

#[derive(Clone, Copy)]
pub(crate) struct Eating {
    pub hands: [Vec3; 2],
    pub lift: f32,
    pub jaw: f32,
    pub reach: f32,
    pub elapsed: f32,
    pub bowl: Vec3,
    food: Vec3,
    spoon: Frame,
    loaded: bool,
}

impl Eating {
    pub(crate) fn settled(self) -> bool {
        self.reach >= 1.
    }

    fn at(seat: BodyContact, scale: f32, bite: Bite, elapsed: f32) -> Option<Self> {
        let food = seat.food?;
        let front = Quat::from_rotation_y(seat.yaw);
        let hip = seat.horizontal().with_y(seat.hips_y());
        let reach = bite.reach;
        let lift = bite.lift;
        let rim = food + front * Vec3::new(0.095, 0.018, -0.058);
        let mouth = hip + front * (crate::explorer_figure::bite_offset() * scale);
        let start = food + front * Vec3::new(-0.017, 0.014, -0.014);
        let arc = 4. * lift * (1. - lift);
        let bowl = start.lerp(mouth, lift) + front * Vec3::new(-0.036, 0.010, 0.079) * arc;
        // Turn the handle out to the right, clearing the near rim on
        // pickup and the diner's chin at the top of the arc.
        let rot = front
            * Quat::from_rotation_y(-2.07 + 1.25 * lift)
            * Quat::from_rotation_x(-0.31 + 0.63 * lift);
        let mut spoon = Fitted {
            frame: Frame { origin: bowl, rot },
            scale: Vec3::ONE,
            model: library().pieces[&Model::Spoon].clone(),
        };
        spoon.frame.origin -= rot * spoon.support(PadKind::Bite)?.center();
        let grip = spoon.on_pad(spoon.support(PadKind::Grip)?).origin;
        Some(Self {
            hands: [rim, grip],
            jaw: bite.jaw,
            reach,
            lift,
            elapsed,
            food,
            bowl,
            spoon: spoon.frame,
            loaded: bite.loaded,
        })
    }

    pub(super) fn emit(
        self,
        batch: &mut Batch,
        local_food: Vec3,
        finishes: &Finishes,
        item: ItemKind,
    ) {
        if self.reach < 0.8 {
            return;
        }
        let mut frame = self.spoon;
        frame.origin += local_food - self.food;
        let spoon = Fitted {
            frame,
            scale: Vec3::ONE,
            model: library().pieces[&Model::Spoon].clone(),
        };
        spoon.emit(batch, finishes);
        if self.loaded {
            cook::morsel(batch, self.bowl + (local_food - self.food), frame.rot, item);
        }
    }
}

pub(crate) fn eating_for(world: &Sandbox, id: AgentId) -> Option<Eating> {
    let user = world.agent_fixture_use(id)?;
    serving(user.activity)?;
    let seat = contact::body_contact_for(world, id)?;
    let scale = live::operator_scale(world, id)?;
    Eating::at(seat, scale, Bite::during(user), live::elapsed(user))
}

#[cfg(test)]
impl Eating {
    /// The same installed contacts the game uses, including a separate table,
    /// a single-cell counter and a cushion with removable tableware.
    pub(crate) fn places() -> Vec<BodyContact> {
        use super::contact::Site;
        use worldgen::Point;
        let seat = Point::new(-243111, 371966);
        let site = Site::Grid(seat);
        let mut seats = vec![];
        let sides =
            [(0, 1), (1, 0), (0, -1), (-1, 0)].map(|(x, z)| Point::new(seat.x + x, seat.y + z));
        for aisle in sides {
            seats.push(dining::Lounge::at(seat, aisle).contact(site, 4).unwrap());
            for table in sides.into_iter().chain([seat]).filter(|&p| p != aisle) {
                seats.push(dining::contact(seat, aisle, table, site, 4).unwrap());
            }
        }
        seats
    }

    pub(crate) fn sample(seat: BodyContact, scale: f32, lift: f32) -> Self {
        Self::at(
            seat,
            scale,
            Bite {
                lift,
                jaw: 0.,
                reach: 1.,
                loaded: true,
                remaining: 1.,
            },
            0.,
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_bite_clears_the_plate_even_when_a_frame_skips_scooping() {
        for duration in [1.75, 5.333, 10., 24.] {
            let at = |step: u32| Bite::at(step as f32 * duration / 1200., duration);
            assert_eq!(at(0).remaining, 1.);
            assert_eq!(at(0).reach, 0.);
            let mut bites = 0;
            for i in 1..=1200 {
                let (prev, now) = (at(i - 1), at(i));
                assert!(now.remaining <= prev.remaining);
                assert!((0.0..=1.0).contains(&now.lift));
                if !prev.loaded && now.loaded {
                    bites += 1;
                    assert_eq!(now.reach, 1.);
                    assert!(now.lift < 0.08);
                }
                if prev.loaded && !now.loaded {
                    assert_eq!(now.lift, 1.);
                    assert!(now.jaw > 0.3);
                }
            }
            assert!((1..=5).contains(&bites));
            assert_eq!(at(1200).remaining, 0.);
            assert_eq!(at(1200).jaw, 0.);
            assert!(at(1200).reach < 0.001);
            let jump = Bite::at(duration * 0.8, duration);
            assert_eq!(jump.remaining, at(960).remaining);
        }
    }

    #[test]
    fn food_and_fingers_move_with_the_authored_pads_in_every_orientation() {
        for seat in Eating::places() {
            let food = seat.food.unwrap();
            for i in 0..=32 {
                let meal = Eating::sample(seat, 1., i as f32 / 32.);
                let spoon = Fitted {
                    frame: meal.spoon,
                    scale: Vec3::ONE,
                    model: library().pieces[&Model::Spoon].clone(),
                };
                for (kind, target) in [(PadKind::Bite, meal.bowl), (PadKind::Grip, meal.hands[1])] {
                    let pad = spoon.on_pad(spoon.support(kind).unwrap());
                    assert!(pad.origin.distance(target) < 0.0001);
                }
                assert!(meal.bowl.y > food.y);
                assert!(meal.hands[1].y > meal.hands[0].y);
                if i == 0 {
                    assert!(meal.bowl.distance(food) < 0.03);
                }
            }
        }
    }
}
