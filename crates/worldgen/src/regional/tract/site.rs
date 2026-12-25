//! Road, blocks and parcel programs in one cardinal street frame.

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind, district::BuildingLot,
    region::SettlementKind, sample, storeys::FloorCellKind,
};

use super::super::{
    CompactHouseFamily, EstateBuilding, EstateBuildingKind,
    RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION, RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION,
    ResidentialDrive, fringe::compact::CompactHouse,
};

mod homes;

pub(super) const BLOCK: i32 = 56;
const HALF_STREET: i32 = 3;
const SHAPE: u64 = 0xc224_2ba3_85a9_69c3;
const NEIGHBOR_PROGRAM: u64 = 0x852d_4e99_cb16_780b;
const FITTINGS: u64 = 0xd138_3aeb_4d0c_19b7;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TractParcelKind {
    Home,
    Service,
    Commons,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TractTile {
    Street,
    Sidewalk,
    Path,
    Lawn,
    Meadow,
    Planting,
    ParkBench { facing: [i32; 2] },
    PavilionPost,
    Wall,
    Door,
    Room(RoomKind),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TractBlock {
    pub index: usize,
    pub min: Point,
    pub max: Point,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TractParcel {
    pub id: Point,
    pub kind: TractParcelKind,
    pub donor: Option<Point>,
    pub approach: Point,
    /// Direction from the threshold (or park walk) into the parcel.
    pub forward: [i32; 2],
    pub min: Point,
    pub max: Point,
    pub(in crate::regional) compact: Option<CompactHouseFamily>,
    pub(in crate::regional) plan: Option<BuildingPlan>,
    pub(in crate::regional) donor_lot: Option<BuildingLot>,
    pub(in crate::regional) path: (Point, Point),
}

impl TractParcel {
    pub fn plan(&self) -> Option<BuildingPlan> {
        self.plan.clone()
    }

    pub fn compact_family(&self) -> Option<CompactHouseFamily> {
        self.compact
    }

    /// The owned residential route between the sidewalk and the grade threshold.
    pub fn residential_walk_contains(&self, point: Point) -> bool {
        self.compact.is_some() && within(point, self.path.0, self.path.1)
    }

    pub fn donor_tiles(&self) -> impl Iterator<Item = Point> + '_ {
        self.donor_lot
            .into_iter()
            .flat_map(BuildingLot::footprint_tiles)
    }

    pub(in crate::regional) fn donor_lot(&self) -> Option<BuildingLot> {
        self.donor_lot
    }

    pub(in crate::regional) fn plan_ref(&self) -> Option<&BuildingPlan> {
        self.plan.as_ref()
    }

    pub(in crate::regional) fn floor_cell(&self, point: Point) -> Option<FloorCellKind> {
        self.plan_ref()?
            .resolved_storeys
            .as_ref()?
            .floor(0)?
            .cell(point)
    }

    pub(in crate::regional) fn blocks_ground(&self, point: Point) -> bool {
        self.floor_cell(point) == Some(FloorCellKind::Opening)
            || self.plan_ref().is_some_and(|plan| {
                plan.props.iter().any(|prop| prop.point == point)
                    || plan.domestic_blocks_at(0, point)
            })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SettlementTract {
    pub id: Point,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub road: [u32; 2],
    /// Last tile of the existing road on the new street centerline.
    pub access: Point,
    pub forward: [i32; 2],
    pub min: Point,
    /// Exclusive maximum of the original subdivision. New commercial streets
    /// are indexed by their occupied tiles, preserving older land reservations.
    pub max: Point,
    pub blocks: Vec<TractBlock>,
    pub parcels: Vec<TractParcel>,
    pub(in crate::regional) compounds: Vec<super::TractCompound>,
    pub park: Option<crate::regional::NeighborhoodPark>,
    pub(super) frame: Frame,
    /// Added commercial streets beyond the original subdivision.
    pub commercial_streets: Vec<crate::regional::CommercialStreet>,
    pub(super) extension: std::collections::BTreeMap<Point, TractTile>,
    public_approach: Vec<Point>,
    residential_drives: Vec<ResidentialDrive>,
    pub(super) infill_paths: std::collections::BTreeSet<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Frame {
    pub center: Point,
    pub forward: [i32; 2],
    pub shoulders: [i32; 7],
    pub start: i32,
    pub count: usize,
}

impl Frame {
    pub(super) fn world(self, across: i32, along: i32) -> Point {
        orient(self.center, self.forward, across, along)
    }

    fn local(self, point: Point) -> (i32, i32) {
        let [dx, dy] = self.forward;
        let x = point.x - self.center.x;
        let y = point.y - self.center.y;
        (x * dy - y * dx, x * dx + y * dy)
    }

    pub(super) fn bounds(self) -> (Point, Point) {
        bounds(
            self.world(-59, self.shoulders.into_iter().min().unwrap_or(0) + 1),
            self.world(59, self.start + 2 * BLOCK - 1),
        )
    }

    pub(super) fn street(self, x: i32, y: i32) -> bool {
        x.abs() <= HALF_STREET
            && (self.shoulders[(x + HALF_STREET) as usize] + 1..self.start + 2 * BLOCK).contains(&y)
    }

    pub(super) fn owns(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        if self.street(x, y) {
            return true;
        }
        if !(4..=59).contains(&x.abs()) || !(self.start..self.start + 2 * BLOCK).contains(&y) {
            return false;
        }
        self.count == 4 || x <= 0 || y < self.start + BLOCK
    }

    pub(super) fn area(self) -> impl Iterator<Item = Point> {
        let (min, max) = self.bounds();
        (min.y..max.y).flat_map(move |y| {
            (min.x..max.x)
                .map(move |x| Point::new(x, y))
                .filter(move |&p| self.owns(p))
        })
    }

    fn rect(self, x: i32, y: i32, end_x: i32, end_y: i32) -> (Point, Point) {
        bounds(self.world(x, y), self.world(end_x, end_y))
    }
}

impl SettlementTract {
    pub(super) fn new(
        seed: u64,
        version: u32,
        frame: Frame,
        road: [u32; 2],
        tier: SettlementKind,
        donors: Option<&[BuildingLot]>,
        mut public_approach: Vec<Point>,
    ) -> Self {
        let (min, max) = frame.bounds();
        let shoulders = frame.shoulders[HALF_STREET as usize];
        let access = frame.world(0, shoulders);
        public_approach.extend((1..=shoulders).map(|step| frame.world(0, step)));
        let mut blocks = Vec::new();
        let mut parcels = Vec::new();
        let mut residential_drives = Vec::new();
        let mut donors = donors.map(|lots| lots.iter().copied());
        for (index, (sign, row)) in [(-1, 0), (1, 0), (-1, 1), (1, 1)]
            .into_iter()
            .take(frame.count)
            .enumerate()
        {
            let front = frame.start + row * BLOCK;
            let (min, max) = frame.rect(sign * 4, front, sign * 59, front + BLOCK - 1);
            blocks.push(TractBlock { index, min, max });
            let [dx, dy] = frame.forward;
            let inward = [sign * dy, -sign * dx];
            if index + 1 == frame.count {
                let suite = frame.world(sign * 12, front + 16);
                let origin = orient(suite, inward, -7, 0);
                let mut service =
                    EstateBuilding::new(EstateBuildingKind::Office, origin, inward, 14, 12, false)
                        .plan();
                service.kind = BuildingKind::Civic;
                let approach = frame.world(sign * 11, front + 16);
                let (min, max) = frame.rect(sign * 6, front + 5, sign * 36, front + 28);
                parcels.push(TractParcel {
                    id: service.id,
                    kind: TractParcelKind::Service,
                    donor: None,
                    approach,
                    forward: inward,
                    min,
                    max,
                    compact: None,
                    plan: Some(service),
                    donor_lot: None,
                    path: frame.rect(sign * 6, front + 15, sign * 11, front + 17),
                });
                let (min, max) = frame.rect(sign * 6, front + 30, sign * 50, front + 52);
                let id = frame.world(sign * 28, front + 41);
                parcels.push(TractParcel {
                    id,
                    kind: TractParcelKind::Commons,
                    donor: None,
                    approach: id,
                    forward: inward,
                    min,
                    max,
                    compact: None,
                    plan: None,
                    donor_lot: None,
                    path: frame.rect(sign * 6, front + 40, sign * 28, front + 42),
                });
                continue;
            }
            let neighbors = sample(seed, NEIGHBOR_PROGRAM, min.x, min.y);
            let mut first_house: Option<CompactHouse> = None;
            let mut house_forms = [None; 2];
            for (slot, offset) in [16, 40].into_iter().enumerate() {
                let donor = donors.as_mut().and_then(Iterator::next);
                let roll = sample(
                    seed,
                    SHAPE,
                    frame.center.x,
                    frame.center.y + index as i32 * 7 + slot as i32,
                );
                let setback =
                    10 + (roll % 4) as i32 + i32::from(tier == SettlementKind::Village) * 2;
                let (min, max) = frame.rect(
                    sign * 6,
                    front + offset - 11,
                    sign * 45,
                    front + offset + 11,
                );
                // Small streets have a nominal 21 m center pitch, adjusted by
                // up to three metres. The complete fitted shell must stay in
                // the original reserved plot, including any side wing.
                let nominal = [17, 38][slot];
                let preference = nominal + ((roll >> 14) % 7) as i32 - 3;
                let (offset, id, mut house, mut plan) = [preference, nominal, offset]
                    .into_iter()
                    .find_map(|offset| {
                        let id = frame.world(sign * setback, front + offset);
                        let house = CompactHouse::new(seed, id, 25);
                        let plan = house.plan(id, inward);
                        plan.tiles
                            .iter()
                            .all(|&point| within(point, min, max))
                            .then_some((offset, id, house, plan))
                    })
                    .unwrap_or_else(|| {
                        let id = frame.world(sign * setback, front + offset);
                        let house = CompactHouse::new(seed, id, 25);
                        let plan = house.plan(id, inward);
                        (offset, id, house, plan)
                    });
                let draw = neighbors % 100;
                if let Some(previous) = first_house {
                    if draw < 40 {
                        let same_grade = draw < 30;
                        let variant =
                            previous.neighbor_variant(!same_grade, (neighbors >> 18) % 100 < 24);
                        let fitted = variant.plan(id, inward);
                        if fitted.tiles.iter().all(|&point| within(point, min, max)) {
                            house = variant;
                            plan = fitted;
                        }
                    }
                } else {
                    first_house = Some(house);
                }
                orient_fittings(seed, &mut plan);
                house_forms[slot] = Some(house);
                let path = frame.rect(
                    sign * 6,
                    front + offset - 1,
                    sign * (setback - 1),
                    front + offset + 1,
                );
                parcels.push(TractParcel {
                    id,
                    kind: TractParcelKind::Home,
                    donor: donor.map(|lot| lot.door),
                    approach: frame.world(sign * (setback - 1), front + offset),
                    forward: inward,
                    min,
                    max,
                    compact: Some(house.family),
                    path,
                    plan: Some(plan),
                    donor_lot: donor,
                });
            }
            if version >= RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION
                && let [Some(first), Some(second)] = house_forms
            {
                let pair_start = parcels.len() - 2;
                let drives = homes::fit_pair(
                    seed,
                    version >= RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION,
                    homes::HomeRow {
                        frame,
                        tier,
                        sign,
                        front,
                    },
                    [first, second],
                    &mut parcels[pair_start..],
                );
                residential_drives.extend(drives.into_iter().flatten());
            }
        }
        Self {
            id: frame.world(0, frame.start),
            settlement: road[0],
            tier,
            road,
            access,
            forward: frame.forward,
            min,
            max,
            blocks,
            parcels,
            compounds: Vec::new(),
            frame,
            extension: Default::default(),
            commercial_streets: Vec::new(),
            park: None,
            public_approach,
            residential_drives,
            infill_paths: Default::default(),
        }
    }

    pub fn compounds(&self) -> &[super::TractCompound] {
        &self.compounds
    }

    pub fn street_centerline(&self) -> Vec<Point> {
        (self.frame.shoulders[HALF_STREET as usize] + 1..self.frame.start + 2 * BLOCK)
            .map(|y| self.frame.world(0, y))
            .collect()
    }

    pub fn road_approach(&self) -> &[Point] {
        &self.public_approach
    }

    pub fn residential_drives(&self) -> &[ResidentialDrive] {
        &self.residential_drives
    }

    pub fn tile(&self, point: Point) -> Option<TractTile> {
        use TractTile::*;
        if let Some(&role) = self.extension.get(&point) {
            return Some(role);
        }
        if let Some(role) = self.park.as_ref().and_then(|park| park.tile(point)) {
            return Some(role);
        }
        let frame = self.frame;
        if !within(point, self.min, self.max) || !frame.owns(point) {
            return None;
        }
        let (x, y) = frame.local(point);
        if frame.street(x, y) {
            return Some(Street);
        }
        if x.abs() <= 5 {
            return Some(Sidewalk);
        }
        // A transverse footpath gives the two block rows independent addresses
        // and leaves an open pedestrian connection to each side of the street.
        if (frame.start + BLOCK - 2..frame.start + BLOCK + 2).contains(&y) && x.abs() <= 45 {
            return Some(Path);
        }
        if let Some(tile) = self
            .compounds
            .iter()
            .find_map(|site| site.outdoor_tile(point))
        {
            return Some(tile);
        }
        if self
            .residential_drives
            .iter()
            .any(|drive| drive.on_pad(point))
        {
            return Some(Path);
        }
        for parcel in &self.parcels {
            if !within(point, parcel.min, parcel.max) {
                continue;
            }
            if let Some(cell) = parcel.floor_cell(point) {
                return Some(match cell {
                    FloorCellKind::Wall => Wall,
                    FloorCellKind::Door => Door,
                    FloorCellKind::Room(room) => Room(room),
                    FloorCellKind::Opening => Room(RoomKind::Circulation),
                });
            }
            if within(point, parcel.path.0, parcel.path.1) || self.infill_paths.contains(&point) {
                return Some(Path);
            }
            if parcel.kind == TractParcelKind::Commons && x.abs() == 48 && y.rem_euclid(7) == 0 {
                return Some(Planting);
            }
            return Some(Lawn);
        }
        Some(Meadow)
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, TractTile)> + '_ {
        self.frame
            .area()
            .filter_map(|p| self.tile(p).map(|tile| (p, tile)))
            .chain(self.extension.iter().map(|(&p, &t)| (p, t)))
    }

    pub(super) fn parcel_at(&self, point: Point) -> Option<&TractParcel> {
        self.parcels
            .iter()
            .find(|p| within(point, p.min, p.max) && p.floor_cell(point).is_some())
    }
}

fn orient(origin: Point, [dx, dy]: [i32; 2], x: i32, y: i32) -> Point {
    Point::new(origin.x + x * dy + y * dx, origin.y - x * dx + y * dy)
}

fn orient_fittings(seed: u64, plan: &mut BuildingPlan) {
    let Some(interior) = &mut plan.resolved_storeys else {
        return;
    };
    for floor in &mut interior.floors {
        for prop in &mut floor.props {
            if matches!(prop.role, PropRole::Table | PropRole::Lamp)
                && sample(
                    seed,
                    FITTINGS ^ floor.level as u64,
                    prop.point.x,
                    prop.point.y,
                ) & 1
                    != 0
            {
                prop.facing ^= 2;
            }
        }
    }
    if let Some(grade) = interior.floor(0) {
        plan.props.clone_from(&grade.props);
    }
}

fn bounds(a: Point, b: Point) -> (Point, Point) {
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    )
}

pub(in crate::regional) fn within(p: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&p.x) && (min.y..max.y).contains(&p.y)
}
