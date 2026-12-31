//! Rural production, buildings and the streamed custody chain.
use super::world;
use std::time::Instant;
use worldgen::region::SettlementKind;
use worldgen::{
    BARN_HAYLOFT_MEZZANINE_ELEVATION_M, CropGrowthStage, OuterRuralArchetype,
    regional::{Q010_MAX_RING3_DRAWS, Q010_MAX_SPLINE_GRADE_PCT, Q010_MIN_ROAD_CLEARANCE_M},
};

#[test]
fn q011_outer_rural_24_towns_and_operating_floors() {
    let world = world();
    let t_q011 = Instant::now();
    let summary = world.q011_rural_interior_summary();
    let q011_ms = t_q011.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Q011_INTEGRATION_SUMMARY towns={} interiors={} lanes={} sockets={} chains={} overlaps={} portal_mm={:.4} ag_mm={:.4} fillet_mm={:.4} draws={} q011_ms={q011_ms:.2}",
        summary.towns_covered,
        summary.outer_rural_interior_count,
        summary.rural_lane_ribbon_count,
        summary.agricultural_socket_count,
        summary.conserved_town_chains,
        summary.pairwise_obb_overlaps,
        summary.max_portal_socket_error_mm,
        summary.max_ag_socket_error_mm,
        summary.max_fillet_endpoint_gap_mm,
        summary.max_town_ring3_draw_calls,
    );

    assert!(summary.enabled);
    assert_eq!(summary.towns_covered, 24);
    assert_eq!(summary.streaming_batch_count, 24);
    assert_eq!(summary.outer_rural_interior_count, 96);
    assert_eq!(summary.homestead_count, 24);
    assert_eq!(summary.timber_barn_count, 24);
    assert_eq!(summary.granary_silo_count, 24);
    assert_eq!(summary.general_store_count, 24);
    assert_eq!(summary.agricultural_socket_count, 96);
    assert_eq!(summary.conserved_town_chains, 24);
    assert!(summary.total_room_zones >= 96 * 4);
    assert!(summary.total_fixture_count >= 96 * 4);
    assert_eq!(summary.max_portal_socket_error_mm, 0.0);
    assert_eq!(summary.max_ag_socket_error_mm, 0.0);
    assert_eq!(summary.max_fillet_endpoint_gap_mm, 0.0);
    assert!(summary.max_lane_grade_pct <= Q010_MAX_SPLINE_GRADE_PCT);
    assert!(summary.min_road_clearance_m >= Q010_MIN_ROAD_CLEARANCE_M);
    assert_eq!(summary.pairwise_obb_overlaps, 0);
    assert!(summary.all_can_round_corner_ok);
    assert!(summary.within_ring3_draw_budget);
    assert!(summary.max_town_ring3_draw_calls <= Q010_MAX_RING3_DRAWS);
    assert_eq!(summary.hayloft_barn_count, 24);
    assert_eq!(summary.hayloft_bale_socket_count, 72);
    assert_eq!(summary.max_hayloft_socket_error_mm, 0.0);
    assert_eq!(summary.hayloft_sat_overlaps, 0);
    assert!(summary.all_hayloft_ladders_traversable);
    assert_eq!(summary.crop_plot_count, 48);

    // v53: 48 `-2.60 m` stone-vaulted root cellars with 96 cold-storage sockets & bidirectional stairs.
    println!(
        "Q011_V53_ROOT_CELLARS count={} sockets={} err_mm={:.4} ovlp={} traversable={}",
        summary.root_cellar_count,
        summary.root_cellar_storage_socket_count,
        summary.max_root_cellar_socket_error_mm,
        summary.root_cellar_sat_overlaps,
        summary.all_root_cellars_traversable
    );
    assert_eq!(summary.root_cellar_count, 48);
    assert_eq!(summary.root_cellar_storage_socket_count, 96);
    assert_eq!(summary.max_root_cellar_socket_error_mm, 0.0);
    assert_eq!(summary.root_cellar_sat_overlaps, 0);
    assert!(summary.all_root_cellars_traversable);
    for cellar in world.root_cellar_plans() {
        assert_eq!(cellar.level, worldgen::ROOT_CELLAR_LEVEL);
        assert!((cellar.floor_elevation_m + 2.60).abs() < 1.0e-6);
        assert!(cellar.contained_in_host_footprint);
        assert_eq!(cellar.storage_sockets.len(), 2);
        let up = world
            .query_root_cellar_vertical_traversal(
                cellar.settlement_id,
                cellar.host_archetype,
                worldgen::ROOT_CELLAR_LEVEL,
                [cellar.stair.bottom_xyz[0], cellar.stair.bottom_xyz[2]],
                0,
                [cellar.stair.top_xyz[0], cellar.stair.top_xyz[2]],
            )
            .expect("cellar -> ground traversal");
        assert!(up.uses_bulkhead_stair);
        assert!((up.vertical_delta_m - 2.60).abs() < 1.0e-4);
    }
    let walls = world.architectural_wall_audit();
    assert!(walls.all_slim, "slim wall audit failed: {walls:?}");
    assert!(
        world
            .high_rise_massing_profiles()
            .iter()
            .all(worldgen::HighRiseMassingProfile::is_articulated_three_tier)
    );

    // Verify +3.20 m hayloft mezzanine elevation & bidirectional ladder traversal across all 24 TimberBarns.
    for barn in world
        .outer_rural_village_atlas()
        .rural_interiors()
        .iter()
        .filter(|b| b.archetype == OuterRuralArchetype::TimberBarn)
    {
        let loft = barn
            .hayloft_mezzanine
            .as_ref()
            .expect("TimberBarn +3.20 m hayloft mezzanine");
        assert!((loft.floor_elevation_m - BARN_HAYLOFT_MEZZANINE_ELEVATION_M).abs() < 1.0e-5);
        assert!(
            (loft.world_floor_y_m - (barn.elevation_m + BARN_HAYLOFT_MEZZANINE_ELEVATION_M)).abs()
                < 1.0e-4
        );
        assert_eq!(loft.internal_sat_overlaps, 0);
        assert_eq!(loft.max_socket_error_mm, 0.0);
    }

    for arch in OuterRuralArchetype::ALL {
        let count = world
            .outer_rural_village_atlas()
            .rural_interiors()
            .iter()
            .filter(|b| b.archetype == arch)
            .count();
        assert_eq!(count, 24, "expected 24 {arch:?} compounds across 24 towns");
    }
}

