use super::{
    Activity, Person,
    paths::Paths,
    plan::{Duties, Plan, Station, identity, offset},
};
use crate::{
    Sandbox,
    stock::{ItemKind, StockContainer},
};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::{InteriorUse, StockSurface, stock_surface},
    regional::ShopGoods,
    storeys::StoreyPosition,
};

#[derive(Clone, Copy)]
enum Job {
    Meal,
    PickUp(ItemKind),
    Deliver(ItemKind),
    Return(ItemKind),
    Task,
    Make(crate::stock::Process),
    Break,
    Sit(u8),
    Browse,
    Home(crate::home_activity::HomeActivityUse),
    CarryMeal(ItemKind),
}

struct Destination {
    station: Station,
    job: Job,
    distance: u32,
    first: u8,
}

fn best(
    paths: &Paths,
    plan: &Plan,
    rank: impl FnMut(&Station) -> Option<(u64, Job)>,
) -> Option<Destination> {
    best_station(paths, &plan.stations, rank)
}

fn best_station(
    paths: &Paths,
    stations: &[Station],
    mut rank: impl FnMut(&Station) -> Option<(u64, Job)>,
) -> Option<Destination> {
    stations
        .iter()
        .filter_map(|s| {
            let (distance, first) = paths.get(s.stand)?;
            let (priority, job) = rank(s)?;
            Some((
                (priority, distance, s.fixture),
                Destination {
                    station: *s,
                    job,
                    distance,
                    first,
                },
            ))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, v)| v)
}

fn wants_meal(person: &Person, id: u64) -> bool {
    person.hunger >= 30 + (id % 9) as u8
}

struct Worker {
    id: u64,
    tick: u64,
    specialty: ShopGoods,
    duty: Duties,
    hauls: bool,
}

fn household_job(
    world: &Sandbox,
    plan: &Plan,
    id: u64,
    person: &Person,
    containers: &BTreeMap<Point, StockContainer>,
    occupied: &super::OccupiedGrid,
) -> Option<Destination> {
    let through_doors = Paths::traverse(
        &plan.cells,
        plan.path_grid.as_ref(),
        person.point,
        |from, to| {
            !plan.key.visitor_here(world, to)
                && !occupied.contains(&plan.key.at(to))
                && (plan.can_cross(world, from, to)
                    || plan.closed_household_door(world, from, to).is_some())
        },
        plan.key.visitor_here(world, person.point),
    );
    let select = |k| {
        plan.home_stands
            .iter()
            .filter(|s| {
                s.session.kind == k
                    && !plan.key.visitor_here(world, s.session.position.point)
                    && !occupied.contains(&s.session.position)
                    && !world.player_home_activity().is_some_and(|a| {
                        k == worldgen::furnishing::activity::ActivityKind::Music
                            && a.fixture == s.session.fixture
                    })
                    && (k != worldgen::furnishing::activity::ActivityKind::Music
                        || !plan.home_stands.iter().any(|other| {
                            other.session.fixture == s.session.fixture
                                && occupied.contains(&other.session.position)
                        }))
            })
            .filter_map(|s| {
                let (distance, first) = through_doors.get(s.session.approach)?;
                Some((
                    (distance, s.subject),
                    Destination {
                        distance,
                        first,
                        job: Job::Home(s.session),
                        station: Station {
                            fixture: s.subject,
                            stand: s.session.approach,
                            facing: s.session.facing,
                            role: PropRole::Chair,
                            room: worldgen::RoomKind::Living,
                        },
                    },
                ))
            })
            .min_by_key(|x| x.0)
            .map(|x| x.1)
    };
    use worldgen::furnishing::activity::ActivityKind::{Dining, Music, Study};
    if person.portion.is_some() {
        return select(Dining);
    }
    if wants_meal(person, id)
        && select(Dining).is_some()
        && let Some(food) = best(&through_doors, plan, |s| {
            let item = containers
                .get(&s.fixture)?
                .stacks
                .iter()
                .find(|v| v.item.is_food() && v.quantity > 0)?
                .item;
            let pantry_first = u64::from(plan.pantry.is_some_and(|p| p.point != s.fixture));
            Some((pantry_first, Job::CarryMeal(item)))
        })
    {
        return Some(food);
    }
    // If the dining seat is occupied or unavailable when hunger is high (>= 65),
    // allow direct pantry/food-container consumption without requiring the chair.
    if person.hunger >= 65
        && let Some(direct_meal) = best(&through_doors, plan, |s| {
            let c = containers.get(&s.fixture)?;
            c.stacks
                .iter()
                .any(|v| v.item.is_food() && v.quantity > 0)
                .then_some((0, Job::Meal))
        })
    {
        return Some(direct_meal);
    }
    // Once the household provisions are exhausted, residents may still work or
    // play between ordinary tasks. Refilled stock takes priority on the next turn.
    let pantry_empty = !containers
        .values()
        .any(|c| c.stacks.iter().any(|s| s.quantity > 0 && s.item.is_food()));
    if !wants_meal(person, id) || (person.jobs.is_multiple_of(2) && pantry_empty) {
        let preferred = if (u64::from(person.jobs / 2) + id % 2).is_multiple_of(2) {
            [Study, Music]
        } else {
            [Music, Study]
        };
        if let Some(job) = preferred.into_iter().find_map(select) {
            return Some(job);
        }
    }
    None
}

