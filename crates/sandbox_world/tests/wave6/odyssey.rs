//! End-to-end travel, seven independent services and a mid-action save.
use super::*;
use NonGridBuildingRole as Role;
use PlayerFixtureActionKind as Action;
use sandbox_world::{CurbAccess, nav::local_astar_weighted};
use std::sync::Arc;
use worldgen::regional::NonGridInteriorFixtures as Interior;

fn dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

struct Stop {
    plan: Arc<Interior>,
    action: Option<(Action, Point)>,
}

struct Trip {
    start: (Point, CurbAccess),
    parking: Point,
    stops: Vec<Stop>,
    landmark: Point,
    end: Point,
}

fn discover(world: &Sandbox) -> Trip {
    use FacilityRole as F;
    let WorldSource::Region(r) = world.worldgen() else {
        unreachable!()
    };
    // Survey actual tenants before fitting a trip. The seven services
    // can occupy different buildings and need not exist in every town.
    let mut towns: Vec<_> = r
        .non_grid_towns()
        .iter()
        .filter(|t| {
            let mut reading = false;
            let mut counter = false;
            for b in t.buildings.iter().filter(|b| b.role() == Role::CivicHall) {
                if let Some(fx) = r.shared_town_interior(b.id) {
                    match world.town_tenant(&fx) {
                        Some(F::Library | F::School) => reading = true,
                        Some(F::CivicBankPost) => counter = true,
                        _ => {}
                    }
                }
            }
            reading && counter
        })
        .collect();
    towns.sort_by_key(|t| {
        std::cmp::Reverse(
            r.landmarks()
                .all()
                .iter()
                .filter(|l| dist(l.arrival_portal, t.center) < 8000)
                .count(),
        )
    });
    // Use a through-road stop that leaves the landmark accessible on foot.
    for town in towns {
        let Some(portal) = r
            .landmarks()
            .all()
            .iter()
            .map(|l| l.arrival_portal)
            .filter(|&p| dist(p, town.center) < 8_000)
            .max_by_key(|&p| dist(p, town.center))
        else {
            continue;
        };
        let Some((end, _)) = world.trip_curb(portal, 96, VehicleKind::Car, Some(portal), |_, _| {
            Some((0, ()))
        }) else {
            continue;
        };
        let mut sites: Vec<_> = town.buildings.iter().collect();
        let Some(focus) = sites
            .iter()
            .filter(|b| b.role() == Role::CivicHall)
            .min_by_key(|b| dist(b.door_world, town.center))
            .map(|b| b.door_world)
        else {
            continue;
        };
        sites.sort_unstable_by_key(|b| (dist(focus, b.door_world), b.id));
        let Some((parking, _)) = world.nearest_curb(focus, 96, VehicleKind::Car) else {
            continue;
        };
        let mut stops = vec![];
        let mut wanted = vec![
            (F::Clinic, Action::ClinicTreatment),
            (F::Laundromat, Action::LaundryWash),
            (F::CivicBankPost, Action::BankPostal),
            (F::Library, Action::LibraryStudy),
            (F::ClothingShop, Action::WardrobeChange),
            (F::SanitationDepot, Action::CleanRestroom),
            (F::UtilityPlant, Action::RepairUtility),
        ];
        let mut home = None;
        for b in sites {
            let residential = matches!(b.role(), Role::ResidentialHouse | Role::ApartmentBlock);
            if residential && (b.storeys < 2 || home.is_some()) {
                continue;
            }
            if !residential
                && !matches!(
                    b.role(),
                    Role::CivicHall
                        | Role::GroceryShop
                        | Role::ClinicApothecary
                        | Role::WorkshopIndustrial
                )
            {
                continue;
            }
            let Some(fx) = r.shared_town_interior(b.id) else {
                continue;
            };
            let mut tenant = world.town_tenant(&fx);
            if tenant == Some(F::School) {
                tenant = Some(F::Library)
            }
            if !residential && !wanted.iter().any(|&(r, _)| Some(r) == tenant) {
                continue;
            }
            if !world.can_step_between(fx.approach, fx.door)
                || !world.can_step_between(fx.door, fx.entry)
            {
                continue;
            }
            if residential {
                home = Some(Stop {
                    plan: fx,
                    action: None,
                });
                continue;
            }
            let Some(i) = wanted.iter().position(|&(r, _)| Some(r) == tenant) else {
                continue;
            };
            let kind = wanted[i].1;
            if let Some(p) = fx
                .anchors
                .iter()
                .filter(|a| a.level == 0)
                .filter(|a| {
                    if !matches!(kind, Action::RepairUtility | Action::CleanRestroom) {
                        return true;
                    }
                    fx.floor(0).is_some_and(|floor| {
                        floor.fitting_at(a.point).is_some_and(|f| {
                            floor.fitting_department(fx.role, f)
                                == Some(worldgen::regional::town_interior::TownDepartment::Workshop)
                                && f.kind == worldgen::NonGridFixtureKind::Workstation
                        })
                    })
                })
                .find(|a| {
                    world.player_usable_fixture_at(a.point).is_some_and(|q| {
                        q.kind == kind && q.at.point == a.point && q.building == fx.door
                    })
                })
                .map(|a| a.point)
            {
                stops.push(Stop {
                    plan: fx,
                    action: Some((kind, p)),
                });
                wanted.remove(i);
            }
            if wanted.is_empty() && home.is_some() {
                break;
            }
        }

        if !wanted.is_empty() {
            continue;
        }
        let Some(home) = home else { continue };
        let mut ordered = vec![home];
        while !stops.is_empty() {
            let from = ordered.last().unwrap().plan.approach;
            let (i, _) = stops
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| dist(s.plan.approach, from))
                .unwrap();
            ordered.push(stops.remove(i));
        }
        // The departure is on an incoming intercity link. Keep both legs
        // in the endurance budget using actual distances driven below.
        let mut approaches: Vec<_> = r
            .town_gateways()
            .iter()
            .filter(|g| g.settlement == town.settlement_id)
            .collect();
        approaches.sort_by_key(|g| {
            r.atlas()
                .settlements()
                .iter()
                .find(|s| s.id == g.neighbor)
                .map(|s| dist(s.center, town.center))
        });
        for g in approaches {
            let Some(link) = r.road_link_route(g.settlement, g.neighbor) else {
                continue;
            };
            let Some(&origin) = link.iter().find(|&&p| dist(p, parking) >= 8_000) else {
                continue;
            };
            if let Some(start) = world.nearest_curb(origin, 48, VehicleKind::Car) {
                return Trip {
                    start,
                    parking,
                    stops: ordered,
                    landmark: portal,
                    end,
                };
            }
        }
    }
    panic!("No town with a private upstairs dwelling, seven services and a landmark");
}

