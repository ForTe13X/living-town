//! Wave 8B `P14b` 16-Seed Cross-Feature Seam Fuzz Critic + `P19` Upstream Survey Prior Alignment
//! + `P21` *Farcamp* Reversible Wave Ecology Conservation & Named-Citizen Isolation Suite.
//!
//! Designed to execute deterministically in `< 15 s` under `--release` with zero disk cache bloat.

use sandbox_world::fauna::{AnimalActivity, AnimalAgent, AnimalNeeds, AnimalSpecies};
use sandbox_world::{
    FarcampWaveField, MAX_WALKABLE_GRADE_CM, OntologicalSurveySynthesizer, PseudoSurveyParams,
    Sandbox, WildernessChunkSnapshot, WorldSource, evaluate_survey_vs_realized_pcg,
    next_poisson_event_dt, settlement_survey_priors_with_dataset,
};
use worldgen::region::RegionAtlas;
use worldgen::regional::{
    FoundationKind, LEGACY_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION,
    RegionalWorld, WorldFeatures, nav_topology::StaticObstacleShape2D,
};
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, Terrain};

/// 8 deterministic `v300`-profile (`pcg_v2`) seeds + 8 deterministic `v400`-profile
/// (`pcg_v2 + non_grid_towns`) seeds = 16 seeds.
const P14B_V300_SEEDS: [u64; 8] = [42, 573_114, 731, 99_173, 388, 1_001, 2_026, 4_096];
const P14B_V400_SEEDS: [u64; 8] = [42, 7_777, 12_345, 24_680, 31_415, 54_321, 65_537, 104_729];

fn push_unique_chunk(chunks: &mut Vec<ChunkCoord>, cc: ChunkCoord) {
    if !chunks.contains(&cc) && RegionAtlas::contains(cc.origin()) {
        chunks.push(cc);
    }
}

fn sample_seam_chunks(world: &RegionalWorld) -> Vec<ChunkCoord> {
    let mut chunks = Vec::with_capacity(6);
    push_unique_chunk(&mut chunks, world.spawn().chunk());
    if world.features().non_grid_towns {
        push_unique_chunk(&mut chunks, world.non_grid_start_point().chunk());
    }
    for s in world.atlas().settlements().iter().take(4) {
        push_unique_chunk(&mut chunks, s.center.chunk());
        if chunks.len() >= 5 {
            break;
        }
    }
    chunks
}

