use super::{FloorStock, ItemKind, ItemStack, StockContainer, draw};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::activity::{ActivityKind, ActivityRole, activity_groups, kitchen_cupboards},
    storeys::{FloorPlan, StoreyPosition},
};

fn provisions(seed: u64, house: Point, entrance: StoreyPosition, seats: usize) -> Vec<ItemStack> {
    let mix = draw(
        seed,
        &[
            0x5041_4e54,
            house.x,
            house.y,
            entrance.point.x,
            entrance.point.y,
            i32::from(entrance.level),
        ],
    );
    let primary =
        [ItemKind::Bread, ItemKind::Beans, ItemKind::Preserves][((mix >> 8) % 3) as usize];
    // The dining flat had one can among two cupboard objects and tea on a second
    // support. Nearby homes ranged from a single staple to several stocked shelves.
    let amounts = match mix % 8 {
        0 | 1 => [1, 0, 0],
        2..=4 => [2 + seats.clamp(2, 4) as u16 / 2, 2, 1],
        _ => [2, 1, 0],
    };
    let foods = [
        primary,
        ItemKind::Tea,
        if primary == ItemKind::Beans {
            ItemKind::Preserves
        } else {
            ItemKind::Beans
        },
    ];
    foods
        .into_iter()
        .zip(amounts)
        .filter_map(|(item, quantity)| (quantity > 0).then_some(ItemStack { item, quantity }))
        .collect()
}

pub(super) fn fit(seed: u64, b: &BuildingPlan, floor: &FloorPlan, stock: &mut FloorStock) {
    for pantry in kitchen_cupboards(b, floor.level) {
        let Some(unit) = b.dwellings.iter().find(|u| u.entrance == pantry.entrance) else {
            continue;
        };
        let Some(dining) = activity_groups(b, floor.level)
            .find(|g| g.entrance == pantry.entrance && g.kind == ActivityKind::Dining)
        else {
            continue;
        };
        let seats = dining
            .fixtures
            .iter()
            .filter(|f| f.role == ActivityRole::DiningChair)
            .count();
        // Dishes already fitted to the prep counter retain their quantities.
        for bin in stock.values_mut().filter(|c| {
            c.room == RoomKind::Kitchen
                && c.role == PropRole::Counter
                && c.stacks.iter().any(|s| s.item == ItemKind::StonewareMug)
                && c.at.point != pantry.point
                && unit.cells.binary_search(&c.at.point).is_ok()
        }) {
            bin.stacks.retain(|s| !s.item.is_food());
        }
        stock.insert(
            pantry.point,
            StockContainer {
                at: StoreyPosition {
                    point: pantry.point,
                    level: floor.level,
                },
                room: RoomKind::Kitchen,
                role: PropRole::Shelf,
                facing: pantry.facing,
                stacks: provisions(seed, b.id, pantry.entrance, seats),
                wall_mounted: false,
                display_capacity: None,
                weight_limit: Some(50),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pantry_variety_includes_single_servings_and_larger_households() {
        let house = Point::new(18, -10);
        let entrance = StoreyPosition {
            point: Point::new(21, -9),
            level: 1,
        };
        let mut distinct = std::collections::BTreeSet::new();
        let mut staples = std::collections::BTreeSet::new();
        for seed in 0..128 {
            let small = provisions(seed, house, entrance, 2);
            let family = provisions(seed, house, entrance, 4);
            assert_eq!(small, provisions(seed, house, entrance, 2));
            let total = |v: &[ItemStack]| v.iter().map(|s| s.quantity).sum::<u16>();
            assert!(small.iter().all(|s| s.item.is_food() && s.quantity > 0));
            distinct.insert((total(&small), total(&family)));
            staples.insert(small[0].item);
        }
        assert_eq!(distinct, [(1, 1), (3, 3), (6, 7)].into());
        assert_eq!(
            staples,
            [ItemKind::Bread, ItemKind::Beans, ItemKind::Preserves].into()
        );
    }
}
