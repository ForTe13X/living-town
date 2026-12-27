//! Observation only. Exercise live fixture prompts and the normal input path
//! on a visit to a generated building, including the return to its frontage.
use super::*;

#[derive(Default)]
pub(super) struct Visit {
    start: Option<(u64, i8)>,
    observed: std::collections::BTreeSet<StoreyPosition>,
    exit: Option<(Point, Point)>,
    returned: bool,
}

// Report the committed step. A queued input can be refused or interrupted.
pub(super) fn observe_step(walk: &mut Walk) {
    if let Some((door, approach)) = walk.town.exit
        && let [.., from, to] = walk.trail.as_slice()
        && *from
            == (StoreyPosition {
                point: door,
                level: 0,
            })
        && *to
            == (StoreyPosition {
                point: approach,
                level: 0,
            })
    {
        walk.log("exit", json!({"door":door,"approach":approach}));
        walk.town.exit = None;
        walk.town.returned = true;
    }
}

fn approach(walk: &mut Walk, world: &Sandbox, goal: Point) -> bool {
    let Some(route) = world.local_actor_path(world.active_protagonist_id(), goal) else {
        return false;
    };
    if route.is_empty() {
        return false;
    }
    walk.route = route.into_iter().collect();
    true
}

pub(super) fn visit(walk: &mut Walk, exp: &mut Expedition) -> bool {
    if walk.town.returned {
        return true;
    }
    let world = &exp.world;
    let Some(fx) = world.active_non_grid_fixtures() else {
        return false;
    };
    if exp.stair_motion.is_some() {
        return true;
    }
    let level = world.player_level();
    let p = world.player();
    let here = StoreyPosition { point: p, level };
    if walk.town.start.is_none() {
        walk.town.start = Some((fx.building_id, level));
        walk.log(
            "enter",
            json!({"building":fx.building_id,"role":format!("{:?}",fx.role),
            "door":fx.door,"approach":fx.approach,"level":level,"storeys":fx.storey_count}),
        );
    }
    let (_, start) = walk.town.start.unwrap();
    let phase = walk.elapsed / walk.duration.max(1.);
    let returning = phase >= 0.64;
    let ascend = level == start
        && level == 0
        && !walk.climbed
        && fx.storey_count > 1
        && phase >= 0.22
        && !returning;
    if ascend || (returning && level > 0) {
        if p != fx.stair_tile {
            approach(walk, world, fx.stair_tile);
        } else if begin_stair(exp, ascend) {
            walk.climbed = true;
            walk.log(
                if ascend { "ascend" } else { "descend" },
                json!({"from":here,"to":exp.world.player_level()}),
            );
            walk.next_action = walk.elapsed + 0.8;
        }
        return true;
    }
    if level == 0 && returning {
        if p == fx.door {
            if world.can_step_between(p, fx.approach) {
                walk.route.push_back(fx.approach);
                walk.town.exit = Some((p, fx.approach));
            }
        } else {
            approach(walk, world, fx.door);
        }
        return true;
    }
    let Some(floor) = fx.floor(level) else {
        return true;
    };
    if let Some(fitting) = floor.fitting_at(p)
        && walk.town.observed.insert(here)
        && let Some(prompt) = world
            .player_usable_fixture_at(p)
            .filter(|prompt| prompt.at == here)
    {
        let role = format!("{:?}", floor.rooms[fitting.room].kind);
        let model = format!("{:?}", fitting.kind);
        let result = exp.world.start_player_fixture_action(prompt);
        walk.log("fixture",json!({"at":here,"room":role,"model":model,"action":format!("{:?}",result.kind),
            "accepted":result.accepted,"detail":result.summary,"spent":result.cost_cents,"earned":result.earned_cents}));
        walk.visits += 1;
        walk.next_action = walk.elapsed + 1.5;
        return true;
    }
    let mut targets = floor
        .fixtures
        .iter()
        .filter(|f| {
            !walk.town.observed.contains(&StoreyPosition {
                point: f.point,
                level,
            })
        })
        .collect::<Vec<_>>();
    targets.sort_by_key(|f| {
        let seen_room = walk.town.observed.iter().any(|at| {
            at.level == level
                && floor
                    .fitting_at(at.point)
                    .is_some_and(|old| old.room == f.room)
        });
        (seen_room, manhattan(p, f.point), f.point)
    });
    for target in targets {
        if approach(walk, world, target.point) {
            return true;
        }
    }
    walk.next_action = walk.elapsed + 0.5;
    true
}