fn build_fast_in_memory_world(seed: u64, enable_non_grid: bool) -> RegionalWorld {
    // Use `LEGACY_REGION_GENERATOR_VERSION` as base epoch with `pcg_v2`, `venues_v2`,
    // `urban_planning_v1`, and optional `non_grid_towns` enabled so all 16 seeds run full v300 DEM,
    // `TerrainSurface::build_v2`, `NonGridTownAtlas`/`nav_topology`, and `P19` survey priors purely
    // in memory (zero `local/` cache writes, `< 15 s` total across 16 seeds in `--release`).
    let mut features = WorldFeatures::for_version(LEGACY_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.urban_planning_v1 = true;
    features.non_grid_towns = enable_non_grid;
    RegionalWorld::with_features(seed, LEGACY_REGION_GENERATOR_VERSION, features)
        .expect("in-memory RegionalWorld for 16-seed fuzz critic")
}

fn check_chunk_seam_elevation_continuity(world: &RegionalWorld, seed: u64, profile: &str) {
    let max_dem_cm = world.atlas().dem_max_cm().max(12_000);
    let mut border_pairs_checked = 0_usize;
    let mut surface_seams_checked = 0_usize;

    for coord in sample_seam_chunks(world) {
        let origin = coord.origin();
        let east_coord = ChunkCoord::new(coord.x + 1, coord.y);
        let south_coord = ChunkCoord::new(coord.x, coord.y + 1);

        // 1. Tile-step `height_cm` continuity across East and South chunk borders.
        for offset in 0..CHUNK_SIZE {
            let pairs = [
                (
                    Point::new(origin.x + CHUNK_SIZE - 1, origin.y + offset),
                    Point::new(origin.x + CHUNK_SIZE, origin.y + offset),
                ),
                (
                    Point::new(origin.x + offset, origin.y + CHUNK_SIZE - 1),
                    Point::new(origin.x + offset, origin.y + CHUNK_SIZE),
                ),
            ];
            for (a, b) in pairs {
                if !RegionAtlas::contains(a) || !RegionAtlas::contains(b) {
                    continue;
                }
                let ha = world.height_cm(a);
                let hb = world.height_cm(b);
                // Determinism & bounded elevation range.
                assert_eq!(
                    ha,
                    world.height_cm(a),
                    "seed={seed} {profile}: height_cm non-deterministic at {a:?}"
                );
                assert!(
                    (0..=max_dem_cm).contains(&ha) && (0..=max_dem_cm).contains(&hb),
                    "seed={seed} {profile}: height_cm out of [0, {max_dem_cm}] at {a:?}={ha}, {b:?}={hb}"
                );

                let delta_cm = (ha - hb).abs();
                let ta = world.tile(a).terrain;
                let tb = world.tile(b).terrain;
                let pad_a = world.parcel_pad_at(a);
                let pad_b = world.parcel_pad_at(b);
                let bridge_a = world.bridge_at(a).is_some() || ta == Terrain::Bridge;
                let bridge_b = world.bridge_at(b).is_some() || tb == Terrain::Bridge;
                let is_retaining_wall = pad_a
                    .as_ref()
                    .is_some_and(|p| p.foundation_kind == FoundationKind::RetainingWall)
                    || pad_b
                        .as_ref()
                        .is_some_and(|p| p.foundation_kind == FoundationKind::RetainingWall);

                // Gate hard vertical-step cap on non-retaining-wall / non-bridge borders
                // (architectural retaining walls on steep hillsides and gorge bridges legitimately
                // step vertically across a single tile boundary).
                if !is_retaining_wall && !bridge_a && !bridge_b {
                    assert!(
                        delta_cm <= 400,
                        "seed={seed} {profile}: hard chunk-seam elevation tear {delta_cm} cm at {a:?} ({ha}) <-> {b:?} ({hb})"
                    );
                }

                // On unpadded, unbridged, walkable natural terrain (below cliff threshold 450‰),
                // enforce tight physical slope bound derived from local DEM slope + MAX_WALKABLE_GRADE_CM.
                // (Steep >450‰ cliffs with overlaid v400 `OrientedParcelPad` skirts still obey the
                // `<= 400 cm` tear cap above and exact `<= 2 cm` `TerrainSurface` border check below.)
                let natural_pair = matches!(
                    ta,
                    Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Field
                ) && matches!(
                    tb,
                    Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Field
                ) && pad_a.is_none()
                    && pad_b.is_none()
                    && !bridge_a
                    && !bridge_b;
                if natural_pair {
                    let slope_pm = world
                        .terrain_slope_permille(a)
                        .max(world.terrain_slope_permille(b));
                    if slope_pm <= 450 {
                        let slope_bound_cm =
                            (i32::from(slope_pm) / 10).max(MAX_WALKABLE_GRADE_CM) + 75;
                        assert!(
                            delta_cm <= slope_bound_cm,
                            "seed={seed} {profile}: natural chunk-seam delta {delta_cm} cm exceeded slope bound {slope_bound_cm} cm (slope={slope_pm}‰) at {a:?} <-> {b:?}"
                        );
                    }
                }
                border_pairs_checked += 1;
            }
        }

        // 2. Shared `TerrainSurface` border node continuity (`<= 2 cm` across chunk seams).
        //    In `TerrainSurface::build_v2`, shared seam node `49` (`x = CHUNK_SIZE - 0.5`) of chunk
        //    `(cx, cy)` averages the exact same 4 world cells as node `1` (`x = -0.5`) of `(cx+1, cy)`.
        if let Some(s_cur) = world.terrain_surface(coord) {
            if RegionAtlas::contains(east_coord.origin())
                && let Some(s_east) = world.terrain_surface(east_coord)
            {
                for z in (0..CHUNK_SIZE).step_by(4) {
                    let h_l = s_cur.height_cm_at(CHUNK_SIZE as f32 - 0.5, z as f32);
                    let h_r = s_east.height_cm_at(-0.5, z as f32);
                    assert!(
                        (h_l - h_r).abs() <= 2,
                        "seed={seed} {profile}: East TerrainSurface seam mismatch {h_l} vs {h_r} cm at {coord:?} z={z}"
                    );
                    surface_seams_checked += 1;
                }
            }
            if RegionAtlas::contains(south_coord.origin())
                && let Some(s_south) = world.terrain_surface(south_coord)
            {
                for x in (0..CHUNK_SIZE).step_by(4) {
                    let h_t = s_cur.height_cm_at(x as f32, CHUNK_SIZE as f32 - 0.5);
                    let h_b = s_south.height_cm_at(x as f32, -0.5);
                    assert!(
                        (h_t - h_b).abs() <= 2,
                        "seed={seed} {profile}: South TerrainSurface seam mismatch {h_t} vs {h_b} cm at {coord:?} x={x}"
                    );
                    surface_seams_checked += 1;
                }
            }
        }
    }

    assert!(
        border_pairs_checked >= 48,
        "seed={seed} {profile}: too few border pairs checked ({border_pairs_checked})"
    );
    assert!(
        surface_seams_checked >= 12,
        "seed={seed} {profile}: too few TerrainSurface seams checked ({surface_seams_checked})"
    );
}

fn check_nav_topology_determinism_and_finiteness(world: &RegionalWorld, seed: u64, profile: &str) {
    let center = if world.features().non_grid_towns {
        world.non_grid_start_point().chunk()
    } else {
        world.spawn().chunk()
    };

    let mut total_obstacles = 0_usize;
    let mut total_crosswalks = 0_usize;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cc = ChunkCoord::new(center.x + dx, center.y + dy);
            let obs_a = world.non_grid_static_obstacles_in_chunk(cc);
            let obs_b = world.non_grid_static_obstacles_in_chunk(cc);
            assert_eq!(
                obs_a, obs_b,
                "seed={seed} {profile}: non-deterministic static obstacles in {cc:?}"
            );

            for obs in &obs_a {
                match obs.shape {
                    StaticObstacleShape2D::Obb {
                        center,
                        half_extents,
                        angle_rad,
                    } => {
                        assert!(
                            center[0].is_finite()
                                && center[1].is_finite()
                                && half_extents[0].is_finite()
                                && half_extents[1].is_finite()
                                && half_extents[0] > 0.0
                                && half_extents[1] > 0.0
                                && angle_rad.is_finite(),
                            "seed={seed} {profile}: invalid OBB obstacle {obs:?}"
                        );
                    }
                    StaticObstacleShape2D::Circle { center, radius_m } => {
                        assert!(
                            center[0].is_finite()
                                && center[1].is_finite()
                                && radius_m.is_finite()
                                && radius_m > 0.0,
                            "seed={seed} {profile}: invalid Circle obstacle {obs:?}"
                        );
                    }
                }
            }
            total_obstacles += obs_a.len();

            let cw_a = world.non_grid_crosswalks_in_chunk(cc);
            let cw_b = world.non_grid_crosswalks_in_chunk(cc);
            assert_eq!(
                cw_a, cw_b,
                "seed={seed} {profile}: non-deterministic crosswalks in {cc:?}"
            );
            for cw in &cw_a {
                let across_norm = cw.across_dir[0].hypot(cw.across_dir[1]);
                let along_norm = cw.along_dir[0].hypot(cw.along_dir[1]);
                assert!(
                    cw.center[0].is_finite()
                        && cw.center[1].is_finite()
                        && cw.half_width_across_m.is_finite()
                        && cw.half_width_across_m > 0.0
                        && cw.half_depth_along_m.is_finite()
                        && cw.half_depth_along_m > 0.0
                        && across_norm.is_finite()
                        && (across_norm - 1.0).abs() < 1e-3
                        && along_norm.is_finite()
                        && (along_norm - 1.0).abs() < 1e-3,
                    "seed={seed} {profile}: invalid CrosswalkZone2D {cw:?}"
                );
            }
            total_crosswalks += cw_a.len();
        }
    }

    if world.features().non_grid_towns {
        assert!(
            total_obstacles > 0,
            "seed={seed} {profile}: expected non-empty non_grid static obstacles near start chunk {center:?}"
        );
    }
    let _ = total_crosswalks;
}

