//! Public teaching facilities on completed civic service plots.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, Terrain, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StoreyPosition},
};

use super::{RegionalWorld, TractParcel, TractParcelKind, TractTile, tract::site::within};

const DRAW: u64 = 0x78bc_d11e_2b64_2028;
const MIRROR: u64 = 0x54be_04cd_f189_9387;
const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum VocationalProgram {
    CompactWorkshop,
    TeachingStudio,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum VocationalDisplacedUse {
    Office,
    MunicipalHall,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum VocationalRoom {
    Entry,
    Reception,
    Corridor,
    Workshop,
    Washroom,
    Reserve,
}

impl VocationalRoom {
    fn room_kind(self) -> RoomKind {
        match self {
            Self::Entry | Self::Corridor => RoomKind::Circulation,
            Self::Reception => RoomKind::Reception,
            Self::Workshop => RoomKind::Workshop,
            Self::Washroom => RoomKind::Bath,
            Self::Reserve => RoomKind::Storage,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TrainingFixture {
    pub at: Point,
    pub contact: Point,
    /// Clockwise from negative world y, pointing toward the working contact.
    pub facing: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TeachingBoard {
    /// Wall cell centers at the two ends of an uninterrupted span.
    pub first: Point,
    pub last: Point,
    /// Normal from the wall toward the teaching room.
    pub facing: [i32; 2],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VocationalSite {
    pub entrance: Point,
    pub approach: Point,
    pub forward: [i32; 2],
    /// The occupied grade plate. The maximum is exclusive.
    pub min: Point,
    pub max: Point,
    pub program: VocationalProgram,
    pub displaced: VocationalDisplacedUse,
    pub street_to_door: Vec<Point>,
    pub workshop_door: Point,
    pub washroom_door: Option<Point>,
    pub reception: TrainingFixture,
    pub instructor: TrainingFixture,
    pub wheels: Vec<TrainingFixture>,
    pub wash: Vec<TrainingFixture>,
    pub stock: TrainingFixture,
    pub board: TeachingBoard,
    rooms: BTreeMap<Point, VocationalRoom>,
}

impl VocationalSite {
    pub fn room(&self, point: Point) -> Option<VocationalRoom> {
        self.rooms.get(&point).copied()
    }
}

struct Proposal {
    settlement: u32,
    site: VocationalSite,
    plan: BuildingPlan,
}

impl RegionalWorld {
    pub fn vocational_site(&self, entrance: Point) -> Option<&VocationalSite> {
        self.vocational_sites.get(&entrance)
    }

    pub fn vocational_sites(&self) -> impl Iterator<Item = &VocationalSite> {
        self.vocational_sites.values()
    }

    pub(super) fn fit_vocational_sites(&mut self) {
        let mut candidates = Vec::new();
        let mut halls_by_settlement = BTreeMap::<u32, usize>::new();
        for tract in self.settlement_tracts() {
            candidates.extend(fit_parcels(self, tract.settlement, &tract.parcels, |p| {
                tract.tile(p)
            }));
            count_halls(
                self,
                tract.settlement,
                &tract.parcels,
                &mut halls_by_settlement,
            );
        }
        for district in self.urban_districts() {
            candidates.extend(fit_parcels(
                self,
                district.settlement,
                &district.parcels,
                |p| district.tile(p),
            ));
            count_halls(
                self,
                district.settlement,
                &district.parcels,
                &mut halls_by_settlement,
            );
        }
        candidates.sort_unstable_by_key(|fit| {
            let at = fit.site.entrance;
            let hall = fit.site.displaced == VocationalDisplacedUse::MunicipalHall;
            (
                hall,
                hall && halls_by_settlement.get(&fit.settlement) == Some(&1),
                fit.site.program == VocationalProgram::CompactWorkshop,
                sample(self.seed(), DRAW, at.x, at.y),
                at,
            )
        });
        let mut remaining_halls = self.neighborhood_halls.len();
        let mut programs = BTreeSet::new();
        let mut settlements = BTreeSet::new();
        let mut selected = BTreeMap::<Point, Proposal>::new();
        for fit in candidates {
            let hall = fit.site.displaced == VocationalDisplacedUse::MunicipalHall;
            if settlements.contains(&fit.settlement)
                || programs.contains(&fit.site.program)
                || hall && remaining_halls <= 1
            {
                continue;
            }
            remaining_halls -= usize::from(hall);
            programs.insert(fit.site.program);
            settlements.insert(fit.settlement);
            selected.insert(fit.site.entrance, fit);
        }
        for parcel in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if let Some(fit) = selected.remove(&parcel.id) {
                parcel.plan = Some(fit.plan);
                self.neighborhood_halls.remove(&parcel.id);
                self.vocational_sites.insert(parcel.id, fit.site);
            }
        }
    }
}

fn count_halls(
    world: &RegionalWorld,
    settlement: u32,
    parcels: &[TractParcel],
    counts: &mut BTreeMap<u32, usize>,
) {
    let count = parcels
        .iter()
        .filter(|p| world.neighborhood_hall(p.id).is_some())
        .count();
    *counts.entry(settlement).or_default() += count;
}

fn fit_parcels(
    world: &RegionalWorld,
    settlement: u32,
    parcels: &[TractParcel],
    surface: impl Fn(Point) -> Option<TractTile>,
) -> Vec<Proposal> {
    parcels
        .iter()
        .filter_map(|parcel| {
            let owns = |point| {
                parcels
                    .iter()
                    .find(|other| within(point, other.min, other.max))
                    .is_some_and(|owner| owner.id == parcel.id)
            };
            let (site, plan) = fit(world, parcel, &surface, owns)?;
            Some(Proposal {
                settlement,
                site,
                plan,
            })
        })
        .collect()
}

fn fit(
    world: &RegionalWorld,
    parcel: &TractParcel,
    surface: impl Fn(Point) -> Option<TractTile>,
    owns: impl Fn(Point) -> bool,
) -> Option<(VocationalSite, BuildingPlan)> {
    let former = parcel.plan_ref()?;
    if parcel.kind != TractParcelKind::Service
        || former.kind != BuildingKind::Civic
        || former.civic_venue().is_some()
        || former.id != parcel.id
        || former.door != parcel.id
        || !CARDINAL.contains(&parcel.forward)
    {
        return None;
    }
    let displaced = if world.neighborhood_hall(parcel.id).is_some() {
        VocationalDisplacedUse::MunicipalHall
    } else {
        if former.storeys != 1
            || ![RoomKind::Bath, RoomKind::Meeting, RoomKind::Staff]
                .into_iter()
                .all(|role| former.room_tiles.iter().any(|&(_, kind)| kind == role))
        {
            return None;
        }
        VocationalDisplacedUse::Office
    };
    let old_tiles: BTreeSet<_> = former.tiles.iter().copied().collect();
    let base = Frame {
        entrance: parcel.id,
        forward: parcel.forward,
        mirror: 1,
        half: 9,
        back: 13,
    };
    let route = street_to_door(world, parcel, base, &surface)?;
    let roll = sample(world.seed(), MIRROR, parcel.id.x, parcel.id.y);
    let mirror = if roll & 1 == 0 { 1 } else { -1 };
    use VocationalProgram::{CompactWorkshop, TeachingStudio};
    for (program, half, back) in [
        (TeachingStudio, 9, 13),
        (CompactWorkshop, 7, 9),
        (CompactWorkshop, 6, 9),
        (CompactWorkshop, 6, 8),
        (CompactWorkshop, 5, 8),
    ] {
        for handed in [mirror, -mirror] {
            let frame = Frame {
                half,
                back,
                mirror: handed,
                ..base
            };
            let mut low = u16::MAX;
            let mut high = 0;
            let fits = (-1..=back + 1).all(|y| {
                (-half - 1..=half + 1).all(|x| {
                    let point = frame.at(x, y);
                    if !owns(point) || world.urban_verge_plant_at(point).is_some() {
                        return false;
                    }
                    let floor = (0..=back).contains(&y) && (-half..=half).contains(&x);
                    let paved_parking = world.parking_pavement_at(point);
                    if floor && paved_parking {
                        return false;
                    }
                    if !old_tiles.contains(&point) {
                        let tile = world.tile(point);
                        let clear = match surface(point) {
                            Some(TractTile::Lawn | TractTile::Meadow) => {
                                tile.terrain == Terrain::Grass
                                    || (!floor
                                        && paved_parking
                                        && tile.terrain == Terrain::Pavement)
                            }
                            Some(TractTile::Path | TractTile::Sidewalk) if !floor => {
                                tile.terrain == Terrain::Pavement
                            }
                            _ => false,
                        };
                        if !clear
                            || tile.feature.is_some()
                            || world.building_id_at(point).is_some()
                            || world.ground_detail_blocks_at(point)
                        {
                            return false;
                        }
                    }
                    let Some(land) = world.atlas().sample(point) else {
                        return false;
                    };
                    if floor {
                        low = low.min(land.elevation_m);
                        high = high.max(land.elevation_m);
                    }
                    !land.water && high.saturating_sub(low) <= 1
                })
            });
            if fits
                && let Some((site, plan)) = frame.plan(program, displaced, parcel.approach, &route)
            {
                return Some((site, plan));
            }
        }
    }
    None
}

fn street_to_door(
    world: &RegionalWorld,
    parcel: &TractParcel,
    frame: Frame,
    surface: impl Fn(Point) -> Option<TractTile>,
) -> Option<Vec<Point>> {
    if parcel.approach != frame.at(0, -1) {
        return None;
    }
    let path_depth = (1..=12)
        .take_while(|&depth| within(frame.at(0, -depth), parcel.path.0, parcel.path.1))
        .count() as i32;
    if path_depth == 0 {
        return None;
    }
    for depth in 1..=path_depth + 3 {
        let (role, terrain) = if depth <= path_depth {
            (TractTile::Path, Terrain::Pavement)
        } else if depth < path_depth + 3 {
            (TractTile::Sidewalk, Terrain::Pavement)
        } else {
            (TractTile::Street, Terrain::Road)
        };
        for x in -1..=1 {
            let p = frame.at(x, -depth);
            let tile = world.tile(p);
            if surface(p) != Some(role)
                || tile.terrain != terrain
                || tile.feature.is_some()
                || world.ground_detail_blocks_at(p)
                || (role == TractTile::Path && !within(p, parcel.path.0, parcel.path.1))
            {
                return None;
            }
        }
    }
    let route: Vec<_> = (-path_depth - 3..=0)
        .map(|depth| frame.at(0, depth))
        .collect();
    route
        .windows(2)
        .all(|pair| {
            world
                .atlas()
                .sample(pair[0])
                .zip(world.atlas().sample(pair[1]))
                .is_some_and(|(a, b)| {
                    !a.water && !b.water && a.elevation_m.abs_diff(b.elevation_m) <= 1
                })
        })
        .then_some(route)
}

#[derive(Clone, Copy)]
struct Frame {
    entrance: Point,
    forward: [i32; 2],
    mirror: i32,
    half: i32,
    back: i32,
}

impl Frame {
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.forward;
        Point::new(
            self.entrance.x + dy * x * self.mirror + dx * y,
            self.entrance.y - dx * x * self.mirror + dy * y,
        )
    }

    fn sign(
        at: Point,
        contact: Point,
        role: PropRole,
        props: &mut Vec<PropSlot>,
    ) -> TrainingFixture {
        let normal = [contact.x - at.x, contact.y - at.y];
        let facing = CARDINAL.iter().position(|&d| d == normal).unwrap_or(0) as u8;
        props.push(PropSlot {
            point: at,
            role,
            facing,
        });
        TrainingFixture {
            at,
            contact,
            facing,
        }
    }

    fn room(self, program: VocationalProgram, x: i32, y: i32) -> Option<VocationalRoom> {
        use VocationalRoom::{Corridor, Entry, Reception, Reserve, Washroom, Workshop};
        if x.abs() == self.half || y == self.back || y == 0 {
            return None;
        }
        if program == VocationalProgram::TeachingStudio {
            match (x, y) {
                (-1..=1, 1) => Some(Entry),
                (-8..=-7, 1..=2) => Some(Reserve),
                (-8..=-3, 1..=3) => Some(Reception),
                (_, 1..=3) | (6..=8, 4..=7) => Some(Corridor),
                (-8..=4, 5..=12) => Some(Workshop),
                (6..=8, 9..=12) => Some(Washroom),
                _ => None,
            }
        } else {
            match (x, y) {
                (-1..=1, 1) => Some(Entry),
                (..=-2, 1..=2) => Some(Reception),
                (_, 1..=2) => Some(Corridor),
                (_, 4..) => Some(Workshop),
                _ => None,
            }
        }
    }

    fn plan(
        self,
        program: VocationalProgram,
        displaced: VocationalDisplacedUse,
        approach: Point,
        route: &[Point],
    ) -> Option<(VocationalSite, BuildingPlan)> {
        let studio = program == VocationalProgram::TeachingStudio;
        let divider = if studio { 4 } else { 3 };
        let workshop_door = self.at(0, divider);
        let washroom_door = studio.then(|| self.at(7, 8));
        let a = self.at(-self.half, 0);
        let b = self.at(self.half, self.back);
        let min = Point::new(a.x.min(b.x), a.y.min(b.y));
        let max = Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1);
        let mut rooms = BTreeMap::new();
        let mut cells = Vec::new();
        for y in 0..=self.back {
            for x in -self.half..=self.half {
                let point = self.at(x, y);
                let kind = if point == self.entrance
                    || point == workshop_door
                    || Some(point) == washroom_door
                {
                    FloorCellKind::Door
                } else if let Some(room) = self.room(program, x, y) {
                    rooms.insert(point, room);
                    FloorCellKind::Room(room.room_kind())
                } else {
                    FloorCellKind::Wall
                };
                cells.push(FloorCell { point, kind });
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        let mut props = Vec::new();
        let mut fixture = |x, y, [dx, dy]: [i32; 2], role| {
            Self::sign(self.at(x, y), self.at(x + dx, y + dy), role, &mut props)
        };
        let (reception, instructor, wheels, wash, stock) = if studio {
            (
                fixture(-5, 2, [1, 0], PropRole::Counter),
                fixture(-3, 6, [0, 1], PropRole::Table),
                [-5, -2, 1, 3]
                    .map(|x| fixture(x, 9, [0, 1], PropRole::Table))
                    .to_vec(),
                vec![
                    fixture(-8, 8, [1, 0], PropRole::Counter),
                    fixture(-8, 11, [1, 0], PropRole::Counter),
                    fixture(8, 10, [-1, 0], PropRole::Counter),
                ],
                fixture(-8, 2, [1, 0], PropRole::Shelf),
            )
        } else {
            (
                fixture(-3, 1, [1, 0], PropRole::Counter),
                fixture(-3, 5, [1, 0], PropRole::Table),
                [-2, 2]
                    .map(|x| fixture(x, 6, [0, 1], PropRole::Table))
                    .to_vec(),
                vec![fixture(self.half - 1, 5, [-1, 0], PropRole::Counter)],
                fixture(self.half - 1, 7, [-1, 0], PropRole::Shelf),
            )
        };
        props.sort_unstable_by_key(|slot| slot.point);
        let board = TeachingBoard {
            first: self.at(-4, divider),
            last: self.at(-2, divider),
            facing: self.forward,
        };
        let storeys = BuildingStoreys {
            id: self.entrance,
            floors: vec![FloorPlan {
                level: 0,
                cells,
                props,
                edges: Vec::new(),
            }],
            stairs: Vec::new(),
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
        };
        let floor = storeys.floor(0)?;
        let reached = storeys.reachable_cells(grade(self.entrance), |_| true);
        let mut contacts = BTreeSet::new();
        for fixture in [reception, instructor, stock]
            .into_iter()
            .chain(wheels.iter().chain(&wash).copied())
        {
            if !matches!(floor.cell(fixture.at), Some(FloorCellKind::Room(_)))
                || !matches!(floor.cell(fixture.contact), Some(FloorCellKind::Room(_)))
                || !contacts.insert(fixture.contact)
                || !reached.contains(&grade(fixture.contact))
            {
                return None;
            }
        }
        let occupied = |point| {
            floor
                .props
                .binary_search_by_key(&point, |p| p.point)
                .is_ok()
        };
        if floor
            .props
            .windows(2)
            .any(|pair| pair[0].point == pair[1].point)
            || floor.cells.iter().any(|cell| {
                cell.kind.walkable()
                    && !occupied(cell.point)
                    && !reached.contains(&grade(cell.point))
            })
            || (-4..=-2).any(|x| {
                floor.cell(self.at(x, divider)) != Some(FloorCellKind::Wall)
                    || rooms.get(&self.at(x, divider + 1)) != Some(&VocationalRoom::Workshop)
                    || !reached.contains(&grade(self.at(x, divider + 1)))
            })
        {
            return None;
        }
        rooms.insert(self.entrance, VocationalRoom::Entry);
        rooms.insert(workshop_door, VocationalRoom::Corridor);
        if let Some(door) = washroom_door {
            rooms.insert(door, VocationalRoom::Corridor);
        }
        let mut tiles: Vec<_> = floor.cells.iter().map(|cell| cell.point).collect();
        let mut room_tiles: Vec<_> = floor
            .cells
            .iter()
            .filter_map(|cell| match cell.kind {
                FloorCellKind::Room(room) => Some((cell.point, room)),
                FloorCellKind::Door => Some((cell.point, RoomKind::Circulation)),
                _ => None,
            })
            .collect();
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
        let plan = BuildingPlan {
            id: self.entrance,
            kind: BuildingKind::Civic,
            storeys: 1,
            door: self.entrance,
            supply: stock.contact,
            tiles,
            room_tiles,
            props: floor.props.clone(),
            resolved_storeys: Some(Box::new(storeys)),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let site = VocationalSite {
            entrance: self.entrance,
            approach,
            forward: self.forward,
            min,
            max,
            program,
            displaced,
            street_to_door: route.to_vec(),
            workshop_door,
            washroom_door,
            reception,
            instructor,
            wheels,
            wash,
            stock,
            board,
            rooms,
        };
        Some((site, plan))
    }
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { level: 0, point }
}
