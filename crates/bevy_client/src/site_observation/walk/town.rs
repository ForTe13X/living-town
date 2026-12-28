//! Observation only. Exercise live fixture prompts and the normal input path
//! on a visit to a generated building, including the return to its frontage.
use super::*;

#[derive(Default)]
pub(super) struct Visit {
    start: Option<(u64, i8)>,
    observed: std::collections::BTreeSet<StoreyPosition>,
    exit: Option<(Point, Point)>,
    returned: bool,
    stay: Stay,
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

/// The observer finds the reception in the generated lobby and follows the
/// key that was actually issued. No assumption about room number or stairs.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Stay {
    #[default]
    Arrival,
    Room,
    Rest,
    Checkout,
    Done,
}

fn use_fitting(walk: &mut Walk, exp: &mut Expedition, at: StoreyPosition) -> Option<bool> {
    let world = &exp.world;
    let fx = world.active_non_grid_fixtures()?;
    let floor = fx.floor(at.level)?;
    let fitting = floor.fitting_at(at.point)?;
    let prompt = world
        .player_usable_fixture_at(at.point)
        .filter(|p| p.at == at)?;
    let picture = floor.screen_at(at.point);
    let first_show =
        picture.is_some() && !world.has_venue_ticket(world.active_protagonist_id(), fx.door);
    let role = format!("{:?}", floor.rooms[fitting.room].kind);
    let model = format!("{:?}", fitting.kind);
    let result = exp.world.start_player_fixture_action(prompt);
    walk.log("fixture",json!({"at":at,"room":role,"model":model,"action":format!("{:?}",result.kind),
        "accepted":result.accepted,"detail":result.summary,"spent":result.cost_cents,"earned":result.earned_cents, "screen":picture}));
    walk.visits += 1;
    walk.next_action = walk.elapsed
        + match (result.accepted, picture.is_some(), first_show) {
            (true, true, true) => 7.0,
            (true, true, false) => 3.5,
            _ => 1.5,
        };
    Some(result.accepted)
}

fn floor_change(
    walk: &mut Walk,
    exp: &mut Expedition,
    ascending: bool,
    here: StoreyPosition,
    stairs: Point,
) {
    if here.point != stairs {
        approach(walk, &exp.world, stairs);
    } else if begin_stair(exp, ascending) {
        walk.climbed = true;
        walk.log(
            if ascending { "ascend" } else { "descend" },
            json!({"from":here,"to":exp.world.player_level()}),
        );
        walk.next_action = walk.elapsed + 0.8;
    }
}

fn guest(walk: &mut Walk, exp: &mut Expedition, here: StoreyPosition) {
    let w = &exp.world;
    let Some(fx) = w.active_non_grid_fixtures() else {
        return;
    };
    let door = fx.door;
    let stairs = fx.stair_tile;
    let room = w.booked_town_suite(door);
    let state = walk.town.stay;
    let expected = if state == Stay::Room {
        room.map_or(0, |r| r.level)
    } else {
        0
    };
    if here.level != expected && state != Stay::Rest {
        floor_change(walk, exp, here.level < expected, here, stairs);
        return;
    }
    match state {
        Stay::Arrival | Stay::Checkout => {
            let Some(desk) = fx
                .hotel_desks()
                .min_by_key(|&p| (manhattan(here.point, p), p))
            else {
                walk.log("reception missing", json!(door));
                walk.town.stay = Stay::Done;
                return;
            };
            if here.point != desk {
                approach(walk, w, desk);
                return;
            }
            if state == Stay::Arrival && room.is_some() {
                walk.town.stay = Stay::Room;
                return;
            }
            let accepted = use_fitting(walk, exp, here) == Some(true);
            if state == Stay::Arrival
                && accepted
                && let Some(r) = exp.world.booked_town_suite(door)
            {
                walk.log(
                    "key",
                    json!({"room":r.number,"floor":r.level,"suite":r.entrance(),"beds":r.beds}),
                );
                walk.town.stay = Stay::Room;
            } else {
                walk.log(
                    "register",
                    json!({"accepted":accepted,"holding_key":exp.world.hotel_stay(door).is_some()}),
                );
                walk.town.stay = Stay::Done;
            }
        }
        Stay::Room => {
            let Some(room) = room else {
                walk.log("lost key", json!(door));
                walk.town.stay = Stay::Done;
                return;
            };
            if here.point != room.bedside {
                approach(walk, w, room.bedside);
                return;
            }
            if use_fitting(walk, exp, here) == Some(true) && exp.world.player_resting_on(here) {
                walk.town.stay = Stay::Rest;
                walk.next_action = walk.elapsed + 5.;
            } else {
                walk.town.stay = Stay::Checkout;
            }
        }
        Stay::Rest => {
            let stood = exp.world.leave_bed();
            walk.log("rise", json!({"at":here,"accepted":stood}));
            walk.town.stay = Stay::Checkout;
            walk.next_action = walk.elapsed + 1.0;
        }
        Stay::Done => {}
    }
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
    let visiting_hotel = fx.role == worldgen::NonGridBuildingRole::HotelLodging && start == 0;
    if visiting_hotel && walk.town.stay != Stay::Done {
        guest(walk, exp, here);
        return true;
    }
    let phase = walk.elapsed / walk.duration.max(1.);
    let returning = visiting_hotel || phase >= 0.64;
    let ascend = level == start
        && level == 0
        && !walk.climbed
        && fx.storey_count > 1
        && phase >= 0.22
        && !returning;
    if ascend || (returning && level > 0) {
        floor_change(walk, exp, ascend, here, fx.stair_tile);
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
    if floor.fitting_at(p).is_some() && walk.town.observed.insert(here) {
        let _ = use_fitting(walk, exp, here);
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
        (
            floor.auditorium.is_some() && floor.screen_at(f.point).is_none(),
            seen_room,
            manhattan(p, f.point),
            f.point,
        )
    });
    for target in targets {
        if approach(walk, world, target.point) {
            return true;
        }
    }
    walk.next_action = walk.elapsed + 0.5;
    true
}
