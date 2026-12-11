//! Visit real destinations in the fitted workplace using ordinary movement and stock actions.
use super::*;
use sandbox_world::stock::ItemKind;
use worldgen::regional::{OfficeStation, WorksTenant};

pub(super) fn visit(walk: &mut Walk, exp: &mut Expedition, tenant: WorksTenant) {
    use OfficeStation::*;
    let stops = [ReceptionDesk, ClerkDesk, ArchiveFiles, Copier, Refreshments];
    let Some(&target) = stops.get(walk.visits) else {
        return;
    };
    let Some(floor) = exp.world.active_interior().and_then(|b| b.floor(0)) else {
        return;
    };
    let here = exp.world.player();
    let mut fixtures: Vec<_> = floor
        .props
        .iter()
        .filter_map(|p| {
            let FloorCellKind::Room(room) = floor.cell(p.point)? else {
                return None;
            };
            (tenant.office_station(room, p.role) == Some(target)).then_some(p.point)
        })
        .collect();
    let featured = match target {
        ArchiveFiles => Some(ItemKind::ReferenceBook),
        Refreshments => Some(ItemKind::StonewareMug),
        _ => None,
    }
    .filter(|_| {
        exp.world.generation_version() >= worldgen::regional::ROOM_DRESSING_REGION_GENERATOR_VERSION
    });
    let stocked: std::collections::BTreeSet<_> = featured
        .into_iter()
        .flat_map(|item| {
            exp.world.active_stock().into_iter().filter_map(move |bin| {
                bin.stacks
                    .iter()
                    .any(|s| s.item == item)
                    .then_some(bin.at.point)
            })
        })
        .collect();
    fixtures.sort_unstable_by_key(|p| (!stocked.contains(p), manhattan(here, *p), *p));
    if fixtures.is_empty() {
        walk.visits += 1;
        return;
    }
    for p in fixtures {
        if manhattan(here, p) == 1 {
            let at = StoreyPosition { point: p, level: 0 };
            let bin = exp
                .world
                .stock_within_reach()
                .into_iter()
                .find(|b| b.at == at);
            let item = bin.and_then(|b| {
                featured
                    .filter(|item| b.stacks.iter().any(|s| s.item == *item))
                    .or_else(|| b.stacks.first().map(|s| s.item))
            });
            if let Some(item) = item
                && exp.world.take_item(at, item)
            {
                walk.held = Some((at, item));
            }
            walk.log("office station",json!({"use":format!("{target:?}"),"at":p,"item":item,"surface":exp.world.works_step_surface(),"staff":exp.world.inhabitants()}));
            walk.visits += 1;
            walk.next_action = walk.elapsed + 1.25;
            return;
        }
        if let Some(path) = route_crossings(here, p, true, |a, b| {
            floor.cell(b).is_some_and(FloorCellKind::walkable)
                && (exp.world.can_step_between(a, b)
                    || exp.world.interaction_feature_between(a, b) == Some(Feature::Door))
        }) {
            walk.route = path;
            break;
        }
    }
    walk.next_action = walk.elapsed + 0.2;
}
