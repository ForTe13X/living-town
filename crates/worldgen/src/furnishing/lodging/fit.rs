use super::*;
use crate::{
    PropRole, RoomKind,
    hotel::HotelGuest,
    motel::MotelGuest,
    regional::GUEST_SUITE_REGION_GENERATOR_VERSION,
    sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};
use std::collections::{BTreeSet, VecDeque};
mod counters;
mod twins;

pub(crate) fn motel_guest(g: MotelGuest, level: i8) -> HotelGuest {
    HotelGuest {
        level,
        index: g.index,
        entrance: g.entrance,
        outside: g.outside,
        bath_door: g.bath_door,
        bath_approach: g.bath_approach,
        furnishing: g.furnishing,
        terrace_door: None,
    }
}

const DIR: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
pub(super) fn step(p: Point, d: u8) -> Point {
    let (x, y) = DIR[usize::from(d % 4)];
    Point::new(p.x + x, p.y + y)
}
fn dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
fn inward_wall(f: &FloorPlan, p: Point, d: u8) -> bool {
    f.edge_between(p, step(p, d + 2))
        .is_some_and(|e| e.kind == FloorEdgeKind::Wall)
}
fn slot(point: Point, facing: u8, role: PropRole) -> PropSlot {
    PropSlot {
        point,
        facing,
        role,
    }
}

// Cross grid faces in the order a straight segment between tile centres reaches them.
// At a corner either pair of open faces admits the view.
fn sightline(f: &FloorPlan, cells: &BTreeSet<Point>, from: Point, to: Point) -> Option<Vec<Point>> {
    let mut p = from;
    let mut line = vec![from];
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let (mut ix, mut iy) = (0, 0);
    let pass = |a, b| cells.contains(&b) && f.edge_between(a, b).is_none();
    while p != to {
        let x = Point::new(p.x + dx.signum(), p.y);
        let y = Point::new(p.x, p.y + dy.signum());
        let cross_x = (2 * ix + 1) * dy.abs();
        let cross_y = (2 * iy + 1) * dx.abs();
        let next = if p.x == to.x || (p.y != to.y && cross_y < cross_x) {
            iy += 1;
            if !pass(p, y) {
                return None;
            }
            y
        } else if p.y == to.y || cross_x < cross_y {
            ix += 1;
            if !pass(p, x) {
                return None;
            }
            x
        } else {
            let diagonal = Point::new(x.x, y.y);
            if !(pass(p, x) && pass(x, diagonal) || pass(p, y) && pass(y, diagonal)) {
                return None;
            }
            ix += 1;
            iy += 1;
            diagonal
        };
        line.push(next);
        p = next;
    }
    Some(line)
}

pub(crate) fn fit(
    seed: u64,
    version: u32,
    building: &mut BuildingPlan,
    property: Property,
    guests: impl Fn(i8) -> Vec<HotelGuest>,
) {
    let id = building.id;
    let profile = sample(seed, 0x57ab_009f, id.x, id.y);
    let property = match property {
        Property::CompactRoadside if profile % 100 >= 70 => Property::CompactTowerVariant,
        _ => property,
    };
    let Some(model) = building.resolved_storeys.as_mut() else {
        return;
    };
    for f in &mut model.floors {
        let guests = guests(f.level);
        if guests.is_empty() {
            continue;
        }
        let mut protect = BTreeSet::new();
        for edge in &f.edges {
            if !matches!(edge.kind, FloorEdgeKind::Wall) {
                protect.extend([edge.a, edge.b]);
            }
        }
        for s in &model.stairs {
            if s.lower.level == f.level {
                protect.insert(s.lower.point);
                protect.extend(s.treads);
            }
            if s.upper.level == f.level {
                protect.insert(s.upper.point);
                protect.extend(s.treads);
            }
        }
        let service = service_shelf(f, &model.stairs, &protect, profile);
        let property = if property == Property::MotorCourt && f.level == 1 {
            match profile % 100 {
                0..55 => Property::GalleryLampCourt,
                55..82 => Property::GalleryWritingCourt,
                _ => Property::GalleryPrintCourt,
            }
        } else if f.level == 0
            && matches!(
                property,
                Property::GalleryLampCourt | Property::GalleryWritingCourt
            )
        {
            Property::MotorCourt
        } else {
            property
        };
        let units: Vec<_> = guests
            .into_iter()
            .map(|g| {
                let bedroom = f.room_region(g.entrance, |_| true);
                (g, bedroom)
            })
            .collect();
        let twin_plan = twins::allocate(version, property, profile, &units);
        let counters = counters::allocate(version, property, profile, &units, &twin_plan);
        let mut fitted = Vec::with_capacity(units.len());
        for (g, bedroom) in units {
            let roll = sample(
                profile,
                0x57ae_d381 ^ u64::from(f.level as u8),
                g.entrance.x,
                g.entrance.y,
            );
            let bathroom = f.room_region(g.bath_door, |_| true);
            if bedroom.is_empty() || bathroom.is_empty() {
                continue;
            }
            f.props
                .retain(|s| !bedroom.contains(&s.point) && !bathroom.contains(&s.point));
            let tier =
                (version >= GUEST_SUITE_REGION_GENERATOR_VERSION).then(|| suite::finish_tier(roll));
            let region = Room::new(f, &bedroom, &protect, roll);
            let mut room = bedroom_fittings(
                region,
                g,
                property,
                profile,
                twin_plan.get(&g.entrance).copied(),
                counters.get(&g.entrance).copied(),
                tier,
            );
            let bath = Room::new(f, &bathroom, &protect, roll.rotate_left(19));
            bath_fittings(bath, &mut room, property, profile, roll);
            room.service = service;
            room.suite =
                tier.and_then(|tier| suite::fit(f, &room, &bedroom, &bathroom, tier, roll));
            fitted.push(room);
        }
        f.props.sort_unstable_by_key(|s| s.point);
        if !fitted.is_empty() {
            model.lodging.insert(f.level, fitted);
        }
    }
    if let Some(grade) = model.floor(0) {
        building.props = grade.props.clone();
    }
}

