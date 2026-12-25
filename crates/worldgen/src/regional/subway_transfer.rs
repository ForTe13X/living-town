//! Street transfer courts fitted to retained Prairie Loop approaches and rail headhouses.
mod coach;
pub use coach::{CoachSubwayAccess, CoachSubwayInterchange};

use std::collections::{BTreeMap, BTreeSet};

use super::{RegionalWorld, SubwayStation, TractTile, UrbanCrossingTile, UrbanDistrict};
use crate::{ChunkCoord, Point, Terrain, Tile, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SubwayTransferSurface {
    Walk { toward_station: [i32; 2] },
    Crossing { toward_station: [i32; 2] },
    Apron,
    FixtureBay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SubwayTransferFixtureKind {
    Information,
    Bench,
    Planter,
    BicycleRack,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayTransferFixture {
    pub anchor: Point,
    /// World direction facing the public arrival side of the court.
    pub facing: [i32; 2],
    /// Owned metre cells. A multi-cell fixture uses their centre when mounted.
    pub footprint: Vec<Point>,
    pub kind: SubwayTransferFixtureKind,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayTransferCourt {
    pub station: Point,
    /// The Prairie Loop bus line and boarding stop.
    pub line: Point,
    pub stop: usize,
    /// Ordered cardinal route from the signed bus contact to the headhouse.
    pub walk: Vec<Point>,
    pub fixtures: Vec<SubwayTransferFixture>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct SubwayTransferAtlas {
    courts: BTreeMap<Point, SubwayTransferCourt>,
    surfaces: BTreeMap<ChunkCoord, BTreeMap<Point, SubwayTransferSurface>>,
    coach_interchanges: BTreeMap<Point, CoachSubwayInterchange>,
}

impl SubwayTransferAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut result = Self::default();
        let reserved_walks: BTreeSet<_> = world
            .subway_stations()
            .flat_map(|station| {
                station
                    .transfer
                    .iter()
                    .chain(station.exit_transfer.iter().flatten())
            })
            .copied()
            .collect();
        let mut occupied = BTreeSet::new();
        let mut marks = BTreeMap::<Point, Option<SubwayTransferSurface>>::new();
        for end in world.subway_rail_lines().flat_map(|line| &line.stops) {
            let Some(station) = world.subway_station(end.station) else {
                continue;
            };
            let Some(district) = world
                .urban_districts()
                .iter()
                .find(|d| d.id == station.line)
            else {
                continue;
            };
            let Some(walk) = transfer_walk(world, district, station) else {
                continue;
            };
            let Some((cells, fixtures)) = fit_apron(world, district, station, |p| {
                reserved_walks.contains(&p) || occupied.contains(&p)
            }) else {
                continue;
            };
            occupied.extend(cells.iter().copied());
            for p in cells {
                result.insert(p, SubwayTransferSurface::Apron);
            }
            for fixture in &fixtures {
                for &p in &fixture.footprint {
                    result.insert(p, SubwayTransferSurface::FixtureBay);
                }
            }
            for (point, role) in walk {
                marks
                    .entry(point)
                    .and_modify(|previous| {
                        if *previous != Some(role) {
                            // Two endpoints can share a bus approach. Omit any fork whose
                            // single arrow would send one of those routes the wrong way.
                            *previous = None;
                        }
                    })
                    .or_insert(Some(role));
            }
            result.courts.insert(
                station.id,
                SubwayTransferCourt {
                    station: station.id,
                    line: station.line,
                    stop: station.stop,
                    walk: station.transfer.clone(),
                    fixtures,
                },
            );
        }
        for (point, role) in marks {
            if let Some(role) = role {
                result.insert(point, role);
            }
        }
        result
    }

    fn insert(&mut self, point: Point, role: SubwayTransferSurface) {
        self.surfaces
            .entry(point.chunk())
            .or_default()
            .insert(point, role);
    }

    fn surface(&self, point: Point) -> Option<SubwayTransferSurface> {
        self.surfaces.get(&point.chunk())?.get(&point).copied()
    }

    pub(super) fn tile(&self, point: Point, elevation: u16) -> Option<Tile> {
        matches!(
            self.surface(point)?,
            SubwayTransferSurface::Apron | SubwayTransferSurface::FixtureBay
        )
        .then_some(Tile {
            terrain: Terrain::Pavement,
            feature: None,
            elevation: elevation.min(255) as u8,
        })
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.surface(point) == Some(SubwayTransferSurface::FixtureBay)
    }
}

impl RegionalWorld {
    pub fn subway_transfer_courts(&self) -> impl Iterator<Item = &SubwayTransferCourt> {
        self.subway_transfers.courts.values()
    }

    pub fn subway_transfer_court(&self, station: Point) -> Option<&SubwayTransferCourt> {
        self.subway_transfers.courts.get(&station)
    }

    pub fn subway_transfer_surface_at(&self, point: Point) -> Option<SubwayTransferSurface> {
        self.subway_transfers.surface(point)
    }

    pub fn subway_transfer_blocks_at(&self, point: Point) -> bool {
        self.subway_transfers.blocks(point)
    }
}

fn transfer_walk(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    station: &SubwayStation,
) -> Option<Vec<(Point, SubwayTransferSurface)>> {
    let bus_start = world
        .bus_loop(station.line)?
        .stops
        .get(station.stop)?
        .boarding;
    if station.transfer.first() != Some(&bus_start) || station.transfer.last() != Some(&station.id)
    {
        return None;
    }
    station
        .transfer
        .windows(2)
        .map(|pair| {
            let [p, q] = [pair[0], pair[1]];
            if !is_public_step(world, p) || distance(p, q) != 1 {
                return None;
            }
            let toward_station = [q.x - p.x, q.y - p.y];
            let role = match world.tile(p).terrain {
                Terrain::Pavement => SubwayTransferSurface::Walk { toward_station },
                Terrain::Road
                    if matches!(
                        district.crossing_at(p),
                        Some(UrbanCrossingTile::Road { .. })
                    ) =>
                {
                    SubwayTransferSurface::Crossing { toward_station }
                }
                _ => return None,
            };
            Some((p, role))
        })
        .collect()
}

#[derive(Clone, Copy)]
struct ApronLayout {
    width: i32,
    depth: i32,
    service: SubwayTransferFixtureKind,
}

const APRONS: [ApronLayout; 3] = [
    ApronLayout {
        width: 6,
        depth: 3,
        service: SubwayTransferFixtureKind::BicycleRack,
    },
    ApronLayout {
        width: 4,
        depth: 3,
        service: SubwayTransferFixtureKind::Bench,
    },
    ApronLayout {
        width: 2,
        depth: 3,
        service: SubwayTransferFixtureKind::Planter,
    },
];

fn fit_apron(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    station: &SubwayStation,
    occupied: impl Fn(Point) -> bool,
) -> Option<(Vec<Point>, Vec<SubwayTransferFixture>)> {
    let facing = station.inward.map(|axis| -axis);
    let datum = world.atlas().sample(station.id)?.elevation_m;
    for layout in APRONS {
        for setback in 2..=10 {
            for side in [-1, 1] {
                let sideway = station.platform_axis.map(|axis| axis * side);
                let position = |x, z| shift(shift(station.id, sideway, x), station.inward, z);
                let sidewalk_width = setback + layout.width;
                if !(0..sidewalk_width).all(|x| {
                    let point = position(x, -1);
                    district.tile(point) == Some(TractTile::Sidewalk)
                        && world.tile(point).terrain == Terrain::Pavement
                        && is_public_step(world, point)
                        && world
                            .atlas()
                            .sample(point)
                            .is_some_and(|sample| sample.elevation_m == datum)
                }) {
                    continue;
                }
                let cells: Vec<_> = (setback..sidewalk_width)
                    .flat_map(|x| (0..layout.depth).map(move |z| position(x, z)))
                    .collect();
                if cells
                    .iter()
                    .any(|&p| occupied(p) || !available_ground(world, district, p, datum))
                    || !world
                        .urban_verges
                        .intersecting(&cells.iter().copied().collect())
                        .is_empty()
                {
                    continue;
                }

                // The first two rows remain open from the pavement to every bay.
                // Fixtures mount in the back row and look onto the shared approach.
                let back = layout.depth - 1;
                let information = position(setback, back);
                let service_cells = match layout.service {
                    SubwayTransferFixtureKind::Bench | SubwayTransferFixtureKind::BicycleRack => {
                        vec![
                            position(sidewalk_width - 2, back),
                            position(sidewalk_width - 1, back),
                        ]
                    }
                    _ => vec![position(sidewalk_width - 1, back)],
                };
                let fixtures = vec![
                    SubwayTransferFixture {
                        anchor: information,
                        facing,
                        footprint: vec![information],
                        kind: SubwayTransferFixtureKind::Information,
                    },
                    SubwayTransferFixture {
                        anchor: service_cells[0],
                        facing,
                        footprint: service_cells,
                        kind: layout.service,
                    },
                ];
                return Some((cells, fixtures));
            }
        }
    }
    None
}

fn available_ground(world: &RegionalWorld, district: &UrbanDistrict, p: Point, datum: u16) -> bool {
    let tile = world.tile(p);
    matches!(district.tile(p), Some(TractTile::Meadow | TractTile::Lawn))
        && tile.terrain == Terrain::Grass
        && tile.feature.is_none()
        && world
            .atlas()
            .sample(p)
            .is_some_and(|sample| sample.elevation_m == datum)
        && district
            .parcels
            .iter()
            .all(|parcel| !super::tract::site::within(p, parcel.min, parcel.max))
        && world
            .subway_station_on(StoreyPosition { point: p, level: 0 })
            .is_none()
        && world.building_id_at(p).is_none()
        && world.neighborhood_park_at(p).is_none()
        && world.park_fieldhouse_surface_at(p).is_none()
        && world.civic_site_at(p).is_none()
        && !world.parking_pavement_at(p)
        && !world.bus_shelter_pad_at(p)
        && !world.ground_detail_blocks_at(p)
}

fn is_public_step(world: &RegionalWorld, point: Point) -> bool {
    let tile = world.tile(point);
    tile.feature.is_none() && !world.ground_detail_blocks_at(point)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn shift(point: Point, [x, y]: [i32; 2], metres: i32) -> Point {
    Point::new(point.x + x * metres, point.y + y * metres)
}
