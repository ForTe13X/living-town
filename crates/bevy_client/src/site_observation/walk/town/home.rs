//! Observe a sequence of player interactions at home. Only the requested
//! controls differ. Every stop uses the same walking, arrival and use path.
use super::*;
use crate::town_visit::{self, HomeVisit, RestStop, WashStop};
use sandbox_world::routines::{FloorSpan, MealTask};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
enum Stop {
    Meal(usize, StoreyPosition),
    Wash(WashStop),
    Rest(RestStop),
    Spread(FloorSpan),
    Shelf(RestStop, StoreyPosition, Option<ItemKind>),
    Return(StoreyPosition),
}

#[derive(Clone, Copy)]
enum Activity {
    Meal(MealTask),
    Wash(WashStop),
    Rest(RestStop),
    Spread(FloorSpan),
}

#[derive(Default)]
pub(super) struct Route {
    stops: VecDeque<Stop>,
    running: Option<Activity>,
    tray: bool,
    redirected: bool,
    bedding: town_visit::bedroll::Alternatives,
}

impl Visit {
    pub(in crate::site_observation::walk) fn start_home(
        &mut self,
        world: &Sandbox,
        visit: HomeVisit,
    ) {
        let actor = world.active_protagonist_id();
        let mut route = Route::default();
        match visit {
            HomeVisit::Household => {}
            HomeVisit::Breakfast | HomeVisit::Tray => {
                route.tray = visit == HomeVisit::Tray;
                if let Some(stations) =
                    town_visit::breakfast::meal_stations(world, actor, route.tray)
                {
                    route.stops.extend(
                        stations
                            .into_iter()
                            .enumerate()
                            .map(|(i, at)| Stop::Meal(i, at)),
                    );
                }
            }
            HomeVisit::Bed | HomeVisit::Wardrobe => {
                if let Some(stop) = RestStop::find(world, actor) {
                    if visit == HomeVisit::Wardrobe
                        && let Some(side) = stop.wardrobe(world, actor)
                    {
                        route.stops.push_back(Stop::Shelf(stop, side, None));
                    }
                    route.stops.push_back(Stop::Rest(stop));
                    route
                        .stops
                        .push_back(Stop::Return(world.agent_position(actor)));
                }
            }
            HomeVisit::Bedroll(level) => {
                route.bedding = town_visit::bedroll::Alternatives::new(level);
                if let Some(span) = town_visit::bedroll::find(world, actor, level) {
                    route.stops.push_back(Stop::Spread(span));
                    route
                        .stops
                        .push_back(Stop::Return(world.agent_position(actor)));
                }
            }
            HomeVisit::Wash(kind) => {
                if let Some(stations) = kind.stops(world, actor) {
                    route.stops.extend(stations.into_iter().map(Stop::Wash));
                    route
                        .stops
                        .push_back(Stop::Return(world.agent_position(actor)));
                }
            }
        }
        self.home = Some(route);
    }
}

fn meal_status(world: &Sandbox, task: sandbox_world::routines::MealTask) -> Value {
    let id = world.active_protagonist_id();
    let home = world
        .household_of(id)
        .expect("breakfast belongs to a resident")
        .home;
    let input = task.ingredient();
    json!({"resident":id.0, "task":task, "home":home,
        "pantry":world.economy().spoilage.site_qty(home.point,input),
        "carried":world.agent_bag_item_count(id,input),
        "plate":world.agent_bag_item_count(id,ItemKind::PreparedBreakfast),
        "hunger":world.agent_needs(id).hunger})
}