fn service_shelf(
    f: &mut FloorPlan,
    stairs: &[crate::storeys::StairFlight],
    protected: &BTreeSet<Point>,
    seed: u64,
) -> Option<PropSlot> {
    let blocked: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
    let eligible = |p| {
        matches!(
            f.cell(p),
            Some(FloorCellKind::Room(RoomKind::Storage | RoomKind::Staff))
        )
    };
    if let Some(s) = f
        .props
        .iter()
        .filter(|s| s.role == PropRole::Shelf && eligible(s.point))
        .find(|s| {
            let front = step(s.point, s.facing);
            eligible(front) && !blocked.contains(&front) && f.edge_between(s.point, front).is_none()
        })
    {
        return Some(*s);
    }
    let mut stops = protected.clone();
    for s in &f.props {
        stops.insert(step(s.point, s.facing));
    }
    let mut choices = Vec::new();
    for c in &f.cells {
        let priority = match c.kind {
            FloorCellKind::Room(RoomKind::Storage) => 0,
            FloorCellKind::Room(RoomKind::Staff) => 1,
            FloorCellKind::Room(RoomKind::Circulation) => 2,
            _ => continue,
        };
        for d in 0..4 {
            let p = c.point;
            let q = step(p, d);
            if !stops.contains(&p)
                && !blocked.contains(&p)
                && !blocked.contains(&q)
                && f.cell(q) == Some(c.kind)
                && f.edge_between(p, q).is_none()
                && inward_wall(f, p, d)
            {
                choices.push((priority, sample(seed, u64::from(d), p.x, p.y), p, d));
            }
        }
    }
    choices.sort_unstable();
    let (_, _, p, d) = choices.into_iter().find(|&(_, _, p, _)| {
        super::super::room_fit::contacts_connected(
            f.passages(stairs),
            p,
            &blocked,
            &BTreeSet::from([p]),
        )
    })?;
    let s = slot(p, d, PropRole::Shelf);
    f.props.push(s);
    Some(s)
}

