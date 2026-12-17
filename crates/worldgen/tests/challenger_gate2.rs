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

#[test]
fn gate2_furn_affordance_sdf_all_10_kinds_4_facings_and_seating_groups() {
    use worldgen::furnishing::activity::ActivityRole;
    use worldgen::furnishing::domestic::DomesticRole;
    use worldgen::furnishing::seating::seating_groups;
    use worldgen::{
        FurnAffordanceSDF, FurnKind, MAX_FURN_OBSTACLES, PropRole, PropSlot, RoomKind,
        affordance_for_activity_role, affordance_for_domestic_role, affordance_for_prop_slot,
        affordance_for_transit_seat,
    };

    let all_kinds = [
        FurnKind::Chair,
        FurnKind::DiningChair,
        FurnKind::Bench,
        FurnKind::CafeTable,
        FurnKind::Barstool,
        FurnKind::Counter,
        FurnKind::Desk,
        FurnKind::Bed,
        FurnKind::Piano,
        FurnKind::TransitSeat,
    ];
    for kind in all_kinds {
        for facing in [0u8, 1, 2, 3, 4, 7, 255] {
            let sdf = FurnAffordanceSDF::for_kind(kind, [-123.5, 3.25, 456.75], facing);
            assert_eq!(sdf.kind, kind);
            assert!(!sdf.obstacles.is_empty(), "{kind:?} has 0 obstacles");
            assert!(
                sdf.obstacles.len() <= MAX_FURN_OBSTACLES,
                "{kind:?} facing {facing}: obstacles {} > 8",
                sdf.obstacles.len()
            );
            assert!(sdf.is_valid(), "{kind:?} facing {facing} invalid");
            let shifted = sdf.clone().translated([10.0, -1.5, -20.0]);
            assert!(shifted.is_valid());
            assert_eq!(shifted.obstacles.len(), sdf.obstacles.len());
            assert!((shifted.gaze_focus[0] - (sdf.gaze_focus[0] + 10.0)).abs() < 1e-5);
        }
    }

    let rooms = [
        RoomKind::Circulation,
        RoomKind::Storage,
        RoomKind::Workshop,
        RoomKind::Rest,
        RoomKind::Living,
        RoomKind::Kitchen,
        RoomKind::Bath,
        RoomKind::Retail,
        RoomKind::Reading,
        RoomKind::Meeting,
        RoomKind::Staff,
        RoomKind::Service,
        RoomKind::Reception,
        RoomKind::Examination,
        RoomKind::Nursing,
        RoomKind::Ward,
    ];
    let roles = [
        PropRole::Cot,
        PropRole::Table,
        PropRole::Chair,
        PropRole::Shelf,
        PropRole::Counter,
        PropRole::Lamp,
        PropRole::TextileMachine,
        PropRole::WoodMachine,
        PropRole::FoodMachine,
        PropRole::MachineFrame,
        PropRole::DepositBox,
        PropRole::CinemaScreen,
        PropRole::BedFoot,
        PropRole::FilmProjector,
        PropRole::PottedFicus,
        PropRole::LitterBin,
        PropRole::MetalMachine,
    ];
    for room in rooms {
        for role in roles {
            if let Some(sdf) = affordance_for_prop_slot(
                PropSlot {
                    point: Point::new(5, -9),
                    role,
                    facing: 3,
                },
                room,
            ) {
                assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES);
                assert!(sdf.is_valid());
            }
        }
    }

    for dom in [
        DomesticRole::Vanity,
        DomesticRole::Toilet,
        DomesticRole::Tub,
        DomesticRole::Shower,
        DomesticRole::ShowerScreen,
        DomesticRole::Bed,
        DomesticRole::Nightstand,
    ] {
        if let Some(sdf) = affordance_for_domestic_role(dom, Point::new(-4, 12), 1) {
            assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES && sdf.is_valid());
        }
    }
    for act in [
        ActivityRole::ComputerDesk,
        ActivityRole::LampDesk,
        ActivityRole::FileCabinet,
        ActivityRole::DeskChair,
        ActivityRole::DiningTable,
        ActivityRole::DiningChair,
        ActivityRole::PianoLeft,
        ActivityRole::PianoRight,
        ActivityRole::Bookcase,
    ] {
        if let Some(sdf) = affordance_for_activity_role(act, Point::new(1, 2), 2) {
            assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES && sdf.is_valid());
        }
    }
    for f in 0..4u8 {
        let ts = affordance_for_transit_seat(Point::new(0, 0), f);
        assert!(ts.obstacles.len() <= MAX_FURN_OBSTACLES && ts.is_valid());
    }

    let world = RegionalWorld::new_v2(573114).expect("v300 world");
    let spawn_chunk = world.spawn().chunk();
    let mut group_sdfs = 0usize;
    for b in world.buildings_in_chunk(spawn_chunk) {
        if let Some(storeys) = &b.resolved_storeys {
            for f in &storeys.floors {
                for g in seating_groups(world.seed(), world.version(), &b, f) {
                    for sdf in g.affordance_sdf() {
                        assert!(sdf.obstacles.len() <= MAX_FURN_OBSTACLES && sdf.is_valid());
                        group_sdfs += 1;
                    }
                }
            }
        }
    }
    assert!(
        group_sdfs > 0,
        "expected real seating group affordances near spawn"
    );
}