fn drive(w: &mut Sandbox, goal: Point) -> usize {
    let from = w.player();
    let mut route = w
        .plan_long_horizon_route(from, goal, LongRouteMode::Car)
        .unwrap();
    assert_eq!((route.start, route.goal), (from, goal));
    assert!(route.macro_polyline().len() >= 2 && !route.local_window.is_empty());
    let mut n = 0usize;
    while w.player() != goal {
        let here = w.player();
        let next = w
            .next_corridor_step(&mut route)
            .unwrap_or_else(|| panic!("stalled after {n} m at {here:?} heading to {goal:?}"));
        assert_eq!(dist(here, next), 1);
        let result = w.drive_vehicle_step(next.x - here.x, next.y - here.y);
        assert!(result.moved(), "{result:?} at {here:?} going to {next:?}");
        assert_eq!(w.player(), next);
        n += 1;
        assert!(n < 24_000, "drive loop at {next:?}");
    }
    assert!(route.is_finished(w.player()));
    assert!(
        w.alight_vehicle_for(AgentId(0), None),
        "no exit at {goal:?}"
    );
    assert_eq!(w.activity(), PlayerActivity::Free);
    eprintln!(
        "parked after {n} m at {goal:?} and exited to {:?}",
        w.player()
    );
    n
}
fn step(w: &mut Sandbox, to: Point) {
    let p = w.player();
    assert_eq!(dist(p, to), 1);
    assert!(w.step(to.x - p.x, to.y - p.y), "step from {p:?} to {to:?}");
    assert_eq!(w.player(), to);
}

fn street(w: &mut Sandbox, to: Point) -> usize {
    let from = w.player();
    if from == to {
        return 0;
    }
    let path = local_astar_weighted(from, to, false, None, 250_000, 1, None, |a, b| {
        if w.is_indoor_or_building_tile(b) {
            return None;
        }
        w.actor_step_cost(AgentId(0), a, b, to).map(|_| 1)
    })
    .unwrap_or_else(|| panic!("no walking route {from:?} to {to:?}"));
    for &p in &path {
        step(w, p);
    }
    assert_eq!(w.player(), to);
    path.len()
}

fn inside(w: &mut Sandbox, to: Point) -> usize {
    if w.player() == to {
        return 0;
    }
    let path = w
        .local_actor_path(AgentId(0), to)
        .expect("fitted room walk");
    for &p in &path {
        step(w, p);
    }
    assert_eq!(w.player(), to);
    path.len()
}