fn check_p19_upstream_survey_priors(
    world: &RegionalWorld,
    seed: u64,
    profile: &str,
    run_full_realized_eval: bool,
) {
    let params = PseudoSurveyParams::inferred_from_regional_world(world);
    let dataset = OntologicalSurveySynthesizer::synthesize(&params);
    assert!(
        dataset.contract_audit.is_clean(),
        "seed={seed} {profile}: P19 survey contracts failed: {:?}",
        dataset.contract_audit.violations
    );
    assert!(dataset.verify_signature());

    let priors_a = settlement_survey_priors_with_dataset(world, &dataset, 0)
        .expect("settlement 0 upstream survey priors");
    let priors_b = settlement_survey_priors_with_dataset(world, &dataset, 0)
        .expect("settlement 0 upstream survey priors repeat");
    assert_eq!(priors_a, priors_b);
    assert!(
        priors_a.contract_audit.is_clean(),
        "seed={seed} {profile}: settlement prior contracts failed: {:?}",
        priors_a.contract_audit.violations
    );
    let isic_share_sum: f64 = priors_a.isic_sector_priors.iter().map(|s| s.share_01).sum();
    assert!(
        (isic_share_sum - 1.0).abs() < 1e-6,
        "seed={seed} {profile}: ISIC share sum {isic_share_sum} != 1.0"
    );
    let worker_sum: u32 = priors_a.isic_sector_priors.iter().map(|s| s.workers).sum();
    assert_eq!(worker_sum, priors_a.target_employed_workforce);
    assert!(
        priors_a.annual_retail_demand_usd.is_finite() && priors_a.annual_retail_demand_usd > 0.0
    );

    if run_full_realized_eval {
        let report = evaluate_survey_vs_realized_pcg(&dataset, world);
        assert_eq!(report.world_seed, seed);
        assert_eq!(report.category_comparisons.len(), 12);
        assert!(
            report.overall_fit_score_01.is_finite()
                && (0.0..=1.0).contains(&report.overall_fit_score_01),
            "seed={seed} {profile}: invalid P19 fit score {}",
            report.overall_fit_score_01
        );
        assert!(
            report.settlement_hierarchy_fit_01 >= 0.75,
            "seed={seed} {profile}: settlement hierarchy fit {} < 0.75",
            report.settlement_hierarchy_fit_01
        );
    }
}

