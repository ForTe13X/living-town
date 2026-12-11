//! Gate 1 M2 integration tests for `worldgen`:
//! - `v215` frozen determinism (`seed 573114` / `42` match `WorldFeatures::for_version(215)`)
//! - Cache-key isolation (`atlas-{seed}-v215.bin` vs `atlas-{seed}-v215-f{tag:08x}.bin`)
//! - `venues_v2` feature override
//! - `non_grid_town` Boeing `phi < 0.55` & OBB validity
//! - `rv_sites` / `ferry_routes` / `surface_rail_stops` hooks

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};
use worldgen::config::R2VenueKind;
use worldgen::regional::{
    PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION,
    RegionalWorld, VenueCategory, WorldFeatures,
};
use worldgen::{ChunkCoord, Point};

fn temp_cache_dir(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("worldgen_gate1_{label}_{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp cache dir");
    dir
}

#[test]
fn gate1_v215_frozen_determinism_and_bus_geometry() {
    assert_eq!(REGION_GENERATOR_VERSION, 215);
    assert_eq!(PCG_V2_REGION_GENERATOR_VERSION, 300);
    assert_eq!(PCG_V3_REGION_GENERATOR_VERSION, 400);

    for seed in [42_u64, 573_114_u64] {
        let f_default = WorldFeatures::for_version(215);
        assert!(!f_default.pcg_v2);
        assert!(!f_default.venues_v2);
        assert!(!f_default.non_grid_towns);

        let w_ver = RegionalWorld::with_version(seed, 215).expect("v215 via with_version");
        let w_feat =
            RegionalWorld::with_features(seed, 215, f_default).expect("v215 via with_features");

        assert_eq!(w_ver.features(), w_feat.features());
        assert_eq!(w_ver.spawn(), w_feat.spawn());
        assert_eq!(w_ver.atlas().summary(), w_feat.atlas().summary());
        assert_eq!(w_ver.atlas().settlements(), w_feat.atlas().settlements());

        let loops_a: Vec<_> = w_ver.bus_loops().collect();
        let loops_b: Vec<_> = w_feat.bus_loops().collect();
        assert_eq!(loops_a.len(), loops_b.len());
        assert!(!loops_a.is_empty(), "seed {seed} must have bus loops");
        for (a, b) in loops_a.iter().zip(loops_b.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.stops.len(), b.stops.len());
            assert_eq!(a.lane, b.lane);
        }

        // Check tile/chunk bit-identity around spawn and around the (-106470, -15339) corridor for seed 573114.
        let mut probe_chunks = vec![w_ver.spawn().chunk()];
        if seed == 573_114 {
            probe_chunks.push(Point::new(-106_470, -15_339).chunk());
        }
        for cc in probe_chunks {
            let ca = w_ver.chunk(cc);
            let cb = w_feat.chunk(cc);
            assert_eq!(ca.tiles, cb.tiles);
            assert_eq!(
                w_ver.buildings_in_chunk(cc).len(),
                w_feat.buildings_in_chunk(cc).len()
            );
        }

        assert!(w_ver.venues_v2().is_empty());
        assert!(w_ver.non_grid_towns().is_empty());
    }
}

