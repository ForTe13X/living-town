//! A town fitting has a fixed use point beside its solid. A person may
//! also reach it across one open edge. In a tight room, reserve a place
//! on that edge instead of blocking circulation at the usual control.
use super::{Circulation, HOUSEHOLD_CAPACITY, HomeFloor, Place, Point, StoreyPosition};
use crate::housing::private_floor;
use std::collections::BTreeMap;
use worldgen::regional::NonGridInteriorFixtures;

type Sides = BTreeMap<StoreyPosition, Point>;

/// This is the same survey used for the lease. A rotated floor can sit
/// above a different tenant, so each level has its own set of controls.
pub(crate) fn town_bed_sides(fx: &NonGridInteriorFixtures) -> Sides {
    let mut sides = Sides::new();
    for level in 0..fx.storey_count as i8 {
        if private_floor(fx, level) && fx.beds.iter().any(|a| a.level == level) {
            survey(None, fx, level, &mut sides);
        }
    }
    sides
}

impl HomeFloor {
    pub(in crate::housing) fn town(
        b: &worldgen::regional::NonGridBuilding,
        fx: &NonGridInteriorFixtures,
        level: i8,
    ) -> Self {
        survey(Some(b), fx, level, &mut Sides::new())
    }
}

fn survey(
    building: Option<&worldgen::regional::NonGridBuilding>,
    fx: &NonGridInteriorFixtures,
    level: i8,
    sides: &mut Sides,
) -> HomeFloor {
    let mut all = fx.reachable_tiles(level).collect::<Vec<_>>();
    all.sort_unstable();
    let mut home = HomeFloor::from_points(
        level,
        all.iter()
            .copied()
            .filter(|&p| p != fx.stair_tile && p != fx.entry && p != fx.door)
            .collect(),
    );
    let Some(floor) = fx.floor(level) else {
        return home;
    };
    let step = |a, b| fx.allows_step(level, a, b);
    let opening = |p| {
        floor
            .openings
            .iter()
            .any(|o| p == o.inside || p == o.outside)
    };
    let heads: Vec<_> = fx
        .beds
        .iter()
        .filter(|a| a.level == level)
        .map(|a| a.point)
        .collect();

    // The private positions determine the dwelling's stable address and
    // spawn slots. Also check the entire floor including the landing. Two
    // open rooms do not help if neither still connects to the staircase.
    let points = home.points.clone();
    let mut rooms = Circulation::new(&points, step);
    let mut whole = Circulation::new(&all, step);
    let options = home.pause_options(&mut rooms, |p| {
        if opening(p) || crate::cardinal_neighbors(fx.landing(level), p) {
            return None;
        }
        if heads.contains(&p) {
            Some(Place::Control)
        } else {
            floor.fitting_at(p).is_none().then_some(Place::Other)
        }
    });
    let mut reserve = |p| rooms.can_pause(p) && whole.reserve(p) && rooms.reserve(p);
    let mut rest = Vec::with_capacity(HOUSEHOLD_CAPACITY);
    let mut take = |p| {
        if rest.len() == HOUSEHOLD_CAPACITY || !reserve(p) {
            return false;
        }
        rest.push(p);
        true
    };
    let mut spare = Vec::new();
    let mut controls = Vec::new();
    for (priority, _, point) in options {
        if priority == Place::Control {
            controls.push(point);
        } else {
            spare.push(point);
        }
    }
    // A through route may be the conventional bedside. Keep the head
    // available from a legal side without ever reserving that route.
    for head in heads {
        if !controls.contains(&head) && !opening(head) && points.binary_search(&head).is_ok() {
            controls.push(head);
        }
    }
    let mut alternate = Vec::new();
    for (point, working) in crate::ai::positions::assign(controls, &spare, step, |p| {
        !crate::cardinal_neighbors(fx.landing(level), p) && take(p)
    }) {
        if point != working {
            alternate.push(working);
            sides.insert(StoreyPosition { level, point }, working);
        }
    }
    if let Some(b) = building {
        spare.retain(|q| !alternate.contains(q));
        home.fit_places(
            rest,
            &spare,
            |p, q| step(p, q) && super::spans::room_for_spread(b, floor, p, q),
            |held| rooms.can_hold(held) && whole.can_hold(held),
        );
    }
    home
}

#[cfg(test)]
mod tests;
