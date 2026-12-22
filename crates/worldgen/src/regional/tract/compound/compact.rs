use super::{TractCompound, TractParcel};
use crate::{
    Point, RoomKind,
    storeys::{FloorCellKind, StoreyPosition},
};

/// Keep an unbroken service route, working fixtures and private rooms on a
/// reduced frontage. Every working side must survive the assembled furniture.
pub(super) fn usable(compound: &TractCompound, parcels: &[TractParcel; 3]) -> bool {
    let [produce, lobby, stationery] = parcels;
    let [dx, dy] = compound.forward;
    for (parcel, shop) in [
        (produce, compound.produce),
        (stationery, compound.stationery),
    ] {
        let Some(plan) = parcel.plan_ref() else {
            return false;
        };
        let Some(storeys) = plan.resolved_storeys.as_ref() else {
            return false;
        };
        let at = |point| StoreyPosition { level: 0, point };
        let reachable = storeys.reachable_cells(at(shop.entrance), |_| true);
        let usable = [shop.counter_side, shop.stock_side, shop.receiving]
            .into_iter()
            .all(|point| reachable.contains(&at(point)));
        let apron = Point::new(shop.receiving.x + dx, shop.receiving.y + dy);
        if !usable || compound.receiving_apron.binary_search(&apron).is_err() {
            return false;
        }
    }
    let Some(plan) = lobby.plan_ref() else {
        return false;
    };
    let Some(storeys) = plan.resolved_storeys.as_ref() else {
        return false;
    };
    let reachable = storeys.reachable_cells(
        StoreyPosition {
            level: 0,
            point: compound.lobby,
        },
        |_| true,
    );
    plan.dwellings.iter().all(|unit| {
        let StoreyPosition { level, .. } = unit.entrance;
        let Some(floor) = storeys.floor(level) else {
            return false;
        };
        reachable.contains(&unit.entrance)
            && [
                RoomKind::Living,
                RoomKind::Kitchen,
                RoomKind::Bath,
                RoomKind::Rest,
            ]
            .into_iter()
            .all(|room| {
                unit.cells.iter().any(|&point| {
                    reachable.contains(&StoreyPosition { level, point })
                        && floor.cell(point) == Some(FloorCellKind::Room(room))
                })
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::tract::compound::{ParcelFrame, Program, assemble};

    #[test]
    fn compact_programs_fit_working_shops_and_two_flats() {
        let frame = ParcelFrame {
            origin: Point::new(-40, 44),
            forward: [0, 1],
            mirror: -1,
        };
        for program in Program::draw(0).compact_forms() {
            let (compound, members) = assemble(42, 90, frame.at(4, 2), frame, program);
            assert!(compound.is_compact());
            assert!(
                usable(&compound, &members),
                "frontage = {}",
                program.envelope()
            );
        }
    }
}
