use std::collections::{BTreeSet, HashMap, VecDeque};
use worldgen::{
    BuildingKind, ChunkCoord, Point, Terrain,
    motel::{MotelPaving, MotelSpace},
    regional::{
        MOTEL_REGION_GENERATOR_VERSION, MotelBuilding, MotelContext, RegionalWorld,
        STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
    },
    storeys::FloorEdgeKind,
};

fn offset(p: Point, n: Point) -> Point {
    Point::new(p.x + n.x, p.y + n.y)
}

fn check_site(old: &RegionalWorld, new: &RegionalWorld, b: &MotelBuilding) {
    let s = b.site;
    if b.context == MotelContext::TownNeighborhood {
        assert_eq!(
            old.atlas()
                .sample(s.entrance)
                .unwrap()
                .settlement
                .unwrap()
                .id,
            b.settlement
        );
        assert!((6..=28).contains(&b.nearby_ordinary.unwrap()));
    }
    let seed = new.seed();
    let plan = b.plan();
    assert_eq!(plan.kind, BuildingKind::Motel);
    assert_eq!(plan.door, s.entrance);
    assert!(plan.dwellings.is_empty());
    let floors = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(floors.floors.len(), 1);
    let floor = floors.floor(0).unwrap();
    assert_eq!(s.space_at(seed, s.entrance), Some(MotelSpace::Reception));
    assert_eq!(new.motel_building_at(s.entrance).unwrap().site, s);
    assert!(new.motel_building_on(s.entrance, 1).is_none());
    let road = new.road_link_route(b.road[0], b.road[1]).unwrap();
    assert_eq!(road[b.approach_metres], b.street);
    assert_eq!(b.pedestrian_approach().next(), Some(b.street));
    assert_eq!(b.pedestrian_approach().last(), Some(s.entrance));
    assert_eq!(old.tile(b.street), new.tile(b.street));
    assert_eq!(old.tile(b.access).terrain, Terrain::Road);
    assert_eq!(new.tile(b.access), old.tile(b.access));
    assert_eq!(b.paving_at(b.sidewalk), Some(MotelPaving::Walkway));
    assert_eq!(offset(b.sidewalk, s.inward), s.entrance);

    let (lo, hi) = b.parcel_bounds();
    let a = lo.chunk();
    let z = Point::new(hi.x - 1, hi.y - 1).chunk();
    let mut old_chunks = HashMap::new();
    let mut new_chunks = HashMap::new();
    let mut old_ids = BTreeSet::new();
    for cy in a.y..=z.y {
        for cx in a.x..=z.x {
            let c = ChunkCoord::new(cx, cy);
            old_chunks.insert(c, old.chunk(c));
            new_chunks.insert(c, new.chunk(c));
            let prior = old.buildings_in_chunk(c);
            old_ids.extend(prior.iter().map(|p| p.id));
            let mut current = new.buildings_in_chunk(c);
            let owns = floor.cells.iter().any(|t| t.point.chunk() == c);
            assert_eq!(
                current.iter().filter(|p| p.id == plan.id).count(),
                usize::from(owns)
            );
            current.retain(|p| p.id != plan.id);
            assert_eq!(current, prior);
        }
    }
    assert!(!old_ids.contains(&s.entrance));
    let props: BTreeSet<_> = plan.props.iter().map(|p| p.point).collect();
    let mut outdoor = BTreeSet::new();
    for y in lo.y..hi.y {
        for x in lo.x..hi.x {
            let p = Point::new(x, y);
            let prev = old_chunks[&p.chunk()].tile(p).unwrap();
            let now = new_chunks[&p.chunk()].tile(p).unwrap();
            assert_eq!(new.tile(p), now);
            let role = s.space_at(seed, p);
            let paving = b.paving_at(p);
            assert_eq!(
                new.motel_parcel_at(p).is_some(),
                role.is_some() || paving.is_some()
            );
            assert_eq!(
                new.building_id_at(p),
                if role.is_some() {
                    Some(s.entrance)
                } else {
                    old.building_id_at(p)
                }
            );
            if role.is_none() && paving.is_none() {
                assert_eq!(prev, now);
                continue;
            }
            let ground = old.atlas().sample(p).unwrap();
            assert!(
                !ground.water
                    && ground.settlement.is_none_or(|a| b.context
                        == MotelContext::TownNeighborhood
                        && a.id == b.settlement)
            );
            assert!(
                prev.feature.is_none()
                    && (matches!(prev.terrain, Terrain::Field | Terrain::Grass)
                        || (b.context == MotelContext::TownNeighborhood
                            && prev == now
                            && prev.terrain == Terrain::Pavement))
            );
            assert_eq!(old.building_id_at(p), None);
            assert_eq!(prev.elevation, now.elevation);
            if role.is_some() {
                assert!(floor.cell(p).is_some() && paving.is_none());
                assert_eq!(now.terrain, Terrain::Floor);
                assert!(now.feature.is_none());
                assert_eq!(new.ground_detail_blocks_at(p), props.contains(&p));
            } else {
                assert_eq!(now.terrain, Terrain::Pavement);
                assert!(now.walkable());
                outdoor.insert(p);
            }
        }
    }
    let mut queue = VecDeque::from([b.sidewalk]);
    let mut reached = BTreeSet::from([b.sidewalk]);
    while let Some(p) = queue.pop_front() {
        for n in [
            Point::new(0, 1),
            Point::new(1, 0),
            Point::new(-1, 0),
            Point::new(0, -1),
        ] {
            let q = offset(p, n);
            if outdoor.contains(&q) && reached.insert(q) {
                queue.push_back(q);
            }
        }
    }
    let guests = s.guest_rooms(seed);
    assert_eq!(
        guests.len(),
        usize::from(s.front_bays) + usize::from(s.rear_bays)
    );
    let mut keys = BTreeSet::new();
    for g in guests {
        assert!(reached.contains(&g.outside));
        assert_eq!(b.paving_at(g.outside), Some(MotelPaving::Walkway));
        for (outside, inside) in [(g.outside, g.entrance), (g.bath_approach, g.bath_door)] {
            assert!(keys.insert(inside));
            let door = new.motel_edge_between(outside, inside, 0).unwrap();
            assert_eq!(door.kind, FloorEdgeKind::Door { anchor: inside });
            assert_eq!(new.motel_edge_between(inside, outside, 0), Some(door));
            assert!(
                old.motel_edge_between(outside, inside, 0).is_none()
                    && new.motel_edge_between(outside, inside, 1).is_none()
            );
            assert_eq!(new.motel_building_at(inside).unwrap().site, s);
        }
    }
    for edge in &floor.edges {
        assert_eq!(new.motel_edge_between(edge.a, edge.b, 0), Some(*edge));
    }
    let lanes: Vec<_> = b.vehicle_lanes().collect();
    assert_eq!(lanes.len(), 5);
    for (mut p, last) in lanes {
        assert_eq!(old.tile(p).terrain, Terrain::Road);
        assert_eq!(new.tile(p), old.tile(p));
        let mut h = old.atlas().sample(p).unwrap().elevation_m;
        while p != last {
            p = offset(p, s.inward);
            let next = old.atlas().sample(p).unwrap().elevation_m;
            assert!(next.abs_diff(h) <= 1);
            h = next;
            assert_eq!(b.paving_at(p), Some(MotelPaving::Forecourt));
        }
    }
    let mut stalls = BTreeSet::new();
    for (low, high) in b.parking_bays() {
        let dx = high.x - low.x;
        let dy = high.y - low.y;
        assert!(matches!((dx, dy), (3, 5) | (5, 3)));
        for y in low.y..high.y {
            for x in low.x..high.x {
                let p = Point::new(x, y);
                assert!(stalls.insert(p));
                assert_eq!(b.paving_at(p), Some(MotelPaving::Forecourt));
            }
        }
    }
    assert!(!stalls.is_empty());
}

