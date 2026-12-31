//! Comprehensive PCG v2 (`P3.1`–`P3.6`) exit-gate integration tests.

use std::{collections::BTreeSet, sync::LazyLock};

use worldgen::{
    BuildingKind, CHUNK_SIZE, ChunkCoord, CivicArchetypeKind, Feature, FixtureKind,
    PCG_V2_REGION_GENERATOR_VERSION, Point, R2VenueKind, Terrain, WorldgenConfigError,
    WorldgenSpecs,
    config::{BIOMES_RON, DENSITY_BUDGETS_RON, DESIGN_SCHOOLS_RON},
    ecology::flora_in_chunk_v2,
    region::{REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, WaterBodyKind},
    regional::{FoundationKind, RegionalWorld, ShopGoods, StageDag, WorldFeatures},
    storeys::FloorEdgeKind,
};

// Build each seed from source once. The checks share the immutable map
// and keep their searches, RNG samples and assertions independent.
static PARITY: LazyLock<RegionalWorld> = LazyLock::new(|| county(731));

fn county(seed: u64) -> RegionalWorld {
    RegionalWorld::new_v2(seed).expect("v300 world")
}

fn counties() -> impl Iterator<Item = &'static RegionalWorld> {
    static FIRST: LazyLock<RegionalWorld> = LazyLock::new(|| county(42));
    static LAST: LazyLock<RegionalWorld> = LazyLock::new(|| county(20261117));
    [&FIRST, &PARITY, &LAST].into_iter().map(LazyLock::force)
}

fn det_mix(seed: u64, i: u64) -> u64 {
    let mut z = seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[test]
fn p3_1_unified_tile_chunk_parity_across_10000_samples_and_dag_validation() {
    let dag = StageDag::regional_siting().expect("regional stage DAG must validate");
    assert!(!dag.ordered().is_empty());

    let legacy = RegionalWorld::new(42).expect("v215 world");
    for world in [&legacy, LazyLock::force(&PARITY)] {
        let mut anchors: Vec<Point> = Vec::new();
        // Downtown / metro core
        anchors.push(world.spawn());
        // Coastal eastern lake shore
        for shore in world.atlas().shore_sites() {
            anchors.push(shore.dry);
            anchors.push(shore.water);
        }
        // Riparian crossings
        if let Some(survey) = world.survey_route() {
            if let Some(bridge) = survey.bridge {
                anchors.push(bridge);
            }
            anchors.push(survey.end);
        }
        // Airports
        for airport in world.airports() {
            anchors.push(airport.id);
        }
        // Settlement tracts & rural venues
        for tract in world.settlement_tracts().iter().take(6) {
            anchors.push(tract.id);
        }
        // Additional deterministic pseudo-random regional chunks
        for i in 0..48u64 {
            let h = det_mix(world.seed(), i);
            let x = REGION_MIN_X + (h % REGION_WIDTH as u64) as i32;
            let y = REGION_MIN_Y + ((h >> 24) % REGION_HEIGHT as u64) as i32;
            anchors.push(Point::new(x, y));
        }

        // Gather >= 10,000 points across diverse chunks around anchors.
        let mut points = Vec::with_capacity(10_240);
        let mut chunk_cache = std::collections::BTreeMap::new();
        for (a_idx, &anchor) in anchors.iter().enumerate() {
            let c = anchor.chunk();
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let cc = ChunkCoord::new(c.x + dx, c.y + dy);
                    let origin = cc.origin();
                    for py in (0..CHUNK_SIZE).step_by(2) {
                        for px in (0..CHUNK_SIZE).step_by(2) {
                            points.push(Point::new(origin.x + px, origin.y + py));
                            if points.len() >= 10_000 {
                                break;
                            }
                        }
                        if points.len() >= 10_000 {
                            break;
                        }
                    }
                    if points.len() >= 10_000 {
                        break;
                    }
                }
                if points.len() >= 10_000 {
                    break;
                }
            }
            let _ = a_idx;
            if points.len() >= 10_000 {
                break;
            }
        }
        // Top up if needed to ensure >= 10,000 samples.
        let mut idx = 0u64;
        while points.len() < 10_000 {
            let h = det_mix(world.seed() ^ 0xface, idx);
            idx += 1;
            let x = REGION_MIN_X + (h % REGION_WIDTH as u64) as i32;
            let y = REGION_MIN_Y + ((h >> 24) % REGION_HEIGHT as u64) as i32;
            points.push(Point::new(x, y));
        }
        assert!(points.len() >= 10_000);

        let mut mismatches = 0usize;
        for &p in &points {
            let cc = p.chunk();
            let chunk = chunk_cache.entry(cc).or_insert_with(|| world.chunk(cc));
            let chunk_tile = chunk.tile(p).expect("point inside own chunk");
            let point_tile = world.tile(p);
            if chunk_tile != point_tile {
                mismatches += 1;
            }
        }
        assert_eq!(
            mismatches,
            0,
            "version {} had {mismatches} chunk(c).tile(p) != tile(p) mismatches",
            world.version()
        );
    }
}