fn choose(
    world: &Sandbox,
    plan: &Plan,
    worker: Worker,
    person: &Person,
    paths: &Paths,
    containers: &BTreeMap<Point, StockContainer>,
    occupied: &super::OccupiedGrid,
) -> Option<Destination> {
    let Worker {
        id,
        tick,
        specialty,
        duty,
        hauls,
    } = worker;
    let minute = world.world_clock().minute_of_day % 1440;
    let is_night_sleep = !(6 * 60..22 * 60 + 30).contains(&minute);
    if is_night_sleep
        && duty.household
        && duty.use_ != InteriorUse::Nursing
        && duty.patient_bed.is_none()
        && duty.lodging.is_none()
        && duty.vocational.is_none()
        && duty.r2_venue.is_none()
        && person.parcel.is_none()
        && person.portion.is_none()
    {
        return best(paths, plan, |s| {
            (s.room == RoomKind::Rest && s.role == PropRole::Cot).then_some((0, Job::Break))
        });
    }
    if duty.household
        && !plan.home_stands.is_empty()
        && person.parcel.is_none()
        && (wants_meal(person, id) || person.portion.is_some() || person.jobs.is_multiple_of(2))
    {
        let home = household_job(world, plan, id, person, containers, occupied);
        if home.is_some() || person.portion.is_some() {
            return home;
        }
    }
    let tract_shop = plan.key.level == 0 && world.tract_shop_kind(plan.key.building).is_some();
    if wants_meal(person, id) {
        let meal = best(paths, plan, |s| {
            if tract_shop && s.room != RoomKind::Staff {
                return None;
            }
            let c = containers.get(&s.fixture)?;
            c.stacks
                .iter()
                .any(|v| v.item.is_food() && v.quantity > 0)
                .then_some((0, Job::Meal))
        });
        if meal.is_some() {
            return meal;
        }
    }
    // The row handler releases patrons to concessions during intermission.
    if duty.row.is_some() {
        return None;
    }
    if let Some((projector, work)) = duty.projector {
        return best(paths, plan, |s| {
            (s.fixture == projector && s.stand == work && s.role == PropRole::FilmProjector)
                .then_some((0, Job::Task))
        });
    }
    if let Some((seat, _)) = duty.patron_seat {
        // Customers alternate between their place in the waiting area and the teller.
        // Spectators keep their seats until they need a reachable refreshment.
        let counter_room = match (duty.venue, duty.works) {
            (Some(worldgen::regional::CivicVenue::Bank), _) => Some(worldgen::RoomKind::Service),
            (_, Some(worldgen::regional::WorksTenantKind::Office)) => {
                Some(worldgen::RoomKind::Reception)
            }
            _ => None,
        };
        if let Some(room) = counter_room
            && person.jobs % 4 == 3
            && let Some(counter) = best(paths, plan, |s| {
                (s.room == room && s.role == PropRole::Counter).then_some((0, Job::Task))
            })
        {
            return Some(counter);
        }
        return best(paths, plan, |s| {
            (s.fixture == seat).then_some((0, Job::Break))
        });
    }
    let interval = u64::from(super::Temperament::for_id(id).break_interval());
    let taking_break = (u64::from(person.jobs) + id % interval) % interval == interval - 1;
    if taking_break && duty.household && person.parcel.is_none() && !plan.wall_shelves.is_empty() {
        let stocked = |s: &Station| {
            let shelf = containers.get(&s.fixture)?;
            let readable = shelf
                .stacks
                .iter()
                .any(|stack| stack.item.is_reading_material());
            (readable && !plan.key.visitor_here(world, s.stand)).then_some((0, Job::Browse))
        };
        if let Some(open_route) = best_station(paths, &plan.wall_shelves, stocked) {
            return Some(open_route);
        }
        let through_doors = Paths::traverse(
            &plan.cells,
            plan.path_grid.as_ref(),
            person.point,
            |from, to| {
                !plan.key.visitor_here(world, to)
                    && !occupied.contains(&plan.key.at(to))
                    && (plan.can_cross(world, from, to)
                        || plan.closed_household_door(world, from, to).is_some())
            },
            plan.key.visitor_here(world, person.point),
        );
        if let Some(route) = best_station(&through_doors, &plan.wall_shelves, stocked) {
            return Some(route);
        }
    }
    if taking_break
        && duty.household
        && person.parcel.is_none()
        && !plan.lounge_seats.is_empty()
        && let Some(seat) = best(paths, plan, |s| {
            let facing = *plan.lounge_seats.get(&s.fixture)?;
            let cushion = plan.key.at(s.fixture);
            if s.stand != offset(s.fixture, facing)
                || occupied.contains(&cushion)
                || plan.key.visitor_here(world, s.fixture)
            {
                return None;
            }
            let watching = world.station_from_cushion(cushion, facing, tick).is_some();
            Some((u64::from(!watching), Job::Sit(facing)))
        })
    {
        return Some(seat);
    }
    if hauls || person.parcel.is_some() {
        // A receiving bench or counter accepts its own supplies. A storage shelf
        // in a mixed-use building can feed several different work surfaces.

        let fits = |s: &Station| crate::stock::supply_items(duty.use_.supplies(s.room, specialty));
        let receiving = |s: &Station| {
            s.role != PropRole::FilmProjector
                && stock_surface(s.room, s.role) == Some(StockSurface::Worktop)
                && containers.get(&s.fixture).is_some_and(|c| {
                    c.has_space()
                        && (!tract_shop || (s.room == RoomKind::Retail && c.stacks.is_empty()))
                })
        };
        let reserve = |s: &Station| {
            stock_surface(s.room, s.role) == Some(StockSurface::Reserve)
                && (!tract_shop || s.room == RoomKind::Storage)
        };
        let assortment = |s: &Station| {
            world.clinical_reserve_items(StoreyPosition {
                point: s.fixture,
                level: plan.key.level,
            })
        };
        if let Some(item) = person.parcel {
            let deliver = best(paths, plan, |s| {
                (receiving(s) && fits(s).contains(&item)).then_some((0, Job::Deliver(item)))
            });
            let put_back = || {
                best(paths, plan, |s| {
                    let assigned = assortment(s);
                    (reserve(s)
                        && containers.get(&s.fixture)?.has_space()
                        && assigned.is_none_or(|list| list.contains(&item)))
                    .then_some((u64::from(assigned.is_none()), Job::Return(item)))
                })
            };
            if let Some(dest) = deliver.or_else(put_back) {
                return Some(dest);
            }
        } else {
            let wanted: BTreeSet<_> = plan
                .stations
                .iter()
                .filter(|s| paths.get(s.stand).is_some() && receiving(s))
                .flat_map(|s| fits(s).iter().copied())
                .collect();
            if !wanted.is_empty() {
                let pickup = best(paths, plan, |s| {
                    if !reserve(s) {
                        return None;
                    }
                    let assigned = assortment(s);
                    let item = containers
                        .get(&s.fixture)?
                        .stacks
                        .iter()
                        .find(|v| {
                            wanted.contains(&v.item)
                                && assigned.is_none_or(|list| list.contains(&v.item))
                        })?
                        .item;
                    Some((u64::from(assigned.is_none()), Job::PickUp(item)))
                });
                if pickup.is_some() {
                    return pickup;
                }
            }
        }
    }
    let choose_task = |resting: bool| {
        let job = if resting { Job::Break } else { Job::Task };
        best(paths, plan, |s| {
            let suitable = if resting {
                if let Some(bed) = duty.patient_bed {
                    s.fixture == bed
                } else {
                    matches!(s.role, PropRole::Chair | PropRole::Cot)
                }
            } else {
                matches!(
                    s.role,
                    PropRole::Counter
                        | PropRole::Table
                        | PropRole::Shelf
                        | PropRole::TextileMachine
                        | PropRole::WoodMachine
                        | PropRole::FoodMachine
                )
            };
            if !suitable {
                return None;
            }
            // Select a fixture, then use its closest reachable free side.
            let salt = (s.fixture.x as u32 as u64) << 32 | s.fixture.y as u32 as u64;
            let elsewhere = !resting && InteriorUse::of_fixture(s.room, s.role) != duty.use_;
            let draw = super::plan::mix(id ^ salt ^ u64::from(person.jobs));
            // In a mixed workplace take a task in the assigned department
            // whenever one is reachable. Support staff serve the full floor.
            let priority = if plan.mixed && !duty.support {
                (draw >> 1) | (u64::from(elsewhere) << 63)
            } else if elsewhere {
                draw
            } else {
                draw / 2
            };
            Some((priority, job))
        })
    };
    choose_task(taking_break).or_else(|| choose_task(!taking_break))
}

