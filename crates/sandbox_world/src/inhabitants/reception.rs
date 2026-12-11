use super::{
    Activity, Person,
    paths::Paths,
    plan::{Duties, Plan, offset},
};
use crate::{Sandbox, WorldSource};
use worldgen::{
    BuildingPlan, Point,
    furnishing::{InteriorUse, lodging::reception},
    regional::HOTEL_CHECK_IN_REGION_GENERATOR_VERSION,
    storeys::{FloorCellKind, FloorPlan},
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Post {
    pub staff: Point,
    pub facing: u8,
    rest: Point,
}

const SHIFT_CYCLE: u64 = 128;
const ON_DUTY_TICKS: u64 = 96;

fn on_duty(id: u64, tick: u64) -> bool {
    (tick % SHIFT_CYCLE + id % 16) % SHIFT_CYCLE < ON_DUTY_TICKS
}

pub(super) fn assign(world: &Sandbox, building: &BuildingPlan, floor: &FloorPlan, plan: &mut Plan) {
    if world.generation_version() < HOTEL_CHECK_IN_REGION_GENERATOR_VERSION
        || plan.key.level != 0
        || plan.key.home.is_some()
    {
        return;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let Some(desk) = reception(region, building) else {
        return;
    };
    if !plan.cells.contains(&desk.staff) || !plan.cells.contains(&desk.visitor) {
        return;
    }
    let facing = desk.counter.facing;
    let neighbors = |from, sides: [u8; 3]| {
        sides
            .into_iter()
            .map(move |side| offset(from, side))
            .filter(move |&p| {
                matches!(floor.cell(p), Some(FloorCellKind::Room(_)))
                    && floor.cell(p) == floor.cell(from)
                    && floor.edge_between(from, p).is_none()
            })
    };
    let mut starts = plan.starts.clone();
    let Some(rest) = neighbors(desk.staff, [facing + 2, facing + 1, facing + 3])
        .find(|p| plan.cells.contains(p) && !starts.contains(p))
    else {
        return;
    };
    let reserved = [desk.visitor, desk.staff, rest];
    // Keep each existing actor's identity and program. Only starts that would
    // occupy the check-in lane or the staff stance need another floor square.
    for (slot, original) in plan.starts.iter().copied().enumerate() {
        if !reserved.contains(&original) {
            continue;
        }
        if plan.posts[slot].lodging.is_some() {
            return;
        }
        let outward = if original == desk.visitor {
            facing
        } else {
            facing + 2
        };
        let Some(start) = neighbors(original, [outward, outward + 1, outward + 3])
            .find(|p| plan.cells.contains(p) && !starts.contains(p) && !reserved.contains(p))
        else {
            return;
        };
        starts[slot] = start;
    }
    if plan.staff_count == plan.posts.len() {
        plan.staff_count += 1;
    }
    plan.starts = starts;
    plan.starts.push(rest);
    plan.posts.push(Duties {
        reception: Some(Post {
            staff: desk.staff,
            facing,
            rest,
        }),
        use_: InteriorUse::Reception,
        ..Default::default()
    });
    plan.stations
        .retain(|s| s.fixture != desk.counter.point && !reserved.contains(&s.stand));
}

impl Post {
    pub(super) fn advance(
        self,
        world: &Sandbox,
        plan: &Plan,
        id: u64,
        tick: u64,
        person: &mut Person,
        occupied: &super::OccupiedGrid,
    ) {
        if person.hold > 0 {
            person.hold -= 1;
            if person.activity == Activity::Eating {
                return;
            }
        }
        let working = on_duty(id, tick);
        let target = if working { self.staff } else { self.rest };
        if person.point == target {
            person.activity = if working {
                Activity::Working
            } else {
                Activity::Resting
            };
            person.facing = self.facing;
        } else if let Some((_, first)) =
            Paths::from(world, plan, person.point, occupied).get(target)
        {
            person.point = offset(person.point, first);
            person.facing = first;
            person.activity = Activity::Walking;
        } else {
            person.activity = Activity::Waiting;
        }
    }

    pub(super) fn valid(self, person: &Person, id: u64, tick: u64) -> bool {
        match person.activity {
            Activity::Working => {
                person.point == self.staff && person.facing == self.facing && on_duty(id, tick)
            }
            Activity::Resting => person.point == self.rest && !on_duty(id, tick),
            Activity::Walking | Activity::Waiting | Activity::Eating => true,
            Activity::Browsing => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::HOTEL_LIGHTING_REGION_GENERATOR_VERSION;
    use worldgen::storeys::StoreyPosition;

    const MIXED: (Point, Point, Point) = (
        Point::new(63728, -214184),
        Point::new(63716, -214170),
        Point::new(63714, -214170),
    );
    const DINING: (Point, Point, Point) = (
        Point::new(-3614, -261056),
        Point::new(-3610, -261057),
        Point::new(-3608, -261057),
    );

    fn worker(world: &Sandbox) -> super::super::Resident {
        world
            .inhabitants()
            .into_iter()
            .find(|p| p.occupation == "Hotel receptionist")
            .expect("fitted grade receptionist")
    }

    #[test]
    fn hotel_receptionist_walks_returns_and_resumes_cold_at_both_desks() {
        let generated =
            Sandbox::new_region_at_version(42, HOTEL_CHECK_IN_REGION_GENERATOR_VERSION, MIXED.1)
                .unwrap();
        for (building, visitor, staff) in [MIXED, DINING] {
            let mut world = Sandbox::from_shared_source(generated.generator.clone());
            assert!(world.restore_position(StoreyPosition {
                point: visitor,
                level: 0
            }));
            assert_eq!(world.hotel_clerk(building, staff), None);
            world.advance_inhabitants();
            let assigned = worker(&world);
            assert_eq!(assigned.at.level, 0);
            assert_eq!(world.hotel_clerk(building, staff), None);
            for _ in 0..12 {
                world.advance_inhabitants();
                if world.hotel_clerk(building, staff) == Some(assigned.id) {
                    break;
                }
            }
            assert_eq!(
                world.hotel_clerk(building, staff),
                Some(assigned.id),
                "{building:?} clerk could not reach the desk: {:?}",
                world.inhabitants()
            );
            assert_eq!(worker(&world).at.point, staff);
            assert_eq!(world.hotel_clerk(building, visitor), None);
            assert_eq!(world.hotel_clerk(visitor, staff), None);

            let save = world.to_json().unwrap();
            let mut cold = Sandbox::from_json(&save).unwrap();
            assert_eq!(cold.hotel_clerk(building, staff), Some(assigned.id));
            let mut left_desk = false;
            let mut returned = false;
            for _ in 0..SHIFT_CYCLE + 2 {
                world.advance_inhabitants();
                cold.advance_inhabitants();
                let actual = worker(&world);
                assert_eq!(actual, worker(&cold));
                assert_eq!(
                    world.hotel_clerk(building, staff),
                    cold.hotel_clerk(building, staff)
                );
                if !on_duty(assigned.id, world.inhabitant_tick()) {
                    assert_eq!(world.hotel_clerk(building, staff), None);
                    left_desk |= actual.at.point != staff && actual.activity == Activity::Resting;
                } else if left_desk && world.hotel_clerk(building, staff) == Some(assigned.id) {
                    returned = true;
                }
            }
            assert!(left_desk && returned);
            assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
        }
    }

    #[test]
    fn hotel_receptionist_adds_one_slot_and_preserves_archived_actor_ids() {
        for (building, visitor, staff) in [MIXED, DINING] {
            let mut archive = Sandbox::new_region_at_version(
                42,
                HOTEL_LIGHTING_REGION_GENERATOR_VERSION,
                visitor,
            )
            .unwrap();
            archive.advance_inhabitants();
            assert_eq!(archive.hotel_clerk(building, staff), None);
            let mut new = Sandbox::new_region_at_version(
                42,
                HOTEL_CHECK_IN_REGION_GENERATOR_VERSION,
                visitor,
            )
            .unwrap();
            new.advance_inhabitants();
            let mut people = new.inhabitants();
            assert_eq!(people.pop().unwrap().id, worker(&new).id);
            assert_eq!(
                people.iter().map(|p| p.id).collect::<Vec<_>>(),
                archive
                    .inhabitants()
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>(),
            );
            let save = archive.to_json().unwrap();
            assert_eq!(Sandbox::from_json(&save).unwrap().to_json().unwrap(), save);
        }
    }
}
