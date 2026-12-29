//! A domestic cot opens into one private, reachable cell. The head stays
//! put. The user and the extended foot share a reservation on the clear side.
//! Guests and patients already have their own bed plans and access rules.
use super::{Cell, Circulation, DiningPlace, PropSlot, SIDES, ServiceFloor, WorkingSide};
use crate::{Point, PropRole, RoomKind, furnishing::domestic::DomesticRole};
use rustc_hash::FxHashSet;
use std::collections::BTreeMap;

impl ServiceFloor<'_> {
    fn room_to_open(&self, p: Point) -> bool {
        let level = self.floor.level;
        !self.landing(p)
            && !self
                .plan
                .dwellings
                .iter()
                .any(|u| u.entrance.level == level && u.entrance.point == p)
            && !SIDES.into_iter().any(|(x, y)| {
                let q = Point::new(p.x + x, p.y + y);
                self.landing(q)
                    || self.floor.cell(q) == Some(Cell::Door)
                    || self.floor.edge_between(p, q).is_some_and(|e| {
                        matches!(e.kind, crate::storeys::FloorEdgeKind::Door { .. })
                    })
            })
    }

    /// All four orientations of a cabinet use the same wall, lease and exit tests.
    fn clear_sides(
        &self,
        slot: PropSlot,
        room: RoomKind,
    ) -> impl Iterator<Item = WorkingSide> + '_ {
        [0, 1, 3, 2]
            .into_iter()
            .filter_map(move |turn| self.facing_side(slot.point, (slot.facing % 4 + turn) % 4))
            .filter(move |s| {
                self.floor.cell(s.approach) == Some(Cell::Room(room))
                    && self.room_to_open(s.approach)
            })
    }

    /// The household and the fixture registry must agree about the very
    /// same approach, including a daybed installed in a spare furniture bay.
    pub fn bed_places(&self, seed: u64, version: u32) -> Vec<WorkingSide> {
        self.fit_beds(seed, version, None)
    }

    pub(super) fn fit_beds(
        &self,
        seed: u64,
        version: u32,
        dining: Option<&[DiningPlace]>,
    ) -> Vec<WorkingSide> {
        let level = self.floor.level;
        if !self.plan.residential_floor(level) {
            return vec![];
        }
        let divided = self
            .plan
            .dwellings
            .iter()
            .any(|u| u.entrance.level == level);
        let mut homes = BTreeMap::<_, Vec<_>>::new();
        let mut choices = Vec::new();
        for &slot in &self.floor.props {
            if slot.role != PropRole::Cot
                || self.floor.cell(slot.point) != Some(Cell::Room(RoomKind::Rest))
            {
                continue;
            }
            // A detached upper room can belong to the house downstairs.
            // On a divided floor never fit the shared corridor.
            let owner = self.unit(slot.point);
            if owner.is_none() && divided {
                continue;
            }
            homes.entry(owner).or_default().push(slot.point);
            let mut sides: Vec<_> = self.clear_sides(slot, RoomKind::Rest).collect();
            // Prefer the signed contacts. A one-cell frame can be turned
            // around in its own bay when the front would cut off the exit.
            if let Some(f) = self
                .storeys
                .domestic_rooms(level)
                .iter()
                .flat_map(|r| &r.fixtures)
                .find(|f| f.role == DomesticRole::Bed && f.point == slot.point)
            {
                sides.sort_by_key(|s| !f.working.contains(&s.approach));
            }
            if !sides.is_empty() {
                choices.push(sides);
            }
        }
        if homes.is_empty() {
            return vec![];
        }
        let mut cells: Vec<_> = self.reached.iter().copied().collect();
        cells.sort_unstable();
        let mut circulation = Circulation::new(&cells, |a, b| {
            self.unit(a) == self.unit(b) && self.storeys.connected_on(self.floor, a, b)
        });
        for sides in &mut choices {
            sides.retain(|s| circulation.can_pause(s.approach));
        }
        choices.retain(|c| !c.is_empty());
        let mut beds = assign(choices, |p| circulation.reserve(p));
        for s in &beds {
            homes.remove(&self.unit(s.at.point));
        }
        if homes.is_empty() {
            return beds;
        }

        // Only a household with no usable bed can refit one spare bay.
        // Keep dining, work and lounge installations. A signed wardrobe
        // can share its footprint only if its own front stays accessible.
        let mut busy = self.assigned_surfaces(&self.lounges(seed, version));
        let mut ranked = Vec::new();
        let mut checked_meals = false;
        for (owner, heads) in homes {
            let mut bedroom = FxHashSet::default();
            for p in heads {
                if bedroom.contains(&p) {
                    continue;
                }
                let cells = self.room(p);
                if self
                    .floor
                    .props
                    .iter()
                    .filter(|f| cells.contains(&f.point))
                    .all(|f| {
                        matches!(
                            f.role,
                            PropRole::Cot
                                | PropRole::Lamp
                                | PropRole::Table
                                | PropRole::Shelf
                                | PropRole::Chair
                                | PropRole::PottedFicus
                        )
                    })
                {
                    bedroom.extend(cells);
                }
            }
            if bedroom.is_empty() {
                continue;
            }
            for room in [RoomKind::Rest, RoomKind::Living] {
                if room == RoomKind::Living && !checked_meals {
                    let planned;
                    let places = if let Some(places) = dining {
                        places
                    } else {
                        planned = self.meal_places(&self.appliances(), seed, version);
                        &planned
                    };
                    for place in places {
                        busy.extend([place.side.at.point, place.side.approach]);
                        busy.extend(place.table());
                    }
                    checked_meals = true;
                }
                ranked.clear();
                for &prop in &self.floor.props {
                    let p = prop.point;
                    let class = match prop.role {
                        PropRole::Shelf if room == RoomKind::Rest => 0,
                        PropRole::Chair => 1,
                        PropRole::Table => 2,
                        _ => continue,
                    };
                    if self.floor.cell(p) != Some(Cell::Room(room))
                        || self.unit(p) != owner
                        || room == RoomKind::Rest && !bedroom.contains(&p)
                        || busy.contains(&p)
                    {
                        continue;
                    }
                    let cabinet = if self.storeys.domestic_blocks_at(level, p) {
                        let rooms = self.storeys.domestic_rooms(level);
                        // The bedroom pass writes both newly fitted and
                        // reused shelves back to this floor. Match the
                        // final installation, irrespective of its origin.
                        let Some(bay) = rooms
                            .iter()
                            .filter_map(|r| r.bedroom.as_ref())
                            .flat_map(|r| &r.storage)
                            .find(|bay| bay.slot == prop && prop.role == PropRole::Shelf)
                        else {
                            continue;
                        };
                        if self
                            .facing_side(p, prop.facing)
                            .is_none_or(|s| s.approach != bay.stand)
                            || rooms
                                .iter()
                                .flat_map(|r| &r.fixtures)
                                .any(|f| f.footprint.contains(&p))
                        {
                            continue;
                        }
                        Some(bay.stand)
                    } else {
                        None
                    };
                    let class = if cabinet.is_some() { 3 } else { class };
                    for (turn, side) in self.clear_sides(prop, room).enumerate() {
                        // Storage and sleep are mutually exclusive uses of one bay.
                        // Keep an independent front if possible. A shared front
                        // still has to pass the same exit and reservation tests.
                        if !busy.contains(&side.approach) {
                            ranked.push((
                                (
                                    class,
                                    cabinet == Some(side.approach),
                                    circulation.degree(side.approach),
                                    turn,
                                    p,
                                ),
                                side,
                            ));
                        }
                    }
                }
                ranked.sort_unstable_by_key(|r| r.0);
                if let Some((_, side)) = ranked
                    .iter()
                    .find(|(_, side)| circulation.reserve(side.approach))
                {
                    beds.push(*side);
                    break;
                }
            }
        }
        beds.sort_unstable_by_key(|s| s.at.point);
        beds
    }
}

/// Match the approaches together. A bed with two options can yield to
/// a neighbor whose only usable side lies between them.
fn assign(
    mut choices: Vec<Vec<WorkingSide>>,
    reserve: impl FnMut(Point) -> bool,
) -> Vec<WorkingSide> {
    choices.sort_unstable_by_key(|sides| sides[0].at.point);
    super::reserve_approaches(&choices, |side| side.approach, reserve)
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storeys::StoreyPosition;

    #[test]
    fn a_second_cot_can_take_the_only_shared_side_in_either_order() {
        let side = |head: i32, foot: i32| WorkingSide {
            at: StoreyPosition {
                point: Point::new(head, 1),
                level: 3,
            },
            approach: Point::new(foot, 1),
            facing: if head < foot { 1 } else { 3 },
        };
        let a = vec![side(1, 2), side(1, 0)];
        let b = vec![side(3, 2)];
        for choices in [vec![a.clone(), b.clone()], vec![b, a]] {
            assert_eq!(assign(choices, |_| true), [side(1, 0), side(3, 2)]);
        }
    }
}
