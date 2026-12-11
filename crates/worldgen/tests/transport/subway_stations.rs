use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    regional::{
        BUS_REGION_GENERATOR_VERSION, RegionalWorld, SUBWAY_REGION_GENERATOR_VERSION,
        SubwayFixtureKind, SubwayStation, SubwaySurface, TractTile,
    },
    storeys::{FloorPlan, StoreyPosition},
};

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x + 1, p.y),
        Point::new(p.x - 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x, p.y - 1),
    ]
}

fn reachable(floor: &FloorPlan, from: Point, cabin: Point) -> BTreeSet<Point> {
    let passable = |point| {
        point != cabin
            && floor.cell(point).is_some_and(|cell| cell.walkable())
            && !floor.props.iter().any(|prop| prop.point == point)
    };
    assert!(passable(from));
    let mut reached = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        for next in neighbors(p) {
            if passable(next) && reached.insert(next) {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn verify_station(region: &RegionalWorld, archived: &RegionalWorld, station: &SubwayStation) {
    let line = region.bus_loop(station.line).unwrap();
    let old_line = archived.bus_loop(station.line).unwrap();
    assert_eq!(line.lane, old_line.lane);
    assert_eq!(line.stops, old_line.stops);
    assert_eq!(station.transfer[0], line.stops[station.stop].boarding);
    assert_eq!(station.transfer.last(), Some(&station.id));
    assert!(station.transfer.len() <= 57);
    assert_eq!(
        station
            .exit_transfer
            .as_ref()
            .and_then(|path| path.last())
            .copied(),
        station.exit
    );
    for path in std::iter::once(&station.transfer).chain(station.exit_transfer.as_ref()) {
        assert_eq!(path[0], line.stops[station.stop].boarding);
        for pair in path.windows(2) {
            assert!(neighbors(pair[0]).contains(&pair[1]));
            assert!(region.tile(pair[0]).walkable());
            assert!(!region.ground_detail_blocks_at(pair[0]));
            assert_eq!(region.tile(pair[0]), archived.tile(pair[0]));
        }
    }

    assert_eq!(station.elevation(0), Some(0.));
    assert_eq!(station.elevation(-1), Some(-4.));
    assert_eq!(station.elevation(-2), Some(-8.3));
    assert_eq!(station.elevation(1), None);
    let stack = station.building.resolved_storeys.as_deref().unwrap();
    let stairs = &stack.stairs;
    assert_eq!(stairs.len(), if station.exit.is_some() { 4 } else { 2 });
    let starts = [station.id, stairs[0].lower.point, stairs[1].lower.point];
    let mut chunks = BTreeMap::new();
    for (index, level) in [0_i8, -1, -2].into_iter().enumerate() {
        let floor = stack.floor(level).unwrap();
        let cab = station.lift.stop(level).unwrap();
        assert_eq!(cab.cab.point, station.lift.cab);
        assert_eq!(cab.cab.level, level);
        assert_eq!(station.surface(cab.cab), Some(SubwaySurface::Shaft));
        assert!(neighbors(cab.cab.point).contains(&cab.landing.point));
        let mut visited = reachable(floor, starts[index], cab.cab.point);
        if level == 0
            && let Some(exit) = station.exit
        {
            visited.extend(reachable(floor, exit, cab.cab.point));
        }
        assert!(visited.contains(&cab.landing.point));
        for stair in stairs {
            for endpoint in [stair.lower, stair.upper] {
                if endpoint.level == level {
                    assert!(
                        visited.contains(&endpoint.point),
                        "level {level}, endpoint {endpoint:?} cannot reach station {:?}",
                        station.id
                    );
                }
            }
        }
        let mut below_road = 0;
        for cell in &floor.cells {
            let at = StoreyPosition {
                point: cell.point,
                level,
            };
            assert_eq!(region.subway_station_on(at).map(|s| s.id), Some(station.id));
            if level == 0 {
                let tile = region.tile(at.point);
                let coord = at.point.chunk();
                assert_eq!(
                    chunks
                        .entry(coord)
                        .or_insert_with(|| region.chunk(coord))
                        .tile(at.point),
                    Some(tile)
                );
                assert_eq!(region.building_id_at(at.point), Some(station.id));
                assert_eq!(archived.tile(at.point).terrain, Terrain::Grass);
                assert_eq!(tile.terrain, Terrain::Pavement);
            } else {
                assert_eq!(archived.building_id_at(at.point), None);
                if stack.floor(0).unwrap().cell(at.point).is_none() {
                    assert_eq!(region.tile(at.point), archived.tile(at.point));
                }
                if region.tile(at.point).terrain == Terrain::Road && visited.contains(&cell.point) {
                    below_road += 1;
                    assert!(
                        region
                            .subway_station_on(StoreyPosition {
                                point: at.point,
                                level: 0
                            })
                            .is_none()
                    );
                }
            }
        }
        if level != 0 {
            assert!(
                below_road >= 8,
                "level {level} lacks actual under-street circulation"
            );
        }
    }
    assert!(station.track.len() >= 24);
    for cell in &station.track {
        let at = StoreyPosition {
            point: *cell,
            level: -2,
        };
        assert_eq!(station.surface(at), Some(SubwaySurface::Track));
        assert!(!stack.floor(-2).unwrap().cell(*cell).unwrap().walkable());
        assert_eq!(region.tile(*cell).terrain, Terrain::Road);
    }
    assert!(station.track.windows(2).all(|pair| {
        Point::new(
            pair[0].x + station.platform_axis[0],
            pair[0].y + station.platform_axis[1],
        ) == pair[1]
    }));
    for kind in [
        SubwayFixtureKind::Entrance,
        SubwayFixtureKind::StreetSign,
        SubwayFixtureKind::TicketMachine,
        SubwayFixtureKind::Validator,
        SubwayFixtureKind::Bench,
        SubwayFixtureKind::PlatformSign,
    ] {
        assert!(station.fixtures.iter().any(|fixture| fixture.kind == kind));
    }
}

fn verify(seed: u64) {
    let region = RegionalWorld::with_version(seed, SUBWAY_REGION_GENERATOR_VERSION).unwrap();
    let stations: Vec<_> = region.subway_stations().collect();
    assert!(!stations.is_empty(), "seed {seed} needs a transfer station");
    let archived = RegionalWorld::with_version(seed, BUS_REGION_GENERATOR_VERSION).unwrap();
    assert!(archived.subway_stations().next().is_none());
    assert_eq!(region.urban_districts(), archived.urban_districts());
    assert_eq!(region.bus_loops().count(), archived.bus_loops().count());
    for station in &stations {
        println!(
            "seed {seed}, door {:?}, Prairie Loop {:?} stop {}, transfer {} m, exit {:?}, orientation {:?}",
            station.id,
            station.line,
            station.stop,
            station.transfer.len() - 1,
            station.exit,
            station.inward,
        );
        verify_station(&region, &archived, station);
    }
    assert!(
        stations
            .iter()
            .any(|site| site.stop == 1 && site.exit.is_some()),
        "seed {seed} needs a destination-side station with two exits"
    );
}

#[test]
fn neighborhood_square_transfer_keeps_streets_and_fit() {
    verify(42);
}

#[test]
fn formal_garden_transfer_restores_its_own_depth() {
    verify(731);
}

#[test]
fn railway_keeps_road_cells_and_connects_two_clear_platforms() {
    for seed in [42, 731] {
        let region = RegionalWorld::new(seed).unwrap();
        let archived = RegionalWorld::with_version(seed, SUBWAY_REGION_GENERATOR_VERSION).unwrap();
        assert!(archived.subway_rail_lines().next().is_none());
        assert_eq!(
            region.urban_districts().len(),
            archived.urban_districts().len()
        );
        for (current, old) in region
            .urban_districts()
            .iter()
            .zip(archived.urban_districts())
        {
            assert_eq!(
                (
                    current.id,
                    current.settlement,
                    current.tier,
                    current.road,
                    &current.accesses
                ),
                (old.id, old.settlement, old.tier, old.road, &old.accesses)
            );
        }
        assert!(region.subway_rail_lines().next().is_some(), "seed {seed}");
        let mut reserved = BTreeSet::new();
        for line in region.subway_rail_lines() {
            let [first, last] = line.stops;
            assert_ne!(first.station, last.station);
            assert_eq!(line.level(), -2);
            assert_eq!(line.elevation(), -8.3);
            assert!(first.lane_index >= 8 && last.lane_index + 8 < line.lane.len());
            assert!(line.lane.windows(2).all(|pair| {
                let [x, y] = line.forward;
                Point::new(pair[0].x + x, pair[0].y + y) == pair[1]
            }));
            let original = region.subway_station(first.station).unwrap();
            assert_eq!(Some(original), archived.subway_station(first.station));
            let district = region
                .urban_districts()
                .iter()
                .find(|d| d.id == original.line)
                .unwrap();
            let height = region.atlas().sample(first.station).unwrap().elevation_m;
            for stop in line.stops {
                let station = region.subway_station(stop.station).unwrap();
                let [x, y] = stop.side;
                let berth = line.lane[stop.lane_index];
                let stack = station.building.resolved_storeys.as_deref().unwrap();
                let floor = stack.floor(line.level()).unwrap();
                let start = stack.stairs[1].lower.point;
                let from_lift = station.lift.stop(-2).unwrap().landing.point;
                assert_eq!(
                    stop.boarding.point,
                    Point::new(berth.x + 2 * x, berth.y + 2 * y)
                );
                assert_eq!(x * line.forward[0] + y * line.forward[1], 0);
                assert_eq!(station.surface(stop.boarding), Some(SubwaySurface::Tactile));
                assert!(reachable(floor, start, station.lift.cab).contains(&stop.boarding.point));
                assert!(
                    reachable(floor, from_lift, station.lift.cab).contains(&stop.boarding.point)
                );
                assert_eq!(region.subway_rail_stop(stop.station), Some(&stop));
                for delta in -1..=1 {
                    let track = Point::new(berth.x + delta * x, berth.y + delta * y);
                    assert!(!floor.cell(track).unwrap().walkable());
                }
            }
            for &point in &line.lane {
                let [a, b] = line.stops[0].side;
                for lateral in -1..=1 {
                    let cell = Point::new(point.x + lateral * a, point.y + lateral * b);
                    assert!(reserved.insert(cell));
                    assert_eq!(region.tile(cell), archived.tile(cell));
                    assert_eq!(region.tile(cell).terrain, Terrain::Road);
                    assert_eq!(district.tile(cell), Some(TractTile::Street));
                    assert!(
                        region
                            .atlas()
                            .sample(cell)
                            .unwrap()
                            .elevation_m
                            .abs_diff(height)
                            <= 2
                    );
                    let at = StoreyPosition {
                        point: cell,
                        level: line.level(),
                    };
                    if let Some(station) = region.subway_station_on(at) {
                        assert_eq!(station.surface(at), Some(SubwaySurface::Track));
                    }
                }
            }
            println!(
                "seed {seed}: {} metres of usable rail, {:?}",
                line.lane.len(),
                line.id
            );
        }
    }
}
