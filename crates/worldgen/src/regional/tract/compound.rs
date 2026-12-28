//! Independently owned shops and flats fit to one tract service plot.
mod compact;
mod displays;
mod highstreet;
mod plans;

pub use crate::district::SourceFrontage;
pub use displays::{ShopDisplay, ShopDisplayKind, ShopWindow};
pub(in crate::regional) use highstreet::HighStreetAtlas;
pub use highstreet::{
    HardwareFit, HighStreetCover, HighStreetDoorFrame, HighStreetFacade, HighStreetFacadeBay,
    HighStreetFacadeOpening, HighStreetFacadeSide, HighStreetPlant, HighStreetPlantKind,
    HighStreetStudy, SideReceiving,
};

use super::{RegionalWorld, SettlementTract, TractParcel, TractParcelKind, TractTile};
use crate::{BuildingKind, Point, sample};
use std::ops::Range;

const PROGRAM: u64 = 0x736d_2e12_e76c_a410;
const REAR_WALL: i32 = 14;
const APRON_END: i32 = 20;
const PARKING_END: i32 = 26;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TractShopKind {
    Produce,
    Stationery,
    Hardware,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TractShop {
    pub entrance: Point,
    pub receiving: Point,
    pub counter: Point,
    pub counter_side: Point,
    pub stock: Point,
    pub stock_side: Point,
}

/// The signed grade allocation retained for each current member of the compound.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CompoundAddress {
    pub entrance: Point,
    pub outside: Point,
    pub min: Point,
    /// Exclusive maximum of the member's plot.
    pub max: Point,
}

/// The two original land allocations and the owners projected onto that land.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HighStreetParcels {
    pub sources: [SourceFrontage; 2],
    pub addresses: [CompoundAddress; 3],
}

/// Physical street connection and donor of an ordinary compound.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HighStreetFrontage {
    pub former_yard: Point,
    pub parcels: Option<HighStreetParcels>,
    pub sidewalk: Point,
    pub street: Point,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TractCompound {
    /// The host address is the stable compound key.
    pub id: Point,
    /// Direction from the street toward the rear of the parcel.
    pub forward: [i32; 2],
    pub produce: TractShop,
    pub stationery: TractShop,
    pub lobby: Point,
    pub lobby_mail: Point,
    pub lobby_light: Point,
    pub covered_landing: Vec<Point>,
    pub canopy_posts: [Point; 2],
    pub bench: Option<Point>,
    pub service_lane: Vec<Point>,
    pub receiving_apron: Vec<Point>,
    pub public_approach: Vec<Point>,
    pub parking_bays: [Point; 2],
    pub displays: Vec<ShopDisplay>,
    /// Public glazing aligned with the additional forward retail fixtures.
    pub shop_windows: Vec<ShopWindow>,
    pub highstreet_frontage: Option<HighStreetFrontage>,
    pub side_receiving: Option<SideReceiving>,
    pub hardware: Option<HardwareFit>,
    compact: bool,
    bounds: (Point, Point),
    pub(in crate::regional) parking_pavement: Vec<Point>,
}

impl TractCompound {
    /// The operating program of either independently addressed shop.
    pub fn shop_kind(&self, id: Point) -> Option<TractShopKind> {
        if self.produce.entrance == id {
            Some(TractShopKind::Produce)
        } else if self.stationery.entrance == id {
            Some(if self.hardware.is_some() {
                TractShopKind::Hardware
            } else {
                TractShopKind::Stationery
            })
        } else {
            None
        }
    }

    /// A narrow frontage program with a separate lobby, two shops and a service lane.
    pub fn is_compact(&self) -> bool {
        self.compact
    }

    pub(in crate::regional) fn is_member(&self, id: Point) -> bool {
        [self.produce.entrance, self.stationery.entrance, self.lobby].contains(&id)
    }

