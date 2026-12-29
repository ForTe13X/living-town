//! Admit complete kitchen runs against a resolved floor and its existing working sides.
mod appliances;
mod program;
pub(super) mod room;

pub use appliances::KitchenCounter;
pub use program::{
    KitchenAccent, KitchenAccentKind, KitchenContact, KitchenFinishTier, KitchenLayout,
    KitchenProgram, KitchenRoomSize, KitchenZone, KitchenZoneKind,
};

use std::collections::BTreeSet;

use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan},
};
use room::{Reservations, RoomFit};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum KitchenRunKind {
    Straight,
    Return,
    Single,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenModule {
    pub point: Point,
    pub approach: Point,
    /// Clockwise quarter turns from north, pointing from the fixture toward its working square.
    pub facing: u8,
    pub role: PropRole,
    pub reused: bool,
}

#[derive(Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenRun {
    /// Lowest ordered cell in the resolved Kitchen room component.
    pub room: Point,
    pub kind: KitchenRunKind,
    /// The existing or open junction of a return. It never acquires a new fixture.
    pub corner: Option<Point>,
    pub modules: Vec<KitchenModule>,
    pub program: Option<KitchenProgram>,
}

impl std::fmt::Debug for KitchenRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut record = f.debug_struct("KitchenRun");
        record
            .field("room", &self.room)
            .field("kind", &self.kind)
            .field("corner", &self.corner)
            .field("modules", &self.modules);
        if let Some(program) = &self.program {
            record.field("program", program);
        }
        record.finish()
    }
}

impl KitchenModule {
    fn slot(self) -> PropSlot {
        PropSlot {
            point: self.point,
            role: self.role,
            facing: self.facing,
        }
    }
}

pub(crate) fn fit(seed: u64, version: u32, building: &mut BuildingPlan, single_flat: bool) {
    if version < KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION {
        return;
    }
    let Some(storeys) = building.resolved_storeys.as_deref() else {
        return;
    };
    let results: Vec<_> = storeys
        .floors
        .iter()
        .filter(|floor| floor.level >= 0)
        .filter_map(|floor| {
            let runs = fit_floor(seed, building, storeys, floor, single_flat);
            (!runs.is_empty()).then_some((floor.level, runs))
        })
        .collect();

    let Some(storeys) = building.resolved_storeys.as_deref_mut() else {
        return;
    };
    for (level, runs) in results {
        let Some(floor) = storeys.floors.iter_mut().find(|floor| floor.level == level) else {
            continue;
        };
        for prop in runs
            .iter()
            .flat_map(|run| &run.modules)
            .filter(|module| !module.reused)
            .copied()
            .map(KitchenModule::slot)
        {
            floor.props.push(prop);
            if level == 0 {
                building.props.push(prop);
            }
        }
        storeys.kitchen_runs.insert(level, runs);
    }
    if version >= crate::regional::DOMESTIC_KITCHEN_PROGRAM_REGION_GENERATOR_VERSION {
        program::furnish(seed, building);
    }
}

fn fit_floor(
    seed: u64,
    building: &BuildingPlan,
    storeys: &BuildingStoreys,
    floor: &FloorPlan,
    single_flat: bool,
) -> Vec<KitchenRun> {
    let mut reservations = Reservations::new(building, storeys, floor);
    let mut examined = BTreeSet::new();
    let mut result = Vec::new();
    for cell in &floor.cells {
        if cell.kind != FloorCellKind::Room(RoomKind::Kitchen) || examined.contains(&cell.point) {
            continue;
        }
        let kitchen = floor.room_region(cell.point, |_| true);
        examined.extend(kitchen.iter().copied());
        let Some(room) = RoomFit::new(floor, building, storeys, &reservations, &kitchen) else {
            continue;
        };
        let walls = room.wall_runs(seed, building);
        let straight = room.straight(&walls);
        let return_run = room.return_run(&walls);
        let single = || {
            (single_flat && floor.level > 0 && kitchen.len() == 3)
                .then(|| room.single(&walls))
                .flatten()
        };
        let Some(candidate) = straight
            .into_iter()
            .chain(return_run)
            .max_by_key(|candidate| {
                (
                    candidate.seats.len(),
                    candidate.kind == KitchenRunKind::Straight,
                )
            })
            .or_else(single)
        else {
            continue;
        };

        let new_count = candidate
            .seats
            .iter()
            .filter(|seat| seat.role.is_none())
            .count();
        let mut added_counter = false;
        let modules = candidate
            .seats
            .into_iter()
            .map(|seat| {
                let role = seat.role.unwrap_or_else(|| {
                    if candidate.kind == KitchenRunKind::Straight && new_count > 1 && !added_counter
                    {
                        added_counter = true;
                        PropRole::Counter
                    } else {
                        PropRole::Shelf
                    }
                });
                KitchenModule {
                    point: seat.point,
                    approach: seat.approach,
                    facing: (seat.outward + 2) % 4,
                    role,
                    reused: seat.role.is_some(),
                }
            })
            .collect::<Vec<_>>();
        for module in modules.iter().filter(|module| !module.reused) {
            reservations.occupied.insert(module.point);
            reservations.approaches.insert(module.approach);
        }
        result.push(KitchenRun {
            room: cell.point,
            kind: candidate.kind,
            corner: candidate.corner,
            modules,
            program: None,
        });
    }
    result
}