#[test]
fn gate1_cache_key_isolation_preserves_canonical_v215_atlas() {
    let dir = temp_cache_dir("cache_isolation");
    let seed = 573_114_u64;
    let default_v215 = WorldFeatures::for_version(215);
    let custom_features = WorldFeatures {
        venues_v2: true,
        non_grid_towns: true,
        ..default_v215
    };
    assert_ne!(custom_features, default_v215);
    let tag = custom_features.features_tag();

    let w_canon = RegionalWorld::load_or_build_cached_with_features(seed, 215, default_v215, &dir)
        .expect("canonical cached v215");
    let canon_bin = dir.join(format!("atlas-{seed}-v215.bin"));
    assert!(canon_bin.exists(), "canonical cache path must exist");
    let canon_bytes_before = std::fs::read(&canon_bin).expect("read canonical bin");

    let w_custom =
        RegionalWorld::load_or_build_cached_with_features(seed, 215, custom_features, &dir)
            .expect("custom cached v215");
    let custom_bin = dir.join(format!("atlas-{seed}-v215-f{tag:08x}.bin"));
    assert!(
        custom_bin.exists(),
        "isolated cache path {custom_bin:?} must exist"
    );

    let canon_bytes_after = std::fs::read(&canon_bin).expect("re-read canonical bin");
    assert_eq!(
        canon_bytes_before, canon_bytes_after,
        "custom feature build must never mutate canonical atlas-{seed}-v215.bin"
    );
    assert_eq!(w_canon.spawn(), w_custom.spawn());
    assert!(!w_custom.venues_v2().is_empty());
    assert!(!w_custom.non_grid_towns().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gate1_venues_v2_feature_override_places_all_r2_venues() {
    let f = WorldFeatures {
        venues_v2: true,
        ..WorldFeatures::for_version(215)
    };
    let w = RegionalWorld::with_features(573_114, 215, f).expect("v215 + venues_v2 override");
    let venues = w.venues_v2();
    assert!(!venues.is_empty(), "venues_v2 override must place venues");

    let mut r2_kinds = BTreeSet::new();
    for v in venues {
        if let VenueCategory::R2(kind) = v.category {
            r2_kinds.insert(kind);
        }
    }
    for required in [
        R2VenueKind::Gym,
        R2VenueKind::KaraokeLounge,
        R2VenueKind::Restaurant,
        R2VenueKind::PartyHall,
    ] {
        assert!(
            r2_kinds.contains(&required),
            "expected R2 venue {required:?} in venues_v2 override, found {r2_kinds:?}"
        );
    }
}

#[test]
fn gate1_non_grid_town_boeing_phi_and_obb_validity() {
    let f = WorldFeatures {
        non_grid_towns: true,
        ..WorldFeatures::for_version(215)
    };
    let w_override = RegionalWorld::with_features(573_114, 215, f).expect("v215 + non_grid_towns");
    let w_v3 = RegionalWorld::with_version(42, PCG_V3_REGION_GENERATOR_VERSION).expect("v400");

    for (label, towns) in [
        ("v215+non_grid_towns", w_override.non_grid_towns()),
        ("v400", w_v3.non_grid_towns()),
    ] {
        assert!(!towns.is_empty(), "{label} must generate non_grid_towns");
        for town in towns {
            assert!(!town.nodes.is_empty());
            assert!(!town.edges.is_empty());
            assert!(!town.blocks.is_empty());
            assert!(!town.parcels.is_empty());
            assert!(
                town.metrics.boeing_phi.is_finite() && town.metrics.boeing_phi < 0.55,
                "{label} town {} boeing_phi={} >= 0.55",
                town.settlement_id,
                town.metrics.boeing_phi
            );
            for parcel in &town.parcels {
                assert!(parcel.area_m2.is_finite() && parcel.area_m2 > 0.0);
                assert!(parcel.frontage_m.is_finite() && parcel.frontage_m > 0.0);
                assert!(parcel.obb.center[0].is_finite() && parcel.obb.center[1].is_finite());
                assert!(parcel.obb.half_extents[0].is_finite() && parcel.obb.half_extents[0] > 0.0);
                assert!(parcel.obb.half_extents[1].is_finite() && parcel.obb.half_extents[1] > 0.0);
                assert!(parcel.obb.angle_rad.is_finite());
            }
        }
    }
}

#[test]
fn gate1_rv_ferry_and_surface_rail_hooks_valid() {
    let w215 = RegionalWorld::with_version(573_114, 215).expect("v215");
    let w300 = RegionalWorld::with_version(573_114, PCG_V2_REGION_GENERATOR_VERSION).expect("v300");

    for (label, w) in [("v215", &w215), ("v300", &w300)] {
        assert!(!w.rv_sites().is_empty(), "{label} must expose rv_sites");
        for rv in w.rv_sites() {
            assert!(rv.center.in_bounds());
            let in_chunk = w.rv_sites_in_chunk(rv.center.chunk());
            assert!(
                in_chunk.iter().any(|s| s.center == rv.center),
                "{label} rv_sites_in_chunk missing {:?}",
                rv.center
            );
        }

        assert!(
            !w.ferry_routes().is_empty(),
            "{label} must expose ferry_routes"
        );
        for route in w.ferry_routes() {
            assert!(route.pier_a.in_bounds() && route.pier_b.in_bounds());
            assert_ne!(route.pier_a, route.pier_b);
            let in_chunk = w.ferry_routes_in_chunk(route.pier_a.chunk());
            assert!(
                in_chunk.iter().any(|r| r.id == route.id),
                "{label} ferry_routes_in_chunk missing {:?}",
                route.id
            );
        }

        assert!(
            !w.surface_rail_stops().is_empty(),
            "{label} must expose surface_rail_stops"
        );
        assert!(
            !w.surface_rail_showcase_segments().is_empty(),
            "{label} must expose surface_rail_showcase_segments"
        );
        // Probe chunk query safety around origin/spawn
        let _ = w.rail_segments_in_chunk(ChunkCoord::new(0, 0));
    }
}
