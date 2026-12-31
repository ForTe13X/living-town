//! Merchandise, cloth and batch budgets for every default town.
use super::world;
use std::time::Instant;
use worldgen::{
    DefaultTownInteriorClass, Q013_MAX_SKU_ATLAS_VRAM_MIB, SkuDomainCategory,
    regional::Q010_MAX_RING3_DRAWS,
};

#[test]
fn q013_default_town_24_towns_single_draw_merchandise_and_cloth() {
    let world = world();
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
}
