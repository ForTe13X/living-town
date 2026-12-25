use super::{DomesticFixture, DomesticRole, Room, neighbors, step};
use crate::{
    Point, sample,
    storeys::{FloorCellKind, FloorEdgeKind},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const FINISH: u64 = 0x09b1_4b68_2fae_6a02;
const DECOR: u64 = 0x579c_b062_ebdf_6221;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BathFinishTier {
    Serviceable,
    Refined,
    Premium,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BathThreshold {
    pub door: Point,
    /// The side outside the bath. For a tile door this is the door cell itself.
    pub outside: Point,
    pub inside: Point,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BathZoneKind {
    Circulation,
    Vanity,
    Toilet,
    Wet,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BathZone {
    pub kind: BathZoneKind,
    pub cells: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BathAccess {
    pub role: DomesticRole,
    pub fixture: Point,
    /// From the inside of the signed threshold to an existing working side.
    pub cells: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BathServiceWall {
    /// From the backing wall toward the room.
    pub facing: u8,
    /// Contiguous signed backing bays at existing sanitary fixtures.
    pub bays: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BathDecorationKind {
    SoapDish,
    TowelRack,
    ToiletryLedge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BathDecorationSupport {
    VanityRim {
        anchor: Point,
        facing: u8,
        offset_mm: [i16; 3],
        clear_mm: [u16; 2],
    },
    Wall {
        bay: Point,
        facing: u8,
        height_mm: u16,
        clear_mm: [u16; 2],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BathDecoration {
    pub kind: BathDecorationKind,
    pub support: BathDecorationSupport,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DomesticBathPlan {
    pub threshold: BathThreshold,
    pub tier: BathFinishTier,
    pub zones: Vec<BathZone>,
    pub routes: Vec<BathAccess>,
    pub service_walls: Vec<BathServiceWall>,
    pub decorations: Vec<BathDecoration>,
}

pub(super) fn fit(
    room: &Room<'_>,
    anchor: Point,
    fixtures: &[DomesticFixture],
) -> Option<DomesticBathPlan> {
    use BathFinishTier::*;
    let threshold = threshold(room)?;
    let solids: BTreeSet<_> = fixtures
        .iter()
        .flat_map(|fixture| fixture.footprint.iter().copied())
        .collect();
    let working: Vec<_> = fixtures
        .iter()
        .filter(|fixture| fixture_zone(fixture.role).is_some())
        .collect();
    let free: BTreeSet<_> = room.free.difference(&solids).copied().collect();
    let parents = walk(room, threshold.inside, &free);
    let routes = working
        .iter()
        .flat_map(|f| f.working.iter().map(move |&stand| (f, stand)))
        .map(|(f, stand)| {
            Some(BathAccess {
                role: f.role,
                fixture: f.point,
                cells: trace(&parents, threshold.inside, stand)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let key = room.seed ^ u64::from(room.floor.level as u8);
    let tier = match sample(key, FINISH, anchor.x, anchor.y) % 100 {
        0..=41 => Serviceable,
        42..=82 => Refined,
        _ => Premium,
    };
    let zoning = zones(room, threshold.inside, &working, &free, &routes);
    let decorations = decor(
        room,
        fixtures,
        &zoning,
        tier,
        sample(key, DECOR, anchor.x, anchor.y),
    );
    let mut grouped: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (cell, kind) in zoning {
        grouped.entry(kind).or_default().push(cell);
    }
    Some(DomesticBathPlan {
        threshold,
        tier,
        zones: grouped
            .into_iter()
            .map(|(kind, cells)| BathZone { kind, cells })
            .collect(),
        routes,
        service_walls: service_walls(room, &working),
        decorations,
    })
}

fn threshold(room: &Room<'_>) -> Option<BathThreshold> {
    room.entries.iter().find_map(|&inside| {
        neighbors(inside)
            .into_iter()
            .filter(|outside| !room.cells.contains(outside))
            .filter(|outside| !room.reserved.occupied.contains(outside))
            .filter(|&outside| {
                room.floor
                    .cell(outside)
                    .is_some_and(FloorCellKind::walkable)
            })
            .find_map(|outside| {
                let door = match room
                    .floor
                    .edge_between(outside, inside)
                    .map(|edge| edge.kind)
                {
                    Some(FloorEdgeKind::Door { anchor }) => anchor,
                    None if room.floor.cell(outside) == Some(FloorCellKind::Door) => outside,
                    _ => return None,
                };
                Some(BathThreshold {
                    door,
                    outside,
                    inside,
                })
            })
    })
}

fn walk(room: &Room<'_>, start: Point, free: &BTreeSet<Point>) -> BTreeMap<Point, Point> {
    if !free.contains(&start) {
        return BTreeMap::new();
    }
    let mut parents = BTreeMap::from([(start, start)]);
    let mut pending = VecDeque::from([start]);
    while let Some(p) = pending.pop_front() {
        for q in neighbors(p) {
            if free.contains(&q)
                && room.floor.edge_between(p, q).is_none()
                && let std::collections::btree_map::Entry::Vacant(entry) = parents.entry(q)
            {
                entry.insert(p);
                pending.push_back(q);
            }
        }
    }
    parents
}

fn trace(parents: &BTreeMap<Point, Point>, start: Point, mut p: Point) -> Option<Vec<Point>> {
    if !parents.contains_key(&p) {
        return None;
    }
    let mut walk = vec![p];
    while p != start {
        p = *parents.get(&p)?;
        walk.push(p);
    }
    walk.reverse();
    Some(walk)
}

fn fixture_zone(role: DomesticRole) -> Option<BathZoneKind> {
    match role {
        DomesticRole::Vanity => Some(BathZoneKind::Vanity),
        DomesticRole::Toilet => Some(BathZoneKind::Toilet),
        DomesticRole::Tub | DomesticRole::Shower => Some(BathZoneKind::Wet),
        _ => None,
    }
}

fn zones(
    room: &Room<'_>,
    entry: Point,
    fixtures: &[&DomesticFixture],
    free: &BTreeSet<Point>,
    routes: &[BathAccess],
) -> BTreeMap<Point, BathZoneKind> {
    use BathZoneKind::Circulation;
    let mut zones = BTreeMap::from([(entry, Circulation)]);
    let mut frontier = VecDeque::new();
    for f in fixtures {
        let Some(kind) = fixture_zone(f.role) else {
            continue;
        };
        for &tile in &f.footprint {
            zones.insert(tile, kind);
        }
        for &contact in &f.working {
            if let std::collections::btree_map::Entry::Vacant(slot) = zones.entry(contact) {
                slot.insert(kind);
                frontier.push_back((contact, kind));
            }
        }
    }
    for &tile in routes.iter().flat_map(|r| &r.cells) {
        zones.entry(tile).or_insert(Circulation);
    }
    while let Some((p, kind)) = frontier.pop_front() {
        for q in neighbors(p) {
            if free.contains(&q)
                && room.floor.edge_between(p, q).is_none()
                && let std::collections::btree_map::Entry::Vacant(slot) = zones.entry(q)
            {
                slot.insert(kind);
                frontier.push_back((q, kind));
            }
        }
    }
    for &tile in &room.cells {
        zones.entry(tile).or_insert(Circulation);
    }
    zones
}

fn service_walls(room: &Room<'_>, fixtures: &[&DomesticFixture]) -> Vec<BathServiceWall> {
    let mut backed: BTreeSet<_> = fixtures
        .iter()
        .flat_map(|f| f.footprint.iter().map(move |&p| (f.facing, p)))
        .filter(|&(facing, p)| room.solid_wall(p, facing))
        .collect();
    let mut walls = Vec::new();
    while let Some((facing, start)) = backed.pop_first() {
        let mut bays = vec![start];
        for direction in [facing + 1, facing + 3] {
            let mut from = start;
            loop {
                let next = step(from, direction);
                if room.floor.edge_between(from, next).is_some() || !backed.remove(&(facing, next))
                {
                    break;
                }
                bays.push(next);
                from = next;
            }
        }
        bays.sort_unstable();
        walls.push(BathServiceWall { facing, bays });
    }
    walls
}

fn decor(
    room: &Room<'_>,
    fixtures: &[DomesticFixture],
    zones: &BTreeMap<Point, BathZoneKind>,
    tier: BathFinishTier,
    roll: u64,
) -> Vec<BathDecoration> {
    use BathDecorationKind::*;
    use BathDecorationSupport::*;
    use BathFinishTier::*;
    let Some(vanity) = fixtures.iter().find(|f| f.role == DomesticRole::Vanity) else {
        return Vec::new();
    };
    let mut works = Vec::new();
    let rim = BathDecoration {
        kind: SoapDish,
        support: VanityRim {
            anchor: vanity.point,
            facing: vanity.facing,
            offset_mm: [-347, 830, -36],
            clear_mm: [60, 115],
        },
    };
    let soap_on_rim = roll & 1 == 0;
    if soap_on_rim {
        // The right rim is already the stock tray. This is the measured opposite rim.
        works.push(rim);
    }
    let mut walls: Vec<_> = room
        .free
        .iter()
        .flat_map(|&p| (0..4).map(move |face| (p, face)))
        .filter(|&(p, face)| {
            zones[&p] != BathZoneKind::Wet
                && !room.reserved.protects_opening(p)
                && !fixtures
                    .iter()
                    .any(|f| f.point == p || f.footprint.contains(&p))
                && room.solid_wall(p, face)
        })
        .collect();
    walls.sort_unstable_by_key(|&(p, facing)| {
        (
            p.x.abs_diff(vanity.point.x) + p.y.abs_diff(vanity.point.y),
            sample(roll ^ u64::from(facing), DECOR, p.x, p.y),
            p,
            facing,
        )
    });
    let first = match (soap_on_rim, tier) {
        (false, _) => SoapDish,
        (true, Serviceable | Refined) => TowelRack,
        (true, Premium) => ToiletryLedge,
    };
    let second = match tier {
        Serviceable => None,
        Refined if roll & 2 == 0 => Some(TowelRack),
        Refined => None,
        Premium => Some(if first == ToiletryLedge {
            TowelRack
        } else {
            ToiletryLedge
        }),
    };
    for kind in [Some(first), second.filter(|&kind| kind != first)]
        .into_iter()
        .flatten()
    {
        let Some((bay, facing)) = walls.first().copied() else {
            break;
        };
        works.push(BathDecoration {
            kind,
            support: Wall {
                bay,
                facing,
                height_mm: 1220,
                clear_mm: [650, 125],
            },
        });
        walls.retain(|&(p, _)| p != bay);
    }
    // Some small bays have no usable wall face. Keep a supported hygiene object.
    if works.is_empty() {
        works.push(rim);
    }
    works
}
