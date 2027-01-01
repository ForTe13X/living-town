//! A stair crosses the slab of its upper landing. The simulation commits
//! the move at departure. Keep that slab and the stairs through it in the
//! view until the body finishes moving, including on the way down.
use crate::Expedition;
use bevy::prelude::{Vec3, Vec3Swizzles};
use sandbox_world::Sandbox;
use worldgen::{
    BuildingKind, Point,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};
mod flight;
mod rail;
pub(crate) use flight::{Flight, Layout, TreadPose};
pub(super) use flight::{PER_TILE, tread_height};
pub(crate) use rail::Contact;
pub(super) use rail::{Lane, Rail, Stringer, TOP, WIDTH};

impl crate::StairMotion {
    pub(crate) fn handrail(&self, yaw: f32, free: [bool; 2]) -> Option<Contact> {
        if self.progress <= 0. {
            return None;
        }
        self.flight
            .as_ref()?
            .contact(self.progress, self.end.y > self.start.y, yaw, free)
    }
}

/// Resolve the same installed flight as the world action. Lifts, portals
/// and stations with their own travel animation have no tread path here.
pub(crate) fn installed(world: &Sandbox, from: StoreyPosition, rise: f32) -> Option<Flight> {
    let to = StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    };
    if from.point == to.point {
        return super::non_grid::town_flight(world, from.level, to.level);
    }
    let plan = world.active_storeys()?;
    let stair = plan
        .stairs
        .iter()
        .find(|s| (s.lower == from && s.upper == to) || (s.lower == to && s.upper == from))?;
    let kind = world.active_building_kind()?;
    let lane = if kind == BuildingKind::Motel {
        Lane::for_motel(world, stair).unwrap_or_else(Lane::standard)
    } else {
        Lane::standard()
    };
    Some(Flight::straight(*stair, kind, rise, lane))
}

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

/// Finish the approach to the landing before starting a flight. A
/// committed stair action can still have a full walking step in view.
/// Return the actor in the current render frame, including on arrival.
pub(crate) fn advance(
    exp: &mut Expedition,
    mut dt: f32,
    approach: Option<(Vec3, f32)>,
) -> Option<Vec3> {
    let origin = crate::ground(exp.render_origin);
    let motion = exp.stair_motion.as_mut()?;
    if motion.progress == 0.
        && let Some((previous, speed)) = approach
    {
        let start = motion.start - origin;
        let delta = start - previous;
        let distance = delta.xz().length();
        // The same discontinuity bounds as ordinary travel. Restoring
        // a save or switching storeys cannot become a running start.
        if distance <= 3.5 && delta.y.abs() <= 1.8 {
            let seconds = distance / speed.max(0.35);
            if seconds > dt {
                return Some(previous.lerp(start, dt / seconds));
            }
            dt -= seconds;
        }
    }
    let end = if motion.frame_at_half { 0.5 } else { 1. };
    motion.progress = (motion.progress + dt / motion.seconds()).min(end);
    let point = motion.relative_to(origin);
    if motion.progress >= 1. {
        exp.stair_motion = None;
    }
    Some(point)
}

pub(crate) fn crossing(exp: &Expedition) -> Option<StairFlight> {
    let motion = exp.stair_motion.as_ref()?;
    if !exp.is_archviz() || exp.force_exterior {
        return None;
    }
    let Layout::Straight(stair, _) = motion.flight.as_ref()?.layout else {
        return None;
    };
    let w = &exp.world;
    enclosed(w, w.active_storeys()?, &stair).then_some(stair)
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
