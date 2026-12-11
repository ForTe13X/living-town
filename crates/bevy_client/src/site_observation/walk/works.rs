use super::*;
use sandbox_world::WorldSource;

/// Film an actual employer entrance or accompany a saved, moving consignment.
/// Both walks start from normal player checkpoints and use ordinary door input.
pub(super) fn visit(walk: &mut Walk, exp: &mut Expedition) -> bool {
    if exp.world.player_level() != 0 {
        return false;
    }
    let here = exp.world.player();
    if let Some(cart) = exp
        .world
        .works_freight_carts()
        .into_iter()
        .filter(|c| {
            (here.x as f32 - c.position[0]).abs() + (here.y as f32 - c.position[1]).abs() <= 5.0
        })
        .min_by_key(|c| (c.departed, c.origin))
    {
        let xy = Point::new(
            cart.position[0].round() as i32,
            cart.position[1].round() as i32,
        );
        exp.zoom = 0.64;
        if walk.visited.last() != Some(&xy) {
            walk.log("mill delivery",json!({"origin":cart.origin,"customer":cart.receiver,"departed":cart.departed,"porter":cart.porter_name,"porter_id":cart.porter_id,"boards":cart.quantity,"tile":xy}));
            walk.visited.push(xy);
        }
        // Keep the observer beside the lane. Following the cart by its shortest
        // approach places the observer directly on the porter's pushing stance.
        let [dx, dy] = cart.direction;
        let grip = Point::new(xy.x - dx, xy.y - dy);
        let mut sides = [-2, 2].map(|side| Point::new(xy.x - side * dy, xy.y + side * dx));
        sides.sort_by_key(|p| (manhattan(here, *p), p.x + p.y));
        for side in sides {
            if exp.world.worldgen().building_id_at(side).is_none()
                && exp.world.is_walkable(side)
                && let Some(path) = route_crossings(here, side, false, |from, to| {
                    to != xy && to != grip && exp.world.can_step_between(from, to)
                })
            {
                walk.route = path;
                break;
            }
        }
        walk.next_action = walk.elapsed + 0.16;
        return true;
    }
    let WorldSource::Region(region) = exp.world.worldgen() else {
        return false;
    };
    let address = if let Some(id) = walk.works_door {
        region.works_tenant_at(id)
    } else {
        let start = walk.start.unwrap_or(here);
        region
            .works_districts()
            .iter()
            .flat_map(|d| &d.tenants)
            .filter_map(|a| {
                let i = a.public_route.iter().position(|p| *p == start)?;
                let left = a.public_route.len() - i;
                (i == 0 || left <= 16).then_some((left, a))
            })
            .min_by_key(|(left, a)| (*left, a.tenant.door))
            .map(|(_, a)| a)
    };
    let Some(address) = address else { return false };
    let t = address.tenant;
    walk.works_door = Some(t.door);
    let inside = exp
        .world
        .active_building_plan()
        .is_some_and(|b| b.id == t.door);
    exp.zoom = if inside { 0.57 } else { 0.85 };
    if inside && t.fitted_office {
        super::office::visit(walk, exp, t);
        return true;
    }
    if !inside {
        if let Some(i) = address.public_route.iter().position(|p| *p == here) {
            walk.route = address.public_route.iter().skip(i + 1).copied().collect();
        }
    } else if walk.visits == 0 {
        walk.log(
            "enter workplace",
            json!({"employer":t.kind.label(),"door":t.door,"staff":exp.world.inhabitants()}),
        );
        let next = t.point(0, (t.depth / 2).min(6));
        if let Some(path) = route(&exp.world, next, false) {
            walk.route = path;
            walk.visits += 1;
        }
    } else if walk.visits == 1 {
        let shelf = exp
            .world
            .active_stock()
            .into_iter()
            .filter(|b| !b.stacks.is_empty())
            .min_by_key(|b| (manhattan(here, b.at.point), b.at));
        if let Some(bin) = shelf {
            if manhattan(here, bin.at.point) == 1 {
                let item = bin.stacks[0].item;
                if exp.world.take_item(bin.at, item) {
                    walk.log(
                        "inspect workplace stock",
                        json!({"employer":t.kind.label(),"item":item,"fixture":bin.at}),
                    );
                    walk.held = Some((bin.at, item));
                    walk.visits += 1;
                }
            } else if let Some(path) = route(&exp.world, bin.at.point, true) {
                walk.route = path;
            }
        }
    }
    walk.next_action = walk.elapsed + 0.25;
    true
}
