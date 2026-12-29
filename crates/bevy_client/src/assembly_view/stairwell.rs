//! A stair crosses the slab of its upper landing. The simulation commits
//! the move at departure. Keep that slab and the stairs through it in the
//! view until the body finishes moving, including on the way down.
use crate::Expedition;
use sandbox_world::Sandbox;
use worldgen::{
    BuildingKind, Point,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

fn connects(plan: &BuildingStoreys, flight: &StairFlight) -> bool {
    let (low, high) = (flight.lower, flight.upper);
    let (Some(a), Some(b)) = (plan.floor(low.level), plan.floor(high.level)) else {
        return false;
    };
    low.level.checked_add(1) == Some(high.level)
        && a.cell(low.point).is_some_and(FloorCellKind::walkable)
        && b.cell(high.point).is_some_and(FloorCellKind::walkable)
        && flight
            .treads
            .iter()
            .all(|&p| b.cell(p) == Some(FloorCellKind::Opening))
}

pub(super) fn enclosed(world: &Sandbox, plan: &BuildingStoreys, flight: &StairFlight) -> bool {
    let Some(building) = world.active_building_plan() else {
        return false;
    };
    if building.kind == BuildingKind::Apartment
        && i8::try_from(building.storeys) == Ok(flight.upper.level)
    {
        return false; // Open maintenance deck
    }
    if let Some(access) = world.active_shop_access()
        && [flight.lower, flight.upper]
            .into_iter()
            .any(|p| access.is_exterior_stair_cell(p.point, p.level))
    {
        return false;
    }
    connects(plan, flight)
}

/// Finish the step before anyone chooses a level. The last sample
/// is already on the destination floor for the actor, camera, lights
/// and cutaway, including a frame that ran longer than the flight.
pub(crate) fn advance(exp: &mut Expedition, dt: f32) -> Option<bevy::prelude::Vec3> {
    let motion = exp.stair_motion.as_mut()?;
    let end = if motion.frame_at_half { 0.5 } else { 1. };
    motion.progress = (motion.progress + dt / motion.seconds()).min(end);
    let point = motion.position();
    if motion.progress >= 1. {
        exp.stair_motion = None;
    }
    Some(point)
}

pub(crate) fn crossing(exp: &Expedition) -> Option<StairFlight> {
    let motion = exp.stair_motion.as_ref()?;
    if !exp.is_archviz()
        || exp.force_exterior
        || motion.town_flight.is_some()
        || motion.subway_flight
    {
        return None;
    }
    let w = &exp.world;
    let plan = w.active_storeys()?;
    let destination = StoreyPosition {
        point: w.player(),
        level: w.player_level(),
    };
    let start = crate::render_cell(Point::new(0, 0), motion.start);
    plan.stairs.iter().copied().find(|s| {
        let (from, to) = if motion.start.y < motion.end.y {
            (s.lower, s.upper)
        } else {
            (s.upper, s.lower)
        };
        to == destination && from.point == start && enclosed(w, plan, s)
    })
}

pub(super) fn level(exp: &Expedition) -> i8 {
    crossing(exp).map_or_else(|| exp.world.player_level(), |s| s.upper.level)
}

/// Visible ceiling and floor finishes share the same signed apertures.
/// An opening in the floor below the observer is not a hole in the roof.
#[derive(Clone, Copy)]
pub(super) struct Deck<'a> {
    pub floor: &'a FloorPlan,
    pub above: Option<&'a FloorPlan>,
    pub below_view: bool,
}

impl Deck<'_> {
    pub fn ceiling(&self, p: Point) -> bool {
        !self
            .above
            .is_some_and(|upper| upper.cell(p) == Some(FloorCellKind::Opening))
    }
}

/// Draw the return walls one level beyond each visible flight. The same
/// section determines lamp supports and which landings to illuminate.
pub(super) fn decks<'a>(
    world: &'a Sandbox,
    active: &'a FloorPlan,
    outdoors: impl Fn(Point, i8) -> bool,
) -> impl Iterator<Item = Deck<'a>> {
    let mut lower = None;
    let mut upper = None;
    if let Some(plan) = world.active_storeys() {
        for s in &plan.stairs {
            if (s.lower.level != active.level && s.upper.level != active.level)
                || outdoors(s.lower.point, s.lower.level)
                || outdoors(s.upper.point, s.upper.level)
                || !enclosed(world, plan, s)
            {
                continue;
            }
            if s.upper.level == active.level {
                lower = plan.floor(s.lower.level);
            } else {
                upper = plan.floor(s.upper.level);
            }
        }
    }
    [
        lower.map(|floor| Deck {
            floor,
            above: Some(active),
            below_view: true,
        }),
        Some(Deck {
            floor: active,
            above: upper,
            below_view: false,
        }),
        upper.map(|floor| Deck {
            floor,
            above: None,
            below_view: false,
        }),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests;
