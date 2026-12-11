use super::{ItemKind, ItemStack, draw};
use worldgen::{PropSlot, regional::PotteryShop};

/// Initial finite contents and unit limit of a fitted grade sales fixture in a v64 pottery shop.
/// The stable stack order also identifies the shelf positions that should empty on withdrawal.
pub fn pottery_display_recipe(
    seed: u64,
    shop: &PotteryShop,
    slot: PropSlot,
) -> Option<(u16, Vec<ItemStack>)> {
    use ItemKind::{CeramicPlate, EarthenwareJug, GlazedBowl, ReferenceBook};
    if !shop.fitted_sales_displays {
        return None;
    }
    let roll = draw(
        seed ^ 0x706f_7464_6973,
        &[shop.building.x, shop.building.y, slot.point.x, slot.point.y],
    );
    let extra = (roll % 3) as u16;
    let pair = |item, quantity| ItemStack { item, quantity };
    let (limit, mut items) = if let Some(index) = shop
        .entrance_tables
        .iter()
        .flatten()
        .position(|&s| s == slot)
    {
        // A pair of tables introduces the demonstration wares and reference books.
        let items = match index {
            0 => vec![pair(GlazedBowl, 2), pair(EarthenwareJug, 1)],
            1 => vec![pair(CeramicPlate, 1 + extra)],
            2 => vec![pair(ReferenceBook, 2 + extra)],
            _ if roll & 1 != 0 => vec![pair(GlazedBowl, 1)],
            _ => Vec::new(),
        };
        (4, items)
    } else if let Some(index) = shop.retail_island.iter().position(|&s| s == slot) {
        let items = match index {
            0 => vec![pair(GlazedBowl, 2 + extra), pair(CeramicPlate, 2)],
            1 => vec![pair(ReferenceBook, 1), pair(EarthenwareJug, 2 + extra)],
            2 if roll & 1 != 0 => vec![pair(CeramicPlate, 1)],
            _ => Vec::new(),
        };
        (6, items)
    } else {
        let index = shop
            .wares
            .iter()
            .filter(|s| !shop.retail_island.contains(s))
            .position(|&s| s == slot)?;
        let items = match index {
            0 => Vec::new(), // Kept clear for the potter's finished work.
            1 => vec![pair(ReferenceBook, 3), pair(GlazedBowl, 4 + extra)],
            2 => vec![pair(CeramicPlate, 5), pair(EarthenwareJug, 2 + extra)],
            3 => vec![
                pair(ReferenceBook, 1),
                pair(GlazedBowl, 2),
                pair(EarthenwareJug, 4 + extra),
            ],
            4 => vec![pair(ReferenceBook, 4), pair(CeramicPlate, 3 + extra)],
            _ => vec![pair(EarthenwareJug, 1 + u16::from(roll & 1 != 0))],
        };
        (12, items)
    };
    items.sort_unstable_by_key(|stack| stack.item);
    Some((limit, items))
}
