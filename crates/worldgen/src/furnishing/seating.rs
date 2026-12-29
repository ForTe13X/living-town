//! Seating groups resolved from actual chair and table slots. Each occupied tile
//! and its working side belong to the same connected room.
mod focal;
mod screen_wall;
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::SEATING_GROUP_REGION_GENERATOR_VERSION as SINCE,
    sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, Passages, StairFlight},
};
use screen_wall::ScreenWall;
use std::collections::{BTreeMap, BTreeSet};
const SALT: u64 = 0x55c1_d933;
use crate::regional::FOCAL_FURNITURE_REGION_GENERATOR_VERSION as FOCAL;
const DELTA: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn step(p: Point, f: u8) -> Point {
    let (dx, dy) = DELTA[usize::from(f % 4)];
    Point::new(p.x + dx, p.y + dy)
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SeatForm {
    Sofa,
    PairedChairs,
    Armchair,
}
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SeatingRug {
    pub cells: Vec<Point>,
    pub facing: u8,
}
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SeatingGroup {
    /// From left to right looking in the direction the occupant faces.
    pub seats: Vec<Point>,
    pub facing: u8,
    pub form: SeatForm,
    pub side_table: Option<Point>,
    pub rug: Option<SeatingRug>,
    pub television: Option<TelevisionFixture>,
    pub coffee_table: Option<PropSlot>,
    pub variant: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TelevisionFixture {
    pub point: Point,
    /// Direction from the screen towards its viewer.
    pub facing: u8,
    /// The device sits on a low table; otherwise it occupies its console cabinet.
    pub low_stand: bool,
}

impl SeatingGroup {
    /// Clear the space from the eyes of seated residents to their fitted CRT.
    /// Low tables can sit in this strip. Extra armchairs and tall pots cannot.
    pub(super) fn viewing_lane(&self) -> BTreeSet<Point> {
        let mut lane = BTreeSet::new();
        if let Some(tv) = self.television {
            let (dx, dy) = DELTA[usize::from(self.facing)];
            for &seat in &self.seats {
                let depth = (tv.point.x - seat.x) * dx + (tv.point.y - seat.y) * dy;
                let lateral = (tv.point.x - seat.x) * dy - (tv.point.y - seat.y) * dx;
                if depth > 0 && lateral.abs() <= 1 {
                    lane.extend((1..=depth).map(|i| Point::new(seat.x + i * dx, seat.y + i * dy)));
                }
            }
        }
        lane
    }

    fn fit_rug(&mut self) {
        self.rug = Some(SeatingRug {
            cells: self
                .seats
                .iter()
                .copied()
                .chain(self.seats.iter().map(|&p| step(p, self.facing)))
                .collect(),
            facing: self.facing,
        });
    }
    /// Extend a living-room rug to six squares when its entire exposed edge
    /// lies within the same room and leaves a free square beside any coffee table.
    fn extend_rug(
        &mut self,
        f: &FloorPlan,
        occupied: &BTreeMap<Point, PropRole>,
        reserved: &BTreeSet<Point>,
    ) {
        let Some(rug) = &mut self.rug else { return };
        let [a, b] = self.seats.as_slice() else {
            return;
        };
        let edge = [*a, *b].map(|p| step(step(p, self.facing), self.facing));
        let continuous = edge.iter().all(|&p| {
            f.cell(p) == Some(FloorCellKind::Room(RoomKind::Living))
                && f.edge_between(step(p, self.facing + 2), p).is_none()
                && (!occupied.contains_key(&p) || self.coffee_table.is_some_and(|s| s.point == p))
        }) && f.edge_between(edge[0], edge[1]).is_none();
        if continuous
            && edge
                .iter()
                .any(|p| !occupied.contains_key(p) && !reserved.contains(p))
        {
            rug.cells.extend(edge);
        }
    }

    /// A small fraction of real side cabinets carry a lamp in the rear-right socket.
    pub fn has_lamp(&self) -> bool {
        self.side_table.is_some_and(|t| {
            sample(u64::from(self.variant), SALT ^ 0xa551, t.x, t.y).is_multiple_of(6)
        })
    }

    /// Analytic zero-clip affordance SDFs for all seats, side table, and coffee table in this group.
    pub fn affordance_sdf(&self) -> Vec<super::affordance::FurnAffordanceSDF> {
        use super::affordance::{FurnAffordanceSDF, FurnKind};
        let seat_kind = match self.form {
            SeatForm::Sofa => FurnKind::Bench,
            SeatForm::PairedChairs | SeatForm::Armchair => FurnKind::Chair,
        };
        let mut out = Vec::with_capacity(self.seats.len() + 2);
        for &seat in &self.seats {
            out.push(FurnAffordanceSDF::for_kind(
                seat_kind,
                [seat.x as f32, 0.0, seat.y as f32],
                self.facing,
            ));
        }
        if let Some(side) = self.side_table {
            out.push(FurnAffordanceSDF::for_kind(
                FurnKind::CafeTable,
                [side.x as f32, 0.0, side.y as f32],
                self.facing,
            ));
        }
        if let Some(coffee) = self.coffee_table {
            out.push(FurnAffordanceSDF::for_kind(
                FurnKind::CafeTable,
                [coffee.point.x as f32, 0.0, coffee.point.y as f32],
                coffee.facing,
            ));
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Row {
    left: Point,
    facing: u8,
    width: u8,
    table: Point,
}
impl Row {
    fn seats(self) -> impl Iterator<Item = Point> {
        let next = step(self.left, self.facing + 1);
        [self.left, next].into_iter().take(usize::from(self.width))
    }
    fn fixtures(self, with_cabinet: bool) -> impl Iterator<Item = PropSlot> {
        self.seats()
            .map(move |point| PropSlot {
                point,
                role: PropRole::Chair,
                facing: self.facing,
            })
            .chain(with_cabinet.then_some(PropSlot {
                point: self.table,
                role: PropRole::Table,
                facing: self.facing,
            }))
    }
    fn group(self, seed: u64, floor: &FloorPlan, with_cabinet: bool) -> SeatingGroup {
        let value = sample(
            seed,
            SALT + floor.level as i64 as u64,
            self.table.x,
            self.table.y,
        );
        SeatingGroup {
            form: if self.width == 1 {
                SeatForm::Armchair
            } else if value.is_multiple_of(31) {
                SeatForm::PairedChairs
            } else {
                SeatForm::Sofa
            },
            variant: ((value >> 8) % 8) as u8,
            side_table: with_cabinet.then_some(self.table),
            television: None,
            coffee_table: None,
            facing: self.facing,
            seats: self.seats().collect(),
            rug: None,
        }
    }
}

fn domestic(building: BuildingKind) -> bool {
    matches!(building, BuildingKind::House | BuildingKind::Apartment)
}

fn private_shop_units(b: &BuildingPlan) -> bool {
    b.kind == BuildingKind::Shop && !b.dwellings.is_empty()
}

fn has_living_room_rug(seed: u64, building: &BuildingPlan, level: i8, anchor: Point) -> bool {
    // The installed sample has a rug on or near a couch in 382/497 isolated
    // couch rooms, 32/192 repeated-unit rooms, and 153/343 other couch rooms.
    let percent = match building.kind {
        BuildingKind::Apartment if building.storeys > 1 && building.dwellings.len() >= 3 => 17,
        BuildingKind::Apartment => 45,
        _ => 77,
    };
    sample(
        seed,
        0x55ae_76e7 ^ u64::from(level as u8),
        anchor.x,
        anchor.y,
    ) % 100
        < percent
}
fn wall_behind(f: &FloorPlan, p: Point, facing: u8) -> bool {
    let back = step(p, facing + 2);
    match f.edge_between(p, back).map(|e| e.kind) {
        Some(FloorEdgeKind::Wall) => true,
        None => {
            f.cell(back) == Some(FloorCellKind::Wall)
                && crate::windows::compact_window_bay(f, back, usize::from((facing + 2) % 4))
                    .is_none()
        }
        _ => false,
    }
}

/// Return the seating represented by this exact floor. Multiple private suites
/// on one level retain separate furniture, rugs and cabinet inventories.
pub fn seating_groups(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> Vec<SeatingGroup> {
    if version >= FOCAL && (domestic(building.kind) || private_shop_units(building))
        || version >= crate::regional::CLINICAL_ALCOVE_REGION_GENERATOR_VERSION
            && building.kind == BuildingKind::Hospital
        || version >= crate::regional::BANK_BRANCH_REGION_GENERATOR_VERSION
            && building.civic_venue() == Some(crate::regional::CivicVenue::Bank)
    {
        return building
            .resolved_storeys
            .as_deref()
            .and_then(|s| s.seating.get(&floor.level))
            .cloned()
            .unwrap_or_default();
    }
    if version < SINCE
        || floor.level < 0
        || (!domestic(building.kind) && building.kind != BuildingKind::Civic)
    {
        return Vec::new();
    }
    let slots: BTreeMap<_, _> = floor.props.iter().map(|s| (s.point, s)).collect();
    let mut claimed = BTreeSet::new();
    let mut rug_rooms = BTreeMap::new();
    let mut groups = Vec::new();
    for (&p, s) in &slots {
        if !domestic(building.kind)
            || s.role != PropRole::Table
            || floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Living))
        {
            continue;
        }
        let mut best = None;
        for side in [1, 3] {
            let seat = step(p, s.facing + side);
            let next = step(seat, s.facing + side);
            let usable = |chair: Point| {
                let front = step(chair, s.facing);
                floor.cell(chair) == floor.cell(p)
                    && !claimed.contains(&chair)
                    && slots
                        .get(&chair)
                        .is_some_and(|c| c.role == PropRole::Chair && c.facing == s.facing)
                    && floor.cell(front) == floor.cell(p)
                    && !slots.contains_key(&front)
                    && floor.edge_between(chair, front).is_none()
            };
            if !usable(seat) || floor.edge_between(p, seat).is_some() {
                continue;
            }
            let pair = usable(next)
                && floor.edge_between(seat, next).is_none()
                && floor
                    .edge_between(step(seat, s.facing), step(next, s.facing))
                    .is_none();
            let left = if side == 3 && pair { next } else { seat };
            let row = Row {
                left,
                facing: s.facing,
                width: if pair { 2 } else { 1 },
                table: p,
            };
            if best.is_none_or(|b: Row| b.width < row.width) {
                best = Some(row);
            }
        }
        if let Some(row) = best {
            claimed.extend(row.seats());
            let room = floor.room_region(row.left, |_| true);
            let anchor = room.first().copied().unwrap_or(row.left);
            let main = row.group(seed, floor, true);
            if has_living_room_rug(seed, building, floor.level, anchor) {
                // Some rooms have several table settings. Center their single rug on a sofa first.
                let candidate = (main.form != SeatForm::Sofa, groups.len());
                let chosen = rug_rooms.entry(anchor).or_insert(candidate);
                *chosen = (*chosen).min(candidate);
            }
            let stairs = building
                .resolved_storeys
                .as_deref()
                .map_or(&[][..], |s| s.stairs.as_slice());
            let additional = companion(
                seed,
                building.kind,
                floor.passages(stairs),
                &room,
                &main,
                row.table,
                None,
            )
            .filter(|s| s.seats.iter().all(|p| !claimed.contains(p)));
            groups.push(main);
            if let Some(s) = additional {
                claimed.extend(s.seats.iter().copied());
                groups.push(s);
            }
        }
    }
    for (_, index) in rug_rooms.into_values() {
        groups[index].fit_rug();
    }
    // Existing office receptions retain their exact seat and service footprint.
    // The public bank can use the same furniture vocabulary as domestic layouts.
    if building.kind == BuildingKind::Civic {
        for (&p, s) in &slots {
            if s.role != PropRole::Chair
                || floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Reception))
            {
                continue;
            }
            let right = step(p, s.facing + 1);
            if claimed.contains(&p)
                || !slots
                    .get(&right)
                    .is_some_and(|q| q.role == PropRole::Chair && q.facing == s.facing)
                || floor.cell(right) != floor.cell(p)
                || floor.edge_between(p, right).is_some()
            {
                continue;
            }
            let a = step(p, s.facing);
            let b = step(right, s.facing);
            if [a, b]
                .iter()
                .any(|x| floor.cell(*x) != floor.cell(p) || slots.contains_key(x))
                || floor.edge_between(a, b).is_some()
                || floor.edge_between(p, a).is_some()
                || floor.edge_between(right, b).is_some()
            {
                continue;
            }
            claimed.extend([p, right]);
            groups.push(SeatingGroup {
                seats: vec![p, right],
                facing: s.facing,
                form: SeatForm::PairedChairs,
                side_table: None,
                television: None,
                coffee_table: None,
                rug: Some(SeatingRug {
                    cells: vec![p, right, a, b],
                    facing: s.facing,
                }),
                variant: (sample(seed, SALT, p.x, p.y) % 8) as u8,
            });
        }
    }
    groups
}

/// Select an occasional seat on the perpendicular side of the sitting area.
/// When installing, the existing chair gets first use. During observation only
/// the installed slots and their actual facings qualify.
fn companion(
    seed: u64,
    kind: BuildingKind,
    routes: Passages<'_>,
    room: &BTreeSet<Point>,
    primary: &SeatingGroup,
    layout_anchor: Point,
    reserved: Option<&BTreeSet<Point>>,
) -> Option<SeatingGroup> {
    let f = routes.floor;
    let roll = sample(seed, SALT ^ 0x99ad, layout_anchor.x, layout_anchor.y);
    let apartment = kind == BuildingKind::Apartment;
    if primary.seats.len() != 2
        || (apartment && (roll >> 4).is_multiple_of(3))
        || roll.is_multiple_of(16)
    {
        return None;
    }
    let pair = room.len() >= 18 && (roll >> 8).is_multiple_of(if apartment { 48 } else { 12 });
    let slots: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, s)).collect();
    let solid: BTreeSet<_> = slots.keys().copied().collect();
    let mut candidates = Vec::new();
    for &left in room {
        for facing in [(primary.facing + 1) % 4, (primary.facing + 3) % 4] {
            let row = Row {
                left,
                facing,
                width: if pair { 2 } else { 1 },
                table: layout_anchor,
            };
            let target = step(primary.seats[0], primary.facing);
            let reach = left.x.abs_diff(target.x) + left.y.abs_diff(target.y);
            if !(1..=5).contains(&reach) {
                continue;
            }
            let (dx, dy) = DELTA[usize::from(facing)];
            if (target.x - left.x) * dx + (target.y - left.y) * dy < 0 {
                continue;
            }
            let mut reuse = 0;
            if !row.seats().all(|p| {
                let front = step(p, facing);
                if !room.contains(&p)
                    || !room.contains(&front)
                    || primary.seats.contains(&p)
                    || primary
                        .seats
                        .iter()
                        .any(|&seat| step(seat, primary.facing) == p)
                    || reserved.is_some_and(|r| r.contains(&p))
                    || slots.contains_key(&front)
                    || f.edge_between(p, front).is_some()
                {
                    return false;
                }
                // A chair facing across a near side table belongs to its own
                // table setting, so it cannot be claimed as a companion.
                if [1, 3].iter().any(|&t| {
                    slots
                        .get(&step(p, facing + t))
                        .is_some_and(|s| s.role == PropRole::Table && s.facing == facing)
                }) {
                    return false;
                }
                match slots.get(&p) {
                    Some(s)
                        if s.role == PropRole::Chair
                            && (reserved.is_some() || s.facing == facing) =>
                    {
                        reuse += 1;
                        true
                    }
                    None => reserved.is_some(),
                    _ => false,
                }
            }) {
                continue;
            }
            let right = step(left, facing + 1);
            if pair
                && (f.edge_between(left, right).is_some()
                    || f.edge_between(step(left, facing), step(right, facing))
                        .is_some())
            {
                continue;
            }
            candidates.push((
                (
                    std::cmp::Reverse(reuse),
                    reach,
                    sample(seed, SALT ^ u64::from(facing), left.x, left.y),
                ),
                row,
            ));
        }
    }
    candidates.sort_unstable_by_key(|(k, _)| *k);
    candidates
        .into_iter()
        .map(|(_, r)| r)
        .find(|r| {
            let added: BTreeSet<_> = r.seats().filter(|p| !solid.contains(p)).collect();
            added.is_empty() || super::room_fit::contacts_connected(routes, r.left, &solid, &added)
        })
        .map(|r| SeatingGroup {
            seats: r.seats().collect(),
            facing: r.facing,
            form: if pair {
                SeatForm::Sofa
            } else {
                SeatForm::Armchair
            },
            side_table: None,
            television: None,
            coffee_table: None,
            rug: None,
            variant: ((roll >> 12) % 8) as u8,
        })
}

