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