    pub(in crate::regional) fn outdoor_tile(&self, at: Point) -> Option<TractTile> {
        if self.canopy_posts.contains(&at) {
            return Some(TractTile::PavilionPost);
        }
        if self.bench == Some(at) {
            let [dx, dy] = self.forward;
            return Some(TractTile::ParkBench { facing: [-dx, -dy] });
        }
        if self
            .side_receiving
            .as_ref()
            .is_some_and(|access| access.paved(at))
        {
            return Some(TractTile::Path);
        }
        [
            &self.covered_landing,
            &self.service_lane,
            &self.receiving_apron,
            &self.public_approach,
        ]
        .into_iter()
        .any(|region| region.binary_search(&at).is_ok())
        .then_some(TractTile::Path)
    }
}

impl RegionalWorld {
    pub fn tract_compounds(&self) -> impl Iterator<Item = &TractCompound> {
        self.settlement_tracts()
            .iter()
            .flat_map(|tract| &tract.compounds)
    }

    /// Compounds redeveloped from ordinary HighStreet parcels outside planned tracts.
    pub fn highstreet_compounds(&self) -> impl Iterator<Item = &TractCompound> {
        self.highstreet.compounds()
    }

    pub fn compound_for_building(&self, id: Point) -> Option<&TractCompound> {
        self.highstreet.for_building(id).or_else(|| {
            self.settlement_tract_at(id)?
                .compounds
                .iter()
                .find(|site| site.is_member(id))
        })
    }

    /// The compound on the grade reservation or its fitted landscape.
    pub fn compound_at(&self, point: Point) -> Option<&TractCompound> {
        self.highstreet.compound_at(point).or_else(|| {
            let tract = self.settlement_tract_at(point)?;
            let owner = tract
                .parcels
                .iter()
                .find(|p| p.floor_cell(point).is_some())
                .map(|p| p.id);
            tract.compounds.iter().find(|site| {
                site.outdoor_tile(point).is_some()
                    || site.parking_pavement.binary_search(&point).is_ok()
                    || owner.is_some_and(|id| site.is_member(id))
            })
        })
    }

    pub fn compounds_in_chunk(
        &self,
        coord: crate::ChunkCoord,
    ) -> impl Iterator<Item = &TractCompound> {
        self.highstreet
            .compounds_in_chunk(coord)
            .chain(self.tract_compounds().filter(move |site| {
                let (min, max) = site.bounds;
                let first = min.chunk();
                let last = Point::new(max.x - 1, max.y - 1).chunk();
                (first.x..=last.x).contains(&coord.x) && (first.y..=last.y).contains(&coord.y)
            }))
    }

    /// A compound's exterior fixture or circulation surface at grade.
    pub fn compound_tile(&self, point: Point) -> Option<TractTile> {
        self.highstreet
            .compound_at(point)
            .and_then(|site| site.outdoor_tile(point))
            .or_else(|| {
                self.settlement_tract_at(point)?
                    .compounds
                    .iter()
                    .find_map(|site| site.outdoor_tile(point))
            })
    }

    pub fn tract_shop_kind(&self, id: Point) -> Option<TractShopKind> {
        self.compound_for_building(id)?.shop_kind(id)
    }

    pub fn tract_compound_owner_on(&self, point: Point, level: i8) -> Option<Point> {
        if self.highstreet.contains(point) {
            return self.highstreet.owner_on(point, level);
        }
        if level <= 0 {
            return None;
        }
        let tract = self.settlement_tract_at(point)?;
        tract.compounds.iter().find_map(|c| {
            tract
                .parcels
                .iter()
                .find(|p| p.id == c.lobby)?
                .plan_ref()?
                .resolved_storeys
                .as_ref()?
                .floor(level)?
                .cell(point)?;
            Some(c.lobby)
        })
    }
}

#[derive(Clone, Copy)]
struct ParcelFrame {
    origin: Point,
    forward: [i32; 2],
    mirror: i32,
}

