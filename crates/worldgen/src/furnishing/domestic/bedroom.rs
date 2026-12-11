use crate::{PropRole, PropSlot};

use super::{DomesticFixture, DomesticRole, DomesticRoomVariant, Group, Room, step};

pub(super) fn fit(room: &Room<'_>) -> Option<Group> {
    let mut fittings: Vec<_> = room
        .floor
        .props
        .iter()
        .filter(|prop| prop.role == PropRole::Cot && room.cells.contains(&prop.point))
        .filter_map(|&prop| bed(room, prop))
        .collect();
    let first = fittings.first()?;
    let head = first.point;
    let front = step(head, first.facing);
    let flanks = first.working.iter().filter(|&&p| p != front).count();
    let furnished = flanks == 2 && first.working.contains(&front);

    let mut stands = room.one_cell_candidates(DomesticRole::Nightstand);
    stands.sort_unstable_by_key(|fixture| {
        (
            fixture.point.x.abs_diff(head.x) + fixture.point.y.abs_diff(head.y),
            room.rank(fixture.role, fixture.point, fixture.facing),
            fixture.point,
            fixture.facing,
        )
    });
    if let Some(stand) = stands
        .into_iter()
        .take_while(|s| s.point.x.abs_diff(head.x) + s.point.y.abs_diff(head.y) <= 2)
        .find(|candidate| {
            let mut group = fittings.iter().collect::<Vec<_>>();
            group.push(candidate);
            room.accepts(&group)
        })
    {
        fittings.push(stand);
    }
    if let Some(picture) = room.spare_mount(&fittings, DomesticRole::BedroomPicture, head, 16) {
        fittings.push(picture);
    }
    if let Some(mirror) = room.spare_mount(&fittings, DomesticRole::BedroomMirror, head, 13) {
        fittings.push(mirror);
    }
    Some((
        if furnished {
            DomesticRoomVariant::BedroomFurnished
        } else {
            DomesticRoomVariant::BedroomCompact
        },
        fittings,
    ))
}

fn bed(room: &Room<'_>, prop: PropSlot) -> Option<DomesticFixture> {
    let direction = prop.facing % 4;
    let working: Vec<_> = [direction, (direction + 1) % 4, (direction + 3) % 4]
        .into_iter()
        .filter_map(|facing| {
            let side = step(prop.point, facing);
            room.contact(prop.point, side).then_some(side)
        })
        .collect();
    if working.is_empty() {
        return None;
    }
    let mut fixture = room.fixture(DomesticRole::Bed, prop.point, prop.facing);
    fixture.footprint.push(prop.point);
    fixture.working = working;
    fixture.reused = true;
    Some(fixture)
}
