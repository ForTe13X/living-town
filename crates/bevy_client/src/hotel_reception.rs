//! The hotel guest side uses the ordinary interaction and the signed suite latch.
use crate::{Expedition, interact as interact_at};
use sandbox_world::{ActionResult, Sandbox, hotel_reception::CheckIn};
use worldgen::{Point, storeys::StoreyPosition};

fn counter_in_reach(world: &Sandbox) -> Option<Point> {
    let desk = world.hotel_reception()?;
    (world.player() == desk.visitor).then_some(desk.counter.point)
}

pub(super) fn interact(exp: &mut Expedition) -> Option<ActionResult> {
    let counter = counter_in_reach(&exp.world)?;
    Some(interact_at(exp, counter))
}

pub(super) fn locked_suite(world: &Sandbox) -> Option<StoreyPosition> {
    let suite = world.hotel_stay(world.active_building_plan()?.id)?.suite;
    (suite.level == world.player_level()
        && world.door_locked_at(suite)
        && world.hotel_key_opens(suite, world.player()))
    .then_some(suite)
}

pub(super) fn hint(world: &Sandbox) -> Option<String> {
    if counter_in_reach(world).is_some() {
        let hotel = world.active_building_plan()?.id;
        return Some(if let Some(stay) = world.hotel_stay(hotel) {
            let door = stay.suite.point;
            format!(
                "Room key for floor {}, door ({}, {})",
                stay.suite.level, door.x, door.y
            )
        } else {
            "E to check in".into()
        });
    }
    locked_suite(world).map(|_| "E to unlock your suite".into())
}

pub(super) fn status(outcome: CheckIn) -> &'static str {
    match outcome {
        CheckIn::Assigned(_) => "Checked in. Room key issued.",
        CheckIn::Existing(_) => "You already hold a room key.",
        CheckIn::ClerkAway => "The receptionist is away. Try again shortly.",
        CheckIn::NoVacancy => "No guest suites are available.",
    }
}
