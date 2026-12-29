//! Some surveyed dwellings have a private sleeping room, a rear service
//! cupboard and a front workroom with a table. Fit the household to the
//! existing furniture while keeping the persisted shell, door edges,
//! stair flights and obstacle map identical.
use super::{BuildingPlan, Cell, FloorPlan};
use crate::{PropRole, RoomKind};
use std::borrow::Cow;

pub(super) fn for_services<'a>(
    building: &BuildingPlan,
    floor: &'a FloorPlan,
) -> Cow<'a, FloorPlan> {
    use PropRole::{Chair, Cot, Counter, Shelf, Table};
    use RoomKind::{Bath, Kitchen, Rest, Storage, Workshop};
    let mut result = Cow::Borrowed(floor);
    if !building.residential_floor(floor.level)
        || !floor
            .props
            .iter()
            .any(|s| s.role == Counter && floor.cell(s.point) == Some(Cell::Room(Workshop)))
    {
        return result;
    }
    for unit in building
        .dwellings
        .iter()
        .filter(|u| u.entrance.level == floor.level)
    {
        let inside = |p| unit.cells.binary_search(&p).is_ok();
        if unit
            .cells
            .iter()
            .any(|&p| matches!(floor.cell(p), Some(Cell::Room(Kitchen | Bath))))
        {
            continue;
        }
        let mut bed = false;
        let mut table = false;
        let mut counter = false;
        let mut cabinet = false;
        let mut industrial = false;
        for s in floor.props.iter().filter(|s| inside(s.point)) {
            match (s.role, floor.cell(s.point)) {
                (Cot, Some(Cell::Room(Rest))) => bed = true,
                (Table | Chair, Some(Cell::Room(Workshop))) => table = true,
                (Counter, Some(Cell::Room(Workshop))) => counter = true,
                (Shelf, Some(Cell::Room(Storage))) => cabinet = true,
                (
                    PropRole::FoodMachine
                    | PropRole::TextileMachine
                    | PropRole::WoodMachine
                    | PropRole::MetalMachine
                    | PropRole::MachineFrame,
                    _,
                ) => industrial = true,
                _ => {}
            }
        }
        if !bed || !table || !counter || !cabinet || industrial {
            continue;
        }
        // Reuse the ordinary equipment survey, including the occupancy,
        // face, room-region, access and unit checks for every new service.
        for c in &mut result.to_mut().cells {
            if inside(c.point) {
                c.kind = match c.kind {
                    Cell::Room(Workshop) => Cell::Room(Kitchen),
                    Cell::Room(Storage) => Cell::Room(Bath),
                    kind => kind,
                };
            }
        }
    }
    result
}