impl ParcelFrame {
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.forward;
        Point::new(
            self.origin.x + self.mirror * x * dy + y * dx,
            self.origin.y - self.mirror * x * dx + y * dy,
        )
    }

    fn bounds(self, area: &Rect) -> (Point, Point) {
        let a = self.at(area.x.start, area.y.start);
        let b = self.at(area.x.end - 1, area.y.end - 1);
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }

    fn points(self, area: &Rect) -> Vec<Point> {
        sorted(area.cells().map(|(x, y)| self.at(x, y)))
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Rect {
    x: Range<i32>,
    y: Range<i32>,
}

impl Rect {
    fn new(x: Range<i32>, y: Range<i32>) -> Self {
        Self { x, y }
    }

    fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.y
            .clone()
            .flat_map(|y| self.x.clone().map(move |x| (x, y)))
    }

    fn boundary(&self, x: i32, y: i32) -> bool {
        x == self.x.start || x == self.x.end - 1 || y == self.y.start || y == self.y.end - 1
    }
}

fn sorted(points: impl IntoIterator<Item = Point>) -> Vec<Point> {
    let mut result: Vec<_> = points.into_iter().collect();
    result.sort_unstable();
    result.dedup();
    result
}

fn local(p: Point, forward: [i32; 2]) -> (i32, i32) {
    let [dx, dy] = forward;
    (p.x * dy - p.y * dx, p.x * dx + p.y * dy)
}

fn fit(
    seed: u64,
    version: u32,
    tract: &SettlementTract,
    parcel: &TractParcel,
) -> Option<(TractCompound, [TractParcel; 3])> {
    let standard = Program::draw(sample(seed, PROGRAM, parcel.id.x, parcel.id.y));
    let try_fit = |program| fit_program(seed, version, tract, parcel, program);
    try_fit(standard).or_else(|| {
        (version >= crate::regional::COMPACT_TRADE_REGION_GENERATOR_VERSION)
            .then(|| standard.compact_forms().into_iter().find_map(try_fit))
            .flatten()
    })
}

fn fit_program(
    seed: u64,
    version: u32,
    tract: &SettlementTract,
    parcel: &TractParcel,
    program: Program,
) -> Option<(TractCompound, [TractParcel; 3])> {
    let f = parcel.forward;
    let (ax, ay) = local(parcel.min, f);
    let (bx, by) = local(Point::new(parcel.max.x - 1, parcel.max.y - 1), f);
    let (left, front) = (ax.min(bx), ay.min(by));
    let (width, depth) = ((ax - bx).abs() + 1, (ay - by).abs() + 1);
    let draw = sample(seed, PROGRAM, parcel.id.x, parcel.id.y);
    let envelope = program.envelope();
    let court = program.rear_court();
    if width < envelope || depth < court.end {
        return None;
    }
    let [dx, dy] = f;
    let grade_origin = Point::new(left * dy + front * dx, -left * dx + front * dy);
    let mirror = if draw & 4 == 0 { 1 } else { -1 };
    let width_spare = width - envelope;
    let offset = (draw >> 4) as i32 & 1;
    let mut frame = ParcelFrame {
        origin: grade_origin,
        forward: f,
        mirror: 1,
    };
    frame.origin = frame.at(
        if mirror == 1 {
            offset.min(width_spare)
        } else {
            width - 1 - offset.min(width_spare)
        },
        0,
    );
    frame.mirror = mirror;
    let reserved = Rect::new(0..envelope, 0..court.end);
    let own_grade = |at| {
        parcel.floor_cell(at).is_some()
            || matches!(tract.tile(at), Some(TractTile::Lawn | TractTile::Meadow))
            || super::site::within(at, parcel.path.0, parcel.path.1)
                && tract.tile(at) == Some(TractTile::Path)
    };
    if !reserved.cells().all(|(x, y)| own_grade(frame.at(x, y))) {
        return None;
    }
    let entrance_x = program.entrances();
    let curb = (-8..0)
        .rev()
        .find(|&y| (0..envelope).all(|x| tract.tile(frame.at(x, y)) == Some(TractTile::Street)))?;
    let walks = entrance_x
        .into_iter()
        .flat_map(|x| [x - 1, x])
        .chain(program.lane()..envelope);
    if !walks.clone().into_iter().all(|x| {
        (curb + 1..0).all(|y| {
            matches!(
                tract.tile(frame.at(x, y)),
                Some(TractTile::Sidewalk | TractTile::Path)
            )
        })
    }) {
        return None;
    }
    let (compound, members) = assemble(seed, version, parcel.id, frame, program);
    (!compound.is_compact() || compact::usable(&compound, &members)).then_some((compound, members))
}

