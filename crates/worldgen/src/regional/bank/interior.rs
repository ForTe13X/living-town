use super::BankOffice;
use crate::{Point, PropRole, PropSlot};

type Place<'a> = &'a dyn Fn(i32, i32, PropRole, i32, i32) -> PropSlot;

#[derive(Default)]
pub(super) struct PublicTerminal {
    pub counter: Vec<PropSlot>,
    pub plant: Option<PropSlot>,
    pub rails: Vec<PropSlot>,
    pub sofa: Option<crate::furnishing::seating::SeatingGroup>,
    pub files: Vec<PropSlot>,
    pub bins: Vec<PropSlot>,
}

pub(super) fn terminal(slot: Place<'_>, props: &mut Vec<PropSlot>) -> PublicTerminal {
    use crate::furnishing::seating::{SeatForm, SeatingGroup};
    use PropRole::{Chair, Counter, LitterBin, MachineFrame, PottedFicus, Table};
    let counter = vec![
        slot(12, 4, Counter, -1, 0),
        slot(12, 5, Counter, -1, 0),
        slot(10, 3, Counter, 0, -1),
        slot(11, 3, Counter, 0, -1),
        slot(9, 6, Counter, -1, 0),
        slot(9, 7, Counter, -1, 0),
        slot(10, 6, Counter, 1, 0),
        slot(10, 7, Counter, 1, 0),
    ];
    // Each divider is two rails and an end post. The fourth sits along the
    // outer edge of the terminal ensemble; the lone post terminates the island.
    let mut rails = Vec::new();
    for x in [4, 6, 8, 12] {
        rails.extend((3..=5).map(|y| slot(x, y, MachineFrame, 1, 0)));
    }
    rails.push(slot(10, 7, MachineFrame, 1, 0));
    let seats = [slot(1, 4, Chair, 1, 0), slot(1, 5, Chair, 1, 0)];
    let table = slot(1, 6, Table, 1, 0);
    let files = vec![slot(14, 8, Counter, -1, 0), slot(14, 9, Counter, -1, 0)];
    let bins = vec![slot(3, 1, LitterBin, 0, 1), slot(13, 7, LitterBin, 0, -1)];
    props.extend(&counter);
    props.extend(seats);
    props.push(table);
    props.extend(&files);
    props.extend(&bins);
    PublicTerminal {
        counter,
        plant: Some(slot(12, 3, PottedFicus, 0, -1)),
        rails,
        sofa: Some(SeatingGroup {
            seats: seats.map(|s| s.point).to_vec(),
            facing: seats[0].facing,
            form: SeatForm::Sofa,
            side_table: None,
            rug: None,
            television: None,
            coffee_table: Some(table),
            variant: 0,
        }),
        files,
        bins,
    }
}

pub(super) fn office(
    roll: u64,
    slot: Place<'_>,
    door: Point,
    props: &mut Vec<PropSlot>,
) -> BankOffice {
    use PropRole::{Chair, Counter, MachineFrame, Shelf, Table};
    let left = 3 + ((roll >> 10) % 3) as i32;
    let reversed = (roll >> 14) & 1 != 0;
    let writing_x = if reversed { left } else { left + 1 };
    let planted_x = if reversed { left + 1 } else { left };
    let desk = [
        slot(planted_x, 18, Table, 0, -1),
        slot(writing_x, 18, Table, 0, -1),
    ];
    let chair = slot(writing_x, 20, Chair, 0, -1);
    let shelf = slot(1, 18, Shelf, 1, 0);
    let files = (!(roll >> 7).is_multiple_of(4)).then(|| slot(10, 20, Counter, -1, 0));
    let secondary_desk = [slot(8, 17, Table, 0, -1), slot(9, 17, Table, 0, -1)];
    let secondary_chair = slot(8, 19, Chair, 0, -1);
    let visitor_chair = slot(8, 15, Chair, 0, 1);
    let visitor_table = [slot(2, 12, Table, 0, 1), slot(3, 12, Table, 0, 1)];
    // The two cubicles leave a passage directly inside the office door. Their
    // low panels are solid at foot level, and neither run occupies a desk aisle.
    let mut partitions: Vec<_> = (2..=5).map(|x| slot(x, 16, MachineFrame, 0, -1)).collect();
    partitions.extend((17..=20).map(|y| slot(7, y, MachineFrame, 1, 0)));
    let records = vec![slot(9, 15, Shelf, 0, 1), slot(10, 15, Shelf, 0, 1)];
    props.extend(desk);
    props.extend([chair, shelf, secondary_chair, visitor_chair]);
    props.extend(files);
    props.extend(secondary_desk);
    props.extend(visitor_table);
    props.extend(&partitions);
    props.extend(&records);
    BankOffice {
        desk,
        chair,
        shelf,
        files,
        secondary_desk,
        secondary_chair,
        visitor_chair,
        visitor_table,
        partitions,
        records,
        door,
    }
}
