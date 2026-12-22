use super::{BankBranch, BankProgram, plan::Frame};
use crate::{
    Point,
    regional::{ParkingBay, ParkingUse, TractParcel, TractTile, tract::site::within},
    storeys::FloorCellKind,
};

/// Two nose-in marked stalls beside a three-square-wide aisle connected to the actual
/// carriageway. Each candidate stays clear of the public walk and the neighboring lots.
pub(in crate::regional) fn branch_parking(
    seed: u64,
    branch: &BankBranch,
    parcel: &TractParcel,
    neighbors: &[TractParcel],
    surface: &impl Fn(Point) -> Option<TractTile>,
) -> Option<([ParkingBay; 2], Vec<Point>)> {
    let target = match branch.program {
        BankProgram::OfficeBonsai => 3,
        BankProgram::TellerTerminal => 4,
        BankProgram::Compact => return None,
    };
    let f = Frame {
        door: branch.entrance,
        inward: parcel.forward,
    };
    let floor = parcel.plan_ref()?.resolved_storeys.as_ref()?.floor(0)?;
    let rooms: Vec<_> = floor
        .cells
        .iter()
        .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
        .map(|c| c.point)
        .collect();
    let street = branch.street_to_door.first()?;
    let setback =
        (branch.entrance.x - street.x) * f.inward[0] + (branch.entrance.y - street.y) * f.inward[1];
    let ground = |q: Point| {
        matches!(surface(q), Some(TractTile::Lawn | TractTile::Meadow))
            && !neighbors
                .iter()
                .any(|p| p.id != parcel.id && within(q, p.min, p.max))
    };
    let nearest_room = |stalls: &[Point]| {
        stalls
            .iter()
            .flat_map(|q| {
                rooms.iter().map(move |r| {
                    r.x.abs_diff(q.x).saturating_sub(1).pow(2)
                        + r.y.abs_diff(q.y).saturating_sub(1).pow(2)
                })
            })
            .min()
            .unwrap_or(u32::MAX)
    };
    let mut best = None;
    let (width, depth) = branch.program.dimensions();
    for along in -setback + 3..depth + 5 {
        for sign in [-1, 1] {
            for center in 3..width / 2 + 9 {
                let at = |x, y| f.at(sign * x, y);
                // A car's nose points away from the aisle, toward the branch.
                let bays: [ParkingBay; 2] = [along + 1, along + 4].map(|y| {
                    ParkingBay::new(
                        seed,
                        parcel.id,
                        at(center, y),
                        [-sign * f.inward[1], sign * f.inward[0]],
                        ParkingUse::Bank,
                        true,
                    )
                });
                let stalls: Vec<_> = (along..along + 6)
                    .flat_map(|y| (center - 2..=center + 2).map(move |x| at(x, y)))
                    .collect();
                if !stalls.iter().all(|&q| ground(q)) {
                    continue;
                }
                if nearest_room(&stalls) != target * target {
                    continue;
                }
                let drive: Vec<_> = (-setback + 1..along + 6)
                    .flat_map(|y| (center + 3..=center + 5).map(move |x| at(x, y)))
                    .collect();
                if !(center + 3..=center + 5)
                    .all(|x| surface(at(x, -setback)) == Some(TractTile::Street))
                    || !drive
                        .iter()
                        .all(|&q| ground(q) || surface(q) == Some(TractTile::Sidewalk))
                {
                    continue;
                }
                let cost = (drive.len(), center, bays[0].center);
                if best.as_ref().is_none_or(|(old, _)| cost < *old) {
                    let pavement = stalls.into_iter().chain(drive).collect();
                    best = Some((cost, (bays, pavement)));
                }
            }
        }
    }
    if best.is_none() {
        // A narrow side yard can take two full-length stalls facing away from
        // a shared turning pad. The drive stays three squares wide alongside
        // the facade, leaving the parallel park passage entirely pedestrian.
        for along in -setback + 3..depth + 5 {
            for sign in [-1, 1] {
                for center in 3..width / 2 + 9 {
                    let at = |x, y| f.at(sign * x, y);
                    let stalls: Vec<_> = (along..along + 5)
                        .chain(along + 8..along + 13)
                        .flat_map(|y| (center - 1..=center + 1).map(move |x| at(x, y)))
                        .collect();
                    if !stalls.iter().all(|&p| ground(p))
                        || nearest_room(&stalls) != target * target
                    {
                        continue;
                    }
                    let turn: Vec<_> = (along + 5..along + 8)
                        .flat_map(|y| (center - 1..=center + 1).map(move |x| at(x, y)))
                        .collect();
                    if !turn.iter().all(|&p| ground(p)) {
                        continue;
                    }
                    let drive: Vec<_> = (-setback + 1..along + 8)
                        .flat_map(|y| (center + 2..=center + 4).map(move |x| at(x, y)))
                        .collect();
                    if !(center + 2..=center + 4)
                        .all(|x| surface(at(x, -setback)) == Some(TractTile::Street))
                        || !drive
                            .iter()
                            .all(|&p| ground(p) || surface(p) == Some(TractTile::Sidewalk))
                    {
                        continue;
                    }
                    let bays = [(along + 2, -1), (along + 10, 1)].map(|(y, a)| {
                        ParkingBay::new(
                            seed,
                            parcel.id,
                            at(center, y),
                            [a * f.inward[0], a * f.inward[1]],
                            ParkingUse::Bank,
                            true,
                        )
                    });
                    let cost = (drive.len() + turn.len(), center, bays[0].center);
                    if best.as_ref().is_none_or(|(old, _)| cost < *old) {
                        best = Some((
                            cost,
                            (bays, stalls.into_iter().chain(turn).chain(drive).collect()),
                        ));
                    }
                }
            }
        }
    }
    best.map(|(_, v)| v)
}