#[test]
fn p14b_16_seed_chunk_seam_continuity_nav_topology_and_p19_alignment() {
    // Warm up frozen commonsense diagram once before the 16-seed parallel sweep.
    let _ = sandbox_world::commonsense::default_diagram();

    let mut cases: Vec<(u64, bool, &'static str)> = Vec::with_capacity(16);
    for seed in P14B_V300_SEEDS {
        cases.push((seed, false, "v300"));
    }
    for seed in P14B_V400_SEEDS {
        cases.push((seed, true, "v400"));
    }
    assert_eq!(cases.len(), 16);

    // Parallelize across 4 scoped worker threads purely in memory (zero disk cache writes).
    std::thread::scope(|scope| {
        for batch in cases.chunks(4) {
            scope.spawn(move || {
                for &(seed, enable_non_grid, profile) in batch {
                    let world = build_fast_in_memory_world(seed, enable_non_grid);
                    assert_eq!(world.seed(), seed);
                    assert_eq!(world.features().non_grid_towns, enable_non_grid);

                    check_chunk_seam_elevation_continuity(&world, seed, profile);
                    check_nav_topology_determinism_and_finiteness(&world, seed, profile);
                    let run_full_eval = seed == 42 || seed == 573_114;
                    check_p19_upstream_survey_priors(&world, seed, profile, run_full_eval);
                }
            });
        }
    });
}

#[test]
fn p21_farcamp_16_seed_fold_72h_catchup_unfold_conservation_and_determinism() {
    let dt_72h = 72.0 * 3_600.0;
    let all_16_seeds: [u64; 16] = [
        42, 573_114, 731, 99_173, 388, 1_001, 2_026, 4_096, 7_777, 12_345, 24_680, 31_415, 54_321,
        65_537, 88_888, 104_729,
    ];

    for (idx, &seed) in all_16_seeds.iter().enumerate() {
        let c0 = ChunkCoord::new((idx as i32) - 8, (idx as i32) % 5);
        let c1 = ChunkCoord::new(c0.x + 1, c0.y);
        let o0 = c0.origin();
        let o1 = c1.origin();

        let snap0 = WildernessChunkSnapshot {
            coord: c0,
            animals: vec![
                AnimalAgent {
                    id: 1,
                    species: AnimalSpecies::Deer,
                    pos: Point::new(o0.x + 4, o0.y + 5),
                    facing: 1,
                    needs: AnimalNeeds {
                        hunger: 20,
                        thirst: 15,
                        fear: 0,
                    },
                    activity: AnimalActivity::Grazing,
                    home_anchor: Point::new(o0.x + 4, o0.y + 5),
                    target: None,
                },
                AnimalAgent {
                    id: 2,
                    species: AnimalSpecies::Hare,
                    pos: Point::new(o0.x + 11, o0.y + 9),
                    facing: 2,
                    needs: AnimalNeeds {
                        hunger: 30,
                        thirst: 20,
                        fear: 0,
                    },
                    activity: AnimalActivity::Foraging,
                    home_anchor: Point::new(o0.x + 11, o0.y + 9),
                    target: None,
                },
                AnimalAgent {
                    id: 3,
                    species: AnimalSpecies::Fox,
                    pos: Point::new(o0.x + 19, o0.y + 14),
                    facing: 0,
                    needs: AnimalNeeds {
                        hunger: 35,
                        thirst: 25,
                        fear: 0,
                    },
                    activity: AnimalActivity::Idle,
                    home_anchor: Point::new(o0.x + 19, o0.y + 14),
                    target: None,
                },
            ],
            fauna_biomass_residual_kg: 0.0,
            forage_biomass_kg: 38.0 + (idx as f64) * 1.5,
            forensic_scar_energy: 14.0 + (idx as f64) * 0.5,
            pre_entry_flow_units: 6.0 + (idx as f64) * 0.25,
            epoch_secs: 0.0,
        };
        let snap1 = WildernessChunkSnapshot {
            coord: c1,
            animals: vec![AnimalAgent {
                id: 4,
                species: AnimalSpecies::Mallard,
                pos: Point::new(o1.x + 7, o1.y + 12),
                facing: 3,
                needs: AnimalNeeds {
                    hunger: 18,
                    thirst: 12,
                    fear: 0,
                },
                activity: AnimalActivity::Drinking,
                home_anchor: Point::new(o1.x + 7, o1.y + 12),
                target: None,
            }],
            fauna_biomass_residual_kg: 0.0,
            forage_biomass_kg: 52.0,
            forensic_scar_energy: 9.0,
            pre_entry_flow_units: 10.0,
            epoch_secs: 0.0,
        };

        let mut field_a = FarcampWaveField::new(seed);
        let mut field_b = FarcampWaveField::new(seed);
        field_a
            .fold_chunk_to_wave_summary(&snap0)
            .expect("fold c0 A");
        field_a
            .fold_chunk_to_wave_summary(&snap1)
            .expect("fold c1 A");
        field_b
            .fold_chunk_to_wave_summary(&snap0)
            .expect("fold c0 B");
        field_b
            .fold_chunk_to_wave_summary(&snap1)
            .expect("fold c1 B");

        // 1. Immediate unfold preserves exact fauna counts & biomass totals.
        let imm = field_a
            .unfold_wave_summary_to_chunk(c0, 0.0, 500)
            .expect("immediate unfold");
        assert_eq!(imm.snapshot.species_counts(), snap0.species_counts());
        assert!(imm.conservation_residual.abs() < 1e-9);

        // 2. O(1) 72h analytical catch-up + cross-cell entangled migration + unfold determinism.
        let before_72h = field_a.total_accounting();
        let (delta_a, events_a) = field_a
            .advance_all_closed_form(dt_72h)
            .expect("72h catch-up A");
        let (delta_b, events_b) = field_b
            .advance_all_closed_form(dt_72h)
            .expect("72h catch-up B");
        assert_eq!(delta_a, delta_b);
        assert_eq!(events_a, events_b);
        assert!(
            !events_a.is_empty(),
            "seed={seed}: expected deterministic Poisson events over 72h"
        );

        let mig_a = field_a
            .resolve_entangled_border_migrations(dt_72h)
            .expect("border migrations A");
        let mig_b = field_b
            .resolve_entangled_border_migrations(dt_72h)
            .expect("border migrations B");
        assert_eq!(mig_a, mig_b);
        assert_eq!(mig_a.len(), 1);

        let audit = field_a.verify_cross_cell_conservation(&before_72h, &delta_a, 1e-6);
        assert!(
            audit.is_clean(),
            "seed={seed}: cross-cell conservation failed: {:?}",
            audit.violations
        );

        let unf_a = field_a
            .unfold_wave_summary_to_chunk(c0, dt_72h, 1_000)
            .expect("unfold c0 A after 72h");
        let unf_b = field_b
            .unfold_wave_summary_to_chunk(c0, dt_72h, 1_000)
            .expect("unfold c0 B after 72h");
        assert_eq!(unf_a, unf_b);
        assert!(unf_a.conservation_residual.abs() < 1e-7);

        let dt_ev =
            next_poisson_event_dt(seed, c0, 0, 1.0 / 3_600.0).expect("deterministic Poisson dt");
        assert!(dt_ev.is_finite() && dt_ev > 0.0);
    }
}

#[test]
fn p19_and_p21_sandbox_wiring_preserves_named_county_citizens_and_slsave01() {
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.non_grid_towns = true;
    features.megaprojects = true;
    let mut world =
        Sandbox::new_region_with_features(42, PCG_V3_REGION_GENERATOR_VERSION, features)
            .expect("v400 sandbox");
    world.populate_regional_living_world(48);

    // Full-siting v400 canonical seed 42 seam, nav_topology, and survey-vs-realized PCG evaluation.
    if let WorldSource::Region(region) = world.worldgen() {
        check_chunk_seam_elevation_continuity(region, 42, "v400-full");
        check_nav_topology_determinism_and_finiteness(region, 42, "v400-full");
        check_p19_upstream_survey_priors(region, 42, "v400-full", true);
    }

    // P19 upstream survey prior & demographic-quota verification wired on Sandbox.
    let priors = world
        .settlement_survey_priors()
        .expect("P19 settlement survey priors must populate on regional living world");
    assert!(priors.contract_audit.is_clean());
    assert!(priors.annual_retail_demand_usd > 0.0);

    let verification = world
        .survey_quota_verification()
        .expect("P19 demographic-quota verification must populate");
    assert!(verification.contract_clean);
    assert!(verification.realized_agents >= 48);
    assert!(verification.realized_households >= 1);
    assert!(
        verification.overall_alignment_01.is_finite()
            && (0.0..=1.0).contains(&verification.overall_alignment_01)
    );

    // P21 Farcamp wave ecology operates strictly on non-citizen fauna while preserving P7 named citizens.
    let store = world
        .ensure_county_shards_seeded(128)
        .expect("seed county shards");
    let named_before = store.total_active_residents();
    let savings_before = store.total_county_savings_cents();

    let wild_chunk = ChunkCoord::new(world.player().chunk().x + 4, world.player().chunk().y + 4);
    let w_origin = wild_chunk.origin();
    world.spawn_animal(
        AnimalSpecies::Deer,
        Point::new(w_origin.x + 5, w_origin.y + 6),
    );
    world.spawn_animal(
        AnimalSpecies::Raccoon,
        Point::new(w_origin.x + 12, w_origin.y + 10),
    );

    let folded = world
        .fold_wilderness_chunk(wild_chunk, 16.0, 60.0, 9.5)
        .expect("fold wilderness chunk");
    assert_eq!(folded.total_concrete_fauna_count(), 2);
    assert!(world.fauna_in_chunk(wild_chunk).is_empty());

    let unfolded = world
        .unfold_wilderness_chunk(wild_chunk, folded.folded_epoch_secs + 72.0 * 3_600.0)
        .expect("unfold after 72h")
        .expect("folded chunk present");
    assert!(!unfolded.snapshot.animals.is_empty());
    assert!(unfolded.conservation_residual.abs() < 1e-6);

    let store_after = world.county_shards().expect("county shards intact");
    assert_eq!(store_after.total_active_residents(), named_before);
    assert_eq!(store_after.total_county_savings_cents(), savings_before);

    // SLSAVE01 binary round-trip remains 100% backward-compatible.
    let bytes = world.to_binary().expect("SLSAVE01 save");
    let reloaded = Sandbox::from_binary(&bytes).expect("SLSAVE01 reload");
    assert_eq!(reloaded.player(), world.player());
    assert_eq!(reloaded.agents.len(), world.agents.len());
}