/// All room cells left empty after each placement stay in a single component.
/// Public doors, windows and the working squares of earlier fittings stay free.
struct Room<'a> {
    f: &'a mut FloorPlan,
    cells: &'a BTreeSet<Point>,
    free: BTreeSet<Point>,
    keep: BTreeSet<Point>,
    seed: u64,
}
impl<'a> Room<'a> {
    fn new(
        f: &'a mut FloorPlan,
        cells: &'a BTreeSet<Point>,
        protect: &BTreeSet<Point>,
        seed: u64,
    ) -> Self {
        Self {
            keep: cells.intersection(protect).copied().collect(),
            free: cells.clone(),
            cells,
            f,
            seed,
        }
    }
    fn clear(&self, p: Point) -> bool {
        self.free.contains(&p) && !self.keep.contains(&p)
    }
    fn can_block(&self, blocked: &[Point]) -> bool {
        if blocked.iter().any(|p| !self.clear(*p)) {
            return false;
        }
        let Some(start) = self.free.iter().copied().find(|p| !blocked.contains(p)) else {
            return false;
        };
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            for d in 0..4 {
                let q = step(p, d);
                if self.free.contains(&q)
                    && !blocked.contains(&q)
                    && self.f.edge_between(p, q).is_none()
                    && seen.insert(q)
                {
                    queue.push_back(q)
                }
            }
        }
        seen.len() + blocked.len() == self.free.len()
    }
    fn add(&mut self, s: PropSlot) {
        self.free.remove(&s.point);
        self.f.props.push(s);
    }
    fn bed(&mut self, prior: Option<&GuestBed>, with_stand: bool, wide: bool) -> Option<GuestBed> {
        let mut choices = Vec::new();
        for &head in &self.free {
            for facing in 0..4 {
                let foot = step(head, facing);
                if !self.clear(head)
                    || !self.clear(foot)
                    || self.f.edge_between(head, foot).is_some()
                {
                    continue;
                }
                for side in [1, 3] {
                    let approach = step(head, facing + side);
                    if !self.free.contains(&approach)
                        || self.f.edge_between(head, approach).is_some()
                    {
                        continue;
                    }
                    let lateral = facing + 4 - side;
                    let h = step(head, lateral);
                    let f = step(foot, lateral);
                    let can_widen = wide
                        && self.clear(h)
                        && self.clear(f)
                        && self.f.edge_between(head, h).is_none()
                        && self.f.edge_between(foot, f).is_none()
                        && self.f.edge_between(h, f).is_none();
                    for companion in std::iter::once(None).chain(can_widen.then_some(Some([h, f])))
                    {
                        let bed = GuestBed {
                            head,
                            foot,
                            companion,
                            facing,
                            approach,
                        };
                        let outer = step(companion.map_or(head, |v| v[0]), lateral);
                        let rank = (
                            wide && companion.is_none(),
                            prior.is_some_and(|b| b.facing != facing),
                            with_stand && !self.clear(outer),
                            !inward_wall(self.f, head, facing),
                            prior.map_or(0, |b| {
                                dist(head, b.head).abs_diff(if wide { 4 } else { 3 })
                            }),
                            sample(
                                self.seed,
                                0xb0 + u64::from(facing + side * 4),
                                head.x,
                                head.y,
                            ),
                            head,
                            facing,
                            approach,
                        );
                        choices.push((rank, bed, outer));
                    }
                }
            }
        }
        choices.sort_unstable_by_key(|(rank, _, _)| *rank);
        let mut fallback = None;
        let mut found = None;
        for (_, bed, outer) in choices {
            let mut parts: Vec<_> = bed.occupied().collect();
            if !self.can_block(&parts) {
                continue;
            }
            if fallback.is_some_and(|b: GuestBed| b.companion.is_some() && bed.companion.is_none())
            {
                break;
            }
            fallback.get_or_insert(bed);
            if with_stand {
                if !self.clear(outer) {
                    continue;
                }
                parts.push(outer);
                if !self.can_block(&parts)
                    || !(0..4).any(|d| {
                        let q = step(outer, d);
                        !parts.contains(&q)
                            && self.free.contains(&q)
                            && self.f.edge_between(outer, q).is_none()
                    })
                {
                    continue;
                }
            }
            found = Some(bed);
            break;
        }
        let bed = found.or(fallback)?;
        self.add_bed(bed);
        Some(bed)
    }
    fn add_bed(&mut self, bed: GuestBed) {
        let towards = (0..4)
            .find(|&d| step(bed.head, d) == bed.approach)
            .unwrap_or(bed.facing);
        self.add(slot(bed.head, towards, PropRole::Cot));
        self.add(slot(bed.foot, (bed.facing + 2) % 4, PropRole::BedFoot));
        if let Some([head, foot]) = bed.companion {
            self.add(slot(head, towards, PropRole::BedFoot));
            self.add(slot(foot, (bed.facing + 2) % 4, PropRole::BedFoot));
        }
        self.keep.insert(bed.approach);
    }
    fn fixture(
        &mut self,
        role: PropRole,
        score: impl Fn(Point, u8) -> Option<u32>,
    ) -> Option<PropSlot> {
        let mut choices = Vec::new();
        for &p in &self.free {
            if !self.clear(p) {
                continue;
            }
            for d in 0..4 {
                let q = step(p, d);
                if self.free.contains(&q)
                    && self.f.edge_between(p, q).is_none()
                    && let Some(rank) = score(p, d)
                {
                    choices.push((
                        rank,
                        !inward_wall(self.f, p, d),
                        !self.keep.contains(&q),
                        sample(self.seed, 0x631 + u64::from(d), p.x, p.y),
                        p,
                        d,
                    ))
                }
            }
        }
        choices.sort_unstable();
        let (_, _, _, _, p, d) = choices
            .into_iter()
            .find(|&(_, _, _, _, p, _)| self.can_block(&[p]))?;
        let s = slot(p, d, role);
        self.add(s);
        self.keep.insert(step(p, d));
        Some(s)
    }
    fn painting(
        &self,
        beds: &[GuestBed],
        away_from_bed: bool,
        tv: Option<GuestTelevision>,
        tall: [Option<PropSlot>; 2],
    ) -> Option<GuestWall> {
        let bed_points: BTreeSet<_> = beds.iter().flat_map(GuestBed::occupied).collect();
        self.cells
            .iter()
            .flat_map(|&p| (0..4).map(move |d| (p, d)))
            .filter(|&(p, d)| {
                inward_wall(self.f, p, d)
                    && (!away_from_bed || !bed_points.contains(&p))
                    && !tv.is_some_and(|s| s.slot.point == p)
                    && tall.iter().flatten().all(|s| s.point != p)
            })
            .min_by_key(|&(p, d)| {
                (
                    !away_from_bed && !bed_points.contains(&p),
                    sample(self.seed, 0x740 + u64::from(d), p.x, p.y),
                )
            })
            .map(|(point, facing)| GuestWall { point, facing })
    }
}