#[test]
fn country_and_town_approaches_stream_only_new_transient_lodging() {
    let old = RegionalWorld::with_version(42, STUDIO_TRANSFER_REGION_GENERATOR_VERSION).unwrap();
    let w = RegionalWorld::with_version(42, MOTEL_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(w.version(), MOTEL_REGION_GENERATOR_VERSION);
    assert!(old.motels().is_empty() && old.motel_siting_stats().is_empty());
    let cases = [
        (Point::new(44091, -221486), Point::new(0, -1), 12, 9),
        (Point::new(75180, -195394), Point::new(1, 0), 6, 4),
        (Point::new(109883, -155649), Point::new(-1, 0), 6, 4),
    ];
    let reopened = RegionalWorld::with_version(42, MOTEL_REGION_GENERATOR_VERSION).unwrap();
    // This lot participates in the older attached-home program. A motel on adjacent
    // land used to change whether the old program fit when its block cache was cold.
    let archived_gate = Point::new(-112154, -4679);
    check_site(
        &old,
        &reopened,
        reopened.motel_building_at(archived_gate).unwrap(),
    );
    for (point, n, a, b) in cases {
        let m = w.motel_building_at(point).unwrap();
        assert_eq!(
            (m.site.inward, m.site.front_bays, m.site.rear_bays),
            (n, a, b)
        );
        check_site(&old, &w, m);
    }
}

#[test]
#[ignore = "Full eight-world check of every prior tile, streamed building, guest threshold, road and stall"]
fn all_eight_worlds_preserve_every_fitted_gateway() {
    for seed in [42, 731, 20261117, 101, 271828, 806573, 260319, 11282026] {
        let old =
            RegionalWorld::with_version(seed, STUDIO_TRANSFER_REGION_GENERATOR_VERSION).unwrap();
        let w = RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).unwrap();
        let mut oriented = BTreeSet::new();
        for m in w.motels() {
            check_site(&old, &w, m);
            oriented.insert(m.site.inward);
        }
        assert_eq!(oriented.len(), 4);
        assert_eq!(
            w.motel_siting_stats()
                .iter()
                .map(|s| s.filled_sites)
                .sum::<usize>(),
            w.motels().len()
        );
        println!(
            "seed {seed}: {} complete motel parcels checked",
            w.motels().len()
        );
    }
}
