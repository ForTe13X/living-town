//! Fit a street entrance and two depth-addressed station levels into existing bus districts.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, ChunkCoord, FixtureKind, FixtureSlot, Point, PropRole, PropSlot,
    RoomKind, Terrain, Tile,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{BusLoop, RegionalWorld, TractTile, UrbanDistrict};

mod rail;
pub use rail::{SubwayRailLine, SubwayRailStop};

const CARDINAL: [[i32; 2]; 4] = [[0, 1], [1, 0], [0, -1], [-1, 0]];
const TRANSFER_LIMIT: usize = 55;
const HALF_PLATFORM: i32 = 15;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SubwaySurface {
    Entry,
    Guard,
    Unpaid,
    Paid,
    Platform,
    Tactile,
    Track,
    Shaft,
    StairOpening,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SubwayFixtureKind {
    Entrance,
    Exit,
    StreetSign,
    TicketMachine,
    Validator,
    Bench,
    PlatformSign,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayFixture {
    pub at: StoreyPosition,
    /// World direction toward the face of the fixture.
    pub facing: [i32; 2],
    pub kind: SubwayFixtureKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayLiftStop {
    pub landing: StoreyPosition,
    pub cab: StoreyPosition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayLift {
    pub cab: Point,
    /// Surface, mezzanine, and platform landings in that order.
    pub stops: [SubwayLiftStop; 3],
}

impl SubwayLift {
    pub fn stop(self, level: i8) -> Option<SubwayLiftStop> {
        self.stops
            .into_iter()
            .find(|stop| stop.landing.level == level)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayStation {
    pub id: Point,
    pub building: BuildingPlan,
    /// Prairie Loop service which can deliver passengers to the station.
    pub line: Point,
    pub stop: usize,
    /// Cardinal public walking route from the bus boarding contact to the front threshold.
    pub transfer: Vec<Point>,
    /// Pointing through the main threshold from the sidewalk into the headhouse.
    pub inward: [i32; 2],
    pub platform_axis: [i32; 2],
    pub lift: SubwayLift,
    pub fixtures: Vec<SubwayFixture>,
    /// Ordered metre centres of the reserved track trough on level -2.
    pub track: Vec<Point>,
    /// Street threshold served by a second platform and mezzanine stair, when the frontage fits.
    pub exit: Option<Point>,
    /// A second curb-to-threshold walk on the retained sidewalk, where provided.
    pub exit_transfer: Option<Vec<Point>>,
    roles: BTreeMap<StoreyPosition, SubwaySurface>,
}

impl SubwayStation {
    pub fn surface(&self, at: StoreyPosition) -> Option<SubwaySurface> {
        self.roles.get(&at).copied()
    }

    pub const fn elevation(&self, level: i8) -> Option<f32> {
        match level {
            0 => Some(0.0),
            -1 => Some(-4.0),
            -2 => Some(-8.3),
            _ => None,
        }
    }

    /// Accessible mezzanine (`level = -1`) public restroom fixtures (`Toilet` + `Vanity`).
    pub fn restroom_fixtures(&self) -> Vec<(i8, FixtureSlot)> {
        let Some(storeys) = self.building.resolved_storeys.as_ref() else {
            return Vec::new();
        };
        let Some(mezz) = storeys.floor(-1) else {
            return Vec::new();
        };
        mezz.props
            .iter()
            .filter(|p| mezz.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Bath)))
            .filter_map(|p| {
                let kind = match p.role {
                    PropRole::Shelf => FixtureKind::Toilet,
                    PropRole::Counter => FixtureKind::Vanity,
                    _ => return None,
                };
                Some((
                    -1,
                    FixtureSlot {
                        point: p.point,
                        kind,
                        facing: p.facing,
                        room: RoomKind::Bath,
                    },
                ))
            })
            .collect()
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct SubwayAtlas {
    sites: BTreeMap<Point, SubwayStation>,
    owners: BTreeMap<StoreyPosition, Point>,
    buildings: BTreeMap<ChunkCoord, Vec<Point>>,
    rail: rail::RailAtlas,
}

impl SubwayAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let lines: Vec<_> = world.bus_loops().collect();
        let stations: Vec<SubwayStation> = lines
            .into_par_iter()
            .filter_map(|line| {
                let district = world.urban_districts().iter().find(|d| d.id == line.id)?;
                fit_station(world, district, line)
            })
            .collect();
        let mut atlas = Self::default();
        for station in stations {
            atlas.insert(station);
        }
        if world.version >= super::SUBWAY_RAIL_REGION_GENERATOR_VERSION {
            rail::connect(world, &mut atlas);
        }
        atlas
    }

    pub(super) fn connect_interchanges(&mut self, world: &RegionalWorld, buses: &[Point]) {
        rail::connect_interchanges(world, self, buses);
    }

    fn overlaps(&self, station: &SubwayStation) -> bool {
        station.roles.keys().any(|at| self.owners.contains_key(at))
    }

    fn insert(&mut self, station: SubwayStation) {
        if self.overlaps(&station) {
            return;
        }
        for at in station.roles.keys() {
            self.owners.insert(*at, station.id);
        }
        for coord in station
            .building
            .tiles
            .iter()
            .map(|p| p.chunk())
            .collect::<BTreeSet<_>>()
        {
            self.buildings.entry(coord).or_default().push(station.id);
        }
        self.sites.insert(station.id, station);
    }

    pub(super) fn ground_tile(&self, point: Point, elevation: u16) -> Option<Tile> {
        self.ground_role(point).map(|_| Tile {
            terrain: Terrain::Pavement,
            feature: None,
            elevation: elevation.min(u16::from(u8::MAX)) as u8,
        })
    }

    pub(super) fn ground_blocks(&self, point: Point) -> bool {
        self.ground_role(point)
            .is_some_and(|role| matches!(role, SubwaySurface::Guard | SubwaySurface::StairOpening))
    }

    fn ground_role(&self, point: Point) -> Option<SubwaySurface> {
        let at = StoreyPosition { point, level: 0 };
        self.station_on(at)?.surface(at)
    }

    fn station_on(&self, at: StoreyPosition) -> Option<&SubwayStation> {
        self.sites.get(self.owners.get(&at)?)
    }

    pub(super) fn append_buildings(&self, coord: ChunkCoord, output: &mut Vec<BuildingPlan>) {
        if let Some(ids) = self.buildings.get(&coord) {
            output.extend(ids.iter().map(|id| self.sites[id].building.clone()));
        }
    }
}

impl RegionalWorld {
    pub fn subway_stations(&self) -> impl Iterator<Item = &SubwayStation> {
        self.subway.sites.values()
    }

    pub fn subway_station(&self, id: Point) -> Option<&SubwayStation> {
        self.subway.sites.get(&id)
    }

    pub fn subway_station_on(&self, at: StoreyPosition) -> Option<&SubwayStation> {
        self.subway.station_on(at)
    }
}

#[derive(Clone, Copy)]
struct Orientation {
    origin: Point,
    inward: [i32; 2],
    mirror: i32,
}

impl Orientation {
    fn point(self, x: i32, z: i32) -> Point {
        let [a, b] = self.inward;
        Point::new(
            self.origin.x + b * x * self.mirror + a * z,
            self.origin.y - a * x * self.mirror + b * z,
        )
    }

    fn at(self, level: i8, x: i32, z: i32) -> StoreyPosition {
        StoreyPosition {
            point: self.point(x, z),
            level,
        }
    }

    fn street(self) -> [i32; 2] {
        [self.inward[1] * self.mirror, -self.inward[0] * self.mirror]
    }

    fn outward(self) -> [i32; 2] {
        self.inward.map(|axis| -axis)
    }
}

fn fit_station(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    line: &BusLoop,
) -> Option<SubwayStation> {
    let mut survey = PlatformSurvey::new(world, district);
    for stop in [1, 0] {
        let boarding = line.stops[stop].boarding;
        let routes = super::bus::walk_graph(world, district, boarding, TRANSFER_LIMIT);
        let mut mouths: Vec<_> = routes
            .iter()
            .filter(|(point, _)| district.tile(**point) == Some(TractTile::Sidewalk))
            .map(|(&point, &(distance, _))| (distance, point))
            .collect();
        mouths.sort_unstable();
        let candidate_halves: &[i32] = if world.features.real_scale_buildings {
            &[31, 23, 22, HALF_PLATFORM]
        } else {
            &[HALF_PLATFORM]
        };
        for &half_platform in candidate_halves {
            let mut fallback = None;
            for (_, mouth) in &mouths {
                let mouth = *mouth;
                for [dx, dz] in CARDINAL {
                    let orientation = Orientation {
                        origin: Point::new(mouth.x + dx, mouth.y + dz),
                        inward: [dx, dz],
                        mirror: 1,
                    };
                    if !survey.permits(orientation, half_platform) {
                        continue;
                    }
                    for mirror in [1, -1] {
                        let orientation = Orientation {
                            mirror,
                            ..orientation
                        };
                        if !surface_clear(world, district, orientation, None) {
                            continue;
                        }
                        let secondary = [-10, 10, -12, 12].into_iter().find(|&x| {
                            let entrance = orientation.point(x, -1);
                            routes.contains_key(&entrance)
                                && district.tile(entrance) == Some(TractTile::Sidewalk)
                                && surface_clear(world, district, orientation, Some(x))
                                && below_clear(
                                    world,
                                    &plan_roles_span(orientation, Some(x), half_platform),
                                )
                        });
                        if fallback.is_some() && secondary.is_none() {
                            continue;
                        }
                        let roles = plan_roles_span(orientation, secondary, half_platform);
                        if !below_clear(world, &roles) {
                            continue;
                        }
                        let walk = |threshold, mouth| {
                            let mut transfer = vec![threshold, mouth];
                            while *transfer.last()? != boarding {
                                transfer.push(routes.get(transfer.last()?)?.1);
                            }
                            transfer.reverse();
                            Some(transfer)
                        };
                        let transfer = walk(orientation.origin, mouth)?;
                        let exit_transfer = secondary
                            .and_then(|x| walk(orientation.point(x, 0), orientation.point(x, -1)));
                        let station = build_span(
                            orientation,
                            roles,
                            half_platform,
                            secondary,
                            line.id,
                            stop,
                            transfer,
                            exit_transfer,
                        );
                        if secondary.is_some() {
                            return Some(station);
                        }
                        fallback = Some(station);
                    }
                }
            }
            if fallback.is_some() {
                return fallback;
            }
        }
    }
    None
}

fn grade(world: &RegionalWorld, point: Point) -> Option<u16> {
    world.atlas().elevation_at(point)
}

/// Many entrances, both orientations and several platform lengths share
/// the same street. Retain only absolute grade and eligibility for this
/// immutable district search. Each entrance supplies its own grade limit.
struct PlatformSurvey<'a> {
    world: &'a RegionalWorld,
    district: &'a UrbanDistrict,
    grades: rustc_hash::FxHashMap<(Point, bool), Option<u16>>,
}

impl<'a> PlatformSurvey<'a> {
    fn new(world: &'a RegionalWorld, district: &'a UrbanDistrict) -> Self {
        Self {
            world,
            district,
            grades: Default::default(),
        }
    }

    fn height(&mut self, point: Point, buried: bool) -> Option<u16> {
        *self.grades.entry((point, buried)).or_insert_with(|| {
            let world = self.world;
            let clear = if buried {
                world.atlas().is_dry_ground(point)
                    && world.building_id_at(point).is_none()
                    && !matches!(world.tile(point).terrain, Terrain::Water | Terrain::Bridge)
            } else {
                self.district.tile(point) == Some(TractTile::Street)
                    && world.tile(point).terrain == Terrain::Road
            };
            if clear { grade(world, point) } else { None }
        })
    }

    fn permits(&mut self, o: Orientation, half_platform: i32) -> bool {
        if ![-1, -2]
            .into_iter()
            .all(|z| self.district.tile(o.point(0, z)) == Some(TractTile::Sidewalk))
        {
            return false;
        }
        let Some(datum) = grade(self.world, o.origin) else {
            return false;
        };
        // Test the street under the entrance before the buried tails.
        let allow_tails = self.world.features.real_scale_buildings;
        std::iter::once(0)
            .chain((1..=half_platform).flat_map(|i| [-i, i]))
            .all(|x| {
                let buried = allow_tails && x.abs() > 8;
                (-9..=-3).all(|z| {
                    self.height(o.point(x, z), buried)
                        .is_some_and(|h| h.abs_diff(datum) <= 2)
                })
            })
    }
}

fn surface_clear(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    o: Orientation,
    exit: Option<i32>,
) -> bool {
    let footprint = grade_roles(o, exit);
    let Some(datum) = grade(world, o.point(exit.unwrap_or(0), -1)) else {
        return false;
    };
    let clear = footprint.iter().all(|(&at, _)| {
        let point = at.point;
        let tile = world.tile(point);
        matches!(
            district.tile(point),
            Some(TractTile::Meadow | TractTile::Lawn)
        ) && district
            .parcels
            .iter()
            .all(|p| !super::tract::site::within(point, p.min, p.max))
            && world.neighborhood_park_at(point).is_none()
            && world.park_fieldhouse_surface_at(point).is_none()
            && world.civic_site_at(point).is_none()
            && !world.bus_shelter_pad_at(point)
            && !world.ground_detail_blocks_at(point)
            && world.building_id_at(point).is_none()
            && tile.terrain == Terrain::Grass
            && tile.feature.is_none()
            && grade(world, point) == Some(datum)
    });
    clear
        && world
            .urban_verges
            .intersecting(&footprint.keys().map(|p| p.point).collect())
            .is_empty()
}

fn below_clear(world: &RegionalWorld, roles: &BTreeMap<StoreyPosition, SubwaySurface>) -> bool {
    // Existing cellar construction stays within the grade building footprint.
    // Reserve this excavation away from those foundations as well as wet ground.
    roles.keys().filter(|at| at.level < 0).all(|at| {
        world.building_id_at(at.point).is_none()
            && !matches!(
                world.tile(at.point).terrain,
                Terrain::Water | Terrain::Bridge
            )
    })
}

fn grade_roles(o: Orientation, exit: Option<i32>) -> BTreeMap<StoreyPosition, SubwaySurface> {
    use SubwaySurface::{Entry, Guard, Shaft, StairOpening};
    let mut roles = BTreeMap::new();
    let x = exit.unwrap_or(0);
    for axis in x - 1..=x + 1 {
        for z in 0..=4 {
            let role = if z == 0 || (axis == x && z == 1) {
                Entry
            } else if axis == x {
                StairOpening
            } else {
                Guard
            };
            roles.insert(o.at(0, axis, z), role);
        }
    }
    if exit.is_none() {
        for x in 2..=4 {
            for z in 0..=2 {
                roles.insert(o.at(0, x, z), Entry);
            }
        }
        for (x, z) in [(2, 3), (4, 3), (3, 4), (5, 0)] {
            roles.insert(o.at(0, x, z), Guard);
        }
        roles.insert(o.at(0, 3, 3), Shaft);
    }
    roles
}

fn plan_roles_span(
    o: Orientation,
    exit: Option<i32>,
    half_platform: i32,
) -> BTreeMap<StoreyPosition, SubwaySurface> {
    use SubwaySurface::{Guard, Paid, Platform, Shaft, StairOpening, Tactile, Track, Unpaid};
    let mut roles = grade_roles(o, None);
    if let Some(x) = exit {
        roles.extend(grade_roles(o, Some(x)));
    }
    // The unpaid landing stays under the headhouse, and a fare line denotes
    // where circulation enters the mezzanine below the sidewalk and road.
    for x in -4..=5 {
        for z in -5..=6 {
            let role = if x == -4 || x == 5 || z == 6 {
                Guard
            } else if z <= 1 {
                Paid
            } else {
                Unpaid
            };
            roles.insert(o.at(-1, x, z), role);
        }
    }
    if let Some(exit) = exit {
        for x in (exit - 2).min(-3)..=(exit + 2).max(4) {
            for z in -2..=5 {
                roles
                    .entry(o.at(-1, x, z))
                    .or_insert(if x == exit && z > 1 { Unpaid } else { Paid });
            }
        }
        // Join the separate stair gallery to the main paid circulation.
        let bridge_x = if exit < 0 { -4 } else { 5 };
        for z in -1..=2 {
            roles.insert(o.at(-1, bridge_x, z), Paid);
        }
    }
    for (x, z) in [(2, 3), (4, 3), (3, 4)] {
        roles.insert(o.at(-1, x, z), Guard);
    }
    roles.insert(o.at(-1, 3, 3), Shaft);
    roles.insert(o.at(-1, 3, 2), Paid);
    for x in std::iter::once(0).chain(exit) {
        for z in -4..=-2 {
            roles.insert(o.at(-1, x, z), StairOpening);
        }
    }
    for x in -half_platform..=half_platform {
        for z in -9..=-3 {
            roles.insert(
                o.at(-2, x, z),
                match z {
                    -9..=-7 => Track,
                    -6 => Tactile,
                    _ => Platform,
                },
            );
        }
    }
    for x in 2..=4 {
        for z in -2..=2 {
            roles.insert(o.at(-2, x, z), Platform);
        }
    }
    for (x, z) in [(2, 3), (4, 3), (3, 4)] {
        roles.insert(o.at(-2, x, z), Guard);
    }
    roles.insert(o.at(-2, 3, 3), Shaft);
    roles
}

fn stairs(o: Orientation, x: i32) -> [StairFlight; 2] {
    [
        StairFlight {
            lower: o.at(-1, x, 5),
            upper: o.at(0, x, 1),
            treads: [o.point(x, 4), o.point(x, 3), o.point(x, 2)],
        },
        StairFlight {
            lower: o.at(-2, x, -5),
            upper: o.at(-1, x, -1),
            treads: [o.point(x, -4), o.point(x, -3), o.point(x, -2)],
        },
    ]
}

#[allow(dead_code)]
fn build(
    o: Orientation,
    roles: BTreeMap<StoreyPosition, SubwaySurface>,
    secondary: Option<i32>,
    line: Point,
    stop: usize,
    transfer: Vec<Point>,
    exit_transfer: Option<Vec<Point>>,
) -> SubwayStation {
    build_span(
        o,
        roles,
        HALF_PLATFORM,
        secondary,
        line,
        stop,
        transfer,
        exit_transfer,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_span(
    o: Orientation,
    roles: BTreeMap<StoreyPosition, SubwaySurface>,
    half_platform: i32,
    secondary: Option<i32>,
    line: Point,
    stop: usize,
    transfer: Vec<Point>,
    exit_transfer: Option<Vec<Point>>,
) -> SubwayStation {
    use SubwayFixtureKind::{
        Bench, Entrance, Exit, PlatformSign, StreetSign, TicketMachine, Validator,
    };
    let fixture = |at, facing, kind| SubwayFixture { at, facing, kind };
    let mut fixtures = vec![
        fixture(o.at(0, 0, 0), o.outward(), Entrance),
        fixture(o.at(0, 5, 0), o.outward(), StreetSign),
        fixture(o.at(-1, -2, 4), o.inward, TicketMachine),
        fixture(o.at(-1, -1, 2), o.inward, Validator),
        fixture(o.at(-1, 1, 2), o.inward, Validator),
        fixture(o.at(-1, 2, 1), o.inward, PlatformSign),
        fixture(o.at(-2, -7, -3), o.outward(), Bench),
        fixture(o.at(-2, 7, -3), o.outward(), Bench),
        fixture(o.at(-2, -5, -3), o.outward(), PlatformSign),
        fixture(o.at(-2, 5, -3), o.outward(), PlatformSign),
    ];
    if let Some(x) = secondary {
        fixtures.push(fixture(o.at(0, x, 0), o.outward(), Exit));
    }
    let mut flights = stairs(o, 0).to_vec();
    if let Some(x) = secondary {
        flights.extend(stairs(o, x));
    }
    let lift = SubwayLift {
        cab: o.point(3, 3),
        stops: [0, -1, -2].map(|level| SubwayLiftStop {
            landing: o.at(level, 3, 2),
            cab: o.at(level, 3, 3),
        }),
    };
    let bath_points = [o.point(-3, 5), o.point(-3, 4)];
    let floors: Vec<_> = [0, -1, -2]
        .into_iter()
        .map(|level| {
            floor(
                level,
                &roles,
                &fixtures,
                o.street(),
                bath_points,
                o.street(),
            )
        })
        .collect();
    let ground = &floors[0];
    let tiles = ground.cells.iter().map(|cell| cell.point).collect();
    let room_tiles = ground
        .cells
        .iter()
        .filter_map(|cell| match cell.kind {
            FloorCellKind::Room(room) => Some((cell.point, room)),
            _ => None,
        })
        .collect();
    let building = BuildingPlan {
        id: o.origin,
        kind: BuildingKind::Civic,
        storeys: 1,
        door: o.origin,
        supply: o.origin,
        tiles,
        room_tiles,
        props: Vec::new(),
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: BTreeMap::new(),
            lodging: BTreeMap::new(),
            kitchen_runs: BTreeMap::new(),
            domestic_rooms: BTreeMap::new(),
            seating: BTreeMap::new(),
            id: o.origin,
            floors,
            stairs: flights,
        })),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };
    SubwayStation {
        id: o.origin,
        building,
        line,
        stop,
        transfer,
        inward: o.inward,
        platform_axis: o.street(),
        lift,
        fixtures,
        track: (-half_platform..=half_platform)
            .map(|x| o.point(x, -8))
            .filter(|&point| roles.contains_key(&StoreyPosition { point, level: -2 }))
            .collect(),
        exit: secondary.map(|x| o.point(x, 0)),
        exit_transfer,
        roles,
    }
}

fn floor(
    level: i8,
    roles: &BTreeMap<StoreyPosition, SubwaySurface>,
    fixtures: &[SubwayFixture],
    axis: [i32; 2],
    bath_points: [Point; 2],
    bath_face: [i32; 2],
) -> FloorPlan {
    use SubwaySurface::{Guard, StairOpening, Track, Unpaid};
    let cells = roles
        .iter()
        .filter(|(at, _)| at.level == level)
        .map(|(at, &role)| {
            let kind = if level == -1 && role == Unpaid && bath_points.contains(&at.point) {
                FloorCellKind::Room(RoomKind::Bath)
            } else {
                match role {
                    Guard => FloorCellKind::Wall,
                    Track | StairOpening => FloorCellKind::Opening,
                    Unpaid => FloorCellKind::Room(RoomKind::Reception),
                    _ => FloorCellKind::Room(RoomKind::Circulation),
                }
            };
            FloorCell {
                point: at.point,
                kind,
            }
        })
        .collect();
    let mut props = Vec::new();
    if level == -1 {
        let facing = crate::geom::facing_from_delta(bath_face[0], bath_face[1]).unwrap_or(0);
        if roles.get(&StoreyPosition {
            point: bath_points[0],
            level: -1,
        }) == Some(&Unpaid)
        {
            props.push(PropSlot {
                point: bath_points[0],
                role: PropRole::Shelf,
                facing,
            });
        }
        if roles.get(&StoreyPosition {
            point: bath_points[1],
            level: -1,
        }) == Some(&Unpaid)
        {
            props.push(PropSlot {
                point: bath_points[1],
                role: PropRole::Counter,
                facing,
            });
        }
    }
    for fixture in fixtures.iter().filter(|fixture| fixture.at.level == level) {
        let kind = match fixture.kind {
            SubwayFixtureKind::TicketMachine => PropRole::Counter,
            SubwayFixtureKind::Validator => PropRole::DepositBox,
            SubwayFixtureKind::Bench => PropRole::Chair,
            _ => continue,
        };
        let facing =
            crate::geom::facing_from_delta(fixture.facing[0], fixture.facing[1]).unwrap_or(0);
        let point = fixture.at.point;
        props.push(PropSlot {
            point,
            role: kind,
            facing,
        });
        if fixture.kind == SubwayFixtureKind::Bench {
            props.push(PropSlot {
                point: Point::new(point.x + axis[0], point.y + axis[1]),
                role: kind,
                facing,
            });
        }
    }
    FloorPlan {
        level,
        cells,
        edges: Vec::new(),
        props,
    }
}
