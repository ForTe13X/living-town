//! Match a successful transfer to the fixture and the unit that changed hands.
//! Resolve stock once. Individual fittings supply their local supports.
use super::*;
use inhabited::stock::{self, FittedTop};
use sandbox_world::stock::{ItemKind, StockContainer};

/// The selected unit belongs to the old layout on pickup and the new
/// one on return. An unchanged count cannot supply a grip.
fn occupied<'a>(
    before: &'a StockContainer,
    after: &'a StockContainer,
    item: ItemKind,
) -> Option<&'a StockContainer> {
    if before.at != after.at || before.wall_mounted || after.wall_mounted {
        return None;
    }
    let count = |bin: &StockContainer| {
        bin.stacks
            .iter()
            .filter(|s| s.item == item)
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
    };
    match count(before).cmp(&count(after)) {
        std::cmp::Ordering::Greater => Some(before),
        std::cmp::Ordering::Less => Some(after),
        std::cmp::Ordering::Equal => None,
    }
}

fn fitted(world: &Sandbox, bin: &StockContainer) -> Option<FittedTop> {
    let plan = world.active_building_plan()?;
    dressing::home_worktop(world, bin)
        .or_else(|| dressing::bedroom::storage_top(world, bin))
        .or_else(|| compound_grocery::stock_top(&compound_grocery::fit(world, plan)?, bin))
        .or_else(|| tract_trade::reachable_top(world, bin))
}

/// Return the target in metres relative to the player's standing cell.
pub(crate) fn shelf_grip(world: &Sandbox, before: &StockContainer, item: ItemKind) -> Option<Vec3> {
    let after = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == before.at)?;
    let source = occupied(before, &after, item)?;
    let local = preserves_market::grip(world, source, item)
        .or_else(|| stock::fitted_grip(fitted(world, source)?, &source.stacks, item))
        .or_else(|| pottery::shelf_grip(world, before, &after, item));
    if let Some(point) = local {
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(source.facing));
        return Some(ground_rel(source.at.point, world.player()) + turn * point);
    }
    outdoor_worktop::grip(world, source, item)
}