fn production_job(
    site: worldgen::IndustrialSite,
    metal: Option<&worldgen::regional::MachineShopFreight>,
    carton_reserve: Option<Point>,
    plan: &Plan,
    paths: &Paths,
    person: &Person,
    containers: &BTreeMap<Point, StockContainer>,
) -> Option<Destination> {
    use crate::stock::Process;
    let machines: Vec<_> = site.machines().collect();
    if let Some(item) = person.parcel {
        if machines
            .iter()
            .any(|m| Process::machine(m.kind).goods().0 == item)
        {
            return best(paths, plan, |s| {
                let m = machines
                    .iter()
                    .find(|m| m.anchor == s.fixture && m.operator == s.stand)?;
                let process = Process::machine(m.kind);
                (process.goods().0 == item).then_some((0, Job::Make(process)))
            });
        }
        let carton_reserve = carton_reserve.filter(|point| {
            item == ItemKind::Preserves
                && containers.get(point).is_some_and(|bin| {
                    !bin.stacks.iter().any(|stack| {
                        stack.item == ItemKind::Preserves
                            && stack.quantity >= crate::corrugated::PRESERVES_PER_CASE
                    })
                })
        });
        return best(paths, plan, |s| {
            if s.role != PropRole::Shelf {
                return None;
            }
            let bin = containers.get(&s.fixture)?;
            if !metal.map_or_else(
                || bin.has_space(),
                |link| s.fixture == link.dispatch && bin.can_hold_one(item),
            ) {
                return None;
            }
            let priority = carton_reserve.map_or_else(
                || u64::from(s.room != worldgen::RoomKind::Storage),
                |reserve| {
                    u64::from(s.fixture != reserve)
                        + u64::from(s.room != worldgen::RoomKind::Storage)
                },
            );
            Some((priority, Job::Deliver(item)))
        });
    }
    let first = machines
        .iter()
        .map(|m| Process::machine(m.kind))
        .find(|p| p.first())?;
    let input = first.goods().0;
    if let Some(link) = metal
        && !containers
            .get(&link.dispatch)?
            .can_hold_one(ItemKind::BearingSleeve)
    {
        return None;
    }
    best(paths, plan, |s| {
        (s.role == PropRole::Shelf
            && metal.is_none_or(|link| s.fixture == link.receiving)
            && containers
                .get(&s.fixture)?
                .stacks
                .iter()
                .any(|g| g.item == input))
        .then_some((0, Job::PickUp(input)))
    })
}