#[test]
fn p3_2_shawnee_hills_dem_grading_and_county_bridges() {
    for world in counties() {
        let seed = world.seed();
        assert_eq!(world.version(), PCG_V2_REGION_GENERATOR_VERSION);
        assert_eq!(
            world.features(),
            WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION)
        );
        assert!(world.features().pcg_v2);

        // Verify continuous 0-120 m DEM relief across Shawnee Hills (southern half) and northern valleys.
        let mut min_cm = i32::MAX;
        let mut max_cm = i32::MIN;
        let mut rock_tiles = 0usize;
        for y in (REGION_MIN_Y + 20_000..REGION_MIN_Y + REGION_HEIGHT - 20_000).step_by(8_000) {
            for x in (REGION_MIN_X + 10_000..REGION_MIN_X + REGION_WIDTH - 10_000).step_by(8_000) {
                let p = Point::new(x, y);
                let h = world.height_cm(p);
                assert!((0..=12_000).contains(&h), "height out of 0..120m: {h}");
                min_cm = min_cm.min(h);
                max_cm = max_cm.max(h);
            }
        }
        // Check Shawnee Hills ridge detail in southern quadrant for exposed Terrain::Rock cliffs & high relief.
        for y in (120_000..260_000).step_by(613) {
            for x in (-90_000..-20_000).step_by(911) {
                let p = Point::new(x, y);
                let h = world.height_cm(p);
                max_cm = max_cm.max(h);
                if world.tile(p).terrain == Terrain::Rock {
                    rock_tiles += 1;
                }
            }
        }
        assert!(
            max_cm - min_cm >= 5_500,
            "seed {seed}: expected >= 55 m relief across region, got min={min_cm} max={max_cm}"
        );
        assert!(
            max_cm > 7_000,
            "seed {seed}: expected Shawnee Hills peaks > 70 m (7000 cm), got {max_cm}"
        );
        assert!(
            rock_tiles > 0,
            "seed {seed}: expected exposed Terrain::Rock cliffs on steep Shawnee ridges"
        );

        // Check 0 chunk seam tears across adjacent TerrainSurface borders.
        let sample_chunk = ChunkCoord::new(12, 180);
        let s0 = world
            .terrain_surface(sample_chunk)
            .expect("v300 terrain surface");
        let s_east = world
            .terrain_surface(ChunkCoord::new(sample_chunk.x + 1, sample_chunk.y))
            .expect("east surface");
        let s_south = world
            .terrain_surface(ChunkCoord::new(sample_chunk.x, sample_chunk.y + 1))
            .expect("south surface");
        let wide = CHUNK_SIZE as f32 - 0.5;
        for i in 0..=CHUNK_SIZE * 2 {
            let edge = i as f32 * 0.5 - 0.5;
            assert_eq!(
                s0.height_cm_at(wide, edge),
                s_east.height_cm_at(-0.5, edge),
                "seed {seed}: east chunk seam mismatch at edge={edge}"
            );
            assert_eq!(
                s0.height_cm_at(edge, wide),
                s_south.height_cm_at(edge, -0.5),
                "seed {seed}: south chunk seam mismatch at edge={edge}"
            );
        }

        // [F3] Check ParcelPad + transition skirt reachability outside building footprint.
        let pads = world.parcel_pads_in_chunk(world.first_outpost().chunk());
        assert!(
            !pads.is_empty(),
            "seed {seed}: expected ParcelPad for buildings in chunk"
        );
        if let Some(skirt_pad) = pads.iter().find(|pad| {
            matches!(
                pad.foundation_kind,
                FoundationKind::Slab | FoundationKind::SteppedSkirt
            )
        }) {
            let min_x = skirt_pad.polygon.iter().map(|p| p.x).min().unwrap();
            let min_y = skirt_pad.polygon.iter().map(|p| p.y).min().unwrap();
            let outside = Point::new(min_x - 1, min_y);
            if world.building_id_at(outside).is_none() {
                let found = world
                    .parcel_pad_at(outside)
                    .expect("parcel_pad_at must detect transition skirt outside walls");
                assert!(found.contains_pad(skirt_pad.building_id) || found.transition_m > 0);
                let natural = world.atlas().base_height_cm(outside);
                let graded = world.height_cm(outside);
                let lo = skirt_pad.pad_cm.min(natural).clamp(0, 12_000);
                let hi = skirt_pad.pad_cm.max(natural).clamp(0, 12_000);
                assert!(
                    (lo..=hi).contains(&graded),
                    "seed {seed}: skirt height {graded} outside [{lo}, {hi}]"
                );
            }
        }
        let grades = world.road_corridor_grades_in_chunk(world.spawn().chunk());
        assert!(
            !grades.is_empty(),
            "seed {seed}: expected RoadCorridorGrade near spawn"
        );

        // Check county river crossings produce BridgeSpan decks!
        let mut county_bridge_count = 0usize;
        for seg in world.atlas().county_segments().take(4000) {
            let mid = Point::new((seg.from.x + seg.to.x) / 2, (seg.from.y + seg.to.y) / 2);
            let spans = world.county_bridge_spans_in_chunk(mid.chunk());
            if !spans.is_empty() {
                county_bridge_count += spans.len();
                break;
            }
        }
        if county_bridge_count == 0 {
            for reach in world.atlas().rivers().iter().take(400) {
                let mid = Point::new(
                    (reach.from.x + reach.to.x) / 2,
                    (reach.from.y + reach.to.y) / 2,
                );
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let cc = ChunkCoord::new(mid.chunk().x + dx, mid.chunk().y + dy);
                        county_bridge_count += world.county_bridge_spans_in_chunk(cc).len();
                    }
                }
                if county_bridge_count > 0 {
                    break;
                }
            }
        }
        assert!(
            county_bridge_count > 0,
            "seed {seed}: expected rural county BridgeSpans across river/creek crossings"
        );
    }
}