#[test]
fn gate2_site_oracle_catches_synthetic_overlaps_weak_trusses_and_slope_defects() {
    use worldgen::physics_oracle::{
        AssemblyBvh, BvhPart, DirectStiffnessTruss, SettlingPropInput, settle_slope_props,
    };
    use worldgen::site_oracle::SettledSlopeSite;

    // 1. Synthetic overlapping structural BVH parts (> 0.02 m)
    let bvh = AssemblyBvh::build(vec![
        BvhPart::from_center_size(1, "SpanA", [0.0, 2.0, 0.0], [4.0, 1.0, 4.0], 0b1),
        BvhPart::from_center_size(2, "SpanB", [1.0, 2.0, 0.0], [4.0, 1.0, 4.0], 0b1),
    ]);
    let overlaps = bvh.find_overlaps(0.02);
    assert_eq!(overlaps.len(), 1);

    // 2. Synthetic weak truss with FoS < 1.45
    let mut weak = DirectStiffnessTruss::new();
    let n0 = weak.add_node(0.0, 0.0, true, true, 0.0, 0.0);
    let n1 = weak.add_node(4.0, 0.0, false, true, 0.0, 0.0);
    let n2 = weak.add_node(2.0, 1.5, false, false, 0.0, -250_000.0);
    weak.add_member(n0, n1, 0.0004, 210.0e9, 250.0e6);
    weak.add_member(n0, n2, 0.0004, 210.0e9, 250.0e6);
    weak.add_member(n1, n2, 0.0004, 210.0e9, 250.0e6);
    let weak_verdict = weak.solve("SyntheticWeakTruss", 20.0, 1.45);
    assert!(!weak_verdict.passed);
    assert!(weak_verdict.factor_of_safety < 1.45);

    let world = RegionalWorld::new(573114).expect("v215 world");
    let baseline = world.site_oracle();
    assert!(baseline.validate().is_ok());

    // 3a. SiteOracleReport::validate must reject synthetic overlap
    let mut rep_overlap = baseline.clone();
    rep_overlap.structural_overlaps = overlaps;
    assert!(rep_overlap.validate().is_err());

    // 3b. SiteOracleReport::validate must reject synthetic weak truss (FoS < 1.45)
    let mut rep_truss = baseline.clone();
    rep_truss.truss_verdicts.push(weak_verdict);
    assert!(rep_truss.validate().is_err());

    // 3c. SiteOracleReport::validate must reject synthetic clipping slope props (>= 2.0 mm)
    let mut rep_clip = baseline.clone();
    rep_clip.max_ground_clip_mm = 2.1;
    assert!(rep_clip.validate().is_err());
    let mut rep_site_clip = baseline.clone();
    if let Some(first_site) = rep_site_clip.slope_sites.first_mut() {
        first_site.audit.max_ground_clip_mm = 2.0;
        assert!(rep_site_clip.validate().is_err());
    }

    // 4. Verify settle_slope_props grounds a +10.0 m airborne prop onto a tilted slope and
    //    SiteOracleReport::validate rejects synthetic airborne gaps (> 2.0 mm).
    let h_fn = |x: f32, z: f32| 0.25 * x - 0.15 * z;
    let n_fn = |_x: f32, _z: f32| [-0.25_f32, 1.0, 0.15];
    let he = [0.35_f32, 0.25, 0.35];
    let floating_input = [SettlingPropInput {
        id: 1,
        pos: [0.0, h_fn(0.0, 0.0) + 10.0, 0.0],
        half_extents: he,
        yaw_rad: 0.0,
        mass_kg: 100.0,
    }];
    let (settled_float, float_audit) = settle_slope_props(&floating_input, h_fn, n_fn, 30);
    let q = settled_float[0].rot_xyzw;
    let p = settled_float[0].pos;
    let mut min_corner_clearance_mm = f32::INFINITY;
    for sx in [-1.0_f32, 1.0] {
        for sy in [-1.0_f32, 1.0] {
            for sz in [-1.0_f32, 1.0] {
                let v = [sx * he[0], sy * he[1], sz * he[2]];
                let qv = [q[0], q[1], q[2]];
                let tx = 2.0 * (qv[1] * v[2] - qv[2] * v[1]);
                let ty = 2.0 * (qv[2] * v[0] - qv[0] * v[2]);
                let tz = 2.0 * (qv[0] * v[1] - qv[1] * v[0]);
                let rx = v[0] + q[3] * tx + (qv[1] * tz - qv[2] * ty);
                let ry = v[1] + q[3] * ty + (qv[2] * tx - qv[0] * tz);
                let rz = v[2] + q[3] * tz + (qv[0] * ty - qv[1] * tx);
                let g = h_fn(p[0] + rx, p[2] + rz);
                let clr_mm = (p[1] + ry - g) * 1_000.0;
                min_corner_clearance_mm = min_corner_clearance_mm.min(clr_mm);
            }
        }
    }
    assert!(
        min_corner_clearance_mm.abs() < 2.0,
        "rotated-corner ground clearance must be < 2.0 mm, got {min_corner_clearance_mm:.3} mm"
    );
    assert!(
        float_audit.max_ground_gap_mm < 2.0 && float_audit.max_ground_clip_mm < 2.0,
        "settle_slope_props failed to ground +10m prop: {float_audit:?}"
    );

    let mut rep_gap = baseline.clone();
    rep_gap.max_ground_gap_mm = 2.5;
    assert!(
        rep_gap.validate().is_err(),
        "SiteOracleReport::validate must reject report max_ground_gap_mm > 2.0"
    );

    let mut rep_site_gap = baseline.clone();
    let mut bad_audit = float_audit;
    bad_audit.max_ground_gap_mm = 5.0;
    rep_site_gap.slope_sites = vec![SettledSlopeSite {
        site_label: "synthetic_floating_prop",
        anchor: Point::new(0, 0),
        chunk: ChunkCoord::new(0, 0),
        poses: settled_float,
        audit: bad_audit,
    }];
    assert!(
        rep_site_gap.validate().is_err(),
        "SiteOracleReport::validate must reject slope site max_ground_gap_mm > 2.0"
    );
}