impl Activity {
    fn report(self, walk: &mut Walk, world: &Sandbox, finished: bool) {
        match self {
            Self::Meal(task) => walk.log(
                if finished {
                    "meal_result"
                } else {
                    "meal_request"
                },
                meal_status(world, task),
            ),
            Self::Spread(span) => {
                let id = world.active_protagonist_id();
                let needs = world.agent_needs(id);
                walk.log(
                    if finished {
                        "bedroll_result"
                    } else {
                        "bedroll_request"
                    },
                    json!({"resident":id.0,"span":span,"position":world.agent_position(id),
                    "fatigue":needs.fatigue,"stress":needs.stress,
                    "sleep_debt":world.agents.drives_of(id).sleep_debt,
                    "occupied":world.agent_bedroll(id)}),
                );
            }
            Self::Rest(stop) => {
                let id = world.active_protagonist_id();
                let needs = world.agent_needs(id);
                walk.log(
                    if finished {
                        "bed_result"
                    } else {
                        "bed_request"
                    },
                    json!({"resident":id.0,"at":stop.at,"standing":stop.standing,
                     "position":world.agent_position(id), "fatigue":needs.fatigue,
                     "stress":needs.stress,"sleep_debt":world.agents.drives_of(id).sleep_debt,
                     "occupied":world.bed_occupied(stop.at)}),
                );
            }
            Self::Wash(stop) => {
                let id = world.active_protagonist_id();
                walk.log(if finished { "wash_result" } else { "wash_request" },
                    json!({"resident":id.0,"action":stop.action,"model":format!("{:?}", stop.fitting),
                    "site":stop.site,"position":world.agent_position(id),
                    "paper_and_soap":world.venue_toiletry_units(stop.site),
                    "water":world.building_has_water(stop.site),
                    "at":stop.at,"standing":stop.standing,"bladder":world.agents.drives_of(id).bladder,
                    "hygiene":world.agent_needs(id).hygiene,
                    "soil":world.agents.apparel_of(id).soil_01,
                    "wash_count":world.agent_routine(id).map_or(0, |r| r.laundry_washes_completed)}));
            }
        }
    }
}

