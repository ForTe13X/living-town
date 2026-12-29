//! The occupied layer replaces the complete older parcel. Compare all
//! cells, including unoccupied sides of fittings and outdoor pavement.
use super::super::*;
use crate::{Feature, FixtureSlot, PCG_V3_REGION_GENERATOR_VERSION as V3, regional::WorldFeatures};

#[test]
fn allocated_sites_keep_their_own_floor_doors_and_obstacles() {
    for seed in [42, 99173, 573114] {
        let mut features = WorldFeatures::for_version(V3);
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        let w =
            RegionalWorld::load_or_build_cached_features(seed, V3, features).expect("planned town");
        let registry = LayerRegistry::standard();
        let mut doors = 0;
        let mut wet = 0;
        let mut outdoor = 0;
        let mut seams = 0;
        let mut check = |p: Point,
                         owner: Option<Point>,
                         terrain: Terrain,
                         feature: Option<Feature>,
                         fixtures: &[FixtureSlot]| {
            let blocked = fixtures
                .iter()
                .any(|s| s.point == p && s.kind.plumbing().is_some());
            let raw = w.tile(p);
            assert_eq!(
                (raw.terrain, raw.feature),
                (terrain, feature),
                "{seed} {p:?} {owner:?}"
            );
            assert_eq!(w.building_id_at(p), owner, "{seed} {p:?}");
            assert_eq!(w.ground_detail_blocks_at(p), blocked, "{seed} {p:?}");
            assert_eq!(w.project_ground(p, raw, None), (raw, owner), "{seed} {p:?}");
            assert_eq!(registry.tile_at(&w, p, u16::from(raw.elevation)), Some(raw));
            assert_eq!(registry.building_at(&w, p), owner);
            assert_eq!(registry.blocks_ground(&w, p), blocked);
            doors += usize::from(feature == Some(Feature::Door));
            wet += usize::from(blocked);
            outdoor += usize::from(owner.is_none());
            seams += usize::from(owner.is_some_and(|id| id.chunk() != p.chunk()));
        };
        for site in w.modular_variants() {
            let owner = (!site.is_open_air).then_some(site.plan.id);
            for &p in &site.plan.tiles {
                let feature = if site.is_open_air {
                    None
                } else if p == site.plan.door {
                    Some(Feature::Door)
                } else if p.x == site.min.x
                    || p.y == site.min.y
                    || p.x + 1 == site.max.x
                    || p.y + 1 == site.max.y
                {
                    Some(Feature::Wall)
                } else {
                    None
                };
                check(p, owner, Terrain::Floor, feature, &site.fixtures);
            }
        }
        for site in w.third_places() {
            for &p in &site.plan.tiles {
                let feature = if p == site.plan.door {
                    Some(Feature::Door)
                } else if site.plan.room_tiles.iter().any(|(q, _)| *q == p) {
                    None
                } else {
                    Some(Feature::Wall)
                };
                check(
                    p,
                    Some(site.plan.id),
                    Terrain::Floor,
                    feature,
                    &site.fixtures,
                );
            }
            if site.kind.is_open_air() {
                let chunk = w.chunk(site.plan.door.chunk());
                assert_eq!(chunk.tile(site.plan.door), Some(w.tile(site.plan.door)));
                for y in site.min.y..site.max.y {
                    for x in site.min.x..site.max.x {
                        check(Point::new(x, y), None, Terrain::Pavement, None, &[]);
                    }
                }
            }
        }
        assert!(doors > 0 && wet > 0 && outdoor > 0 && seams > 0);
        eprintln!("{seed} doors {doors} wet {wet} outdoors {outdoor} seam cells {seams}");
    }
}
