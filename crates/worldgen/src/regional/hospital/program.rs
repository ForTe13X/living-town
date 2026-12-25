//! Clinical departments dimensioned in the street-facing parcel frame.
use super::*;
use crate::furnishing::SupplyFamily;

type Reserves = BTreeMap<StoreyPosition, SupplyFamily>;
use crate::RoomKind::{Bath, Circulation, Examination, Nursing, Reception, Staff, Storage, Ward};

const PROGRAM: u64 = 0x9e4c_f731_0eb2_517d;

pub(super) fn fit(region: &mut RegionalWorld, admitted: &BTreeSet<Point>) {
    let seed = region.seed();
    let allow_open_wards = region.version() >= super::super::OPEN_WARD_REGION_GENERATOR_VERSION;
    // Reserve a deep serviced parcel for regional inpatient care. When the
    // ordinary medical allotment includes such a parcel, use that allotment.
    let inpatient = region
        .settlement_tracts()
        .iter()
        .map(|s| (s.tier, &s.parcels))
        .chain(
            region
                .urban_districts()
                .iter()
                .map(|s| (s.tier, &s.parcels)),
        )
        .filter(|(tier, _)| *tier != SettlementKind::Village)
        .flat_map(|(tier, parcels)| parcels.iter().map(move |p| (tier, p)))
        .filter(|(_, p)| p.kind == TractParcelKind::Service)
        .filter_map(|(tier, p)| {
            let f = fit_plate(seed, p)?;
            (f.half >= 9 && f.depth >= 19).then_some((
                admitted.contains(&p.id),
                tier,
                (2 * f.half + 1) * (f.depth + 1),
                sample(seed, PROGRAM, p.id.x, p.id.y),
                p.id,
            ))
        })
        .max()
        .filter(|_| region.medical_campuses().is_empty())
        .map(|(_, _, _, _, id)| id);
    let mut reserves = Reserves::new();
    for parcel in region
        .tracts
        .service_parcels_mut()
        .chain(region.urban.service_parcels_mut())
    {
        let hospital = Some(parcel.id) == inpatient;
        if (hospital || admitted.contains(&parcel.id))
            && let Some(frame) = fit_plate(seed, parcel)
        {
            parcel.plan = Some(build(
                seed,
                frame,
                hospital,
                allow_open_wards.then_some(&mut reserves),
            ));
        }
    }
    region.clinical_reserves.extend(reserves);
}

fn fit_plate(seed: u64, p: &TractParcel) -> Option<Frame> {
    let mut f = Frame::fit(seed, p)?;
    // Keep a strip outside the side/rear walls for the service entrance.
    let inside = |x, y| within(f.at(x, y), p.min, p.max);
    let half = (6..=12)
        .take_while(|&n| inside(n + 1, 0) && inside(-n - 1, 0))
        .last()?;
    let depth = (9..=25)
        .take_while(|&n| inside(half, n + 1) && inside(-half, n + 1))
        .last()?;
    f.half = half;
    f.depth = depth;
    Some(f)
}

fn flight(f: Frame, level: i8) -> StairFlight {
    // Stack flights in the middle of the hall. Both side aisles stay open
    // at every room threshold, including doors alongside an upper opening.
    let x = 0;
    let y = (f.depth / 2 - 3).max(2);
    StairFlight {
        lower: f.position(x, y, level),
        upper: f.position(x, y + 4, level + 1),
        treads: [1, 2, 3].map(|step| f.at(x, y + step)),
    }
}

fn build(
    seed: u64,
    mut frame: Frame,
    inpatient: bool,
    mut reserves: Option<&mut Reserves>,
) -> BuildingPlan {
    let roll = sample(seed, PROGRAM, frame.door.x, frame.door.y);
    if !inpatient && frame.depth >= 19 {
        // Outpatient surgeries leave part of a deep lot as rear/side yard.
        frame.half -= ((roll >> 3) & 1) as i32;
        frame.depth -= ((roll >> 5) % 4) as i32;
    }
    let levels = if inpatient {
        4 + (roll & 1) as i8
    } else if frame.depth >= 16 && roll.is_multiple_of(3) {
        2
    } else {
        1
    };
    let stairs: Vec<_> = (0..levels - 1).map(|i| flight(frame, i)).collect();
    let floors = (0..levels)
        .map(|level| {
            floor(
                frame,
                inpatient,
                level,
                levels,
                roll,
                reserves.as_deref_mut(),
                stairs.iter().find(|s| s.upper.level == level),
            )
        })
        .collect();
    frame.assemble(floors, stairs)
}