#[test]
fn p3_3_priority_flood_dinf_hydrology_lakes_and_water_table() {
    for world in counties() {
        let seed = world.seed();
        let atlas = world.atlas();

        // 1. Watershed runoff conservation check
        let (input, outlet) = atlas.runoff_totals().expect("v300 hydrology totals");
        let rel_err = (input - outlet).abs() / input.max(1.0);
        assert!(
            rel_err < 1.0e-4,
            "seed {seed}: runoff not conserved (input={input}, outlet={outlet}, rel_err={rel_err})"
        );

        // 2. >= 10 inland lakes / kettles / ponds with valid floor <= stage <= spill
        let bodies = atlas.inland_water_bodies();
        assert!(
            bodies.len() >= 10,
            "seed {seed}: expected >= 10 inland lakes/ponds, got {}",
            bodies.len()
        );
        for body in bodies {
            assert!(
                body.raw_floor_cm <= body.pool_stage_cm && body.pool_stage_cm <= body.spill_cm,
                "seed {seed}: invalid basin stage {:?}",
                body
            );
            assert!(
                atlas.is_inland_water(body.center),
                "seed {seed}: body center not marked inland water"
            );
        }
        assert!(bodies.iter().any(|b| matches!(
            b.kind,
            WaterBodyKind::InlandLake | WaterBodyKind::GlacialKettle
        )));

        // 3. Strahler tributaries down to 2-4m creeks & monotonic downstream stage grading
        assert!(
            atlas.max_strahler_order() >= 3,
            "seed {seed}: expected Strahler order >= 3"
        );
        let reaches = atlas.river_reaches_v2();
        let has_creek = reaches
            .iter()
            .any(|r| r.strahler_order == 1 && (2..=4).contains(&r.segment.width_m));
        assert!(
            has_creek,
            "seed {seed}: expected 2-4m Strahler order-1 creeks"
        );
        for reach in reaches {
            assert!(
                reach.start_stage_cm >= reach.end_stage_cm,
                "seed {seed}: river reach stage climbed downstream: {:?}",
                reach
            );
        }

        // 4. Water-table depth constrains flood/lake zones vs dry uplands
        let shore = atlas.shore_sites()[0];
        assert_eq!(world.water_table_depth_cm(shore.water), 0);
        assert!(world.is_flooded_or_wetland(shore.water));
        let upland_wt = world.water_table_depth_cm(world.spawn());
        assert!(
            upland_wt > 0,
            "seed {seed}: expected positive water-table depth at upland spawn"
        );
    }
}

