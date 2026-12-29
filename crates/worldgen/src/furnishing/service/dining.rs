//! Resolve meal places from installed furniture. A grouped table is
//! addressed through its chairs. An unassigned table in a home can
//! carry a compact place with its own stool inside the existing footprint.
use super::{ServiceFloor, WorkingSide};
use crate::{
    FixtureKind, FixtureSlot, Point, PropRole, PropSlot, RoomKind,
    furnishing::activity::{ActivityRole, activity_groups},
    storeys::FloorCellKind as Cell,
};

/// The support for a meal is distinct from the seat that a diner claims.
/// A lap tray belongs to that use of the chair and has no fixed table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiningSurface {
    /// Already part of the room's dining group.
    Group(Point),
    /// A loose chair facing this table.
    Table(Point),
    /// Stool and tabletop occupy one footprint.
    Compact,
    LapTray,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiningPlace {
    pub side: WorkingSide,
    pub room: RoomKind,
    pub surface: DiningSurface,
}

impl DiningPlace {
    pub fn table(self) -> Option<Point> {
        match self.surface {
            DiningSurface::Group(p) | DiningSurface::Table(p) => Some(p),
            DiningSurface::Compact => Some(self.side.at.point),
            DiningSurface::LapTray => None,
        }
    }

    pub fn compact(self) -> bool {
        self.surface == DiningSurface::Compact
    }

    pub(super) fn slot(self) -> FixtureSlot {
        FixtureSlot {
            kind: if self.surface == DiningSurface::LapTray {
                FixtureKind::TraySeat
            } else {
                FixtureKind::DiningTable
            },
            point: self.side.at.point,
            room: self.room,
            facing: self.side.facing,
        }
    }
}