#[derive(Clone, Copy)]
struct Program {
    produce_width: i32,
    stationery_width: i32,
    produce_front: i32,
    stationery_front: i32,
}

struct RearCourt {
    apron_end: i32,
    end: i32,
    bay_row: i32,
}

impl Program {
    fn draw(draw: u64) -> Self {
        Self {
            produce_width: 8 + i32::from(draw & 1 != 0),
            stationery_width: 7 + i32::from(draw & 2 != 0),
            produce_front: 2 + i32::from(draw & 32 != 0),
            stationery_front: 5 + i32::from(draw & 64 != 0),
        }
    }

    fn compact_forms(self) -> [Self; 3] {
        [(8, 6), (7, 7), (7, 6)].map(|(produce_width, stationery_width)| Self {
            produce_width,
            stationery_width,
            stationery_front: 4,
            ..self
        })
    }

    fn is_compact(self) -> bool {
        self.produce_width < 8 || self.stationery_width < 7
    }

    fn rear_court(self) -> RearCourt {
        if self.is_compact() {
            RearCourt {
                apron_end: 18,
                end: 23,
                bay_row: 20,
            }
        } else {
            RearCourt {
                apron_end: APRON_END,
                end: PARKING_END,
                bay_row: 23,
            }
        }
    }

    fn stationery_left(self) -> i32 {
        self.produce_width + 4
    }

    fn lane(self) -> i32 {
        self.stationery_left() + self.stationery_width
    }

    fn envelope(self) -> i32 {
        self.lane() + 3
    }

    fn entrances(self) -> [i32; 3] {
        [
            self.produce_width / 2,
            self.produce_width + 1,
            self.stationery_left() + 3,
        ]
    }
}

fn fit_displays(
    version: u32,
    seed: u64,
    plan: &mut crate::BuildingPlan,
    shop: &TractShop,
    kind: TractShopKind,
) -> (Vec<ShopDisplay>, Option<ShopWindow>) {
    if version < crate::regional::HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION {
        return (Vec::new(), None);
    }
    let Some(grade) = plan
        .resolved_storeys
        .as_mut()
        .and_then(|storeys| storeys.floor_mut(0))
    else {
        return (Vec::new(), None);
    };
    let mut sites = displays::fit(grade, shop, kind, seed);
    let mut glazing = None;
    if version >= crate::regional::HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION
        && let Some(&first) = sites.first()
        && let Some((display, window)) = displays::fit_window(grade, shop, kind, first, seed)
    {
        sites.push(display);
        glazing = Some(window);
    }
    plan.props.clone_from(&grade.props);
    (sites, glazing)
}

