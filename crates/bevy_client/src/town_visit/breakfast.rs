//! Find a resident at home with an equipped kitchen. Starting a visit
//! changes who is controlled. All food belongs to the existing household.
use super::*;
use sandbox_world::{agents::AgentId, ai::affordances::AffordanceKind};
use worldgen::storeys::StoreyPosition;

pub(crate) fn stations(world: &Sandbox, actor: AgentId) -> Option<[StoreyPosition; 3]> {
    meal_stations(world, actor, false)
}

pub(crate) fn meal_stations(
    world: &Sandbox,
    actor: AgentId,
    tray: bool,
) -> Option<[StoreyPosition; 3]> {
    kitchen(world, actor, tray).map(|(_, route)| route)
}

fn tray_seat(world: &Sandbox, actor: AgentId, from: StoreyPosition) -> Option<StoreyPosition> {
    let household = world.household_of(actor)?;
    let ads = world.ai_affordances();
    ads.affordances_in_building(household.building)
        .filter(|a| a.uses_lap_tray() && a.at.level == from.level)
        .filter(|a| {
            world.resident_at_home(actor, a.destination())
                && ads.available(a, world.inhabitant_tick(), Some(actor))
        })
        .min_by_key(|a| (crate::manhattan(from.point, a.destination().point), a.id))
        .map(|a| a.destination())
}

fn kitchen(world: &Sandbox, actor: AgentId, tray: bool) -> Option<(bool, [StoreyPosition; 3])> {
    let home = world.household_of(actor)?;
    let here = world.agent_position(actor);
    if home.home.level != here.level {
        return None;
    }
    let (fridge, cold) = world.home_service(actor, AffordanceKind::Fridge)?;
    let (stove, hob) = world.home_service(actor, AffordanceKind::Stove)?;
    let seat = if tray {
        tray_seat(world, actor, hob)?
    } else {
        world.home_service(actor, AffordanceKind::DiningChair)?.1
    };
    // A grid kitchen has both appliances fitted to cabinet faces.
    let mounted = fridge.standing().is_some();
    (mounted == stove.standing().is_some()).then_some((mounted, [cold, hob, seat]))
}

/// Follow exactly the prompts available to a player using the control
/// selector. An empty fridge or busy hob can still interrupt a visit.
pub(crate) fn select_course(
    world: &mut Sandbox,
    course: usize,
) -> Option<sandbox_world::routines::MealTask> {
    select_meal(world, course, false)
}

pub(crate) fn select_meal(
    world: &mut Sandbox,
    course: usize,
    tray: bool,
) -> Option<sandbox_world::routines::MealTask> {
    use sandbox_world::routines::MealTask;
    super::choose_control(world, |w, prompt| {
        if tray
            && course == 2
            && !w
                .ai_affordances()
                .at_position(prompt.at)
                .any(|a| a.uses_lap_tray() && a.building == prompt.building)
        {
            return None;
        }
        let task = w.player_meal_task(prompt)?;
        matches!(
            (course, task),
            (0, MealTask::Collect(_)) | (1, MealTask::Cook(_)) | (2, MealTask::Eat(_))
        )
        .then_some(task)
    })
}

/// Execute one edge from the resident path. Opening a door is a
/// separate action. A private latch still checks this resident's access.
pub(crate) fn follow(world: &mut Sandbox, next: Point) -> bool {
    let from = world.player();
    if !world.can_step_between(from, next)
        && world.interaction_feature_between(from, next) == Some(worldgen::Feature::Door)
        && world.operate_door_for(world.active_protagonist_id(), next, true)
            != sandbox_world::ActionResult::DoorOpened
    {
        return false;
    }
    world.step(next.x - from.x, next.y - from.y)
}