impl ServiceFloor<'_> {
    pub(super) fn lounges(
        &self,
        seed: u64,
        version: u32,
    ) -> std::borrow::Cow<'_, [crate::furnishing::seating::SeatingGroup]> {
        use std::borrow::Cow;
        if version == crate::regional::SEATING_GROUP_REGION_GENERATOR_VERSION {
            // The first seating layouts were inferred from the room at display time.
            Cow::Owned(super::super::seating::seating_groups(
                seed, version, self.plan, self.floor,
            ))
        } else {
            Cow::Borrowed(
                self.storeys
                    .seating
                    .get(&self.floor.level)
                    .map_or(&[][..], Vec::as_slice),
            )
        }
    }

    /// Every part of a desk, kitchen or seating group is spoken for.
    /// A sideboard and a television stand stay with their group even
    /// when no interaction is currently available on the surface.
    pub(super) fn assigned_surfaces(
        &self,
        lounges: &[crate::furnishing::seating::SeatingGroup],
    ) -> rustc_hash::FxHashSet<Point> {
        let level = self.floor.level;
        let mut assigned = rustc_hash::FxHashSet::default();
        for group in activity_groups(self.plan, level) {
            assigned.extend(group.fixtures.iter().map(|f| f.point));
        }
        for lounge in lounges {
            assigned.extend(lounge.seats.iter().copied());
            assigned.extend(lounge.side_table);
            assigned.extend(lounge.coffee_table.map(|p| p.point));
            assigned.extend(lounge.television.map(|tv| tv.point));
        }
        for run in self.storeys.kitchen_runs(level) {
            assigned.extend(run.modules.iter().map(|m| m.point));
        }
        assigned
    }

    pub(super) fn meal_places(
        &self,
        banks: &[super::super::kitchen::KitchenCounter],
        seed: u64,
        version: u32,
    ) -> Vec<DiningPlace> {
        let level = self.floor.level;
        if !self.plan.residential_floor(level) {
            return Vec::new();
        }
        let mut result = Vec::new();
        let room = |point| match self.floor.cell(point) {
            Some(Cell::Room(room @ (RoomKind::Kitchen | RoomKind::Living))) => Some(room),
            _ => None,
        };
        let mut busy: Vec<_> = banks.iter().map(|c| c.side.approach).collect();
        let mut served = rustc_hash::FxHashSet::default();
        for group in activity_groups(self.plan, level) {
            for seat in group
                .fixtures
                .iter()
                .filter(|f| f.role == ActivityRole::DiningChair)
            {
                let Some(room) = room(seat.point) else {
                    continue;
                };
                let (dx, dy) = super::SIDES[usize::from(seat.facing % 4)];
                let table = Point::new(seat.point.x + dx, seat.point.y + dy);
                let prop = PropSlot {
                    point: seat.point,
                    role: PropRole::Chair,
                    facing: seat.facing,
                };
                if group
                    .fixtures
                    .iter()
                    .any(|f| f.role == ActivityRole::DiningTable && f.point == table)
                    && self.unit(table) == self.unit(seat.point)
                    && self.floor.edge_between(table, seat.point).is_none()
                    && let Some(side) = self.fit(prop, Some(seat.approach))
                {
                    served.extend(self.room(table));
                    busy.push(side.approach);
                    result.push(DiningPlace {
                        side,
                        room,
                        surface: DiningSurface::Group(table),
                    });
                }
            }
        }

        let lounges = self.lounges(seed, version);
        let assigned = self.assigned_surfaces(&lounges);
        self.loose_places(&assigned, &mut served, &mut busy, &mut result);
        self.tray_places(&lounges, banks, &mut result);
        result.sort_unstable_by_key(|p| p.side.at);
        result.dedup_by_key(|p| p.side.at);
        result
    }

    /// A resident can take a portion to an actual lounge seat. Keep the
    /// chair facing the way it was fitted, with its front clear, and leave
    /// the television, coffee table, sideboard and lamps in service.
    fn tray_places(
        &self,
        lounges: &[crate::furnishing::seating::SeatingGroup],
        banks: &[super::super::kitchen::KitchenCounter],
        places: &mut Vec<DiningPlace>,
    ) {
        if lounges.is_empty() || banks.is_empty() {
            return;
        }
        let living = Some(Cell::Room(RoomKind::Living));
        let private_house = self.plan.kind == crate::BuildingKind::House
            && self
                .plan
                .dwellings
                .iter()
                .all(|u| u.entrance.level != self.floor.level);
        for group in lounges {
            for &point in &group.seats {
                let Some(side) = self.facing_side(point, group.facing) else {
                    continue;
                };
                let owner = self.unit(point);
                if self.floor.cell(point) != living
                    || self.floor.cell(side.approach) != living
                    || (owner.is_none() && !private_house)
                    || !banks
                        .iter()
                        .any(|bank| self.unit(bank.side.at.point) == owner)
                    || !self
                        .floor
                        .props
                        .iter()
                        .any(|p| p.point == point && p.role == PropRole::Chair)
                    || activity_groups(self.plan, self.floor.level)
                        .any(|a| a.fixtures.iter().any(|f| f.point == point))
                    || self.storeys.domestic_blocks_at(self.floor.level, point)
                {
                    continue;
                }
                places.push(DiningPlace {
                    side,
                    room: RoomKind::Living,
                    surface: DiningSurface::LapTray,
                });
            }
        }
    }

    fn loose_places(
        &self,
        assigned: &rustc_hash::FxHashSet<Point>,
        served: &mut rustc_hash::FxHashSet<Point>,
        busy: &mut Vec<Point>,
        places: &mut Vec<DiningPlace>,
    ) {
        // Older homes can have a table against a corner with access only
        // through the adjacent chair. Keep the two solid footprints and
        // let the diner enter from any accessible side of that chair.
        let mut tables = std::collections::BTreeMap::new();
        let mut chairs = std::collections::BTreeMap::new();
        for &slot in &self.floor.props {
            let p = slot.point;
            let Some(Cell::Room(room @ (RoomKind::Kitchen | RoomKind::Living))) =
                self.floor.cell(p)
            else {
                continue;
            };
            if assigned.contains(&p) || self.storeys.domestic_blocks_at(self.floor.level, p) {
                continue;
            }
            match slot.role {
                PropRole::Table => {
                    tables.insert(p, (slot, room));
                }
                PropRole::Chair => {
                    chairs.insert(p, (slot, room));
                }
                _ => {}
            }
        }
        for (p, (chair, room)) in chairs {
            for turn in [0, 1, 3, 2] {
                let facing = (chair.facing % 4 + turn) % 4;
                let (dx, dy) = super::SIDES[usize::from(facing)];
                let table = Point::new(p.x + dx, p.y + dy);
                if tables.get(&table).is_some_and(|t| t.1 == room)
                    && self.unit(table) == self.unit(p)
                    && self.floor.edge_between(p, table).is_none()
                    && let Some(side) = self.fit_clear(
                        PropSlot {
                            facing: (facing + 2) % 4,
                            ..chair
                        },
                        None,
                        busy,
                    )
                {
                    places.push(DiningPlace {
                        side,
                        room,
                        surface: DiningSurface::Table(table),
                    });
                    busy.push(side.approach);
                    served.extend(self.room(table));
                    break;
                }
            }
        }
        // Fit at most one compact place in a room with no dining chairs.
        for (table, (prop, room)) in tables {
            if !served.contains(&table)
                && let Some(side) = self.fit_clear(prop, None, busy)
            {
                places.push(DiningPlace {
                    side,
                    room,
                    surface: DiningSurface::Compact,
                });
                busy.push(side.approach);
                served.extend(self.room(table));
            }
        }
    }
}