fn chance(seed: u64, channel: u64, percent: u64) -> bool {
    sample(seed, channel, 0, 0) % 100 < percent
}

fn bedroom_fittings(
    mut r: Room<'_>,
    g: HotelGuest,
    property: Property,
    profile: u64,
    twin_plan: Option<GuestTwinFit>,
    counter_bays: Option<usize>,
    tier: Option<GuestFinishTier>,
) -> GuestRoom {
    use Property::*;
    let p = profile % 100;
    let seed = r.seed;
    let (tv_rate, art, light, wardrobe, chair_rate, desk_rate, second) = match property {
        MotorCourt if p < 42 => (94, 91, 90, 8, 98, 91, 9),
        MotorCourt if p < 68 => (14, 29, 22, 19, 96, 70, 19),
        MotorCourt => (65, 48, 65, 23, 97, 72, 14),
        MixedHotel => (
            99,
            if p < 75 { 0 } else { 22 },
            if p < 77 { 0 } else { 35 },
            84,
            54,
            55,
            33,
        ),
        CompactRoadside => (94, 0, 0, 100, 0, 0, 25),
        CompactTowerVariant => (100, 58, 100, 8, 100, 100, 0),
        DiningHotel => (99, 39, 97, 19, 99, 98, 49),
        GalleryLampCourt => (25, 0, 100, 13, 94, 40, 5),
        GalleryWritingCourt => (100, 50, 0, 12, 100, 100, 20),
        GalleryPrintCourt => (0, 100, 68, 14, 90, 30, 12),
    };
    let (twins, twin_fit) = match twin_plan {
        Some(kind @ (GuestTwinFit::SharedDrawers | GuestTwinFit::SharedWritingTable)) => {
            let group = twins::install(&mut r, kind);
            let fit = if group.is_some() {
                kind
            } else {
                GuestTwinFit::Unavailable
            };
            (group, fit)
        }
        _ => (None, GuestTwinFit::NotRequested),
    };
    let mut beds = twins.as_ref().map_or_else(Vec::new, |t| t.beds.to_vec());
    let wants_stand = matches!(
        property,
        CompactRoadside | CompactTowerVariant | GalleryLampCourt
    ) || chance(seed, 0x822, if property == MotorCourt { 93 } else { 98 });
    let wants_pair = twin_plan.is_none() && r.cells.len() >= 22 && chance(seed, 0x821, second);
    // Dining property's two-bed units use singles; its remaining units carry a double.
    let wants_wide = match property {
        DiningHotel => !wants_pair,

        _ => true,
    };
    if beds.is_empty()
        && let Some(bed) = r.bed(None, wants_stand, wants_wide)
    {
        beds.push(bed);
    }
    let access = match property {
        MotorCourt => GuestAccess::OutdoorGrade,
        GalleryLampCourt | GalleryWritingCourt | GalleryPrintCourt => GuestAccess::OutdoorGallery,
        _ => GuestAccess::Corridor,
    };
    let nightstand = if let Some(t) = &twins {
        Some(t.drawers)
    } else if wants_stand {
        r.fixture(PropRole::Table, |p, _| {
            beds.iter()
                .flat_map(|b| {
                    b.occupied()
                        .map(|part| {
                            (
                                part,
                                u32::from(
                                    part != b.head && b.companion.is_none_or(|v| part != v[0]),
                                ),
                            )
                        })
                        .map(|(part, rank)| {
                            ([step(part, b.facing + 1), step(part, b.facing + 3)], rank)
                        })
                })
                .filter_map(|(ends, rank)| ends.contains(&p).then_some(rank))
                .min()
        })
    } else {
        None
    };
    if wants_pair && let Some(bed) = r.bed(beds.first(), false, wants_wide) {
        beds.push(bed);
    }
    let counters =
        counter_bays.map_or_else(Vec::new, |bays| counters::install(&mut r, &beds, bays));
    let has_lamp = match twin_fit {
        GuestTwinFit::SharedDrawers => true,
        GuestTwinFit::SharedWritingTable => false,
        _ => nightstand.is_some() && chance(seed, 0x823, light),
    };
    let mut view = BTreeSet::new();
    let television = if chance(seed, 0x824, tv_rate) {
        let rays: std::collections::BTreeMap<_, _> = r
            .free
            .iter()
            .copied()
            .map(|p| {
                (
                    p,
                    beds.iter()
                        .filter_map(|b| sightline(r.f, r.cells, p, b.head).map(|path| (b, path)))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let target = match property {
            MotorCourt => 2,
            MixedHotel => {
                if chance(seed, 0x847, 25) {
                    5
                } else {
                    6
                }
            }
            CompactRoadside => 4,
            GalleryLampCourt | GalleryWritingCourt | GalleryPrintCourt => 3,
            CompactTowerVariant => 3,
            DiningHotel => {
                if chance(seed, 0x847, 50) {
                    5
                } else {
                    4
                }
            }
        };
        r.fixture(PropRole::Table, |p, d| {
            let (dx, dy) = DIR[usize::from(d)];
            rays[&p]
                .iter()
                .filter_map(|(b, _)| {
                    let x = b.head.x - p.x;
                    let y = b.head.y - p.y;
                    (x * dx + y * dy > 0)
                        .then(|| {
                            b.occupied().map(|t| dist(p, t)).min().map(|nearest| {
                                nearest.abs_diff(target) * 3 + (x * dy - y * dx).unsigned_abs()
                            })
                        })
                        .flatten()
                })
                .min()
        })
        .map(|slot| {
            let (dx, dy) = DIR[usize::from(slot.facing)];
            if let Some((_, ray)) = rays[&slot.point]
                .iter()
                .filter(|(b, _)| {
                    (b.head.x - slot.point.x) * dx + (b.head.y - slot.point.y) * dy > 0
                })
                .min_by_key(|(_, ray)| ray.len())
            {
                view.extend(ray.iter().copied());
            }
            GuestTelevision {
                slot,
                support: match property {
                    CompactRoadside => GuestTvSupport::FloorConsole,
                    GalleryWritingCourt => GuestTvSupport::WritingTable,
                    CompactTowerVariant => GuestTvSupport::Drawers,
                    DiningHotel if chance(seed, 0x84a, 94) => GuestTvSupport::WritingTable,
                    _ => GuestTvSupport::LowStand,
                },
            }
        })
    } else {
        None
    };
    let desk = if let Some(table) = twins.as_ref().and_then(|t| t.writing_table) {
        Some(table)
    } else if chance(seed, 0x825, desk_rate) {
        r.fixture(PropRole::Table, |_, _| Some(0))
    } else {
        None
    };
    let chair = if chance(seed, 0x826, chair_rate) {
        r.fixture(PropRole::Chair, |p, _| {
            Some(desk.map_or(0, |s| dist(p, s.point).abs_diff(1)))
        })
    } else {
        None
    };
    let wardrobe = if chance(seed, 0x827, wardrobe) || nightstand.is_none() && desk.is_none() {
        r.fixture(PropRole::Shelf, |p, _| (!view.contains(&p)).then_some(0))
    } else {
        None
    };
    let bookshelf = if access == GuestAccess::OutdoorGallery
        && chance(
            seed,
            0x858,
            if property == GalleryLampCourt { 38 } else { 12 },
        ) {
        r.fixture(PropRole::Shelf, |p, _| (!view.contains(&p)).then_some(0))
    } else {
        None
    };
    let painting = if chance(seed, 0x828, art) || tier == Some(GuestFinishTier::Premium) {
        r.painting(
            &beds,
            matches!(
                property,
                DiningHotel | GalleryWritingCourt | GalleryPrintCourt
            ),
            television,
            [wardrobe, bookshelf],
        )
    } else {
        None
    };
    let desk_lamp = property == GalleryWritingCourt && desk.is_some();
    let adornment = desk
        .filter(|_| !desk_lamp)
        .or(nightstand.filter(|_| !has_lamp))
        .filter(|_| property != CompactRoadside && chance(seed, 0x829, 35))
        .map(|s| {
            (
                s,
                match (seed >> 42) % 8 {
                    0 => GuestAdornment::MiniatureTree,
                    1 | 2 => GuestAdornment::Pottery,
                    _ => GuestAdornment::WaterSet,
                },
            )
        });
    GuestRoom {
        entrance: g.entrance,
        outside: g.outside,
        bath_door: g.bath_door,
        bath_approach: g.bath_approach,
        access,
        style: property,
        twin_fit,
        beds,
        nightstand,
        has_lamp,
        wardrobe,
        bookshelf,
        counters,
        television,
        chair,
        desk,
        desk_lamp,
        bath: vec![],
        painting,
        mirror: None,
        adornment,
        service: None,
        suite: None,
    }
}

fn bath_fittings(
    mut r: Room<'_>,
    room: &mut GuestRoom,
    property: Property,
    profile: u64,
    roll: u64,
) {
    let bathing = if property == Property::MotorCourt && profile % 100 < 23 {
        GuestBathKind::Shower
    } else {
        GuestBathKind::Tub
    };
    let mut choices: Vec<_> = r.free.iter().copied().filter(|p| r.clear(*p)).collect();
    choices.sort_by_key(|&p| {
        (
            !(0..4).any(|d| inward_wall(r.f, p, d)),
            sample(roll, 0x16ac, p.x, p.y),
        )
    });
    let slots = (1..=3)
        .rev()
        .find_map(|size| bath_group(&r, &choices, size, &mut Vec::new()))
        .unwrap_or_default();
    for (kind, slot) in [GuestBathKind::Sink, GuestBathKind::Toilet, bathing]
        .into_iter()
        .zip(slots)
    {
        if kind == GuestBathKind::Sink
            && chance(
                roll,
                0x832,
                match property {
                    Property::MixedHotel => 35,
                    Property::CompactRoadside => 41,
                    Property::CompactTowerVariant => 100,
                    _ => 91,
                },
            )
            && inward_wall(r.f, slot.point, slot.facing)
        {
            room.mirror = Some(GuestWall {
                point: slot.point,
                facing: slot.facing,
            });
        }
        r.add(slot);
        room.bath.push(GuestBathFixture { slot, kind });
    }
}

/// Fit all wet fixtures together. A compact bathroom can share the same free
/// operating square between the sink, toilet and tub.
fn bath_group(
    r: &Room<'_>,
    available: &[Point],
    size: usize,
    selected: &mut Vec<Point>,
) -> Option<Vec<PropSlot>> {
    if selected.len() == size {
        if !r.can_block(selected) {
            return None;
        }
        let mut slots: Vec<PropSlot> = selected
            .iter()
            .map(|&p| {
                (0..4)
                    .filter(|&d| {
                        let q = step(p, d);
                        r.free.contains(&q)
                            && !selected.contains(&q)
                            && r.f.edge_between(p, q).is_none()
                    })
                    .min_by_key(|&d| {
                        (
                            !inward_wall(r.f, p, d),
                            sample(r.seed, u64::from(d), p.x, p.y),
                        )
                    })
                    .map(|d| slot(p, d, PropRole::Counter))
            })
            .collect::<Option<_>>()?;
        slots.sort_by_key(|s| !inward_wall(r.f, s.point, s.facing));
        return Some(slots);
    }
    for (i, &p) in available.iter().enumerate() {
        if available.len() - i < size - selected.len() {
            break;
        }
        selected.push(p);
        let result = bath_group(r, &available[i + 1..], size, selected);
        selected.pop();
        if result.is_some() {
            return result;
        }
    }
    None
}
