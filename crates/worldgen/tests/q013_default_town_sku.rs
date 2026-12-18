//! `Q-013` Broad Default-Town `1`-Draw `1,152+` SKU Interiors, XPBD Cloth & 4-Tier Custody release integration test.

#![forbid(unsafe_code)]

use std::time::Instant;
use worldgen::{
    DefaultTownInteriorClass, Q013_MAX_SKU_ATLAS_VRAM_MIB, SkuDomainCategory,
    regional::{Q010_MAX_RING3_DRAWS, RegionalWorld},
};

#[test]
fn q013_default_town_24_towns_1draw_1248_sku_interiors_xpbd_cloth_and_cold_boot() {
    let mut cold_s = f64::INFINITY;
    let mut world_opt = None;
    for trial in 1..=2 {
        let t0 = Instant::now();
        let w = RegionalWorld::new_v2(42).expect("v300 RegionalWorld::new_v2(42)");
        let dt = t0.elapsed().as_secs_f64();
        println!("Q013_INTEGRATION_COLD_V300_TRIAL{trial}_S={dt:.3}");
        cold_s = cold_s.min(dt);
        world_opt = Some(w);
        if cold_s < 10.0 {
            break;
        }
    }
    let world = world_opt.expect("world");
    let t_q013 = Instant::now();
    let s = world.q013_default_town_sku_summary();
    let q013_ms = t_q013.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Q013_INTEGRATION_SUMMARY towns={} catalog_skus={} stocked_skus={} domains={} vram_mib={:.2} batches={} (shops={}, homes={}, civic={}) cloth={} min_head_m={:.2} err_mm={:.4} chains={} draws={} q013_ms={q013_ms:.2}",
        s.towns_covered,
        s.distinct_canonical_sku_archetypes,
        s.distinct_stocked_skus_across_towns,
        s.domains_covered,
        s.shared_sku_atlas_vram_mib,
        s.total_sku_interior_batches,
        s.retail_shop_batches,
        s.residential_home_batches,
        s.civic_interior_batches,
        s.xpbd_cloth_anchor_count,
        s.min_awning_head_clearance_m,
        s.max_socket_error_mm,
        s.conserved_four_tier_town_chains,
        s.max_town_merged_ring3_draws,
    );

    assert!(s.enabled);
    assert_eq!(s.towns_covered, 24);
    assert!(s.distinct_canonical_sku_archetypes >= 1_152);
    assert!(s.distinct_stocked_skus_across_towns >= 1_152);
    assert_eq!(s.domains_covered, SkuDomainCategory::ALL.len());
    assert!(s.shared_sku_atlas_vram_mib <= Q013_MAX_SKU_ATLAS_VRAM_MIB);
    assert!(s.within_vram_budget);
    assert!(s.all_batches_single_draw);
    assert!(s.retail_shop_batches >= 24);
    assert!(s.residential_home_batches >= 24);
    assert!(s.civic_interior_batches >= 24);
    assert!(s.xpbd_cloth_anchor_count >= 72);
    assert!(s.min_awning_head_clearance_m >= 2.15);
    assert_eq!(s.max_socket_error_mm, 0.0);
    assert_eq!(s.conserved_four_tier_town_chains, 24);
    assert!(s.within_ring3_draw_budget);
    assert!(s.max_town_merged_ring3_draws <= Q010_MAX_RING3_DRAWS);

    // Every single one of the 24 default v300 towns must have ordinary seeded RetailShop,
    // ResidentialHome, and CivicInterior 1-draw SKU batches!
    for chain in world.default_town_sku_atlas().custody_chains() {
        let batches = world.sku_atlas_batches_for_settlement(chain.settlement_id);
        for class in DefaultTownInteriorClass::ALL {
            assert!(
                batches.iter().any(|b| b.interior_class == class),
                "town {} missing {:?} 1-draw SKU batch",
                chain.settlement_id,
                class
            );
        }
    }

    assert!(
        cold_s < 10.0,
        "cold RegionalWorld::new_v2(42) must stay < 10.0 s, got {cold_s:.3} s"
    );
}