pub(super) struct Shift {
    pub slot: usize,
    pub tick: u64,
}

pub(super) fn step(
    world: &mut Sandbox,
    plan: &Plan,
    shift: Shift,
    duty: Duties,
    hauls: bool,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
) {
    let slot = shift.slot;
    let player_close = plan.key.level == world.player_level()
        && ((p.point.x - world.player().x).abs() + (p.point.y - world.player().y).abs())
            <= if duty.household { 6 } else { 2 };
    let can_yield = duty.household
        && !p.lounge_seated
        && p.home_activity.is_none()
        && p.portion.is_none()
        && !matches!(p.activity, Activity::Eating);
    let blocking_doorway = can_yield && plan.is_doorway_tile(p.point);
    if blocking_doorway
        && player_close
        && matches!(p.activity, Activity::Waiting | Activity::Resting)
    {
        p.hold = 0;
        if let Some((yield_pt, facing)) = plan.yield_doorway_step(world, p.point, occupied) {
            p.point = yield_pt;
            p.facing = facing;
            p.activity = Activity::Walking;
            return;
        }
    }
    if p.hold > 0 && !plan.key.visitor_here(world, p.point) {
        p.hold -= 1;
        return;
    }
    if let Some(a) = p.home_activity {
        if (a.kind == worldgen::furnishing::activity::ActivityKind::Music
            || plan.passable(world, p.point, a.approach))
            && (p.point == a.approach
                || (!plan.key.visitor_here(world, a.approach)
                    && !occupied.contains(&plan.key.at(a.approach))))
        {
            p.point = a.approach;
            p.home_activity = None;
            p.activity = Activity::Walking;
        }
        return;
    }
    if p.lounge_seated {
        // A seated resident occupies the cushion. Wait if someone is crossing the approach.
        let front = offset(p.point, p.facing);
        if plan.passable(world, p.point, front)
            && !plan.key.visitor_here(world, front)
            && !occupied.contains(&plan.key.at(front))
        {
            p.point = front;
            p.activity = Activity::Walking;
            p.lounge_seated = false;
        }
        return;
    }
    if let Some(row) = duty.row
        && super::cinema::advance(world, plan, row, shift.tick, p, occupied)
    {
        return;
    }
    if let Some(keeper) = super::warehouse::worker(plan, duty) {
        let id = identity(world.seed(), plan.key, slot);
        keeper.advance(world, plan, id, shift.tick, p, occupied);
        return;
    }
    let factory = world
        .runs_production()
        .then(|| world.industrial_site_at(plan.key.building))
        .flatten()
        .filter(|s| s.factory.is_some() && plan.key.level == 0);
    let metal = factory.and_then(|site| world.machine_shop_link(site.id));
    let carton_reserve = factory.and_then(|site| {
        world
            .corrugated_link(site.id)
            .filter(|link| link.factory == site.id)
            .map(|link| link.preserves)
    });
    let stockroom = factory
        .filter(|_| metal.is_some() || carton_reserve.is_some())
        .map(|site| site.stockroom_door);
    let closed_stockroom = |world: &Sandbox, from, to| {
        let door = stockroom?;
        let position = plan.key.at(door);
        (plan.operating_door(from, to) == Some(door)
            && !world.door_open_at(position)
            && !world.door_locked_at(position)
            && !world.stretcher_blocks_ground(to))
        .then_some(position)
    };
    let paths = if stockroom.is_some() {
        Paths::traverse(
            &plan.cells,
            plan.path_grid.as_ref(),
            p.point,
            |from, to| {
                !plan.key.visitor_here(world, to)
                    && !occupied.contains(&plan.key.at(to))
                    && (plan.can_cross(world, from, to)
                        || closed_stockroom(world, from, to).is_some())
            },
            plan.key.visitor_here(world, p.point),
        )
    } else {
        Paths::from(world, plan, p.point, occupied)
    };
    let containers = if !plan.wall_shelves.is_empty()
        || factory.is_some()
        || hauls
        || p.parcel.is_some()
        || wants_meal(p, identity(world.seed(), plan.key, slot))
    {
        world.stock_at_points(plan.key.level, &plan.stock_points)
    } else {
        BTreeMap::new()
    };
    let normal = || {
        choose(
            world,
            plan,
            Worker {
                id: identity(world.seed(), plan.key, slot),
                tick: shift.tick,
                specialty: world.retail_specialty().unwrap_or(ShopGoods::Groceries),
                duty,
                hauls,
            },
            p,
            &paths,
            &containers,
            occupied,
        )
    };
    let id = identity(world.seed(), plan.key, slot);
    // A shift ends periodically, including when supplies run out. Meal and
    // rest destinations use the same reachable station graph as other work.
    let job = if let Some(site) = factory {
        let clock = shift.tick.wrapping_add(id % 53);
        let rest = clock % 160 >= 136 && p.parcel.is_none();
        let break_job = if rest {
            best(&paths, plan, |s| {
                matches!(s.role, PropRole::Chair | PropRole::Cot).then_some((0, Job::Break))
            })
        } else {
            None
        };
        let meal = if wants_meal(p, id) && p.parcel.is_none() {
            best(&paths, plan, |s| {
                // Staff provisions are separate from the line's input and dispatch racks.
                if world.harvest_backed() && s.role == PropRole::Shelf {
                    return None;
                }
                containers
                    .get(&s.fixture)?
                    .stacks
                    .iter()
                    .any(|x| x.item.is_food())
                    .then_some((0, Job::Meal))
            })
        } else {
            None
        };
        break_job
            .or(meal)
            .or_else(|| production_job(site, metal, carton_reserve, plan, &paths, p, &containers))
    } else {
        normal()
    };
    let minute_now = world.world_clock().minute_of_day % 1440;
    let household_night = duty.household && !(6 * 60..22 * 60 + 30).contains(&minute_now);
    let Some(job) = job else {
        if duty.household && p.hunger >= 65 && p.portion.is_none() {
            p.hunger = p.hunger.saturating_sub(50);
        }
        if blocking_doorway
            && let Some((yield_pt, facing)) = plan.yield_doorway_step(world, p.point, occupied)
        {
            p.point = yield_pt;
            p.facing = facing;
            p.activity = Activity::Walking;
            return;
        }
        p.activity = if household_night {
            p.hold = p.hold.max(4);
            Activity::Resting
        } else {
            Activity::Waiting
        };
        return;
    };
    if duty.household
        && p.hunger >= 65
        && p.portion.is_none()
        && !matches!(job.job, Job::Meal | Job::CarryMeal(_))
    {
        // Pantry stock is empty or dining seat is occupied while resident chose study/music;
        // fulfill an emergency pocket snack/ration without touching conserved Stock or meals.
        p.hunger = p.hunger.saturating_sub(50);
    }
    if job.distance > 0 {
        let next = offset(p.point, job.first);
        let door = closed_stockroom(world, p.point, next).or_else(|| {
            (matches!(job.job, Job::Browse | Job::Home(_) | Job::CarryMeal(_))
                || (household_night && matches!(job.job, Job::Break)))
            .then(|| plan.closed_household_door(world, p.point, next))
            .flatten()
        });
        if let Some(door) = door {
            world.toggle_door_at(door, true);
            p.facing = job.first;
            p.activity = if household_night {
                Activity::Walking
            } else {
                Activity::Working
            };
            return;
        }
        let someone_in_bath = !plan.bath_cells.contains(&p.point)
            && plan.bath_cells.contains(&next)
            && ((plan.key.level == world.player_level()
                && plan.bath_cells.contains(&world.player()))
                || plan
                    .bath_cells
                    .iter()
                    .any(|&bc| occupied.contains(&plan.key.at(bc))));
        let bath_slot_key = ((plan.key.building.x as i64 as u64) << 32)
            ^ (plan.key.building.y as i64 as u32 as u64)
            ^ ((plan.key.level as u8 as u64) << 56);
        let bath_busy = someone_in_bath
            && !world.allows_private_enclosure_entry(id, bath_slot_key, someone_in_bath);
        if bath_busy
            || !plan.can_cross(world, p.point, next)
            || occupied.contains(&plan.key.at(next))
            || plan.key.visitor_here(world, next)
        {
            if can_yield
                && (blocking_doorway || player_close)
                && let Some((yield_pt, facing)) = plan.yield_doorway_step(world, p.point, occupied)
            {
                p.point = yield_pt;
                p.facing = facing;
                p.hold = if bath_busy { 6 } else { 3 };
                p.activity = Activity::Waiting;
                return;
            }
            p.facing = job.first;
            p.activity = Activity::Waiting;
            return;
        }
        p.point = next;
        p.facing = job.first;
        p.activity = Activity::Walking;
        return;
    }
    p.facing = job.station.facing;
    let at = plan.key.at(job.station.fixture);
    let stand = plan.key.at(p.point);
    let building = plan.key.building;
    match job.job {
        Job::Home(mut a) => {
            use worldgen::furnishing::activity::ActivityKind;
            if a.position.point != p.point
                && (occupied.contains(&plan.key.at(a.position.point))
                    || plan.key.visitor_here(world, a.position.point))
            {
                p.activity = Activity::Waiting;
                return;
            }
            a.started_tick = shift.tick;
            match a.kind {
                ActivityKind::Dining => {
                    let Some(item) = p.portion.take() else { return };
                    world.consume_held_meal(item);
                    p.meal();
                }
                ActivityKind::Music => p.activity = Activity::Resting,
                ActivityKind::Study => p.activity = Activity::Working,
            }
            p.facing = a.facing;
            p.point = a.position.point;
            p.home_activity = Some(a);
            p.hold = 4;
            p.jobs = p.jobs.saturating_add(1);
            return;
        }
        Job::CarryMeal(item)
            if p.portion.is_none() && world.withdraw_stock(building, at, stand, item) =>
        {
            p.portion = Some(item);
            p.activity = Activity::Working;
            return;
        }
        Job::Meal if world.consume_stock_food(building, at, stand).is_some() => {
            p.meal();
            return;
        }
        Job::PickUp(item) if world.withdraw_stock(building, at, stand, item) => {
            p.parcel = Some(item);
            p.activity = Activity::Working;
            p.hold = 1;
            return;
        }
        Job::Deliver(item) | Job::Return(item)
            if world.deposit_stock(building, at, stand, item) =>
        {
            p.parcel = None;
            if matches!(job.job, Job::Deliver(_)) {
                p.deliveries = p.deliveries.saturating_add(1);
                if factory.is_some() && world.machine_shop_link(building).is_none() {
                    world.dispatch_finished(building, at, stand, item, shift.tick);
                }
            }
            p.activity = Activity::Working;
        }
        Job::Make(process) if world.operate_machine(process, &mut p.parcel) => {
            p.activity = Activity::Working
        }
        Job::Task => p.activity = Activity::Working,
        Job::Break => p.activity = Activity::Resting,
        Job::Browse => p.activity = Activity::Browsing,
        Job::Sit(facing)
            if job.station.fixture == p.point
                || (!occupied.contains(&plan.key.at(job.station.fixture))
                    && !plan.key.visitor_here(world, job.station.fixture)) =>
        {
            p.point = job.station.fixture;
            p.facing = facing;
            p.activity = Activity::Resting;
            p.lounge_seated = true;
        }
        _ => {
            p.activity = Activity::Waiting;
            return;
        }
    }
    p.jobs = p.jobs.saturating_add(1);
    p.hold = if p.lounge_seated || duty.patron_seat.is_some() && matches!(job.job, Job::Break) {
        super::plan::PATRON_REST_TICKS
    } else {
        2 + (identity(world.seed(), plan.key, slot) % 3) as u8
    };
}
