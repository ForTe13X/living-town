use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, Point, Terrain,
    regional::{
        RegionalWorld, STUDIO_REGION_GENERATOR_VERSION, STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
    },
    storeys::FloorEdgeKind,
};
fn witness(seed: u64, entrance: Point, units: u8) {
    let old = RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(seed, STUDIO_TRANSFER_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(new.version(), STUDIO_TRANSFER_REGION_GENERATOR_VERSION);
    assert!(old.studio_transfers_near(entrance).is_empty());
    let transfer = new
        .studio_transfers_near(entrance)
        .iter()
        .find(|t| t.receiver.site.entrance == entrance)
        .unwrap();
    assert_eq!(old.spawn(), new.spawn());
    assert_eq!(old.first_outpost(), new.first_outpost());
    assert_eq!(old.tile(old.spawn()), new.tile(new.spawn()));
    assert_eq!(
        old.building_id_at(old.first_outpost()),
        new.building_id_at(new.first_outpost())
    );
    let b = &transfer.receiver;
    assert_eq!(b.site.units, units);
    assert!(b.branched);
    let plan = b.build_plan(seed);
    assert_eq!(plan.dwellings.len(), usize::from(units));
    assert_eq!(new.studio_building_on(entrance, 0).unwrap().site, b.site);
    assert_eq!(old.building_id_at(entrance), None);
    assert_eq!(new.building_id_at(entrance), Some(entrance));
    let outdoor = Point::new(entrance.x - b.site.inward.x, entrance.y - b.site.inward.y);
    assert_eq!(
        new.studio_edge_between(outdoor, entrance, 0).unwrap().kind,
        FloorEdgeKind::Door { anchor: entrance }
    );
    assert_eq!(new.tile(b.street).terrain, Terrain::Road);
    assert_eq!(new.tile(b.sidewalk).terrain, Terrain::Pavement);
    let mut used = BTreeSet::new();
    let mut total = 0usize;
    for d in &transfer.donors {
        assert!(used.insert(d.door));
        assert!((5..=9).contains(&d.units));
        assert_eq!(d.route.first(), Some(&d.door));
        assert_eq!(d.route.last(), Some(&entrance));
        let mut walked = 0usize;
        for pair in d.route.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            assert!(a.x == b.x || a.y == b.y);
            let mut p = a;
            while p != b {
                let q = Point::new(p.x + (b.x - p.x).signum(), p.y + (b.y - p.y).signum());
                assert!(
                    new.tile(q).walkable() && !new.ground_detail_blocks_at(q),
                    "{seed} {:?}",
                    q
                );
                assert!(
                    new.atlas()
                        .sample(p)
                        .unwrap()
                        .elevation_m
                        .abs_diff(new.atlas().sample(q).unwrap().elevation_m)
                        <= 1
                );
                if q != entrance {
                    assert_eq!(old.tile(q), new.tile(q));
                }
                p = q;
                walked += 1;
            }
        }
        assert_eq!(walked, usize::from(d.walking_metres));
        assert!(walked <= 600);
        let prior = old
            .buildings_in_chunk(d.door.chunk())
            .into_iter()
            .find(|p| p.door == d.door)
            .unwrap();
        assert_eq!(prior.kind, BuildingKind::Apartment);
        assert_eq!(prior.dwellings.len(), usize::from(d.units));
        total += prior.dwellings.len();
        assert!(
            old.housing_mix_building_at(d.door).is_none() && old.attached_bay_at(d.door).is_none()
        );
        let chunks: BTreeSet<_> = prior.tiles.iter().map(|p| p.chunk()).collect();
        for c in chunks {
            assert!(!new.buildings_in_chunk(c).iter().any(|p| p.id == prior.id));
        }
        for p in prior.tiles {
            assert_ne!(new.building_id_at(p), Some(prior.id));
            assert_ne!(new.tile(p).terrain, Terrain::Floor);
        }
    }
    assert_eq!(total, usize::from(units));
    let streamed = new
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|p| p.id == entrance)
        .unwrap();
    assert_eq!(streamed, plan);
    let (lo, hi) = b.site.bounds();
    let stack = plan.resolved_storeys.as_ref().unwrap();
    let grade = stack.floor(0).unwrap();
    let mut chunks = std::collections::BTreeMap::new();
    for y in lo.y..hi.y {
        for x in lo.x..hi.x {
            let p = Point::new(x, y);
            let chunk = chunks
                .entry(p.chunk())
                .or_insert_with(|| new.chunk(p.chunk()));
            assert_eq!(new.tile(p), chunk.tile(p).unwrap());
            assert_eq!(new.studio_building_at(p).is_some(), grade.cell(p).is_some());
        }
    }
}
#[test]
fn funded_sources_routes_and_receivers_match_the_streamed_game() {
    witness(42, Point::new(52373, -211931), 52);
    witness(101, Point::new(41357, -205165), 66);
    witness(260319, Point::new(52066, -229786), 52);
}
