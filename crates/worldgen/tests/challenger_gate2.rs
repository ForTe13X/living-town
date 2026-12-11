use std::path::PathBuf;
use worldgen::region::RegionAtlas;
use worldgen::regional::{
    PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION,
    RegionalWorld, WorldFeatures,
};
use worldgen::{ChunkCoord, Point};

fn hash_world_sample(world: &RegionalWorld) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&world.seed().to_le_bytes());
    hasher.update(&world.version().to_le_bytes());
    let spawn = world.spawn();
    hasher.update(&spawn.x.to_le_bytes());
    hasher.update(&spawn.y.to_le_bytes());

    let settlements = world.atlas().settlements();
    hasher.update(&(settlements.len() as u64).to_le_bytes());
    for s in settlements {
        hasher.update(&s.id.to_le_bytes());
        hasher.update(&s.center.x.to_le_bytes());
        hasher.update(&s.center.y.to_le_bytes());
        hasher.update(&s.radius.to_le_bytes());
        hasher.update(&(s.kind as u8).to_le_bytes());
    }

    let base_chunk = spawn.chunk();
    for dy in -2..=2 {
        for dx in -2..=2 {
            let coord = ChunkCoord::new(base_chunk.x + dx, base_chunk.y + dy);
            let chunk = world.chunk(coord);
            for tile in &chunk.tiles {
                hasher.update(&[tile.terrain as u8]);
                hasher.update(&[tile.feature.map(|f| f as u8).unwrap_or(255)]);
                hasher.update(&tile.elevation.to_le_bytes());
            }
            for b in world.buildings_in_chunk(coord) {
                hasher.update(&b.id.x.to_le_bytes());
                hasher.update(&b.id.y.to_le_bytes());
                hasher.update(format!("{:?}", b.kind).as_bytes());
                hasher.update(&b.door.x.to_le_bytes());
                hasher.update(&b.door.y.to_le_bytes());
            }
        }
    }

    for bus in world.bus_loops() {
        hasher.update(&bus.id.x.to_le_bytes());
        hasher.update(&bus.id.y.to_le_bytes());
        hasher.update(&(bus.lane.len() as u64).to_le_bytes());
        for pt in &bus.lane {
            hasher.update(&pt.x.to_le_bytes());
            hasher.update(&pt.y.to_le_bytes());
        }
        for stop in &bus.stops {
            hasher.update(&stop.boarding.x.to_le_bytes());
            hasher.update(&stop.boarding.y.to_le_bytes());
            hasher.update(&stop.pole.x.to_le_bytes());
            hasher.update(&stop.pole.y.to_le_bytes());
            hasher.update(&stop.lane_index.to_le_bytes());
        }
        for i in [
            0,
            bus.lane.len() / 4,
            bus.lane.len() / 2,
            bus.lane.len() - 1,
        ] {
            let pose = bus.pose(i);
            hasher.update(&pose.center[0].to_bits().to_le_bytes());
            hasher.update(&pose.center[1].to_bits().to_le_bytes());
            hasher.update(&pose.forward[0].to_bits().to_le_bytes());
            hasher.update(&pose.forward[1].to_bits().to_le_bytes());
        }
    }

    hasher.finalize()
}

fn measure_straight_bus_lateral_offset(bus: &worldgen::regional::BusLoop) -> Option<f32> {
    let n = bus.lane.len();
    for i in 1..(n - 1) {
        let prev = bus.lane[i - 1];
        let cur = bus.lane[i];
        let next = bus.lane[i + 1];
        let dx1 = cur.x - prev.x;
        let dy1 = cur.y - prev.y;
        let dx2 = next.x - cur.x;
        let dy2 = next.y - cur.y;
        if (dx1, dy1) == (dx2, dy2) {
            // Check well away from corners by looking +/- 26 indices along straight segment.
            if i >= 28 && i + 28 < n {
                let far_a = bus.lane[i - 26];
                let far_b = bus.lane[i + 26];
                if (far_b.x - far_a.x) == dx1 * 52 && (far_b.y - far_a.y) == dy1 * 52 {
                    let pose = bus.pose(i);
                    let perp = ((pose.center[0] - cur.x as f32) * (-dy1 as f32)
                        + (pose.center[1] - cur.y as f32) * (dx1 as f32))
                        .abs();
                    return Some(perp);
                }
            }
        }
    }
    None
}