#[derive(Clone, Copy)]
struct Bay {
    side: i32,
    begin: i32,
    end: i32,
    kind: RoomKind,
    service_entry: bool,
    open_beds: u8,
    reserve: Option<SupplyFamily>,
}

/// Place rooms along the main corridor. Deep plots have a transverse delivery
/// corridor behind the last public bay and a pair of rear support rooms.
fn floor(
    f: Frame,
    inpatient: bool,
    level: i8,
    levels: i8,
    roll: u64,
    mut reserves: Option<&mut Reserves>,
    stair: Option<&StairFlight>,
) -> FloorPlan {
    use FloorCellKind::{Door, Opening, Room, Wall};
    let deep = f.depth >= 19;
    let service_y = (level == 0 && deep).then_some(f.depth - 5);
    let mut bays = vec![];
    for side in [-1, 1] {
        let kinds: [RoomKind; 4] = match (inpatient, level, side) {
            (_, 0, -1) => [Reception, Bath, Examination, Storage],
            (_, 0, _) => [Examination, Nursing, Examination, Staff],
            (false, _, -1) => [Examination, Bath, Staff, Storage],
            (false, _, _) => [Examination, Nursing, Examination, Staff],
            (true, _, -1) => [Ward, Bath, Ward, Nursing],
            (true, _, _) if level == levels - 1 => [Ward, Examination, Staff, Ward],
            (true, _, _) => [Ward, Ward, Bath, Ward],
        };
        let mut add = |begin, end, kind, service_entry| {
            let mut room = |begin, end, kind, reserve| {
                bays.push(Bay {
                    side,
                    begin,
                    end,
                    kind,
                    service_entry,
                    open_beds: 0,
                    reserve,
                })
            };
            if kind == Bath && end - begin >= 3 {
                // A pair of short bays puts wash facilities and a linen store
                // beside the ward, both with independent hallway doors.
                room(begin, begin + 1, Bath, None);
                room(begin + 3, end, Storage, Some(SupplyFamily::Wash));
            } else {
                room(
                    begin,
                    end,
                    kind,
                    (kind == Storage).then_some(SupplyFamily::Medical),
                );
            }
        };
        if let Some(y) = service_y {
            let a = (y - 1) / 3;
            let b = 2 * (y - 1) / 3;
            add(1, a, kinds[0], false);
            add(a + 2, b, kinds[1], false);
            add(b + 2, y - 2, kinds[2], false);
            add(y + 2, f.depth - 1, kinds[3], true);
        } else if deep {
            // Distribute the usable depth after the three partition lines.
            // Give inpatient bays first claim on the remainder so a patient
            // bed gains space before the linen and staff rooms do.
            let available = f.depth - 4;
            let mut lengths = [available / 4; 4];
            let phase = ((roll >> (level + 2)) % 4) as usize;
            let mut order = [0, 1, 2, 3];
            order.sort_by_key(|&i| (kinds[i] != Ward, (i + phase) % 4));
            for index in order.into_iter().take((available % 4) as usize) {
                lengths[index] += 1;
            }
            // Some wings trade a row between the first two patient rooms.
            // This produces smaller and larger bays on the same ward.
            let mut ward_indices = (0..4).filter(|&i| kinds[i] == Ward);
            if let (Some(a), Some(b)) = (ward_indices.next(), ward_indices.next())
                && ((roll >> (level + 6)) & 1 != 0)
                && lengths[a] >= 5
            {
                lengths[a] -= 1;
                lengths[b] += 1;
            }
            let mut begin = 1;
            for (length, kind) in lengths.into_iter().zip(kinds) {
                add(begin, begin + length - 1, kind, false);
                begin += length + 1;
            }
            if reserves.is_some() && kinds[..2] == [Ward, Ward] {
                fit_open_ward(&mut bays, side, f.half - 3, (roll >> 13) + level as u64);
            }
        } else {
            let a = f.depth / 3;
            let b = 2 * f.depth / 3;
            add(1, a - 1, kinds[0], false);
            add(a + 1, b - 1, kinds[1], false);
            add(b + 1, f.depth - 1, kinds[3], false);
        }
    }
    let mut cells = BTreeMap::new();
    for y in 0..=f.depth {
        for x in -f.half..=f.half {
            let public_door = level == 0 && x == 0 && y == 0;
            let service_door = match service_y {
                Some(crossing) => y == crossing && x == -f.half,
                None => level == 0 && x == 0 && y == f.depth,
            };
            let kind = if public_door || service_door {
                Door
            } else if x.abs() == f.half || y == 0 || y == f.depth {
                Wall
            } else if x.abs() <= 1 || service_y == Some(y) {
                Room(Circulation)
            } else {
                Wall
            };
            cells.insert(f.at(x, y), kind);
        }
    }
    let mut props = vec![];
    for bay in bays {
        for y in bay.begin..=bay.end {
            for x in 3..f.half {
                cells.insert(f.at(bay.side * x, y), Room(bay.kind));
                if let (Some(index), Some(family)) = (reserves.as_deref_mut(), bay.reserve) {
                    index.insert(f.position(bay.side * x, y, level), family);
                }
            }
        }
        let (door_x, door_y) = if bay.service_entry {
            (bay.side * (f.half + 2) / 2, bay.begin - 1)
        } else {
            let door_y = if bay.kind == Examination && f.half == 6 && bay.end == bay.begin + 1 {
                bay.end
            } else {
                (bay.begin + bay.end) / 2
            };
            (bay.side * 2, door_y)
        };
        cells.insert(f.at(door_x, door_y), Door);
        let rows = bay.end - bay.begin + 1;
        let area = rows * (f.half - 3);
        let room_roll = sample(roll, PROGRAM ^ level as u64, bay.side, bay.begin);
        let twin = bay.kind == Ward
            && rows >= 5
            && area >= 35
            && (area >= 42 || room_roll.is_multiple_of(2));
        furnish_bay(f, bay, twin, reserves.is_some(), &mut props);
    }
    if let Some(stair) = stair {
        for p in stair.treads {
            cells.insert(p, Opening);
        }
    }
    props.sort_unstable_by_key(|p| p.point);
    FloorPlan {
        level,
        cells: cells
            .into_iter()
            .map(|(point, kind)| FloorCell { point, kind })
            .collect(),
        props,
        edges: vec![],
    }
}