fn choose(
    seed: u64,
    routes: Passages<'_>,
    room: &BTreeSet<Point>,
    occupied: &BTreeMap<Point, PropRole>,
    protected: &BTreeSet<Point>,
    program: Option<focal::Program<'_>>,
) -> Option<Row> {
    let f = routes.floor;
    let with_cabinet = program.is_none_or(|p| p.cabinet);
    let mut candidates = Vec::new();
    for &left in room {
        for facing in 0..4 {
            for width in [2, 1] {
                let right = if width == 2 {
                    step(left, facing + 1)
                } else {
                    left
                };
                for table in [step(left, facing + 3), step(right, facing + 1)] {
                    let row = Row {
                        left,
                        facing,
                        width,
                        table,
                    };
                    let mut reused = 0;
                    if !row.fixtures(with_cabinet).all(|s| {
                        let front = step(s.point, facing);
                        if !room.contains(&s.point)
                            || !room.contains(&front)
                            || protected.contains(&s.point)
                            || occupied.contains_key(&front)
                            || f.edge_between(s.point, front).is_some()
                        {
                            return false;
                        }
                        if let Some(&role) = occupied.get(&s.point) {
                            if role != s.role {
                                return false;
                            }
                            reused += 1;
                        }
                        true
                    }) {
                        continue;
                    }
                    let table_seat = if table == step(left, facing + 3) {
                        left
                    } else {
                        right
                    };
                    if (width == 2
                        && (f.edge_between(left, right).is_some()
                            || f.edge_between(step(left, facing), step(right, facing))
                                .is_some()))
                        || (with_cabinet && f.edge_between(table, table_seat).is_some())
                    {
                        continue;
                    }
                    let backed = row.seats().filter(|p| wall_behind(f, *p, facing)).count();
                    let rank =
                        (
                            std::cmp::Reverse(width),
                            std::cmp::Reverse(program.and_then(|p| p.screen_wall).and_then(
                                |wall| wall.screen_ahead(row, f, room, occupied, protected),
                            )),
                            !with_cabinet
                                && [step(left, facing + 3), step(right, facing + 1)]
                                    .iter()
                                    .any(|p| occupied.get(p) == Some(&PropRole::Table)),
                            std::cmp::Reverse(program.is_some_and(|p| {
                                p.room_for_screen(row, room, f, occupied, protected)
                            })),
                            std::cmp::Reverse(backed),
                            std::cmp::Reverse(backed > 0 && matches!(facing, 1 | 2)),
                            std::cmp::Reverse(reused),
                            sample(seed, SALT + u64::from(facing), table.x, table.y),
                            left,
                        );
                    candidates.push((rank, row));
                }
            }
        }
    }
    candidates.sort_unstable_by_key(|(rank, _)| *rank);
    let occupied: BTreeSet<_> = occupied.keys().copied().collect();
    candidates.into_iter().map(|(_, r)| r).find(|row| {
        let newly_blocked: BTreeSet<_> = row
            .fixtures(with_cabinet)
            .map(|s| s.point)
            .filter(|p| !occupied.contains(p))
            .collect();
        newly_blocked.is_empty()
            || super::room_fit::contacts_connected(routes, row.left, &occupied, &newly_blocked)
    })
}