#[test]
fn gate2_v215_seed_573114_bit_identity_bus_lane_offset_and_cache_isolation() {
    let seed = 573114u64;
    let f215 = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
    assert_eq!(REGION_GENERATOR_VERSION, 215);
    assert!(!f215.pcg_v2);
    assert!(!f215.venues_v2);
    assert!(!f215.non_grid_towns);

    let w_new = RegionalWorld::new(seed).expect("RegionalWorld::new(573114)");
    let w_ver = RegionalWorld::with_version(seed, 215).expect("with_version(573114, 215)");
    let w_feat = RegionalWorld::with_features(seed, 215, f215).expect("with_features(573114, 215)");

    assert_eq!(w_new.features(), f215);
    assert_eq!(w_ver.features(), f215);
    assert_eq!(w_feat.features(), f215);
    assert_eq!(
        w_new.atlas().settlements().len(),
        w_feat.atlas().settlements().len()
    );
    assert!(w_new.venues_v2().is_empty());
    assert!(w_new.non_grid_towns().is_empty());

    let h_new = hash_world_sample(&w_new);
    let h_ver = hash_world_sample(&w_ver);
    let h_feat = hash_world_sample(&w_feat);
    assert_eq!(
        h_new, h_ver,
        "new() and with_version(215) must be bit-identical"
    );
    assert_eq!(
        h_new, h_feat,
        "new() and with_features(215, for_version(215)) must be bit-identical"
    );

    // Verify frozen v215 bus LANE_OFFSET == 2.0 on straight legs, vs post-v215 (v300) == 1.15.
    let bus_215 = w_new.bus_loops().next().expect("seed 573114 has bus loop");
    let lateral_215 = measure_straight_bus_lateral_offset(bus_215)
        .expect("expected straight leg on v215 bus loop");
    assert!(
        (lateral_215 - 2.0).abs() < 1e-3,
        "frozen v215 LANE_OFFSET must remain 2.0, got {lateral_215}"
    );

    let w_300 = RegionalWorld::new_v2(seed).expect("v300 world");
    if let Some(bus_300) = w_300.bus_loops().next()
        && let Some(lateral_300) = measure_straight_bus_lateral_offset(bus_300)
    {
        assert!(
            (lateral_300 - 1.15).abs() < 0.02,
            "post-v215 LANE_OFFSET must be 1.15 (within f32 ULP at regional coords), got {lateral_300}"
        );
    }

    // Cache-key isolation probe
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "gate2_v215_cache_probe_{}_{}",
        std::process::id(),
        seed
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp cache dir");

    let canonical_path = RegionAtlas::cache_path_with_features(&dir, seed, 215, None);
    assert_eq!(
        canonical_path.file_name().and_then(|n| n.to_str()),
        Some("atlas-573114-v215.bin")
    );

    let cached_base = RegionalWorld::load_or_build_cached_in(seed, 215, &dir)
        .expect("build canonical v215 cache");
    assert_eq!(hash_world_sample(&cached_base), h_new);
    assert!(canonical_path.exists());
    let canonical_bytes = std::fs::read(&canonical_path).expect("read canonical cache");
    let canonical_blake = blake3::hash(&canonical_bytes);

    let feat_venues = WorldFeatures {
        venues_v2: true,
        ..f215
    };
    let feat_nongrid = WorldFeatures {
        non_grid_towns: true,
        ..f215
    };
    let feat_both = WorldFeatures {
        venues_v2: true,
        non_grid_towns: true,
        ..f215
    };

    let tag_venues = feat_venues.features_tag();
    let tag_nongrid = feat_nongrid.features_tag();
    let tag_both = feat_both.features_tag();
    assert_ne!(tag_venues, tag_nongrid);
    assert_ne!(tag_venues, tag_both);
    assert_ne!(tag_nongrid, tag_both);

    let path_venues = RegionAtlas::cache_path_with_features(&dir, seed, 215, Some(tag_venues));
    let path_nongrid = RegionAtlas::cache_path_with_features(&dir, seed, 215, Some(tag_nongrid));
    let path_both = RegionAtlas::cache_path_with_features(&dir, seed, 215, Some(tag_both));
    assert_eq!(
        path_venues.file_name().and_then(|n| n.to_str()),
        Some(format!("atlas-573114-v215-f{tag_venues:08x}.bin").as_str())
    );
    assert_ne!(path_venues, canonical_path);
    assert_ne!(path_nongrid, canonical_path);
    assert_ne!(path_both, canonical_path);

    let w_venues = RegionalWorld::load_or_build_cached_with_features(seed, 215, feat_venues, &dir)
        .expect("v215 + venues_v2");
    assert!(!w_venues.venues_v2().is_empty());
    assert!(w_venues.non_grid_towns().is_empty());
    assert!(path_venues.exists());

    let w_nongrid =
        RegionalWorld::load_or_build_cached_with_features(seed, 215, feat_nongrid, &dir)
            .expect("v215 + non_grid_towns");
    assert!(w_nongrid.venues_v2().is_empty());
    assert!(!w_nongrid.non_grid_towns().is_empty());
    assert!(path_nongrid.exists());

    let w_both = RegionalWorld::load_or_build_cached_with_features(seed, 215, feat_both, &dir)
        .expect("v215 + venues_v2 + non_grid_towns");
    assert!(!w_both.venues_v2().is_empty());
    assert!(!w_both.non_grid_towns().is_empty());
    assert!(path_both.exists());

    // Canonical atlas-573114-v215.bin must remain byte-for-byte untouched!
    let canonical_after = std::fs::read(&canonical_path).expect("re-read canonical cache");
    assert_eq!(blake3::hash(&canonical_after), canonical_blake);

    // Reloading canonical v215 after overrides must stay bit-identical.
    let reloaded = RegionalWorld::load_or_build_cached_with_features(seed, 215, f215, &dir)
        .expect("reload canonical v215");
    assert_eq!(hash_world_sample(&reloaded), h_new);
    assert!(reloaded.venues_v2().is_empty());
    assert!(reloaded.non_grid_towns().is_empty());

    // Also verify v400 non-grid towns on seed 573114 satisfy Boeing phi and parcel invariants.
    let w_400 = RegionalWorld::with_version(seed, PCG_V3_REGION_GENERATOR_VERSION)
        .expect("v400 world for 573114");
    assert_eq!(
        WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION),
        w_400.features()
    );
    assert!(!w_400.non_grid_towns().is_empty());
    for town in w_400.non_grid_towns() {
        assert!(town.metrics.boeing_phi.is_finite() && town.metrics.boeing_phi < 0.65);
        assert!(!town.parcels.is_empty());
        for p in &town.parcels {
            assert!(p.obb.half_extents[0] > 0.0 && p.obb.half_extents[1] > 0.0);
        }
    }

    let _ = PCG_V2_REGION_GENERATOR_VERSION;
    let _ = Point::new(0, 0);
    let _ = std::fs::remove_dir_all(&dir);
}