#[test]
fn p3_4_climate_aspect_season_wiring() {
    for world in counties() {
        let seed = world.seed();
        let north_pt = Point::new(-40_000, -240_000);
        let south_pt = Point::new(-40_000, 240_000);

        let north_winter = world.climate_at(north_pt, 15).expect("north winter");
        let south_summer = world.climate_at(south_pt, 196).expect("south summer");
        assert!(
            south_summer.ambient_temp_c_tenths > north_winter.ambient_temp_c_tenths,
            "seed {seed}: summer south should be warmer than winter north"
        );

        // Lake-effect moderation near eastern shore
        let shore = world.atlas().shore_sites()[0].dry;
        let shore_clim = world.climate_at(shore, 15).expect("shore climate");
        let inland_clim = world
            .climate_at(Point::new(-80_000, shore.y), 15)
            .expect("inland climate");
        assert!(
            shore_clim.lake_moderation > inland_clim.lake_moderation,
            "seed {seed}: shore should have stronger lake moderation"
        );

        // Residential envelope wiring responds to climate/era
        let plans = world.buildings_in_chunk(world.spawn().chunk());
        if let Some(house) = plans
            .iter()
            .find(|p| p.kind == worldgen::BuildingKind::House)
        {
            let env = world
                .residential_envelope_v2(house)
                .expect("house envelope v2");
            assert!(env.overhang_cm >= 25);
        }

        // Flora species mix spans multiple species across northern/southern biomes
        let mut species = BTreeSet::new();
        for base in [
            Point::new(-60_000, -220_000),
            Point::new(-20_000, 0),
            Point::new(-50_000, 200_000),
        ] {
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let cc = ChunkCoord::new(base.chunk().x + dx, base.chunk().y + dy);
                    for item in flora_in_chunk_v2(world, cc) {
                        species.insert(item.species);
                    }
                }
            }
        }
        assert!(
            species.len() >= 3,
            "seed {seed}: expected diverse flora species across biomes, got {:?}",
            species
        );
    }
}