pub(super) fn serve(walk: &mut Walk, exp: &mut Expedition, at: StoreyPosition) {
    let world = &mut exp.world;
    let home = walk.town.home.as_mut().expect("household route");
    let id = world.active_protagonist_id();
    if let Some(task) = home.running {
        if world.agent_fixture_use(id).is_some() || world.agent_bedroll(id).is_some() {
            walk.next_action = walk.elapsed + 0.1;
            return;
        }
        home.running = None;
        task.report(walk, world, true);
        walk.next_action = walk.elapsed + 0.55;
        return;
    }
    let Some(&stop) = home.stops.front() else {
        walk.town.returned = true;
        return;
    };
    let next = match stop {
        Stop::Meal(_, p) | Stop::Shelf(_, p, _) | Stop::Return(p) => p,
        Stop::Wash(s) => s.standing,
        Stop::Rest(s) => s.standing,
        Stop::Spread(s) => s.anchor,
    };
    if at != next {
        use sandbox_world::FloorLeg;
        let tick = world.inhabitant_tick();
        let delay = walk.town.delay;
        if delay.is_some_and(|d| d.checked == tick) {
            return;
        }
        let leg = world.floor_leg(at, next);
        let advancing = match leg {
            Some(FloorLeg::Walk(goal)) => approach(walk, world, goal),
            Some(FloorLeg::Stairs { landing, ascending }) => {
                floor_change(walk, exp, ascending, at, landing)
            }
            None => false,
        };
        if !advancing {
            // An aide, visitor or claimed fixture may be holding the only
            // approach. Follow the same bounded patience as an NPC procedure.
            let since = delay.map_or(tick, |d| d.since);
            let waited = tick.saturating_sub(since);
            let limit = sandbox_world::routines::procedures::DEFAULT_MAX_WAIT_TICKS;
            if leg.is_some() && waited < u64::from(limit) {
                walk.town.delay = Some(Delay {
                    since,
                    checked: tick,
                });
                if delay.is_none() {
                    walk.log("home_wait", json!({"from":at,"to":next,"tick":tick}));
                }
            } else {
                walk.log(
                    "home_blocked",
                    json!({"from":at,"to":next,"waited_ticks":waited}),
                );
                walk.town.returned = true;
            }
        }
        return;
    }
    let tray = home.tray;
    let task = match stop {
        Stop::Meal(course, _) => if tray {
            town_visit::breakfast::select_meal(world, course, true)
        } else {
            town_visit::select_course(world, course)
        }
        .map(Activity::Meal),
        Stop::Spread(s) if world.player_bedroll_offer() == Some(s) => Some(Activity::Spread(s)),
        Stop::Spread(s) => {
            if let Some(other) = home.bedding.next(world, id, s) {
                home.stops[0] = Stop::Spread(other);
                walk.log(
                    "bedroll_reroute",
                    json!({"resident":id.0,"from":s,"to":other}),
                );
                return;
            }
            None
        }
        Stop::Rest(s) if s.select(world) => Some(Activity::Rest(s)),
        Stop::Rest(s) => {
            // Another resident can take the bed while we walk. Read the
            // same live offers once more, without reserving anything remotely.
            if !home.redirected
                && let Some(other) = RestStop::find(world, id)
                && other != s
            {
                home.redirected = true;
                home.stops[0] = Stop::Rest(other);
                walk.log(
                    "bed_reroute",
                    json!({"resident": id.0, "from": s.at,"to": other.at}),
                );
                return;
            }
            None
        }
        Stop::Shelf(stop, side, returning) => {
            use crate::gameplay::StockTransfer;
            let bin = world
                .stock_within_reach()
                .into_iter()
                .find(|b| b.at == stop.at);
            if let Some(bin) = bin
                && let Some(item) = returning.or_else(|| RestStop::wardrobe_item(world, &bin))
            {
                let action = if returning.is_some() {
                    StockTransfer::Return
                } else {
                    StockTransfer::Take
                };
                let before = bin
                    .stacks
                    .iter()
                    .filter(|s| s.item == item)
                    .map(|s| s.quantity)
                    .sum::<u16>();
                let used = action.apply(exp, &bin, item);
                let after = exp
                    .world
                    .stock_within_reach()
                    .into_iter()
                    .find(|b| b.at == stop.at)
                    .into_iter()
                    .flat_map(|b| b.stacks)
                    .filter(|s| s.item == item)
                    .map(|s| s.quantity)
                    .sum::<u16>();
                if used && returning.is_none() {
                    home.stops[0] = Stop::Shelf(stop, side, Some(item));
                } else {
                    home.stops.pop_front();
                }
                walk.log(if returning.is_some() { "shelf_return" } else { "shelf_take" },
                    json!({"resident":id.0, "at":stop.at, "standing":side, "item":item,
                        "accepted":used, "before":before,"after":after, "reach":exp.shelf_reach.is_some()}));
                walk.town.returned = !used;
                walk.next_action =
                    walk.elapsed + crate::explorer_figure::ShelfReach::DURATION + 0.20;
                return;
            }
            None
        }
        Stop::Wash(s) => s.select(world).then_some(Activity::Wash(s)),
        Stop::Return(_) => {
            walk.log("home_return", json!({"resident":id.0, "at":at}));
            walk.town.returned = true;
            return;
        }
    };
    let Some(task) = task else {
        let label = match stop {
            Stop::Meal(..) => "meal_unavailable",
            Stop::Wash(_) => "wash_unavailable",
            Stop::Rest(_) => "bed_unavailable",
            Stop::Spread(_) => "bedroll_unavailable",
            Stop::Shelf(..) => "shelf_unavailable",
            Stop::Return(_) => unreachable!(),
        };
        walk.log(label, json!({"at":at}));
        walk.town.returned = true;
        return;
    };
    home.stops.pop_front();
    task.report(walk, world, false);
    let accepted = if let Activity::Spread(span) = task {
        let success = crate::toggle_rest(exp) && exp.world.agent_bedroll(id) == Some(span);
        walk.log(
            "bedroll",
            json!({"accepted":success,"span":span,"detail":exp.status}),
        );
        walk.visits += usize::from(success);
        walk.next_action = walk.elapsed + 0.2;
        success
    } else {
        use_fitting(walk, exp, at) == Some(true)
    };
    if accepted {
        if matches!(task, Activity::Meal(MealTask::Eat(_)))
            && let Some((_, seat)) = exp.world.agent_fixture_binding(id)
        {
            walk.log("meal_place",json!({"resident":id.0,"at":seat.at,"standing":seat.destination(),"table":seat.support,"tray":seat.uses_lap_tray()}));
        }
        walk.town.home.as_mut().expect("household route").running = Some(task);
    } else {
        walk.town.returned = true;
    }
}
