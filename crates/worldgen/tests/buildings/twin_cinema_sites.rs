use std::collections::BTreeSet;
use worldgen::{
    Feature, Terrain,
    regional::{
        CivicVenue, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, RegionalWorld, SiteKind,
        TWIN_CINEMA_REGION_GENERATOR_VERSION, TractParcelKind,
    },
};

#[test]
fn a_connected_service_block_streams_the_same_twin_from_each_intersecting_chunk() {
    for seed in [42, 97, 21013] {
        let world =
            RegionalWorld::with_version(seed, TWIN_CINEMA_REGION_GENERATOR_VERSION).unwrap();
        let access = world.twin_cinema_access().unwrap();
        let venues: Vec<_> = world.twin_cinemas().collect();
        assert_eq!(venues.len(), 1);
        let plan = venues[0];
        assert_eq!(plan.id, access.entrance);
        assert_eq!(plan.door, access.entrance);
        let tract = world
            .settlement_tracts()
            .iter()
            .find(|t| t.parcels.iter().any(|parcel| parcel.id == plan.id))
            .unwrap();
        let plot = tract.parcels.iter().find(|p| p.id == plan.id).unwrap();
        assert_eq!(plot.kind, TractParcelKind::Service);
        assert_eq!(plot.forward, access.inward);
        assert_eq!(tract.settlement, access.settlement);
        assert_eq!(tract.road, access.regional_road);
        assert!(
            tract
                .parcels
                .iter()
                .filter(|p| p.id != plot.id)
                .all(|p| plot.max.x <= p.min.x
                    || p.max.x <= plot.min.x
                    || plot.max.y <= p.min.y
                    || p.max.y <= plot.min.y)
        );
        let public = &access.street_to_door;
        let regional = &access.regional_curb_to_street;
        assert_eq!(public.first(), regional.last());
        assert_eq!(public.last(), Some(&plan.door));
        assert!(world.road_link_covers(tract.road[0], tract.road[1], regional[0]));
        assert!(
            regional
                .iter()
                .all(|&p| world.tile(p).terrain == Terrain::Road)
        );
        assert!(
            regional
                .windows(2)
                .chain(public.windows(2))
                .all(|p| p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y) == 1)
        );
        for &p in &public[1..public.len() - 1] {
            assert_eq!(world.tile(p).terrain, Terrain::Pavement);
            assert!(!world.ground_detail_blocks_at(p));
        }
        assert_eq!(world.tile(plan.door).feature, Some(Feature::Door));
        assert_eq!(
            world.find_site(plan.door, SiteKind::Cinema, 4, |b| Some(b.id)),
            Some(plan.id)
        );
        let chunks: BTreeSet<_> = plan.tiles.iter().map(|p| p.chunk()).collect();
        assert!(chunks.len() >= 4);
        for c in chunks {
            let chunk = world.chunk(c);
            let peers = world.buildings_in_chunk(c);
            let copies: Vec<_> = peers.iter().filter(|b| b.id == plan.id).collect();
            assert_eq!(copies.as_slice(), &[plan]);
            for &q in plan.tiles.iter().filter(|q| q.chunk() == c) {
                assert!(world.atlas().is_dry_ground(q));
                assert_eq!(world.building_id_at(q), Some(plan.id));
                assert_eq!(chunk.tile(q), Some(world.tile(q)));
                assert!(
                    peers
                        .iter()
                        .all(|b| b.id == plan.id || !b.tiles.contains(&q))
                );
            }
        }
    }
}

#[test]
fn compact_cinemas_survive_on_tight_plots_and_in_archived_regions() {
    for (seed, version, count) in [
        (42, MEDICAL_CAMPUS_REGION_GENERATOR_VERSION, 2),
        (731, TWIN_CINEMA_REGION_GENERATOR_VERSION, 2),
        (13781, TWIN_CINEMA_REGION_GENERATOR_VERSION, 1),
    ] {
        let world = RegionalWorld::with_version(seed, version).unwrap();
        assert!(world.twin_cinema_access().is_none());
        let compact: Vec<_> = world
            .public_venues()
            .filter(|b| b.civic_venue() == Some(CivicVenue::Cinema))
            .collect();
        assert_eq!(compact.len(), count);
        assert!(compact.iter().all(|b| b.storeys == 1));
    }
}