#[test]
fn p3_5_astar_rail_ew_lots_and_utilities() {
    for world in counties() {
        let seed = world.seed();

        // 1. A* trunk roads produce curved multi-waypoint routes avoiding lakes
        let has_curved_trunk = world
            .atlas()
            .roads()
            .iter()
            .any(|link| link.points.len() >= 3);
        assert!(
            has_curved_trunk,
            "seed {seed}: expected multi-waypoint A* trunk routes"
        );
        for link in world.atlas().roads() {
            for pt in &link.points {
                assert!(
                    !world.atlas().is_lake(*pt),
                    "seed {seed}: A* road point inside lake"
                );
            }
        }

        // 2. Surface rail network connects stations and industrial spurs
        let stations = world.rail_stations();
        assert!(
            stations.len() >= 2,
            "seed {seed}: expected >= 2 surface rail stations, got {}",
            stations.len()
        );
        let near_station = stations[0].id.chunk();
        let rail_segs = world.rail_segments_in_chunk(near_station);
        assert!(
            !rail_segs.is_empty(),
            "seed {seed}: expected rail segments near station"
        );

        // 3. E/W urban lots and v2 street patterns in Metro blocks ([F8]: TeeJunction/ContourAligned/ew_lots off alley)
        let mut found_ew_lots = false;
        let mut patterns = BTreeSet::new();
        for dy in -3..=3 {
            for dx in -3..=3 {
                let p = Point::new(world.spawn().x + dx * 80, world.spawn().y + dy * 80);
                if let Some(f) = world.urban_block_v2_features_at(p) {
                    if !f.ew_lot_doors.is_empty() {
                        found_ew_lots = true;
                        for &door in &f.ew_lot_doors {
                            if let Some(alley_y) = f.alley_y {
                                assert!(
                                    (door.y - alley_y).abs() >= 6,
                                    "seed {seed}: ew_lot door {door:?} overlapped alley_y {alley_y}"
                                );
                            }
                        }
                    }
                    patterns.insert(format!("{:?}", f.pattern));
                }
            }
        }
        assert!(
            found_ew_lots,
            "seed {seed}: expected E/W urban lot doors in v300 Metro"
        );
        assert!(
            patterns.len() >= 2,
            "seed {seed}: expected varied StreetPatterns, got {:?}",
            patterns
        );

        // 4. [F8] Street utilities are collision-clear AND blocking utilities report ground_detail_blocks_at == true
        let mut utilities_found = Vec::new();
        let layers = worldgen::regional::layer::LayerRegistry::standard();
        let utilities = layers
            .layers()
            .iter()
            .find(|l| l.id() == "utilities")
            .expect("street utilities");
        let sc = world.spawn().chunk();
        for dy in -4..=4 {
            for dx in -4..=4 {
                let cc = ChunkCoord::new(sc.x + dx, sc.y + dy);
                let fixtures = world.utilities_in_chunk(cc);
                let blocking = fixtures
                    .iter()
                    .filter(|u| u.kind.blocks_ground())
                    .map(|u| u.point)
                    .collect::<BTreeSet<_>>();
                let p = cc.origin();
                for y in p.y..p.y + CHUNK_SIZE {
                    for x in p.x..p.x + CHUNK_SIZE {
                        let point = Point::new(x, y);
                        assert_eq!(
                            utilities.blocks_ground(world, point),
                            blocking.contains(&point),
                            "utility clearance {seed} {point:?}"
                        );
                    }
                }
                utilities_found.extend(fixtures);
            }
        }
        assert!(
            !utilities_found.is_empty(),
            "seed {seed}: expected deterministic street utilities around metro"
        );
        let mut checked_blocking_util = false;
        for u in &utilities_found {
            assert!(
                world.building_id_at(u.point).is_none(),
                "seed {seed}: utility {:?} collided with building at {:?}",
                u.kind,
                u.point
            );
            assert!(
                world.tile(u.point).feature.is_none(),
                "seed {seed}: utility {:?} collided with feature at {:?}",
                u.kind,
                u.point
            );
            if u.kind.blocks_ground() {
                assert!(
                    world.ground_detail_blocks_at(u.point),
                    "seed {seed}: blocking utility {:?} at {:?} must block ground",
                    u.kind,
                    u.point
                );
                checked_blocking_util = true;
            }
        }
        assert!(
            checked_blocking_util,
            "seed {seed}: expected at least one blocking street utility around metro"
        );
    }
}

