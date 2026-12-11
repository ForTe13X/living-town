use std::collections::{BTreeSet, HashSet};
use worldgen::{
    BuildingKind, CHUNK_SIZE, Point, Terrain,
    hall_hotel::HallHotelProgram,
    regional::{
        HALL_HOTEL_REGION_GENERATOR_VERSION, HOTEL_INTERIOR_REGION_GENERATOR_VERSION,
        HallHotelBuilding, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn line(start: Point, end: Point) -> Vec<Point> {
    assert!(start.x == end.x || start.y == end.y);
    let dx = (end.x - start.x).signum();
    let dy = (end.y - start.y).signum();
    (0..=(end.x - start.x).abs() + (end.y - start.y).abs())
        .map(|i| Point::new(start.x + dx * i, start.y + dy * i))
        .collect()
}

fn verify(old: &RegionalWorld, now: &RegionalWorld, b: &HallHotelBuilding) {
    let site = b.site;
    let plan = b.plan();
    assert_eq!(plan.kind, BuildingKind::Hotel);
    assert!(plan.dwellings.is_empty());
    let floors = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(floors.floors.len(), 3);
    let occupied: HashSet<_> = plan.tiles.iter().copied().collect();
    let mut chunks: BTreeSet<_> = floors
        .floors
        .iter()
        .flat_map(|f| f.cells.iter().map(|c| c.point.chunk()))
        .collect();
    for level in &floors.floors {
        for c in &level.cells {
            assert_eq!(
                now.hall_hotel_building_on(c.point, level.level)
                    .unwrap()
                    .site,
                site
            );
            if level.level == 0 {
                assert_eq!(
                    now.ground_detail_blocks_at(c.point),
                    level.props.iter().any(|r| r.point == c.point)
                        || c.kind == FloorCellKind::Opening
                );
            }
        }
        for &edge in &level.edges {
            assert_eq!(
                now.hall_hotel_edge_between(edge.a, edge.b, level.level),
                Some(edge)
            );
            assert_eq!(
                now.hall_hotel_edge_between(edge.b, edge.a, level.level),
                Some(edge)
            );
        }
    }
    for p in b.street_to_lobby() {
        chunks.insert(p.chunk());
        assert!(now.tile(p).walkable());
        assert!(!now.ground_detail_blocks_at(p));
    }
    let link = b.frontage.link;
    assert!(
        old.road_link_route(link[0], link[1])
            .unwrap()
            .contains(&b.street)
    );
    for (curb, aisle) in b.vehicle_lanes() {
        assert!(old.road_link_covers(link[0], link[1], curb));
        assert_eq!(old.tile(curb).terrain, Terrain::Road);
        assert_eq!(old.tile(curb), now.tile(curb));
        for p in line(curb, aisle).into_iter().skip(1) {
            chunks.insert(p.chunk());
            assert_eq!(now.tile(p).terrain, Terrain::Pavement);
            assert!(matches!(
                old.tile(p).terrain,
                Terrain::Grass | Terrain::Field | Terrain::Pavement
            ));
        }
    }
    let mut stalls = HashSet::new();
    for (lo, hi) in b.parking_bays() {
        assert_eq!((hi.x - lo.x) * (hi.y - lo.y), 15);
        for x in lo.x..hi.x {
            for y in lo.y..hi.y {
                let p = Point::new(x, y);
                chunks.insert(p.chunk());
                assert!(stalls.insert(p));
                assert_eq!(now.tile(p).terrain, Terrain::Pavement);
                assert_eq!(now.building_id_at(p), None);
            }
        }
    }
    let clearance_squared = occupied
        .iter()
        .flat_map(|p| {
            stalls.iter().map(move |q| {
                let dx = p.x.abs_diff(q.x).saturating_sub(1);
                let dy = p.y.abs_diff(q.y).saturating_sub(1);
                dx * dx + dy * dy
            })
        })
        .min()
        .unwrap();
    assert_eq!(
        clearance_squared,
        match site.program {
            HallHotelProgram::Compact32 => 1,
            HallHotelProgram::Dining34 => 4,
        }
    );
    for (inside, outside) in site.exterior_doors(now.seed()) {
        assert_eq!(now.building_id_at(inside), Some(site.entrance));
        assert_eq!(now.building_id_at(outside), None);
        assert_eq!(now.tile(outside).terrain, Terrain::Pavement);
        assert!(matches!(
            now.hall_hotel_edge_between(inside, outside, 0)
                .unwrap()
                .kind,
            FloorEdgeKind::Door { .. }
        ));
    }
    for c in chunks {
        let old_chunk = old.chunk(c);
        let new_chunk = now.chunk(c);
        let prior_plans = old.buildings_in_chunk(c);
        let mut current = now.buildings_in_chunk(c);
        let includes = floors
            .floors
            .iter()
            .any(|f| f.cells.iter().any(|p| p.point.chunk() == c));
        assert_eq!(
            current.iter().filter(|p| p.id == site.entrance).count(),
            usize::from(includes)
        );
        current.retain(|p| p.id != site.entrance);
        assert_eq!(prior_plans, current);
        for i in 0..CHUNK_SIZE * CHUNK_SIZE {
            let p = Point::new(c.origin().x + i % CHUNK_SIZE, c.origin().y + i / CHUNK_SIZE);
            let before = old_chunk.tile(p).unwrap();
            let after = new_chunk.tile(p).unwrap();
            assert_eq!(now.tile(p), after);
            if occupied.contains(&p) {
                assert!(matches!(before.terrain, Terrain::Grass | Terrain::Field));
                assert_eq!(after.terrain, Terrain::Floor);
                assert_eq!(old.building_id_at(p), None);
                assert_eq!(now.building_id_at(p), Some(site.entrance));
            } else if before != after {
                assert!(matches!(before.terrain, Terrain::Grass | Terrain::Field));
                assert_eq!(after.terrain, Terrain::Pavement);
                assert_eq!(old.building_id_at(p), None);
                assert_eq!(now.building_id_at(p), None);
            }
        }
    }
}

#[test]
fn both_lowrise_programs_add_new_properties_with_contiguous_existing_road_access() {
    let old = RegionalWorld::with_version(42, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
    assert!(old.hall_hotels().is_empty());
    let world = RegionalWorld::with_version(42, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
    let corner = world
        .hall_hotel_building_on(Point::new(-5824, -296229), 0)
        .unwrap();
    let link = corner.frontage.link;
    let turn = old.hall_hotel_road_turns(corner.site, link, 150)[1].unwrap();
    assert_eq!(turn.direction, Point::new(0, 1));
    assert_eq!(turn.width_metres, 5);
    assert!(turn.municipal_street && turn.other_incident_link.is_none());
    assert_eq!(turn.lane_distance2, 9);
    assert_eq!(turn.junction_distance2, 58);
    let edge = Point::new(turn.branch.x, turn.branch.y - 1);
    assert_eq!(old.tile(edge).terrain, Terrain::Road);
    assert!(old.road_link_covers(link[0], link[1], edge));
    for step in 0..i32::from(turn.run_metres) {
        let q = Point::new(turn.branch.x, turn.branch.y + step);
        assert_eq!(old.tile(q).terrain, Terrain::Road);
        assert_eq!(old.tile(q), world.tile(q));
        assert!(!old.road_link_covers(link[0], link[1], q));
    }
    for p in [HallHotelProgram::Compact32, HallHotelProgram::Dining34] {
        verify(&old, &world, world.first_hall_hotel(p).unwrap());
    }
}

#[test]
#[ignore = "paired grade, property, road, parking, owner and directed-edge QA on all streamed locations in nine states"]
fn all_new_hall_hotels_stream_without_mutating_prior_buildings_or_roads() {
    for seed in [
        42, 731, 20261117, 101, 271828, 806573, 260319, 11282026, 31122026,
    ] {
        let old =
            RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
        let now = RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
        let mut filled = 0;
        for (_, p, _, stats) in now.hall_hotel_siting_stats() {
            let setbacks = match p {
                HallHotelProgram::Compact32 => 5,
                HallHotelProgram::Dining34 => 6,
            };
            assert_eq!(
                stats.frontages_examined,
                (stats.road_faces - stats.unsuitable_curbs) * setbacks
            );
            assert_eq!(
                stats.frontages_examined,
                stats.blocked_by_neighbors
                    + stats.blocked_by_ground
                    + stats.blocked_by_parking
                    + stats.blocked_by_property
                    + stats.lower_rank
                    + stats.sites
            );
            filled += stats.sites;
        }
        assert_eq!(now.hall_hotels().len(), filled);
        for site in now.hall_hotels() {
            verify(&old, &now, site);
        }
        eprintln!("verified {filled} v32 properties on seed {seed}");
    }
}
