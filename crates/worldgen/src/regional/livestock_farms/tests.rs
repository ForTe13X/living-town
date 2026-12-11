use std::collections::VecDeque;

use crate::Terrain;

use super::*;

fn cardinal(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

fn walk(
    atlas: &LivestockAtlas,
    farm: &LivestockFarm,
    start: Point,
    open_gate: Option<Point>,
) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(p) = pending.pop_front() {
        for [dx, dy] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let next = Point::new(p.x + dx, p.y + dy);
            if atlas.at(next).is_some_and(|(owner, tile)| {
                farm.id == owner.id
                    && tile.is_building()
                    && !tile.blocks()
                    && (tile != LivestockTile::Gate || open_gate == Some(next))
            }) && seen.insert(next)
            {
                pending.push_back(next);
            }
        }
    }
    seen
}

#[test]
fn mills_supply_grade_barns_without_replacing_the_county_road() {
    for seed in [42, 731, 83_557] {
        let world = RegionalWorld::with_version(seed, 159).unwrap();
        let atlas = LivestockAtlas::fit(&world);
        assert!(atlas.sites().len() >= 4, "too few fitted farms in {seed}");
        assert!(
            atlas
                .sites()
                .iter()
                .any(|s| s.tier == LivestockTier::Compact)
        );
        assert!(
            atlas
                .sites()
                .iter()
                .any(|s| s.tier == LivestockTier::County)
        );
        let mut sources = BTreeSet::new();
        for farm in atlas.sites() {
            assert!(sources.insert(farm.source));
            let mill = world.feed_mill(farm.source).unwrap();
            assert_eq!(farm.delivery_route.first(), Some(&mill.exit));
            assert_eq!(farm.delivery_route.last(), Some(&farm.entrance));
            assert_eq!(farm.truck_route.first(), Some(&farm.entrance));
            assert_eq!(farm.truck_route.last(), Some(&farm.exit));
            assert_ne!(farm.entrance, farm.exit);
            let handling = farm.handling.as_ref().unwrap();
            let stop = |point| farm.truck_route.iter().position(|p| *p == point).unwrap();
            assert!(stop(farm.feed_truck) < stop(handling.truck));
            assert!(farm.feed_route.contains(&farm.feed_door));
            assert!(farm.feed_route.contains(&farm.feed.stand));
            assert!(handling.route.contains(&handling.gate));
            assert!(handling.route.contains(&handling.door));
            assert_eq!(handling.route.last(), Some(&handling.stand));
            assert_eq!(farm.staff_route.last(), farm.aisle.first());
            let loaded_chunks: BTreeSet<_> =
                farm.building.tiles.iter().map(|p| p.chunk()).collect();
            for chunk in loaded_chunks {
                assert_eq!(
                    atlas
                        .in_chunk(chunk)
                        .filter(|site| site.id == farm.id)
                        .count(),
                    1
                );
            }
            for route in [
                &farm.delivery_route,
                &farm.truck_route,
                &farm.staff_route,
                &farm.feed_route,
                &farm.aisle,
                &handling.route,
            ] {
                for pair in route.windows(2) {
                    assert!(cardinal(pair[0], pair[1]));
                    let grade = |p| world.atlas().sample(p).unwrap().elevation_m;
                    assert!(grade(pair[0]).abs_diff(grade(pair[1])) <= 1);
                }
            }
            for &point in &farm.delivery_route {
                let tile = world.tile(point);
                assert!(atlas.at(point).is_none());
                assert!(world.atlas().county_road(point));
                assert_eq!(tile.terrain, Terrain::Road);
                assert_eq!(tile.feature, None);
            }
            for pair in farm.truck_route.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                let perpendicular = [a.y - b.y, b.x - a.x];
                for end in [a, b] {
                    for offset in [-1, 0, 1] {
                        let point = Point::new(
                            end.x + offset * perpendicular[0],
                            end.y + offset * perpendicular[1],
                        );
                        match atlas.at(point) {
                            Some((owner, role)) => {
                                assert_eq!(owner.id, farm.id);
                                assert_eq!(role, LivestockTile::Vehicle);
                            }
                            None => assert_eq!(world.tile(point).terrain, Terrain::Road),
                        }
                    }
                }
            }
            for &point in farm
                .staff_route
                .iter()
                .chain(&farm.feed_route)
                .chain(&handling.route)
            {
                assert!(atlas.at(point).is_none_or(|(s, role)| {
                    s.id == farm.id && !role.blocks() && role != LivestockTile::Vehicle
                }));
            }
        }
    }
}

#[test]
fn each_gate_controls_one_pen_without_blocking_the_working_aisle() {
    let world = RegionalWorld::with_version(83_557, 159).unwrap();
    let atlas = LivestockAtlas::fit(&world);
    assert!(!atlas.sites().is_empty());
    for farm in atlas.sites() {
        let closed = walk(&atlas, farm, farm.id, None);
        assert!(closed.contains(&farm.feed.stand));
        assert!(farm.aisle.iter().all(|p| closed.contains(p)));
        let handling = farm.handling.as_ref().unwrap();
        assert!(!closed.contains(&handling.door));
        assert!(walk(&atlas, farm, farm.id, Some(handling.gate)).contains(&handling.door));
        let mut pen_cells = BTreeSet::new();
        for pen in &farm.pens {
            assert_eq!(pen.id, pen.gate);
            assert!(cardinal(pen.gate, pen.aisle) && closed.contains(&pen.aisle));
            assert!(pen.cells.iter().all(|&p| pen_cells.insert(p)));
            assert!(pen.cells.iter().all(|p| !closed.contains(p)));
            let open = walk(&atlas, farm, farm.id, Some(pen.gate));
            assert!(open.contains(&pen.gate));
            assert!(open.contains(&pen.feeder.stand) && open.contains(&pen.drinker.stand));
            assert!(pen.animal_cells.iter().all(|p| open.contains(p)));
            assert!(
                farm.pens
                    .iter()
                    .filter(|other| other.id != pen.id)
                    .all(|other| other.animal_cells.iter().all(|p| !open.contains(p)))
            );
            assert_eq!(pen.animal_tracks.len(), usize::from(pen.herd_size));
            assert_eq!(pen.animal_tracks[0][0], pen.feeder.stand);
            assert_eq!(pen.animal_tracks[1][0], pen.drinker.stand);
            let mut unique = BTreeSet::new();
            for track in &pen.animal_tracks {
                assert_eq!(track.len(), 2);
                assert!(cardinal(track[0], track[1]));
                for point in track {
                    assert!(pen.animal_cells.contains(point) && unique.insert(*point));
                    assert!(atlas.at(*point).is_some_and(|(_, role)| !role.blocks()));
                }
            }
            for station in [pen.feeder, pen.drinker] {
                assert!(cardinal(station.point, station.stand));
                assert!(
                    atlas
                        .at(station.point)
                        .is_some_and(|(_, role)| role.blocks())
                );
                assert!(!pen.animal_cells.contains(&station.point));
            }
            assert_eq!(farm.building.id, farm.id);
            assert_eq!(farm.building.supply, farm.feed.point);
        }
    }
}
