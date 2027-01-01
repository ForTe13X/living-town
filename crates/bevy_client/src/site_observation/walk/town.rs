//! Observation only. Exercise live fixture prompts and the normal input path
//! on a visit to a generated building, including the return to its frontage.
use super::*;
#[path = "town/home.rs"]
mod home;

// Reset only on committed movement. A queued step can be refused.
#[derive(Clone, Copy)]
struct Delay {
    since: u64,
    checked: u64,
}

#[derive(Default)]
pub(super) struct Visit {
    start: Option<(u64, i8)>,
    observed: std::collections::BTreeSet<StoreyPosition>,
    exit: Option<(Point, Point)>,
    returned: bool,
    stay: Stay,
    shift: Option<sandbox_world::routines::WorkSession>,
    saw_work: bool,
    home: Option<home::Route>,
    delay: Option<Delay>,
}

impl Visit {
    pub(super) fn visiting_home(&self) -> bool {
        self.home.is_some()
    }
}

// Report the committed step. A queued input can be refused or interrupted.
pub(super) fn observe_step(walk: &mut Walk) {
    walk.town.delay = None;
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

pub(super) fn workshop_status(
    world: &Sandbox,
    job: sandbox_world::routines::WorkSession,
) -> serde_json::Value {
    let stock = &world.economy().spoilage;
    let at = job.site;
    let mut goods = std::collections::BTreeMap::new();
    if let Some(recipe) = job.role.production_line() {
        for item in recipe
            .inputs
            .iter()
            .map(|i| i.to_item_kind())
            .chain(recipe.outputs().map(|(item, _)| item))
        {
            goods.insert(format!("{item:?}"), stock.site_qty(at, item));
        }
    }
    let produced = world
        .economy()
        .production
        .factories
        .get(&at)
        .map(|f| f.total_produced);
    let live = world.work_session_at(at, job.post);
    json!({"site":at,"at":job.post,"role":format!("{:?}",job.role),
        "worker":job.worker.0,"ticks_left":live.map(|s|s.remaining_ticks),
        "workerWallet":world.agent_wallet_cents(world.economy_agent_id(job.worker)),
        "shifts":world.agent_routine(job.worker).map(|r|r.work_shifts_completed),
        "rate":job.wage_cents,
        "wallet":world.player_cents(),"made":produced,"stock":goods})
}

fn use_fitting(walk: &mut Walk, exp: &mut Expedition, at: StoreyPosition) -> Option<bool> {
    let world = &exp.world;
    let prompt = world.player_usable_fixture_at(at.point)?;
    let (picture, role, model) = if let Some(fx) = world.active_non_grid_fixtures() {
        let floor = fx.floor(at.level)?;
        let fitting = floor.fitting_at(at.point)?;
        if prompt.at != at {
            return None;
        }
        (
            floor.screen_at(at.point),
            format!("{:?}", floor.rooms[fitting.room].kind),
            format!("{:?}", fitting.kind),
        )
    } else {
        let floor = world.active_interior()?.floor(at.level)?;
        (
            None,
            format!("{:?}", floor.cell(prompt.at.point)?),
            format!("{:?}", prompt.kind),
        )
    };
    let first_show = picture.is_some()
        && !world.has_venue_ticket(world.active_protagonist_id(), prompt.building);
    let standing = at;
    let at = prompt.at;
    let Some(crate::Interaction::Fixture(result)) = crate::try_world_interact(exp, None, None)
    else {
        walk.log(
            "interaction_preempted",
            json!({"at":at,"prompt":format!("{:?}",prompt.kind),"detail":exp.status}),
        );
        walk.next_action = walk.elapsed + 0.7;
        return Some(false);
    };
    if result.at != at || result.kind != prompt.kind {
        walk.log(
            "interaction_redirected",
            json!({"at":at,"prompt":format!("{:?}",prompt.kind),"result":result}),
        );
        return Some(false);
    }
    walk.log("fixture",json!({"at":at,"standing":standing,"room":role,"model":model,"action":format!("{:?}",result.kind),
        "accepted":result.accepted,"detail":result.summary,"spent":result.cost_cents,"earned":result.earned_cents, "screen":picture}));
    if result.accepted
        && let Some(job) = exp.world.work_session_at(prompt.building, at)
    {
        walk.town.shift = Some(job);
        walk.town.saw_work = true;
        walk.log("clock_in", workshop_status(&exp.world, job));
    }
    walk.visits += 1;
    let session = exp
        .world
        .agent_fixture_use(exp.world.active_protagonist_id())
        .filter(|use_| use_.at == at);
    walk.next_action = walk.elapsed
        + match (result.accepted, picture.is_some(), first_show) {
            (true, true, true) => 7.0,
            (true, true, false) => 3.5,
            _ => session.map_or(1.5, |use_| {
                (f32::from(use_.remaining_ticks) * sandbox_world::WORLD_TICK.as_secs_f32() + 0.2)
                    .clamp(1.5, 6.0)
            }),
        };
    Some(result.accepted)
}

fn floor_change(
    walk: &mut Walk,
    exp: &mut Expedition,
    ascending: bool,
    here: StoreyPosition,
    stairs: Point,
) -> bool {
    if here.point != stairs {
        return approach(walk, &exp.world, stairs);
    }
    if begin_stair(exp, ascending) {
        walk.climbed = true;
        walk.log(
            if ascending { "ascend" } else { "descend" },
            json!({"from":here,"to":exp.world.player_level()}),
        );
        walk.next_action = walk.elapsed + 0.8;
        return true;
    }
    false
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
            let stood = crate::leave_rest(exp);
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
    let current = world.active_non_grid_fixtures();
    if current.is_none() && walk.town.home.is_none() {
        return false;
    }
    if exp.stair_motion.is_some() {
        return true;
    }
    let level = world.player_level();
    let p = world.player();
    let here = StoreyPosition { point: p, level };
    if let Some(fx) = current.as_ref()
        && walk.town.start.is_none()
    {
        walk.town.start = Some((fx.building_id, level));
        walk.log(
            "enter",
            json!({"building":fx.building_id,"role":format!("{:?}",fx.role),
            "door":fx.door,"approach":fx.approach,"level":level,"storeys":fx.storey_count}),
        );
    }
    if walk.town.home.is_some() {
        home::serve(walk, exp, here);
        return true;
    }
    let fx = current.expect("a town visit or a household route");
    if let Some(job) = walk.town.shift {
        if world.work_session_at(job.site, job.post).is_some() {
            walk.next_action = walk.elapsed + 0.15;
        } else {
            walk.log("clock_out", workshop_status(world, job));
            walk.town.shift = None;
            walk.next_action = walk.elapsed + 1.1;
        }
        return true;
    }
    let (_, start) = walk.town.start.unwrap();
    let visiting_hotel = fx.role == worldgen::NonGridBuildingRole::HotelLodging && start == 0;
    if visiting_hotel && walk.town.stay != Stay::Done {
        guest(walk, exp, here);
        return true;
    }
    let phase = walk.elapsed / walk.duration.max(1.);
    let returning = visiting_hotel || walk.town.saw_work || phase >= 0.64;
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