fn round_trip(w: Sandbox) -> Sandbox {
    let bytes = w.to_binary_serial().unwrap();
    let loaded = Sandbox::from_binary(&bytes).unwrap();
    assert_eq!(loaded.player(), w.player());
    assert_eq!(loaded.player_level(), w.player_level());
    assert!(loaded.is_indoors());
    assert_eq!(
        loaded.active_non_grid_building().unwrap().id,
        w.active_non_grid_building().unwrap().id
    );
    assert_eq!(loaded.player_cents(), w.player_cents());
    assert_eq!(loaded.agent_needs(AgentId(0)), w.agent_needs(AgentId(0)));
    assert_eq!(
        loaded.agents.apparel_of(AgentId(0)),
        w.agents.apparel_of(AgentId(0))
    );
    assert_eq!(
        loaded.player_active_fixture_action(),
        w.player_active_fixture_action()
    );
    assert_eq!(
        loaded.economy().accounts.sum_all_balances(),
        loaded.economy().accounts.total_cents_issued
    );
    loaded
}

fn visit(w: &mut Sandbox, stop: &Stop) -> usize {
    let fx = &stop.plan;
    let mut walked = street(w, fx.approach);
    step(w, fx.door);
    step(w, fx.entry);
    assert!(w.is_indoors());
    assert_eq!(w.active_non_grid_building().unwrap().id, fx.building_id);
    assert_eq!(
        w.active_non_grid_fixtures().unwrap().building_id,
        fx.building_id
    );
    let zone = match fx.role {
        Role::WorkshopIndustrial => OwnershipZone::StaffOnly,
        Role::ResidentialHouse | Role::ApartmentBlock => OwnershipZone::Private,
        _ => OwnershipZone::Public,
    };
    assert_eq!(
        w.ownership_at(StoreyPosition {
            point: w.player(),
            level: 0
        }),
        zone
    );
    if let Some((kind, at)) = stop.action {
        if kind == Action::ClinicTreatment {
            let mut n = w.agent_needs(AgentId(0));
            n.health = 60;
            w.set_player_needs(n);
            let mut cond = w.agent_conditions(AgentId(0));
            cond.set(ConditionFlags::CUT, true);
            w.agents.set_conditions(AgentId(0), cond);
            let day = (w.inhabitant_tick() / sandbox_world::economy::TICKS_PER_DAY) as u32;
            w.economy_mut().venue_demand.record_staff_shift(
                fx.door,
                FacilityRole::Clinic,
                day,
                1500,
            );
        } else if kind == Action::LaundryWash {
            w.agents.set_apparel(
                AgentId(0),
                ApparelWearState {
                    wear_01: 0.35,
                    soil_01: 0.80,
                    has_winter_coat: false,
                    has_rain_gear: false,
                    last_wash_tick: 0,
                },
            );
        }
        let quote = w.player_usable_fixture_at(at).unwrap();
        assert_eq!(
            (quote.kind, quote.at.point, quote.building),
            (kind, at, fx.door)
        );
        if dist(w.player(), at) > 1 {
            assert!(!w.start_player_fixture_action(quote).accepted);
        }
        walked += inside(w, at);
        if kind == Action::RepairUtility {
            let healthy = w.player_usable_fixture_at(at).expect("service panel");
            assert!(!w.start_player_fixture_action(healthy).accepted);
            w.set_district_power(Some(fx.door), false);
            assert!(!w.building_has_power(fx.door));
        } else if kind == Action::CleanRestroom {
            for _ in 0..24 {
                w.consume_toiletry_supply(fx.door, false);
            }
            assert!(w.restroom_cleanliness_at(fx.door) < 1.0);
        }
        let prompt = w.player_usable_fixture_at(w.player()).unwrap();
        let mut forged = prompt;
        forged.kind = if kind == Action::ClinicTreatment {
            Action::RepairUtility
        } else {
            Action::ClinicTreatment
        };
        assert!(!w.start_player_fixture_action(forged).accepted);
        let before = w.economy().accounts.balance(AccountId::Player);
        let wages = w.economy().production.total_wages_paid_cents;
        let out = w.start_player_fixture_action(prompt);
        assert!(out.accepted, "{prompt:?} denied {}", out.summary);
        assert_eq!(out.cost_cents, prompt.cost_cents);
        assert_eq!(
            w.economy().accounts.balance(AccountId::Player) - before,
            out.earned_cents - out.cost_cents,
            "{kind:?}"
        );
        assert_eq!(
            w.economy().production.total_wages_paid_cents - wages,
            out.earned_cents
        );
        if matches!(kind, Action::RepairUtility | Action::CleanRestroom) {
            assert_eq!(out.earned_cents, 0);
            let job = w.agent_work_session(AgentId(0)).expect("clocked in");
            assert_eq!(job.post, prompt.at);
            assert_eq!(job.remaining_ticks, 60);
        }
        if kind == Action::ClinicTreatment {
            assert!(!w.agent_conditions(AgentId(0)).has(ConditionFlags::CUT));
        }
        if kind == Action::LaundryWash {
            assert!(w.agents.apparel_of(AgentId(0)).soil_01 < 0.25);
        }
    } else {
        walked += inside(w, fx.stair_tile);
        assert!(w.use_stairs(true));
        assert_eq!(w.player_level(), 1);
        assert!(w.is_indoors());
        assert_eq!(
            w.ownership_at(StoreyPosition {
                point: w.player(),
                level: 1
            }),
            OwnershipZone::Private
        );
        assert_eq!(w.active_non_grid_building().unwrap().id, fx.building_id);
        assert!(w.use_stairs(false));
    }
    eprintln!(
        "walked {walked} m to {zone:?} {:?} {:?}",
        fx.door, stop.action
    );
    walked + 2
}
#[test]
fn wave6_long_odyssey_multi_leg_non_grid_ownership_parity_and_mid_odyssey_slsave01_reload() {
    let mut world = build_v400_non_grid_world(42);
    world.ensure_player_agent();
    world.seed_economy_baseline(50_000);
    world.set_district_utilities(true, true);
    let trip = discover(&world);
    let (road, curb) = trip.start;
    assert!(world.move_near_outdoor(curb.pedestrian_exit, 0));
    // Only initial placement is staged. Subsequent travel is ordinary play.
    let vid = world
        .parking
        .ensure_curb_vehicle(road, curb.facing, VehicleKind::Car);
    assert_eq!(
        world.board_nearest_vehicle(3),
        VehicleBoardAction::Boarded {
            vehicle_id: vid,
            kind: VehicleKind::Car,
            at: road
        }
    );
    assert_eq!(world.activity(), PlayerActivity::DrivingVehicle(vid));
    let first = drive(&mut world, trip.parking);
    let back = world.player();
    let mut walked = 0;
    for (i, stop) in trip.stops.iter().enumerate() {
        walked += visit(&mut world, stop);
        if i + 1 == trip.stops.len() {
            world = round_trip(world);
        }
        if let Some((kind, _)) = stop.action {
            let work = world.agent_work_session(AgentId(0));
            let cash = world.player_cents();
            let wages = world.economy().production.total_wages_paid_cents;
            let time = work.map_or(16, |job| job.remaining_ticks);
            for minute in 0..time {
                if world.player_active_fixture_action().is_none() {
                    assert!(work.is_none(), "clocked out early on minute {minute}");
                    break;
                }
                if work.is_some() {
                    assert_eq!(world.player_cents(), cash);
                }
                world.advance_time(sandbox_world::WORLD_TICK);
            }
            assert!(world.player_active_fixture_action().is_none());
            if let Some(job) = work {
                assert_eq!(world.player_cents(), cash + job.wage_cents);
                assert_eq!(
                    world.economy().production.total_wages_paid_cents,
                    wages + job.wage_cents
                );
                match kind {
                    Action::RepairUtility => assert!(world.building_has_power(job.site)),
                    Action::CleanRestroom => {
                        assert_eq!(world.restroom_cleanliness_at(job.site), 1.0)
                    }
                    _ => panic!("unexpected shift at {kind:?}"),
                }
            }
        }
        walked += inside(&mut world, stop.plan.door);
        step(&mut world, stop.plan.approach);
        walked += 1;
        assert!(!world.is_indoors());
        assert!(world.active_non_grid_building().is_none());
    }
    assert_eq!(trip.stops.len(), 8);
    walked += street(&mut world, back);
    assert!(world.board_vehicle_for(AgentId(0), vid));
    assert_eq!(world.player(), trip.parking);
    assert_eq!(world.activity(), PlayerActivity::DrivingVehicle(vid));
    let second = drive(&mut world, trip.end);
    assert!((8_000..=15_000).contains(&(first + second)));
    assert!(second >= dist(trip.parking, trip.end) as usize);
    assert!(dist(world.player(), trip.landmark) <= 100);
    walked += street(&mut world, trip.landmark);
    assert_eq!(world.player(), trip.landmark);
    assert!(world.economy().spoilage.check_item_conservation().is_ok());
    eprintln!("odyssey legs {first} + {second} m, {walked} m on foot, vehicle {vid}");
}
