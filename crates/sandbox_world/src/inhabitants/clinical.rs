//! One worker serves the registered work alcove from its adjoining reserve.
use super::{
    Activity, Person,
    paths::Paths,
    plan::{Plan, offset},
};
use crate::{
    Sandbox, WorldSource,
    stock::{ItemKind, StockContainer},
};
use std::collections::BTreeSet;
use worldgen::{Point, PropSlot, regional::ClinicalAlcove};

pub(super) fn alcoves(source: &WorldSource, building: Point) -> &[ClinicalAlcove] {
    match source {
        WorldSource::Region(region) => region.clinical_alcoves(building),
        _ => &[],
    }
}

const MEDICINES: [ItemKind; 2] = [ItemKind::Bandage, ItemKind::Antiseptic];

pub(super) fn valid_parcel(clinic: Option<&ClinicalAlcove>, person: &Person) -> bool {
    if let Some(a) = clinic
        && person.point != a.public_door
        && person.point != a.store_door
        && !a.work_cells.contains(&person.point)
        && !a.store_cells.contains(&person.point)
    {
        return false;
    }
    match (clinic, person.clinical_source, person.parcel) {
        (Some(a), Some(source), Some(item)) => {
            MEDICINES.contains(&item) && a.shelves.iter().any(|s| s.point == source)
        }
        (Some(_), None, None) | (None, None, _) => true,
        _ => false,
    }
}

fn quantity(bin: &StockContainer, item: ItemKind) -> u16 {
    bin.stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}

pub(super) fn advance(
    world: &mut Sandbox,
    plan: &Plan,
    clinic: &ClinicalAlcove,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
) {
    if p.hold > 0 {
        p.hold -= 1;
        return;
    }
    p.activity = Activity::Waiting;
    let key = plan.key;
    let counter = clinic.counters[0];
    let front = |s: PropSlot| offset(s.point, s.facing);
    let fixtures = clinic
        .shelves
        .iter()
        .map(|s| s.point)
        .chain([counter.point])
        .collect();
    let bins = world.stock_at_points(key.level, &fixtures);
    let Some(receiver) = bins.get(&counter.point) else {
        return;
    };
    let needs = |item| receiver.has_space() && quantity(receiver, item) < 2;
    // Stay within this pair of rooms. Public-floor personnel cannot pick targets
    // here and the worker cannot shortcut through a neighboring patient room.
    let allowed: BTreeSet<_> = clinic
        .work_cells
        .iter()
        .chain(&clinic.store_cells)
        .copied()
        .chain([clinic.public_door, clinic.store_door, p.point])
        .filter(|cell| plan.cells.contains(cell))
        .collect();
    let doors = [clinic.public_door, clinic.store_door];
    let paths = Paths::traverse(
        &allowed,
        None,
        p.point,
        |from, to| {
            !key.visitor_here(world, to)
                && !occupied.contains(&key.at(to))
                && (plan.can_cross(world, from, to)
                    || plan.operating_door(from, to).is_some_and(|door| {
                        doors.contains(&door) && !world.door_locked_at(key.at(door))
                    }))
        },
        false,
    );

    let job = if let Some(item) = p.parcel {
        if needs(item) {
            Some((counter, item))
        } else {
            clinic
                .shelves
                .iter()
                .find(|s| {
                    Some(s.point) == p.clinical_source
                        && bins.get(&s.point).is_some_and(StockContainer::has_space)
                })
                .map(|&s| (s, item))
        }
    } else {
        MEDICINES
            .into_iter()
            .filter(|&item| needs(item))
            .find_map(|item| {
                clinic
                    .shelves
                    .iter()
                    .find(|&&s| {
                        bins.get(&s.point).is_some_and(|b| quantity(b, item) > 0)
                            && paths.get(front(s)).is_some()
                    })
                    .map(|&s| (s, item))
            })
    };
    let goal = if let Some((slot, _)) = job {
        front(slot)
    } else if p.parcel.is_none() {
        // Yield the counter approach and the two thresholds after the stores are in order.
        let Some((_, _, _, side)) = clinic
            .work_cells
            .iter()
            .filter(|q| !doors.contains(q) && **q != front(counter))
            .filter_map(|&q| {
                let (d, _) = paths.get(q)?;
                let openings = (0..4).filter(|&f| allowed.contains(&offset(q, f))).count();
                Some((openings, q != front(clinic.chair), d, q))
            })
            .min()
        else {
            return;
        };
        side
    } else {
        return;
    };
    let Some((distance, step)) = paths.get(goal) else {
        return;
    };
    if distance > 0 {
        let next = offset(p.point, step);
        p.facing = step;
        if let Some(door) = plan.operating_door(p.point, next)
            && !world.door_open_at(key.at(door))
        {
            world.opened_storey_doors.insert(key.at(door));
            world.bump_scenery_revision();
            world.update_hall_sight(true);
            p.activity = Activity::Working;
        } else {
            p.point = next;
            p.activity = Activity::Walking;
        }
        return;
    }
    let Some((slot, item)) = job else {
        return;
    };
    p.facing = (slot.facing + 2) % 4;
    let stand = key.at(p.point);
    let fixture = key.at(slot.point);
    if p.parcel.is_some() {
        if world.deposit_stock(key.building, fixture, stand, item) {
            p.parcel = None;
            p.clinical_source = None;
            if slot.point == counter.point {
                p.deliveries = p.deliveries.saturating_add(1);
                p.jobs = p.jobs.saturating_add(1);
            }
            p.activity = Activity::Working;
        }
    } else if world.withdraw_stock(key.building, fixture, stand, item) {
        p.parcel = Some(item);
        p.clinical_source = Some(slot.point);
        p.activity = Activity::Working;
    }
}
