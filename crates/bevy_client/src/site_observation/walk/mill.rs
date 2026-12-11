use super::*;

#[derive(Clone, Copy)]
pub(super) enum Stage {
    FirstFlight,
    Overlook,
    SecondFlight,
    Landing,
    Descend,
    Return,
    Finished,
}

/// Follow the two connected flights from the current player's position. Every step
/// and stair sound goes through the normal game input and movement systems.
pub(super) fn visit(walk: &mut Walk, exp: &mut Expedition) -> bool {
    let Some(gallery) = exp
        .world
        .active_mill_gallery_site()
        .and_then(|s| s.mill_gallery())
    else {
        return false;
    };
    let [first, second] = gallery.stairs();
    let here = exp.world.player();
    let level = exp.world.player_level();
    let stage = match walk.mill_stage {
        Some(s) => s,
        None if level == 0 && here == first.lower.point => Stage::FirstFlight,
        None if level == 1 => Stage::Overlook,
        None if level == 2 => Stage::Landing,
        None => return false,
    };
    walk.mill_stage = Some(stage);
    let aim = match stage {
        Stage::FirstFlight => first.lower.point,
        Stage::Overlook | Stage::Return => gallery.overlook().point,
        Stage::SecondFlight => second.lower.point,
        Stage::Landing => exp
            .world
            .active_interior()
            .and_then(|p| p.floor(2))
            .into_iter()
            .flat_map(|f| &f.cells)
            .filter(|c| c.kind.walkable())
            .map(|c| c.point)
            .max_by_key(|p| (manhattan(*p, second.upper.point), *p))
            .unwrap_or(second.upper.point),
        Stage::Descend => second.upper.point,
        Stage::Finished => return true,
    };
    if here != aim {
        if let Some(path) = route(&exp.world, aim, false) {
            walk.route = path;
        }
        walk.next_action = walk.elapsed + 0.15;
        return true;
    }
    let (next, action) = match stage {
        Stage::FirstFlight => (Stage::Overlook, Some(true)),
        Stage::Overlook => (Stage::SecondFlight, None),
        Stage::SecondFlight => (Stage::Landing, Some(true)),
        Stage::Landing => (Stage::Descend, None),
        Stage::Descend => (Stage::Return, Some(false)),
        Stage::Return => (Stage::Finished, None),
        Stage::Finished => return true,
    };
    if let Some(up) = action
        && !begin_stair(exp, up)
    {
        return true;
    }
    walk.log("mill-visit",json!({"from":here,"from_level":level,"level":exp.world.player_level(),"surface":exp.world.mill_step_surface(),"inside_fraction":exp.world.mill_inside_fraction(),"used_stair":action}));
    walk.mill_stage = Some(next);
    walk.next_action = walk.elapsed + if action.is_some() { 1.3 } else { 1.0 };
    true
}
