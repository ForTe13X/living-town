//! The signed public equipment cart uses ordinary stock and save accounting.
use super::{FloorStock, ItemKind, ItemStack};
use crate::WorldSource;
use worldgen::{
    Point,
    regional::{RECREATION_CENTER_REGION_GENERATOR_VERSION, RecreationFacility, RecreationTier},
    storeys::StoreyPosition,
};

pub(super) fn cart(source: &WorldSource, building: Point, level: i8) -> Option<RecreationFacility> {
    let WorldSource::Region(region) = source else {
        return None;
    };
    if level != 0 || region.version() < RECREATION_CENTER_REGION_GENERATOR_VERSION {
        return None;
    }
    region
        .civic_site_at(building)
        .filter(|site| site.id == building)?
        .recreation()
}

pub(super) fn fit_floor(source: &WorldSource, building: Point, level: i8, bins: &mut FloorStock) {
    let Some(cart) = cart(source, building, level) else {
        return;
    };
    let Some(bin) = bins.get_mut(&cart.ball_cart) else {
        return;
    };
    let quantity = match cart.tier {
        RecreationTier::Compact => 6,
        RecreationTier::Deep => 8,
    };
    bin.display_capacity = Some(quantity);
    bin.stacks = vec![ItemStack {
        item: ItemKind::Basketball,
        quantity,
    }];
}

pub(super) fn cart_at(
    source: &WorldSource,
    building: Point,
    at: StoreyPosition,
) -> Option<RecreationFacility> {
    cart(source, building, at.level).filter(|cart| cart.ball_cart == at.point)
}

pub(super) fn accepts(
    source: &WorldSource,
    building: Point,
    at: StoreyPosition,
    item: ItemKind,
) -> bool {
    item == ItemKind::Basketball || cart_at(source, building, at).is_none()
}

#[cfg(test)]
mod tests;