fn assemble(
    seed: u64,
    version: u32,
    id: Point,
    frame: ParcelFrame,
    program: Program,
) -> (TractCompound, [TractParcel; 3]) {
    let f = frame.forward;
    let Program {
        produce_width,
        produce_front,
        stationery_front,
        ..
    } = program;
    let stationery_left = program.stationery_left();
    let lane = program.lane();
    let envelope = program.envelope();
    let court = program.rear_court();
    let produce_rect = Rect::new(0..produce_width, produce_front..REAR_WALL + 1);
    let lobby_rect = Rect::new(produce_width..stationery_left, 1..REAR_WALL + 1);
    let stationery_rect = Rect::new(stationery_left..lane, stationery_front..REAR_WALL + 1);
    let [pd, ld, sd] = program.entrances();
    let (produce, mut produce_plan) =
        plans::shop(version, frame, &produce_rect, pd, TractShopKind::Produce);
    let (stationery, mut stationery_plan) = plans::shop(
        version,
        frame,
        &stationery_rect,
        sd,
        TractShopKind::Stationery,
    );
    let (mut displays, produce_window) = fit_displays(
        version,
        seed,
        &mut produce_plan,
        &produce,
        TractShopKind::Produce,
    );
    let (stationery_displays, stationery_window) = fit_displays(
        version,
        seed,
        &mut stationery_plan,
        &stationery,
        TractShopKind::Stationery,
    );
    displays.extend(stationery_displays);
    let shop_windows = [produce_window, stationery_window]
        .into_iter()
        .flatten()
        .collect();
    let (lobby_plan, lobby_mail, lobby_light) =
        plans::flats(seed, version, frame, &lobby_rect, ld, produce_front);
    let covered_landing = frame.points(&Rect::new(
        stationery_left..lane,
        stationery_front - 3..stationery_front,
    ));
    let service_lane = frame.points(&Rect::new(lane..envelope, 0..court.apron_end));
    let receiving_apron = frame.points(&Rect::new(0..lane, REAR_WALL + 1..court.apron_end));
    let parking_pavement = frame.points(&Rect::new(1..envelope, court.apron_end..court.end));
    let public_approach = sorted(
        [(pd, produce_front), (ld, 1), (sd, stationery_front)]
            .into_iter()
            .flat_map(|(x, front)| {
                Rect::new(x - 1..x + 1, 0..front)
                    .cells()
                    .map(|(x, y)| frame.at(x, y))
                    .collect::<Vec<_>>()
            })
            .chain(
                (0..lane)
                    .filter(|&x| produce_front > 0 || x >= produce_width)
                    .map(|x| frame.at(x, 0)),
            ),
    );
    let compound = TractCompound {
        id,
        forward: f,
        produce,
        stationery,
        lobby: lobby_plan.id,
        lobby_mail,
        lobby_light,
        covered_landing,
        canopy_posts: [
            frame.at(stationery_left, stationery_front - 3),
            frame.at(lane - 1, stationery_front - 3),
        ],
        bench: Some(frame.at(stationery_left + 1, stationery_front - 2)),
        service_lane,
        receiving_apron,
        public_approach,
        parking_bays: [frame.at(3, court.bay_row), frame.at(7, court.bay_row)],
        displays,
        shop_windows,
        highstreet_frontage: None,
        side_receiving: None,
        hardware: None,
        compact: program.is_compact(),
        bounds: frame.bounds(&Rect::new(0..envelope, 0..court.end)),
        parking_pavement,
    };
    let plot = |plan: crate::BuildingPlan, area: &Rect, kind| {
        let (min, max) = frame.bounds(area);
        TractParcel {
            id: plan.id,
            kind,
            donor: None,
            approach: Point::new(plan.id.x - f[0], plan.id.y - f[1]),
            forward: f,
            min,
            max,
            compact: None,
            plan: Some(plan),
            donor_lot: None,
            path: (min, min),
        }
    };
    (
        compound,
        [
            plot(produce_plan, &produce_rect, TractParcelKind::Service),
            plot(lobby_plan, &lobby_rect, TractParcelKind::Home),
            plot(stationery_plan, &stationery_rect, TractParcelKind::Service),
        ],
    )
}

pub(super) fn fit_sites(seed: u64, version: u32, tract: &mut SettlementTract) {
    let outcomes: Vec<_> = tract
        .parcels
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            if p.kind != TractParcelKind::Service
                || p.plan_ref()?.kind != BuildingKind::Shop
                || p.plan_ref()?.is_pottery_shop()
                || sample(seed, PROGRAM.rotate_left(13), p.id.x, p.id.y).is_multiple_of(3)
            {
                return None;
            }
            fit(seed, version, tract, p).map(|(compound, siblings)| (i, compound, siblings))
        })
        .collect();
    for (i, compound, siblings) in outcomes.into_iter().rev() {
        let former = compound.id;
        let public_doors = [compound.produce.entrance, compound.stationery.entrance];
        let sibling_count = siblings.len();
        let Some(old) = tract.parcels.splice(i..=i, siblings).next() else {
            continue;
        };
        tract.compounds.push(compound);
        if let Some(park) = &tract.park {
            if let Some(frontages) =
                park.compound_frontages(former, public_doors, |p| tract.tile(p))
            {
                if let Some(park_mut) = tract.park.as_mut() {
                    park_mut.frontages = frontages;
                }
            } else {
                tract.compounds.pop();
                tract.parcels.splice(i..i + sibling_count, [old]);
            }
        }
    }
    tract.compounds.sort_unstable_by_key(|c| c.id);
}
