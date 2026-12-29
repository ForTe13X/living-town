//! The object and the person using it occupy different parts of the floor.
//! Keep the two addresses together from layout through interaction.
mod approaches;
mod bed;
mod circulation;
mod dining;
mod domestic;
#[cfg(test)]
mod tests;
mod washroom;
use crate::{
    BuildingPlan, Point, PropSlot,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorPlan, StoreyPosition},
};
pub use approaches::reserve_approaches;
pub use circulation::Circulation;
pub use dining::{DiningPlace, DiningSurface};
use rustc_hash::FxHashSet;
use std::collections::VecDeque;
pub use washroom::{WashFitting, WashStation};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// A bed may open sideways beneath an existing storage bay. Keep both
/// facings intact so the bin, door, approach and sleeper agree on the site.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BedInstallation {
    pub side: WorkingSide,
    pub overhead: Option<WorkingSide>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FloorFixtures {
    pub slots: Vec<crate::FixtureSlot>,
    pub dining: Vec<DiningPlace>,
    pub beds: Vec<BedInstallation>,
    pub counters: Vec<super::kitchen::KitchenCounter>,
    pub washing: Vec<WashStation>,
}

impl FloorFixtures {
    pub fn bed_at(&self, point: Point) -> Option<&BedInstallation> {
        self.beds.iter().find(|b| b.side.at.point == point)
    }

    pub fn counter_at(&self, point: Point) -> Option<&super::kitchen::KitchenCounter> {
        self.counters.iter().find(|c| c.side.at.point == point)
    }

    pub fn working_side(&self, point: Point) -> Option<WorkingSide> {
        self.installation(point).map(|(side, _)| side)
    }

    /// A service can share its control address and standing square with
    /// another service while using a different surface. Look up the
    /// requested operation before transporting the binding to simulation.
    pub fn installation_for(
        &self,
        slot: &crate::FixtureSlot,
    ) -> Option<(WorkingSide, Option<Point>)> {
        use crate::FixtureKind::{Shower, Toilet, Vanity};
        if matches!(slot.kind, Shower | Toilet | Vanity) {
            return self
                .washing
                .iter()
                .find(|s| s.side.at.point == slot.point && s.services().contains(&slot.kind))
                .map(|s| (s.side, s.support()));
        }
        self.installation(slot.point)
    }

    /// Primary contact for placement or for a single service surface.
    pub fn installation(&self, point: Point) -> Option<(WorkingSide, Option<Point>)> {
        if let Some(bed) = self.bed_at(point) {
            return Some((bed.side, None));
        }
        if let Some(c) = self.counter_at(point) {
            return Some((c.side, None));
        }
        if let Some(d) = self.dining.iter().find(|d| d.side.at.point == point) {
            return Some((d.side, d.table()));
        }
        self.washing
            .iter()
            .find(|f| f.side.at.point == point)
            .map(|f| (f.side, f.support()))
    }
}

impl BuildingPlan {
    pub fn residential_floor(&self, level: i8) -> bool {
        level >= 0
            && (matches!(
                self.kind,
                crate::BuildingKind::House | crate::BuildingKind::Apartment
            ) || self.dwellings.iter().any(|u| u.entrance.level == level))
    }