pub(crate) fn enter_home(
    world: &mut Sandbox,
    level: Option<u8>,
    mounted: bool,
    tray: bool,
) -> Result<(), String> {
    let family = world
        .households()
        .iter()
        .filter(|home| level.is_none_or(|l| home.home.level == l as i8))
        .filter(|home| world.building_has_power(home.building))
        .filter_map(|home| {
            let id = home.members.first()?.agent;
            let (layout, stops) = kitchen(world, id, tray)?;
            if layout != mounted {
                return None;
            }
            let cost = crate::manhattan(world.player(), home.home.point);
            Some(((home.size(), cost, home.id), id, stops))
        })
        .min_by_key(|r| r.0);
    let Some((_, id, stops)) = family else {
        let layout = if mounted { "grid" } else { "town" };
        let floor = level.map_or(String::new(), |n| format!(" on floor {n}"));
        return Err(format!(
            "No occupied {layout} home with an available kitchen{floor}"
        ));
    };
    world
        .set_active_protagonist(id)
        .map_err(|e| format!("Cannot switch to the resident {e:?}"))?;
    let to = stops[0].point;
    for next in world
        .local_actor_path(id, to)
        .ok_or("No route to the household fridge")?
    {
        if !follow(world, next) {
            return Err("The way to the fridge is blocked".into());
        }
    }
    if select_course(world, 0).is_none() {
        return Err("No food available from this fridge".into());
    }
    eprintln!(
        "Breakfast for resident {} on floor {} at {:?}",
        id.0,
        world.player_level(),
        stops
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, build_ordinary_expedition};
    use sandbox_world::{WORLD_TICK, routines::MealTask};

    #[test]
    fn breakfast_uses_the_selected_residents_own_pantry_and_plate() {
        for (seed, visit) in [
            (42, "town-breakfast"),
            (573114, "town-breakfast-1"),
            (99173, "town-breakfast-0"),
            (42, "grid-breakfast-1"),
            (573114, "grid-breakfast-0"),
            (99173, "grid-breakfast"),
            (42, "grid-tray-0"),
            (573114, "grid-tray-1"),
            (99173, "grid-tray --classic-atlas"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --hour 7 --weather clear");
            let opts = Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let mut exp = build_ordinary_expedition(&opts).unwrap();
            let id = exp.world.active_protagonist_id();
            assert_ne!(id, AgentId(0));
            let tray = visit.starts_with("grid-tray");
            let route = meal_stations(&exp.world, id, tray).unwrap();
            let grid = visit.starts_with("grid-");
            assert_eq!(exp.world.active_non_grid_building().is_none(), grid);
            let home = exp.world.household_of(id).unwrap().building;
            let shortest: u32 = route
                .windows(2)
                .map(|pair| crate::manhattan(pair[0].point, pair[1].point))
                .sum();
            let mut steps = 0;
            for (course, at) in route.into_iter().enumerate() {
                let w = &mut exp.world;
                for next in w.local_actor_path(id, at.point).unwrap() {
                    assert!(follow(w, next), "{seed} {visit} {next:?}");
                    steps += 1;
                    w.advance_time(WORLD_TICK);
                }
                assert_eq!(w.agent_position(id), at);
                let task = select_meal(w, course, tray).expect("next course");
                let offer = w.usable_fixture_for(id).expect("selected control");
                assert_eq!(offer.building, home);
                if grid {
                    assert_ne!(offer.at, at);
                    assert!(
                        w.ai_affordances()
                            .at_position(offer.at)
                            .any(|ad| ad.standing() == Some(at) && ad.building == home)
                    );
                }
                assert!(matches!(
                    (course, task),
                    (0, MealTask::Collect(_)) | (1, MealTask::Cook(_)) | (2, MealTask::Eat(_))
                ));
                let item = task.ingredient();
                let before = w.agent_bag_item_count(id, item);
                let Some(crate::Interaction::Fixture(result)) =
                    crate::try_world_interact(&mut exp, None, None)
                else {
                    panic!(
                        "Interact did not reach {offer:?} on seed {seed}: {}",
                        exp.status
                    );
                };
                assert!(result.accepted && result.at == offer.at && result.kind == offer.kind);
                let w = &mut exp.world;
                let ticks = w.agent_fixture_use(id).unwrap().total_ticks;
                if course == 2 {
                    let seat = crate::assembly_view::body_contact(w).expect("usable chair");
                    assert!(seat.current_floor(w) && !seat.sleep);
                    if grid {
                        let claim = w
                            .agent_routine(id)
                            .and_then(|s| s.claimed_affordance)
                            .expect("dining lease");
                        let ad = w.ai_affordances().get(claim).expect("claimed chair");
                        assert_eq!(ad.uses_lap_tray(), tray);
                        let table = if tray {
                            assert_eq!(ad.support, None);
                            assert!((seat.offset.y - 0.443).abs() < 0.001);
                            at.point
                        } else {
                            ad.support.expect("support")
                        };
                        let toward = if ad.at.point == table {
                            at.point
                        } else {
                            ad.at.point
                        };
                        let yaw = ((table.x - toward.x) as f32).atan2((table.y - toward.y) as f32);
                        assert!((seat.yaw - yaw).cos() > 0.999);
                        let saved = w.to_json().expect("save meal");
                        let reload = w.restore_matching_json(&saved).expect("restore meal");
                        let still = crate::assembly_view::body_contact(&reload)
                            .expect("same chair on reload");
                        assert_eq!((seat.offset, seat.yaw), (still.offset, still.yaw));
                    }
                }
                for _ in 0..ticks {
                    w.advance_time(WORLD_TICK);
                }
                assert!(crate::assembly_view::body_contact(w).is_none());
                let after = w.agent_bag_item_count(id, item);
                assert_eq!(
                    i32::from(after) - i32::from(before),
                    if course == 0 { 1 } else { -1 }
                );
            }
            eprintln!(
                "Resident {} cooked and ate at home in {steps} steps on seed {seed}",
                id.0
            );
            assert!(steps >= shortest);
            assert_eq!(steps == 0, shortest == 0);
        }
    }
}