pub(crate) fn furnish(seed: u64, version: u32, b: &mut BuildingPlan) {
    let over_shop = version >= FOCAL && private_shop_units(b);
    if version < SINCE || !(domestic(b.kind) || over_shop) {
        return;
    }
    super::upper_home::fit_shop(version, b);
    let mut storeys = b
        .resolved_storeys
        .take()
        .unwrap_or_else(|| Box::new(crate::storeys::plan_building(b)));
    for f in &mut storeys.floors {
        if f.level < 0 {
            continue;
        }
        let mut occupied: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, s.role)).collect();
        let mut reserved = BTreeSet::from([b.door, b.supply]);
        for d in &b.dwellings {
            if d.entrance.level == f.level {
                reserved.insert(d.entrance.point);
            }
        }
        for s in &storeys.stairs {
            if s.lower.level == f.level || s.upper.level == f.level {
                reserved.extend(s.treads);
                reserved.extend([s.lower.point, s.upper.point]);
            }
        }
        for e in &f.edges {
            let managed_window = e.kind == FloorEdgeKind::Window
                && version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
                && storeys
                    .upper_home
                    .get(&f.level)
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r.frontage.as_ref())
                    .flatten()
                    .any(|bay| {
                        (
                            bay.inside.min(bay.wall.point),
                            bay.inside.max(bay.wall.point),
                        ) == (e.a, e.b)
                    });
            if matches!(e.kind, FloorEdgeKind::Door { .. })
                || (version >= FOCAL && e.kind == FloorEdgeKind::Window && !managed_window)
            {
                reserved.extend([e.a, e.b]);
            }
        }
        for c in &f.cells {
            if c.kind == FloorCellKind::Door {
                reserved.extend((0..4).map(|a| step(c.point, a)));
            }
            if version >= FOCAL
                && c.kind == FloorCellKind::Wall
                && let Some(bay) = b.curtain_bay(seed, f, c.point)
            {
                reserved.insert(bay.inside);
            }
        }
        for s in &f.props {
            reserved.insert(step(s.point, s.facing));
        }
        let mut visited = BTreeSet::new();
        let living: Vec<_> = f
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Living))
            .map(|c| c.point)
            .collect();
        for point in living {
            if visited.contains(&point) {
                continue;
            }
            let room = f.room_region(point, |_| true);
            visited.extend(room.iter().copied());
            let upper_room = storeys
                .upper_home
                .get(&f.level)
                .and_then(|rs| rs.iter().find(|r| r.cells.binary_search(&point).is_ok()));
            let upper_program = upper_room.map(|r| r.program);
            if upper_program == Some(super::upper_home::UpperProgram::StairLanding) {
                continue;
            }
            let sitting = upper_program == Some(super::upper_home::UpperProgram::ShopSitting);
            let screen_wall = upper_room
                .filter(|_| {
                    sitting && version >= crate::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
                })
                .and_then(|r| {
                    Some(ScreenWall {
                        bays: r.frontage.as_deref()?,
                        entry: r.entrance.point,
                    })
                });
            // Keep the pre-window reservations. A chair may sit beneath one
            // curtain only if the original approach geometry also permits it.
            let chair_bays = screen_wall.map(|wall| {
                wall.bays
                    .iter()
                    .map(|b| b.inside)
                    .filter(|p| !reserved.contains(p))
                    .collect::<BTreeSet<_>>()
            });
            if let Some(wall) = screen_wall {
                reserved.extend(wall.bays.iter().map(|bay| bay.inside));
            }
            if over_shop
                && !b.dwellings.iter().any(|u| {
                    u.entrance.level == f.level
                        && room.iter().all(|p| u.cells.binary_search(p).is_ok())
                })
            {
                continue;
            }
            // Repeated studio suites use a sparser program than full houses.
            // Keep each floor's occupants independent even where stacks share XY.
            if room.len() < 8
                || (!sitting
                    && b.kind == BuildingKind::Apartment
                    && b.dwellings.len() >= 3
                    && !sample(seed, SALT + u64::from(f.level as u8), point.x, point.y)
                        .is_multiple_of(3))
            {
                continue;
            }
            let Some(&room_anchor) = room.first() else {
                continue;
            };
            let mut program =
                (version >= FOCAL).then(|| focal::Program::for_room(seed, b, f.level, room_anchor));
            if sitting && let Some(p) = &mut program {
                p.fit_sitting_room();
                p.screen_wall = screen_wall;
            }
            let Some(row) = choose(
                seed,
                f.passages(&storeys.stairs),
                &room,
                &occupied,
                &reserved,
                program,
            ) else {
                continue;
            };
            let place = |slot: PropSlot,
                         f: &mut FloorPlan,
                         occupied: &mut BTreeMap<Point, PropRole>,
                         reserved: &mut BTreeSet<Point>| {
                if occupied.insert(slot.point, slot.role).is_some() {
                    if let Some(old) = f.props.iter_mut().find(|old| old.point == slot.point) {
                        old.facing = slot.facing;
                    } else {
                        f.props.push(slot);
                    }
                } else {
                    f.props.push(slot);
                }
                reserved.insert(step(slot.point, slot.facing));
            };
            for slot in row.fixtures(program.is_none_or(|p| p.cabinet)) {
                place(slot, f, &mut occupied, &mut reserved);
            }
            let mut main = row.group(seed, f, program.is_none_or(|p| p.cabinet));
            // Reserve the television sightline and the low work surface before
            // looking for a secondary chair in a fitted upper sitting room.
            if let Some(p) = program.filter(|p| p.screen_wall.is_some()) {
                p.furnish(
                    f,
                    &storeys.stairs,
                    &room,
                    &mut main,
                    &mut occupied,
                    &mut reserved,
                );
                reserved.extend(main.viewing_lane());
            }
            let extra = screen_wall
                .zip(chair_bays.as_ref())
                .and_then(|(wall, eligible)| {
                    wall.window_chair(seed, f.passages(&storeys.stairs), &room, &main, eligible)
                })
                .or_else(|| {
                    companion(
                        seed,
                        b.kind,
                        f.passages(&storeys.stairs),
                        &room,
                        &main,
                        row.table,
                        Some(&reserved),
                    )
                });
            if let Some(extra) = &extra {
                for &point in &extra.seats {
                    place(
                        PropSlot {
                            point,
                            role: PropRole::Chair,
                            facing: extra.facing,
                        },
                        f,
                        &mut occupied,
                        &mut reserved,
                    );
                }
            }
            if let Some(program) = program {
                if has_living_room_rug(seed, b, f.level, room_anchor) {
                    main.fit_rug();
                }
                if program.screen_wall.is_none() {
                    program.furnish(
                        f,
                        &storeys.stairs,
                        &room,
                        &mut main,
                        &mut occupied,
                        &mut reserved,
                    );
                }
                if version >= crate::regional::HOUSEPLANT_REGION_GENERATOR_VERSION {
                    main.extend_rug(f, &occupied, &reserved);
                }
                let groups = storeys.seating.entry(f.level).or_default();
                groups.push(main);
                groups.extend(extra);
            }
        }
        f.props.sort_unstable_by_key(|s| s.point);
    }
    if let Some(ground) = storeys.floor(0) {
        b.props.clone_from(&ground.props);
    }
    b.resolved_storeys = Some(storeys);
    super::upper_home::finish_shop(seed, version, b);
    if version >= crate::regional::HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION {
        super::activity::furnish(seed, version, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::furnishing::affordance::{FurnKind, MAX_FURN_OBSTACLES};

    #[test]
    fn seating_group_affordance_sdf_covers_seats_and_tables() {
        let group = SeatingGroup {
            seats: vec![Point::new(2, 3), Point::new(3, 3)],
            facing: 0,
            form: SeatForm::Sofa,
            side_table: Some(Point::new(1, 3)),
            rug: None,
            television: None,
            coffee_table: Some(PropSlot {
                point: Point::new(2, 2),
                role: PropRole::Table,
                facing: 2,
            }),
            variant: 0,
        };
        let sdfs = group.affordance_sdf();
        assert_eq!(sdfs.len(), 4);
        assert_eq!(sdfs[0].kind, FurnKind::Bench);
        assert_eq!(sdfs[1].kind, FurnKind::Bench);
        assert_eq!(sdfs[2].kind, FurnKind::CafeTable);
        assert_eq!(sdfs[3].kind, FurnKind::CafeTable);
        assert!(
            sdfs.iter()
                .all(|s| s.is_valid() && s.obstacles.len() <= MAX_FURN_OBSTACLES)
        );

        let chairs = SeatingGroup {
            form: SeatForm::PairedChairs,
            ..group
        };
        let chair_sdfs = chairs.affordance_sdf();
        assert_eq!(chair_sdfs[0].kind, FurnKind::Chair);
        assert!(chair_sdfs[0].slide_rail.is_some());
    }
}