/// An upper wing with two adjacent ward bays can share one door. A short
/// three-bed bay returns its remaining frontage to a separate linen room.
fn fit_open_ward(bays: &mut Vec<Bay>, side: i32, width: i32, variation: u64) {
    let Some(first) = bays.iter().position(|b| b.side == side && b.kind == Ward) else {
        return;
    };
    let a = bays[first];
    let b = bays[first + 1];
    let rows = b.end - a.begin + 1;
    if b.kind != Ward || b.begin != a.end + 2 || width < 6 || rows < 9 {
        return;
    }
    let triple_rows = if width == 6 { 8 } else { 7 };
    if variation.is_multiple_of(2) && rows >= triple_rows + 3 {
        bays[first].end = a.begin + triple_rows - 1;
        bays[first].open_beds = 3;
        bays[first + 1].begin = a.begin + triple_rows + 1;
        bays[first + 1].kind = Storage;
        bays[first + 1].reserve = Some(SupplyFamily::Wash);
    } else {
        bays[first].end = b.end;
        bays[first].open_beds = 4;
        bays.remove(first + 1);
    }
}

fn furnish_bay(f: Frame, bay: Bay, twin: bool, visitor_aisle: bool, props: &mut Vec<PropSlot>) {
    use PropRole::{BedFoot, Chair, Cot, Counter, Lamp, Shelf, Table};
    // Keep a free working square in front of every anchor. General room-fit
    // can furnish other positions after reserving those working squares.
    let edge = bay.side * (f.half - 1);
    let inward = -bay.side;
    let mut add = |x, y, dx, dy, role| {
        let base = f.at(x, y);
        let face = f.at(x + dx, y + dy);
        let facing = match (face.x - base.x, face.y - base.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            _ => 3,
        };
        props.push(PropSlot {
            point: base,
            role,
            facing,
        });
    };
    // BedFoot carries the second solid cell. Its facing identifies its own
    // cot; every usable fixture has a separate working square.
    if bay.open_beds != 0 {
        let middle = (bay.begin + bay.end) / 2;
        // Opposing bed heads leave a continuous central aisle. Keep the
        // working sides away from the door and the tables on the other side.
        let high = if bay.open_beds == 3 {
            middle + 1
        } else {
            middle + 2
        };
        for (head, along, count) in [
            (edge, inward, 2),
            (3 * bay.side, bay.side, bay.open_beds - 2),
        ] {
            for &(row, work) in [(high, 1), (middle - 2, -1)]
                .iter()
                .take(usize::from(count))
            {
                add(head, row, 0, work, Cot);
                add(head + along, row, -along, 0, BedFoot);
                add(head + along, row - work, along, 0, Table);
            }
        }
        add(edge + 2 * inward, bay.end, 0, -1, Shelf);
        return;
    }
    if twin {
        // Bed heads share the exterior wall. The long axes run inward and
        // each bed's working aisle faces away from the central divider.
        for (row, aisle) in [(bay.begin + 1, -1), (bay.end - 1, 1)] {
            add(edge, row, 0, aisle, Cot);
            add(edge + inward, row, -inward, 0, BedFoot);
            add(edge + 2 * inward, row, inward, 0, Table);
            add(edge + 4 * inward, row, 0, aisle, Chair);
        }
        add(
            edge + 3 * inward,
            (bay.begin + bay.end) / 2,
            inward,
            0,
            Shelf,
        );
        return;
    }
    if bay.kind == Ward {
        add(edge, bay.begin, inward, 0, Cot);
        add(edge, bay.begin + 1, 0, -1, BedFoot);
        if visitor_aisle {
            // The table protects a visitor position beside the foot, separate
            // from the patient's working square beside the head.
            add(edge + 2 * inward, bay.begin + 1, -inward, 0, Table);
        } else {
            add(edge + inward, bay.begin + 1, inward, 0, Table);
        }
        add(edge + 2 * inward, bay.begin + 2, inward, 0, Chair);
        add(edge + 3 * inward, bay.begin, inward, 0, Shelf);
        return;
    }
    if bay.kind == Examination {
        add(edge, bay.begin, 0, 1, Cot);
        add(edge + inward, bay.begin, -inward, 0, BedFoot);
        add(edge + 2 * inward, bay.begin, 0, 1, Counter);
        if bay.end - bay.begin >= 2 {
            add(edge, bay.end, inward, 0, Lamp);
        }
        return;
    }
    let parts: &[PropRole] = match bay.kind {
        Reception => &[Counter, Chair, Chair],
        Nursing => &[Counter, Shelf, Chair],
        Bath => &[Counter, Shelf],
        Storage => &[Shelf, Shelf],
        Staff => &[Table, Chair, Shelf],
        _ => unreachable!(),
    };
    let available = (bay.end - bay.begin + 1) as usize;
    let count = available.min(parts.len());
    for (i, &role) in parts[..count].iter().enumerate() {
        let offset = if count == 1 {
            (bay.end - bay.begin) / 2
        } else {
            i as i32 * (bay.end - bay.begin) / (count as i32 - 1)
        };
        add(edge, bay.begin + offset, inward, 0, role);
    }
}