#[test]
fn p3_6_thin_edges_risers_ron_specs_civic_r2_venues_and_rural_fields() {
    // 1. Validate RON specs & R3 error handling
    let specs = WorldgenSpecs::load_embedded().expect("embedded RON specs");
    assert_eq!(specs.archetypes.civic_archetypes.len(), 7);
    assert_eq!(specs.archetypes.r2_venues.len(), 5);
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(
            "bad{{{",
            BIOMES_RON,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON
        ),
        Err(WorldgenConfigError::ParseError { .. })
    ));

    for world in counties() {
        let seed = world.seed();

        // 2. [F1] & [F8] All 7 civic archetypes & all 5 R2 venues placed via RON + density_budgets.ron
        // with enclosed exterior perimeter FloorEdges AND Tile Feature::Wall / Feature::Door.
        let venues = world.venues_v2();
        assert!(
            venues.len() > CivicArchetypeKind::ALL.len() + R2VenueKind::ALL.len(),
            "seed {seed}: expected per_1000_km2 budget scaling beyond 1 per kind, got {}",
            venues.len()
        );
        let mut civic_kinds = BTreeSet::new();
        let mut r2_kinds = BTreeSet::new();
        let mut checked_risers = 0usize;
        for venue in venues {
            let storeys = venue.plan.resolved_storeys.as_ref().expect("venue storeys");
            assert!(
                storeys.floors.iter().all(|f| f.is_thin_edge_only()),
                "seed {seed}: venue {} must use thin FloorEdge-only topology",
                venue.spec_id
            );

            // [F1] Verify enclosed perimeter FloorEdges & Feature::Wall / Feature::Door tiles!
            let floor0 = storeys.floor(0).expect("venue ground floor");
            for x in venue.min.x..venue.max.x {
                let north = Point::new(x, venue.min.y);
                let out_n = Point::new(x, venue.min.y - 1);
                let edge_n = floor0
                    .edge_between(north, out_n)
                    .expect("venue north perimeter FloorEdge");
                if north == venue.plan.door {
                    assert!(matches!(edge_n.kind, FloorEdgeKind::Door { .. }));
                    assert_eq!(world.tile(north).feature, Some(Feature::Door));
                } else {
                    assert_eq!(edge_n.kind, FloorEdgeKind::Wall);
                    assert_eq!(world.tile(north).feature, Some(Feature::Wall));
                }

                let south = Point::new(x, venue.max.y - 1);
                let out_s = Point::new(x, venue.max.y);
                assert_eq!(
                    floor0.edge_between(south, out_s).map(|e| e.kind),
                    Some(FloorEdgeKind::Wall)
                );
                assert_eq!(world.tile(south).feature, Some(Feature::Wall));
            }
            for y in venue.min.y..venue.max.y {
                let west = Point::new(venue.min.x, y);
                let out_w = Point::new(venue.min.x - 1, y);
                assert_eq!(
                    floor0.edge_between(west, out_w).map(|e| e.kind),
                    Some(FloorEdgeKind::Wall)
                );
                assert_eq!(world.tile(west).feature, Some(Feature::Wall));

                let east = Point::new(venue.max.x - 1, y);
                let out_e = Point::new(venue.max.x, y);
                assert_eq!(
                    floor0.edge_between(east, out_e).map(|e| e.kind),
                    Some(FloorEdgeKind::Wall)
                );
                assert_eq!(world.tile(east).feature, Some(Feature::Wall));
            }

            if venue.plan.storeys > 1 {
                let risers = world.building_riser_cores(&venue.plan);
                assert!(!risers.is_empty());
                for r in risers {
                    assert_eq!(r.min_level, 0);
                    assert_eq!(r.max_level, (venue.plan.storeys - 1) as i8);
                }
                checked_risers += 1;
            }
            match venue.category {
                worldgen::VenueCategory::Civic(k) => {
                    civic_kinds.insert(k);
                }
                worldgen::VenueCategory::R2(k) => {
                    r2_kinds.insert(k);
                }
            }
        }
        for k in CivicArchetypeKind::ALL {
            assert!(
                civic_kinds.contains(&k),
                "seed {seed}: missing civic archetype {k:?}"
            );
        }
        for k in R2VenueKind::ALL {
            assert!(r2_kinds.contains(&k), "seed {seed}: missing R2 venue {k:?}");
        }
        assert!(checked_risers > 0);

        // 3. Multi-storey risers, [F2] v300 front walks, and [F4] ShopGoods::Hardware in v300
        let mut multi_checked = 0usize;
        let mut hardware_shops = 0usize;
        let mut front_walks = 0usize;
        let sc = world.spawn().chunk();
        for dy in -4..=4 {
            for dx in -4..=4 {
                let cc = ChunkCoord::new(sc.x + dx, sc.y + dy);
                let origin = cc.origin();
                for py in 0..CHUNK_SIZE {
                    for px in 0..CHUNK_SIZE {
                        let p = Point::new(origin.x + px, origin.y + py);
                        if world.residential_front_walk_at(p).is_some() {
                            front_walks += 1;
                        }
                    }
                }
                for plan in world.buildings_in_chunk(cc) {
                    if plan.storeys >= 2 {
                        let storeys = worldgen::storeys::plan_building(&plan);
                        let thin = storeys.to_thin_edge_topology();
                        assert!(thin.floors.iter().all(|f| f.is_thin_edge_only()));
                        let risers = world.building_riser_cores(&plan);
                        assert!(
                            !risers.is_empty(),
                            "seed {seed}: multi-storey building {:?} missing vertical risers",
                            plan.id
                        );
                        let min_l = storeys.floors.iter().map(|f| f.level).min().unwrap();
                        let max_l = storeys.floors.iter().map(|f| f.level).max().unwrap();
                        for r in &risers {
                            assert_eq!(r.min_level, min_l);
                            assert_eq!(r.max_level, max_l);
                            assert!(storeys.floors.iter().all(|f| f.cell(r.point).is_some()));
                        }
                        multi_checked += 1;
                    }
                    if plan.kind == BuildingKind::Shop
                        && let Some(grade) = plan.resolved_storeys.as_ref().and_then(|s| s.floor(0))
                        && world
                            .retail_sales_shelves(&plan, grade)
                            .is_some_and(|s| s.goods == ShopGoods::Hardware)
                    {
                        hardware_shops += 1;
                    }
                    if plan
                        .room_tiles
                        .iter()
                        .any(|&(_, r)| r == worldgen::RoomKind::Kitchen)
                        && matches!(plan.kind, BuildingKind::House | BuildingKind::Apartment)
                    {
                        let fx = world.building_fixtures(&plan);
                        assert!(fx.iter().any(|f| f.kind == FixtureKind::CoffeeMachine));
                        assert!(fx.iter().any(|f| f.kind == FixtureKind::Stove));
                        assert!(fx.iter().any(|f| f.kind == FixtureKind::Toaster));
                        assert!(fx.iter().any(|f| f.kind == FixtureKind::Fridge));
                        assert!(fx.iter().any(|f| f.kind == FixtureKind::Radio));
                    }
                }
            }
        }
        assert!(
            multi_checked > 0,
            "seed {seed}: expected multi-storey buildings checked"
        );
        assert!(
            front_walks > 0,
            "seed {seed}: [F2] expected v300 residential front walks to admit cleanly"
        );
        assert!(
            hardware_shops > 0,
            "seed {seed}: [F4] expected ShopGoods::Hardware wired in v300 shops"
        );

        // [F8] EcologyChunk wires flora_v2 directly
        let eco = world.ecology_chunk(world.spawn().chunk());
        assert_eq!(
            eco.flora_v2,
            flora_in_chunk_v2(world, world.spawn().chunk())
        );

        // 4. Quarter-section rural fields present
        let mut rural_roles = BTreeSet::new();
        for y in (REGION_MIN_Y + 60_000..REGION_MIN_Y + 180_000).step_by(64) {
            for x in (REGION_MIN_X + 20_000..REGION_MIN_X + 100_000).step_by(64) {
                if let Some(role) = world.rural_parcel_role_at(Point::new(x, y)) {
                    rural_roles.insert(format!("{role:?}"));
                }
            }
        }
        assert!(
            rural_roles.len() >= 3,
            "seed {seed}: expected quarter-section rural field features, got {:?}",
            rural_roles
        );
    }
}
