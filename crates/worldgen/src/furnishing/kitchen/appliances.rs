//! Allocate appliances on real cabinets. A small kitchen can combine
//! equipment vertically, while a longer run separates preparation and
//! cooking. No additional occupied floor cells are introduced.
use crate::{
    BuildingPlan, FixtureKind, FixtureSlot, Point, PropRole, RoomKind,
    furnishing::service::{ServiceFloor, WorkingSide},
    storeys::FloorCellKind as Cell,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KitchenCounter {
    pub side: WorkingSide,
    /// Refrigerated under-counter drawer.
    pub cold: bool,
    /// Left worktop cut-out.
    pub hob: bool,
    /// Coffee and toast on the right, radio recessed in the front fascia.
    pub breakfast: bool,
}

impl KitchenCounter {
    pub fn fixtures(self) -> impl Iterator<Item = FixtureSlot> {
        use FixtureKind::*;
        [
            (self.hob, Stove),
            (self.cold, Fridge),
            (self.breakfast, CoffeeMachine),
            (self.breakfast, Toaster),
            (self.breakfast, Radio),
        ]
        .into_iter()
        .filter_map(move |(installed, kind)| {
            installed.then_some(FixtureSlot {
                room: RoomKind::Kitchen,
                point: self.side.at.point,
                facing: self.side.facing,
                kind,
            })
        })
    }
}

#[derive(Clone, Copy)]
struct Support {
    side: WorkingSide,
    shelf: bool,
    fitted: bool,
}

fn equip(mut supports: Vec<Support>, out: &mut Vec<KitchenCounter>) {
    supports.sort_unstable_by_key(|s| (s.shelf, !s.fitted, s.side.at));
    let Some(primary) = supports.first() else {
        return;
    };
    let cold = supports
        .iter()
        .position(|s| s.shelf)
        .unwrap_or(supports.len() - 1);
    let breakfast = (1..supports.len())
        .min_by_key(|&i| {
            let side = supports[i].side;
            (
                supports[i].shelf,
                side.approach == primary.side.approach,
                i == cold,
                side.at,
            )
        })
        .unwrap_or(0);
    for (i, support) in supports.into_iter().enumerate() {
        if i == 0 || i == cold || i == breakfast {
            out.push(KitchenCounter {
                side: support.side,
                cold: i == cold,
                hob: i == 0,
                breakfast: i == breakfast,
            });
        }
    }
}

impl ServiceFloor<'_> {
    pub(in crate::furnishing) fn appliances(&self) -> Vec<KitchenCounter> {
        let floor = self.floor;
        let storeys = self.storeys;
        let mut bodies = floor
            .props
            .iter()
            .filter(|p| {
                matches!(p.role, PropRole::Counter | PropRole::Shelf)
                    && floor.cell(p.point) == Some(Cell::Room(RoomKind::Kitchen))
            })
            .peekable();
        if bodies.peek().is_none() {
            return Vec::new();
        }
        let mut rooms = BTreeMap::<Point, Point>::new();
        let mut supports = BTreeMap::<Point, Vec<Support>>::new();
        for &prop in bodies {
            let module = storeys
                .kitchen_runs(floor.level)
                .iter()
                .flat_map(|r| &r.modules)
                .find(|m| m.point == prop.point);
            let Some(side) = self.fit(prop, module.map(|m| m.approach)) else {
                continue;
            };
            if !rooms.contains_key(&prop.point) {
                let cells = self.room(prop.point);
                let Some(&anchor) = cells.first() else {
                    continue;
                };
                rooms.extend(cells.into_iter().map(|p| (p, anchor)));
            }
            let entry = supports.entry(rooms[&prop.point]).or_default();
            if !entry.iter().any(|s| s.side.at == side.at) {
                entry.push(Support {
                    side,
                    shelf: prop.role == PropRole::Shelf,
                    fitted: module.is_some(),
                });
            }
        }
        let mut result = Vec::new();
        for group in supports.into_values() {
            equip(group, &mut result);
        }
        result
    }
}
impl BuildingPlan {
    pub fn kitchen_counters(&self, level: i8) -> Vec<KitchenCounter> {
        self.survey_services(level, |access| access.appliances())
    }
}