#[test]
fn q011_crop_stage_yield_and_height_track_the_seasons() {
    let world = world();
    let mut heights = [0.0; 3];
    for (i, (day, stage, yield_range)) in [
        (95, CropGrowthStage::SpringSeedling, 0..=0),
        (195, CropGrowthStage::SummerCanopy, 1..=u16::MAX),
        (275, CropGrowthStage::AutumnGoldenHarvest, 32..=u16::MAX),
        (15, CropGrowthStage::WinterStubbleFallow, 0..=0),
    ]
    .into_iter()
    .enumerate()
    {
        let plots = world.evaluate_outer_rural_crops_at_day(day);
        assert_eq!(plots.len(), 48);
        for p in &plots {
            assert_eq!(p.stage, stage);
            assert!(yield_range.contains(&p.harvestable_yield_units));
        }
        if let Some(h) = heights.get_mut(i) {
            *h = plots[0].visual.stem_height_m;
        }
    }
    assert!(heights[0] < heights[1] && heights[1] < heights[2]);
}

#[test]
fn q011_streaming_batches_preserve_town_supply_chains() {
    let world = world();
    let batches = world.town_streaming_batch_descriptors_24();
    assert_eq!(batches.len(), 24);
    for (idx, batch) in batches.iter().enumerate() {
        assert_eq!(usize::from(batch.town_index), idx);
        if batch.settlement_kind >= SettlementKind::Town {
            assert!(!batch.urban_spline_ribbon_ids.is_empty());
        }
        assert!(
            !batch.urban_spline_ribbon_ids.is_empty() || !batch.rural_lane_ribbon_ids.is_empty()
        );
        assert_eq!(batch.outer_rural_interior_ids.len(), 4);
        assert_eq!(batch.agricultural_socket_ids.len(), 4);
        assert_eq!(batch.conserved_daily_ag_flow_units, 24);
        assert!(!batch.covered_chunks.is_empty());
        assert!(batch.merged_ring3_draw_calls <= Q010_MAX_RING3_DRAWS);

        // Check conserved agricultural socket chain 0 -> 1 -> 2 -> 3 for every town.
        let socks = world
            .outer_rural_village_atlas()
            .agricultural_sockets_for_settlement(batch.settlement_id);
        assert_eq!(socks.len(), 4);
        for st in 0..4 {
            assert_eq!(usize::from(socks[st].flow_stage), st);
            assert_eq!(socks[st].conserved_daily_flow_units, 24);
            let expected_next = socks.get(st + 1).map(|n| n.socket_id);
            assert_eq!(socks[st].next_custody_socket_id, expected_next);
        }
    }
    for building in world.outer_rural_village_atlas().rural_interiors() {
        let view = world.chunk_streaming_batch_view(building.owner_chunk());
        assert!(!view.is_empty());
        assert!(view.rural_interiors.iter().any(|r| r.id == building.id));
    }
}