    pub(super) fn survey_services<T: Default>(
        &self,
        level: i8,
        survey: impl FnOnce(&ServiceFloor<'_>) -> T,
    ) -> T {
        let expanded;
        let storeys = match self.resolved_storeys.as_deref() {
            Some(stored) => stored,
            None => {
                if level == 0
                    && !self.residential_floor(level)
                    && !self
                        .room_tiles
                        .iter()
                        .any(|p| matches!(p.1, crate::RoomKind::Kitchen | crate::RoomKind::Bath))
                {
                    return T::default();
                }
                expanded = crate::storeys::plan_building(self);
                &expanded
            }
        };
        let Some(floor) = storeys.floor(level) else {
            return T::default();
        };
        if storeys.domestic_rooms(level).is_empty()
            && !floor.props.iter().any(|p| {
                matches!(
                    p.role,
                    crate::PropRole::Counter
                        | crate::PropRole::Shelf
                        | crate::PropRole::Table
                        | crate::PropRole::Chair
                        | crate::PropRole::Cot
                )
            })
        {
            return T::default();
        }
        let layout = domestic::for_services(self, floor);
        survey(&ServiceFloor::new(self, storeys, &layout))
    }

    pub(crate) fn fitted_services(&self, level: i8, seed: u64, version: u32) -> FloorFixtures {
        self.survey_services(level, |access| {
            let counters = access.appliances();
            let dining = access.meal_places(&counters, seed, version);
            let washing = access.wash_stations();
            let beds = access.fit_beds(seed, version, Some(&dining));
            let slots = counters
                .iter()
                .flat_map(|c| c.fixtures())
                .chain(dining.iter().map(|s| s.slot()))
                .chain(washing.iter().flat_map(|f| f.fixtures()))
                .chain(beds.iter().map(|side| crate::FixtureSlot {
                    point: side.at.point,
                    facing: side.facing,
                    room: match access.floor.cell(side.at.point) {
                        Some(Cell::Room(kind)) => kind,
                        _ => unreachable!("a bed needs a room"),
                    },
                    kind: crate::FixtureKind::Bed,
                }))
                .collect();
            let overhead = |side: WorkingSide| {
                let slot = access
                    .floor
                    .props
                    .iter()
                    .find(|s| s.point == side.at.point && s.role == crate::PropRole::Shelf)?;
                // Keep a cabinet's working side even when the bed opens
                // across it. An older loose shelf may have a nominal back
                // against a wall. Only turn it within the same private room.
                access.fit(*slot, None)
            };
            FloorFixtures {
                slots,
                counters,
                dining,
                beds: beds
                    .into_iter()
                    .map(|side| BedInstallation {
                        side,
                        overhead: overhead(side),
                    })
                    .collect(),
                washing,
            }
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkingSide {
    pub at: StoreyPosition,
    pub approach: Point,
    /// Quarter turns clockwise from north towards the user.
    pub facing: u8,
}

impl WorkingSide {
    pub fn standing(self) -> StoreyPosition {
        StoreyPosition {
            point: self.approach,
            ..self.at
        }
    }
}

/// Reachability is structural. Doors may subsequently be locked and occupied
/// working spaces may require waiting. Neither changes the installed fitting.
pub struct ServiceFloor<'a> {
    plan: &'a BuildingPlan,
    pub(super) floor: &'a FloorPlan,
    pub(super) storeys: &'a BuildingStoreys,
    reached: FxHashSet<Point>,
}

impl<'a> ServiceFloor<'a> {
    pub fn new(plan: &'a BuildingPlan, storeys: &'a BuildingStoreys, floor: &'a FloorPlan) -> Self {
        let level = floor.level;
        let mut blocked: FxHashSet<_> = floor.props.iter().map(|slot| slot.point).collect();
        if level == 0 {
            blocked.extend(plan.props.iter().map(|slot| slot.point));
        }
        blocked.extend(storeys.domestic_footprint(level));
        let mut queue = VecDeque::new();
        let mut reached = FxHashSet::default();
        let admit = |q: Point| !blocked.contains(&q) && floor.cell(q).is_some_and(Cell::walkable);
        let doors = plan.dwellings.iter().map(|u| u.entrance);
        let landings = storeys.stairs.iter().flat_map(|s| [s.lower, s.upper]);
        let front = StoreyPosition {
            point: plan.door,
            level: 0,
        };
        for start in doors.chain(landings).chain([front]) {
            if start.level == level && admit(start.point) && reached.insert(start.point) {
                queue.push_back(start.point);
            }
        }
        while let Some(p) = queue.pop_front() {
            for (dx, dy) in SIDES {
                let q = Point::new(p.x + dx, p.y + dy);
                if !reached.contains(&q) && admit(q) && storeys.connected_on(floor, p, q) {
                    reached.insert(q);
                    queue.push_back(q);
                }
            }
        }
        Self {
            plan,
            storeys,
            floor,
            reached,
        }
    }

    /// A reachable flight or doorway belongs to the route, even when
    /// it cannot hold a stationary person.
    pub fn can_traverse(&self, point: Point) -> bool {
        self.reached.contains(&point)
    }

    pub fn can_stand(&self, point: Point) -> bool {
        self.can_traverse(point)
            && matches!(self.floor.cell(point), Some(Cell::Room(_)))
            && !self
                .storeys
                .stairs
                .iter()
                .any(|s| s.lower.level == self.floor.level && s.treads.contains(&point))
    }

    pub fn landing(&self, p: Point) -> bool {
        let here = StoreyPosition {
            point: p,
            level: self.floor.level,
        };
        self.storeys
            .stairs
            .iter()
            .any(|s| s.lower == here || s.upper == here)
    }

    pub(super) fn room(&self, point: Point) -> std::collections::BTreeSet<Point> {
        let owner = self.unit(point);
        self.floor.room_region(point, |p| self.unit(p) == owner)
    }

    fn unit(&self, p: Point) -> Option<usize> {
        self.plan
            .dwellings
            .iter()
            .position(|u| u.entrance.level == self.floor.level && u.cells.binary_search(&p).is_ok())
    }

    /// Use an authored working square exclusively. On an older furnishing
    /// with a nominal facing, keep that side where possible and prefer a
    /// clear approach from the same room over a reach across a threshold.
    pub(super) fn fit(&self, prop: PropSlot, fixed: Option<Point>) -> Option<WorkingSide> {
        self.fit_clear(prop, fixed, &[])
    }

    /// A place with a choice of sides can leave the aisle free for
    /// fixed equipment. A sole legal side remains usable in turns.
    fn fit_clear(
        &self,
        prop: PropSlot,
        fixed: Option<Point>,
        busy: &[Point],
    ) -> Option<WorkingSide> {
        let kind = self.floor.cell(prop.point)?;
        [0u8, 1, 3, 2]
            .into_iter()
            .filter_map(|turn| self.facing_side(prop.point, (prop.facing % 4 + turn) % 4))
            .filter(|s| fixed.is_none_or(|p| p == s.approach))
            .min_by_key(|side| {
                (
                    busy.contains(&side.approach),
                    self.floor.cell(side.approach) != Some(kind),
                )
            })
    }

    fn facing_side(&self, point: Point, facing: u8) -> Option<WorkingSide> {
        let &(dx, dy) = SIDES.get(usize::from(facing))?;
        let approach = Point::new(point.x + dx, point.y + dy);
        if !matches!(self.floor.cell(point), Some(Cell::Room(_)))
            || !self.can_stand(approach)
            || self.floor.edge_between(point, approach).is_some()
            || self.unit(approach) != self.unit(point)
        {
            return None;
        }
        Some(WorkingSide {
            at: StoreyPosition {
                point,
                level: self.floor.level,
            },
            approach,
            facing,
        })
    }
}
