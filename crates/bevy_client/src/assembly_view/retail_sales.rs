//! Share the admitted public shelves between the occupied interior and street view.
use super::*;
use worldgen::{
    PropSlot,
    regional::{RetailSalesShelves, ShopGoods},
};

pub(super) const SUPPORT_HEIGHTS: [f32; 2] = [0.420, 0.960];
pub(super) const SUPPORT_WIDTH: f32 = 0.640;
pub(super) const SUPPORT_DEPTH: f32 = 0.380;

pub(super) fn fit(
    world: &Sandbox,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    kit: &Kit,
) -> Option<RetailSalesShelves> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if kit.style(Role::Shelf).model.is_some() {
        return None;
    }
    let mut fit = region.retail_sales_shelves(plan, floor)?;
    fit.goods = world.shop_goods_at(plan.id);
    if let Some(display) = world.shop_access_at(plan.id).and_then(|access| {
        shop_service::ShopDisplay::at(world.generation_version(), &access, floor)
    }) {
        fit.slots.retain(|slot| slot.point != display.goods);
    }
    Some(fit)
}

pub(super) fn placement(
    fit: &RetailSalesShelves,
    slot: &PropSlot,
    base: Vec3,
) -> Option<ImportedFixture> {
    if !fit.slots.contains(slot) {
        return None;
    }
    let path = if fit.islands.contains(&slot.point) {
        "kits/models/retail203-island-display.glb"
    } else {
        match fit.goods {
            ShopGoods::Books => "kits/models/retail154-sales-dry.glb",
            ShopGoods::Groceries => "kits/models/retail154-sales-produce.glb",
            ShopGoods::Clothing => "kits/models/retail154-sales-clothing.glb",
            ShopGoods::Hardware => return None,
        }
    };
    let pose = Transform::from_translation(base)
        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)));
    Some(ImportedFixture { path, pose })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v400_bookshop_retail_sales_fit_matches_live_shop_goods_and_dry_books_shelf() {
        let region =
            RegionalWorld::with_version(42, worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("v400 regional world");
        let spawn = region.spawn();
        let world = Sandbox::from_region_at(region, spawn).expect("sandbox at spawn");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let kit = Kit::default();
        let center = spawn.chunk();
        let mut checked_shops = 0usize;
        let mut verified_bookshop = false;
        let mut seen = std::collections::HashSet::new();

        for dz in -14..=14 {
            for dx in -14..=14 {
                let cc = ChunkCoord::new(center.x + dx, center.y + dz);
                for plan in region.buildings_in_chunk(cc) {
                    if plan.kind != BuildingKind::Shop || !seen.insert(plan.id) {
                        continue;
                    }
                    let Some(floor) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0))
                    else {
                        continue;
                    };
                    let Some(fitted) = fit(&world, &plan, floor, &kit) else {
                        continue;
                    };
                    let live_goods = world.shop_goods_at(plan.id);
                    assert_eq!(
                        fitted.goods, live_goods,
                        "retail_sales::fit goods must always match world.shop_goods_at"
                    );
                    checked_shops += 1;
                    if live_goods == ShopGoods::Books {
                        for slot in &fitted.slots {
                            if !fitted.islands.contains(&slot.point) {
                                let placed = placement(&fitted, slot, Vec3::ZERO)
                                    .expect("bookshop shelf placement");
                                assert_eq!(
                                    placed.path, "kits/models/retail154-sales-dry.glb",
                                    "Bookshop must spawn honey-oak BOOKS dry shelf, not FRESH produce"
                                );
                                verified_bookshop = true;
                            }
                        }
                    }
                }
            }
        }
        assert!(checked_shops > 0, "expected at least one v400 retail shop");
        assert!(
            verified_bookshop,
            "expected at least one v400 Bookshop shelf verified with retail154-sales-dry.glb"
        );
    }
}
