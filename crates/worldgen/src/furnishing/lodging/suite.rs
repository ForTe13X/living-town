//! Functional zones over a fitted guest suite. Soft boundaries leave the floor open.
use super::{GuestRoom, fit::step};
use crate::{
    Point, PropSlot, sample,
    storeys::{FloorEdgeKind, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry as MapEntry};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum GuestSuiteLayout {
    Compact,
    Standard,
    Extended,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum GuestFinishTier {
    Serviceable,
    Refined,
    Premium,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum GuestZoneKind {
    Entry,
    Circulation,
    Sleeping,
    Storage,
    Working,
    Seating,
    Media,
    Bathing,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestSuiteZone {
    pub kind: GuestZoneKind,
    /// Floor cells owned by this zone, including its fixture footprints.
    pub cells: Vec<Point>,
    pub fixtures: Vec<Point>,
    /// Working positions can be on the shared route or serve several uses.
    pub contacts: Vec<Point>,
}

impl GuestSuiteZone {
    fn new(kind: GuestZoneKind) -> Self {
        Self {
            kind,
            cells: Vec::new(),
            fixtures: Vec::new(),
            contacts: Vec::new(),
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum GuestDecorKind {
    Stationery,
    DeskReading,
    CeramicAndTree,
    ShelfCollection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestDecor {
    pub support: PropSlot,
    pub kind: GuestDecorKind,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuestSuitePlan {
    pub layout: GuestSuiteLayout,
    pub tier: GuestFinishTier,
    pub guest_area: usize,
    pub bath_area: usize,
    /// Ordered walking line from the guest-side entry to the wet-side threshold.
    pub bath_route: Vec<Point>,
    pub zones: Vec<GuestSuiteZone>,
    pub decorations: Vec<GuestDecor>,
}

pub(super) fn finish_tier(roll: u64) -> GuestFinishTier {
    match sample(roll, 0x3111, 0, 0) % 100 {
        0..26 => GuestFinishTier::Serviceable,
        26..69 => GuestFinishTier::Refined,
        _ => GuestFinishTier::Premium,
    }
}

pub(super) fn fit(
    floor: &FloorPlan,
    room: &GuestRoom,
    guest: &BTreeSet<Point>,
    bath: &BTreeSet<Point>,
    tier: GuestFinishTier,
    roll: u64,
) -> Option<GuestSuitePlan> {
    use GuestZoneKind::*;
    let occupied: BTreeSet<_> = floor
        .props
        .iter()
        .map(|s| s.point)
        .filter(|p| guest.contains(p) || bath.contains(p))
        .collect();
    let bath_route = bath_route(floor, room, guest, &occupied)?;

    let mut zones = BTreeMap::from([
        (Entry, GuestSuiteZone::new(Entry)),
        (Circulation, GuestSuiteZone::new(Circulation)),
        (Bathing, GuestSuiteZone::new(Bathing)),
    ]);
    let mut station = |kind, footprints: &[Point], from, contact| {
        let area = zones
            .entry(kind)
            .or_insert_with(|| GuestSuiteZone::new(kind));
        area.fixtures.extend_from_slice(footprints);
        if (guest.contains(&contact) || bath.contains(&contact))
            && !occupied.contains(&contact)
            && floor.edge_between(from, contact).is_none()
        {
            area.contacts.push(contact);
        }
    };
    for bed in &room.beds {
        station(
            Sleeping,
            &bed.occupied().collect::<Vec<_>>(),
            bed.head,
            bed.approach,
        );
    }
    let mut fixture = |kind, slot: PropSlot| {
        station(
            kind,
            &[slot.point],
            slot.point,
            step(slot.point, slot.facing),
        );
    };
    for (kind, item) in [
        (Sleeping, room.nightstand),
        (Storage, room.wardrobe),
        (Storage, room.bookshelf),
        (Working, room.desk),
        (
            if room.desk.zip(room.chair).is_some_and(|(desk, chair)| {
                let front = step(desk.point, desk.facing);
                front.x.abs_diff(chair.point.x) + front.y.abs_diff(chair.point.y) == 1
                    && floor.edge_between(front, chair.point).is_none()
            }) {
                Working
            } else {
                Seating
            },
            room.chair,
        ),
        (Media, room.television.map(|tv| tv.slot)),
    ] {
        if let Some(item) = item {
            fixture(kind, item);
        }
    }
    for &counter in &room.counters {
        fixture(Storage, counter);
    }
    for bath_fixture in &room.bath {
        fixture(Bathing, bath_fixture.slot);
    }

    let mut owner: BTreeMap<_, _> = bath.iter().map(|&point| (point, Bathing)).collect();
    owner.extend(
        bath_route
            .iter()
            .copied()
            .filter(|p| guest.contains(p))
            .map(|p| (p, Circulation)),
    );
    owner.insert(room.entrance, Entry);
    let mut frontier = VecDeque::new();
    for area in zones.values() {
        for &p in area.fixtures.iter().chain(&area.contacts) {
            if guest.contains(&p)
                && let MapEntry::Vacant(cell) = owner.entry(p)
            {
                cell.insert(area.kind);
                frontier.push_back((p, area.kind));
            }
        }
    }
    while let Some((p, kind)) = frontier.pop_front() {
        for q in (0..4).map(|d| step(p, d)) {
            if guest.contains(&q)
                && floor.edge_between(p, q).is_none()
                && let MapEntry::Vacant(cell) = owner.entry(q)
            {
                cell.insert(kind);
                frontier.push_back((q, kind));
            }
        }
    }
    for &p in guest {
        owner.entry(p).or_insert(Circulation);
    }
    for (point, kind) in owner {
        if let Some(zone) = zones.get_mut(&kind) {
            zone.cells.push(point);
        }
    }
    let clear = guest.difference(&occupied).count();
    let layout = if guest.len() <= 24 || clear <= 15 {
        GuestSuiteLayout::Compact
    } else if guest.len() >= 48
        && clear >= 30
        && (zones.contains_key(&Working) || zones.contains_key(&Seating))
    {
        GuestSuiteLayout::Extended
    } else {
        GuestSuiteLayout::Standard
    };
    let zones = zones
        .into_values()
        .filter_map(|mut area| {
            area.contacts.sort_unstable();
            area.contacts.dedup();
            (!area.cells.is_empty()).then_some(area)
        })
        .collect();
    Some(GuestSuitePlan {
        layout,
        tier,
        guest_area: guest.len(),
        bath_area: bath.len(),
        bath_route,
        zones,
        decorations: displays(room, tier, roll),
    })
}

fn bath_route(
    floor: &FloorPlan,
    room: &GuestRoom,
    guest: &BTreeSet<Point>,
    occupied: &BTreeSet<Point>,
) -> Option<Vec<Point>> {
    if occupied.contains(&room.bath_door)
        || !floor
            .edge_between(room.bath_approach, room.bath_door)
            .is_some_and(|edge| {
                edge.kind
                    == FloorEdgeKind::Door {
                        anchor: room.bath_door,
                    }
            })
    {
        return None;
    }
    let mut previous = BTreeMap::from([(room.entrance, room.entrance)]);
    let mut frontier = VecDeque::from([room.entrance]);
    while let Some(p) = frontier.pop_front() {
        if p == room.bath_approach {
            let mut route = vec![room.bath_door, p];
            let mut at = p;
            while at != room.entrance {
                at = previous[&at];
                route.push(at);
            }
            route.reverse();
            return Some(route);
        }
        for q in (0..4).map(|d| step(p, d)) {
            if guest.contains(&q)
                && !occupied.contains(&q)
                && floor.edge_between(p, q).is_none()
                && let MapEntry::Vacant(cell) = previous.entry(q)
            {
                cell.insert(p);
                frontier.push_back(q);
            }
        }
    }
    None
}

fn displays(room: &GuestRoom, tier: GuestFinishTier, roll: u64) -> Vec<GuestDecor> {
    use GuestDecorKind::*;
    use GuestFinishTier::*;
    let mut sets = Vec::new();
    let clear = |s| room.adornment.is_none_or(|(support, _)| support != s);
    if let Some(support) = room.desk.filter(|&s| !room.desk_lamp && clear(s)) {
        let kind = match (tier, sample(roll, 0x3120, 0, 0) % 4) {
            (Serviceable, _) | (Refined, 0) => Stationery,
            (Premium, 0) => CeramicAndTree,
            _ => DeskReading,
        };
        sets.push(GuestDecor { support, kind });
    }
    if tier == Premium && sets.iter().all(|set| set.kind != CeramicAndTree) {
        // The first counter has the working fittings and the last has the legacy display.
        let spare_counter = if room.counters.len() >= 3 {
            room.counters.get(1).copied()
        } else {
            None
        };
        if let Some(support) = room
            .nightstand
            .filter(|&s| !room.has_lamp && clear(s))
            .or(spare_counter)
        {
            sets.push(GuestDecor {
                support,
                kind: CeramicAndTree,
            });
        }
    }
    if tier != Serviceable
        && let Some(support) = room.bookshelf
    {
        sets.push(GuestDecor {
            support,
            kind: ShelfCollection,
        });
    }
    sets
}
