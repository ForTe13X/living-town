//! Select a journey by the distance driven on the connected network.
//! Geometry ranks promising sites. The vehicle planner decides whether a
//! pair of curbs works, and the walk and transaction still run in play.
use super::*;
use sandbox_world::{PlayerFixtureActionKind as Action, economy::FacilityRole as Trade};

const MIN_JOURNEY: u32 = 5_000;
const MAX_JOURNEY: u32 = 10_000;
// Leave time to slow down and park even when the whole approach lies
// within a settlement and is subject to its lower street speed.
const FIRST_STAGE_LIMIT: u32 = 4_800;

struct MidTownCandidate {
    label: String,
    building_id: Option<u64>,
    building_role: Option<NonGridBuildingRole>,
    door_pt: Option<Point>,
    approach_pt: Point,
    interior_target_pt: Point,
    is_non_grid: bool,
    role_rank: u8,
    dist_to_goal_m: f64,
}

fn mid_stop_role_priority(role: NonGridBuildingRole) -> u8 {
    match role {
        NonGridBuildingRole::DinerCafe => 0,
        NonGridBuildingRole::GroceryShop => 1,
        NonGridBuildingRole::ClinicApothecary => 2,
        NonGridBuildingRole::BarLounge => 3,
        NonGridBuildingRole::CivicHall => 4,
        NonGridBuildingRole::HotelLodging => 5,
        NonGridBuildingRole::CinemaEntertainment => 6,
        NonGridBuildingRole::WorkshopIndustrial => 7,
        NonGridBuildingRole::ResidentialHouse
        | NonGridBuildingRole::ApartmentBlock
        | NonGridBuildingRole::WarehouseDepot => 8,
    }
}

fn select_non_grid_interior_target(
    world: &Sandbox,
    bldg: NonGridBuilding,
) -> Option<(Point, Point, Point)> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let fix = region.shared_town_interior(bldg.id)?;
    if region
        .active_town_building_at(fix.entry, world.pinned_legacy_building())?
        .id
        != bldg.id
        || !world.is_walkable(fix.approach)
    {
        return None;
    }
    let expected = match world.town_tenant(&fix)? {
        Trade::Diner | Trade::Cafe => Action::DinerSeat,
        Trade::Grocery => Action::ShopShelf,
        Trade::Entertainment => Action::EntertainmentSeat,
        _ => return None,
    };
    // An address is not a service. Select the working side of a real
    // fixture, including shops that receive stock on the first visit.
    let target = fix.anchors.iter().filter(|a| a.level == 0).find_map(|a| {
        let at = StoreyPosition {
            point: a.point,
            level: 0,
        };
        let offer = world.player_usable_fixture_at_storey(at)?;
        (offer.kind == expected
            && offer.at == at
            && offer.building == fix.door
            && (expected != Action::EntertainmentSeat || offer.cost_cents > 0))
            .then_some(a.point)
    })?;
    Some((fix.door, fix.approach, target))
}

fn collect_mid_town_candidates(
    world: &Sandbox,
    arrival_pt: Point,
    min_dist_m: f64,
    max_dist_m: f64,
) -> Vec<MidTownCandidate> {
    let WorldSource::Region(region) = world.worldgen() else {
        return Vec::new();
    };
    let dist_m =
        |p: Point| -> f64 { f64::from(p.x - arrival_pt.x).hypot(f64::from(p.y - arrival_pt.y)) };
    let mut out = Vec::new();

    // 1. Prioritize `v400` non-grid town commercial/diner/clinic/civic buildings strictly inside
    // `[min_dist_m, max_dist_m]`, checking per-building distance so both Metro outer sub-centers
    // and neighboring satellite towns (which sit beyond Metro's 16.5–24 km radius) are discovered.
    for town in region.non_grid_towns() {
        let town_d = dist_m(town.center);
        let town_r = f64::from(town.radius_m.max(250));
        if (town_d - town_r) > max_dist_m || (town_d + town_r) < min_dist_m {
            continue;
        }
        let mut ranked: Vec<(bool, u8, f64, NonGridBuilding)> = town
            .buildings
            .iter()
            .copied()
            .filter_map(|b| {
                let bd = dist_m(b.approach_world);
                if !(min_dist_m..=max_dist_m).contains(&bd) {
                    return None;
                }
                let ideal = (2_500.0..=6_500.0).contains(&bd);
                Some((
                    !ideal,
                    mid_stop_role_priority(b.role()),
                    (bd - 4_000.0).abs(),
                    b,
                ))
            })
            .collect();
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| a.3.id.cmp(&b.3.id))
        });
        let mut town_picked = 0usize;
        for (_, role_rank, _, bldg) in ranked {
            if town_picked >= 4 {
                break;
            }
            if !matches!(
                bldg.role(),
                NonGridBuildingRole::DinerCafe
                    | NonGridBuildingRole::GroceryShop
                    | NonGridBuildingRole::BarLounge
                    | NonGridBuildingRole::CinemaEntertainment
            ) {
                continue;
            }
            let Some((door_pt, approach_pt, interior_target_pt)) =
                select_non_grid_interior_target(world, bldg)
            else {
                continue;
            };
            let bd = dist_m(approach_pt);
            if !(min_dist_m..=max_dist_m).contains(&bd) {
                continue;
            }
            let role_name = crate::gameplay::non_grid_role_label(bldg.role());
            out.push(MidTownCandidate {
                label: format!("Town #{} {role_name}", town.settlement_id),
                building_id: Some(bldg.id),
                building_role: Some(bldg.role()),
                door_pt: Some(door_pt),
                approach_pt,
                interior_target_pt,
                is_non_grid: true,
                role_rank,
                dist_to_goal_m: bd,
            });
            town_picked += 1;
        }
    }

    // 2. Fallback: legacy town/village buildings & rural general stores when `non_grid_towns` is
    // disabled or has no in-range stop.
    if !region.features().non_grid_towns {
        let mut visited = 0;
        region.visit_neighborhood_buildings(arrival_pt, world.pinned_legacy_building(), |_, b| {
            visited += 1;
            if visited > 2048 || out.len() >= 24 {
                return false;
            }
            let Some(program) = world.shop_program(b) else {
                return true;
            };
            let Some(desk) = program.food.or(program.checkout) else {
                return true;
            };
            let Some(approach) = sandbox_world::nav::DIRS.iter().find_map(|&(dx, dy, _)| {
                let p = Point::new(b.door.x + dx, b.door.y + dy);
                (world.is_walkable(p)
                    && !world.is_indoor_or_building_tile(p)
                    && world
                        .actor_step_cost(world.active_protagonist_id(), p, b.door, b.door)
                        .is_some())
                .then_some(p)
            }) else {
                return true;
            };
            let d = dist_m(approach);
            if (min_dist_m..=max_dist_m).contains(&d) && program.site == b.door {
                out.push(MidTownCandidate {
                    label: format!("{} stop", program.role().label()),
                    building_id: None,
                    building_role: None,
                    door_pt: Some(b.door),
                    approach_pt: approach,
                    interior_target_pt: desk.customer,
                    is_non_grid: false,
                    role_rank: u8::from(program.food.is_none()),
                    dist_to_goal_m: d,
                });
            }
            true
        });
    }

    out.sort_by(|a, b| {
        let in_ideal = |d: f64| (2_500.0..=6_500.0).contains(&d);
        b.is_non_grid
            .cmp(&a.is_non_grid)
            .then_with(|| in_ideal(b.dist_to_goal_m).cmp(&in_ideal(a.dist_to_goal_m)))
            .then_with(|| a.role_rank.cmp(&b.role_rank))
            .then_with(|| {
                (a.dist_to_goal_m - 4_000.0)
                    .abs()
                    .total_cmp(&(b.dist_to_goal_m - 4_000.0).abs())
            })
            .then_with(|| a.approach_pt.cmp(&b.approach_pt))
    });
    out
}

fn collect_odyssey_start_candidates(
    world: &Sandbox,
    mid_pt: Point,
    goal_pt: Point,
    last_leg: u32,
) -> Vec<StartCandidate> {
    let mut candidates = collect_start_candidates(world, mid_pt);
    let dist_mid = |p: Point| -> f64 { f64::from(p.x - mid_pt.x).hypot(f64::from(p.y - mid_pt.y)) };
    let dist_mid_goal = f64::from(mid_pt.x - goal_pt.x).hypot(f64::from(mid_pt.y - goal_pt.y));
    let dist_to_goal =
        |p: Point| -> f64 { f64::from(p.x - goal_pt.x).hypot(f64::from(p.y - goal_pt.y)) };

    if let WorldSource::Region(region) = world.worldgen() {
        // Also harvest outer `v400` non-grid residences/buildings 0.8–12 km from the mid-stop.
        for town in region.non_grid_towns() {
            let td = dist_mid(town.center);
            let tr = f64::from(town.radius_m.max(250));
            if (td - tr) > 12_500.0 || (td + tr) < 600.0 {
                continue;
            }
            let mut picked = 0usize;
            for b in &town.buildings {
                if picked >= 4 {
                    break;
                }
                let d = dist_mid(b.approach_world);
                if !(750.0..=12_000.0).contains(&d) {
                    continue;
                }
                let role_name = crate::gameplay::non_grid_role_label(b.role());
                candidates.push(StartCandidate {
                    label: format!("Town #{} {role_name}", town.settlement_id),
                    indoor_pt: b.door_world,
                    door_pt: Some(b.door_world),
                    curb_search_center: b.approach_world,
                    dist_to_goal_m: d,
                });
                picked += 1;
            }
        }

        // Sample multiple well-spaced highway points (`0.75–12 km` from mid-stop) so road-connected
        // starts always exist even around outer satellite towns.
        for road in region.atlas().roads() {
            let mut last_picked: Option<Point> = None;
            let mut road_count = 0usize;
            for &pt in &road.points {
                if road_count >= 4 {
                    break;
                }
                let d = dist_mid(pt);
                if !(750.0..=12_000.0).contains(&d) {
                    continue;
                }
                if last_picked.is_some_and(|prev| crate::manhattan(prev, pt) < 900) {
                    continue;
                }
                last_picked = Some(pt);
                road_count += 1;
                candidates.push(StartCandidate {
                    label: "Countryside Highway Overlook".to_owned(),
                    indoor_pt: pt,
                    door_pt: None,
                    curb_search_center: pt,
                    dist_to_goal_m: d,
                });
            }
        }
    }

    let target = f64::from(7_000u32.saturating_sub(last_leg)).clamp(1_600., 5_200.);
    let mut seen = std::collections::BTreeSet::new();
    candidates.retain(|c| {
        crate::manhattan(c.curb_search_center, mid_pt) <= MAX_JOURNEY - last_leg + 44
            && seen.insert(c.curb_search_center)
    });
    candidates.sort_by(|a, b| {
        let total_a = a.dist_to_goal_m + dist_mid_goal;
        let total_b = b.dist_to_goal_m + dist_mid_goal;
        let in_leg1 = |d: f64| (2_000.0..=4_800.0).contains(&d);
        let in_total = |t: f64| (5_000.0..=10_500.0).contains(&t);
        let forward_a = dist_to_goal(a.curb_search_center) > dist_mid_goal * 0.92;
        let forward_b = dist_to_goal(b.curb_search_center) > dist_mid_goal * 0.92;
        in_total(total_b)
            .cmp(&in_total(total_a))
            .then_with(|| in_leg1(b.dist_to_goal_m).cmp(&in_leg1(a.dist_to_goal_m)))
            .then_with(|| forward_b.cmp(&forward_a))
            .then_with(|| b.door_pt.is_some().cmp(&a.door_pt.is_some()))
            .then_with(|| {
                (a.dist_to_goal_m - target)
                    .abs()
                    .total_cmp(&(b.dist_to_goal_m - target).abs())
            })
            .then_with(|| a.indoor_pt.cmp(&b.indoor_pt))
    });
    candidates
}

/// Search the generated town and road network for an actual 5–10 km
/// itinerary. Neither the simulation nor generation knows about this trip.
pub fn plan_odyssey_tour(
    world: &mut Sandbox,
    prefer_citadel: bool,
) -> Result<ExpeditionTourPlan, String> {
    let landmarks = select_ranked_goal_landmarks(world, prefer_citadel);
    for goal in landmarks.iter().take(24) {
        let Some(arrival) = find_best_arrival_car_tile(world, goal.arrival_portal, 64)
            .or_else(|| find_best_arrival_car_tile(world, goal.anchor, 96))
        else {
            continue;
        };
        let mut seen = std::collections::BTreeSet::new();
        let candidates = collect_mid_town_candidates(world, arrival, 450., 7_000.);
        for mid in candidates.into_iter().take(16) {
            if crate::manhattan(arrival, mid.approach_pt) > MAX_JOURNEY - 1_000 + 48 {
                continue;
            }
            let Some(curb) = find_best_arrival_car_tile(world, mid.approach_pt, 48) else {
                continue;
            };
            if !seen.insert(curb)
                || (curb.x - arrival.x).pow(2) + (curb.y - arrival.y).pow(2) < 450 * 450
            {
                continue;
            }
            let Some(second) =
                world.survey_drive(curb, arrival, VehicleKind::Car, MAX_JOURNEY - 1_000)
            else {
                continue;
            };
            for start in
                collect_odyssey_start_candidates(world, curb, arrival, second.total_distance_m)
                    .into_iter()
                    .take(32)
            {
                let Some(origin) = find_nearest_car_tile(world, start.curb_search_center, 44)
                else {
                    continue;
                };
                let chord = f64::from(origin.x - curb.x).hypot(f64::from(origin.y - curb.y));
                if chord < 1_000. || chord + mid.dist_to_goal_m < 2_000. {
                    continue;
                }
                let Some(first) = world.survey_drive_stage(
                    origin,
                    curb,
                    VehicleKind::Car,
                    MAX_JOURNEY - second.total_distance_m,
                    |w, p, remaining| {
                        remaining <= FIRST_STAGE_LIMIT
                            && remaining + second.total_distance_m >= MIN_JOURNEY
                            && f64::from(p.x - curb.x).hypot(f64::from(p.y - curb.y))
                                >= 1_000.0_f64.max(2_000. - mid.dist_to_goal_m)
                            && w.curb_access(p, VehicleKind::Car).is_some()
                    },
                ) else {
                    continue;
                };
                let start = if first.start == origin {
                    start
                } else {
                    StartCandidate {
                        label: "Roadside pickup".into(),
                        indoor_pt: first.start,
                        door_pt: None,
                        curb_search_center: first.start,
                        dist_to_goal_m: f64::from(first.total_distance_m),
                    }
                };
                let stop = MidTownStopPlan {
                    town_label: mid.label,
                    building_id: mid.building_id,
                    building_role: mid.building_role,
                    curb_pt: curb,
                    door_pt: mid.door_pt,
                    approach_pt: mid.approach_pt,
                    interior_target_pt: mid.interior_target_pt,
                    leg2_route: second,
                };
                return prepare_trip(world, start, goal, first, Some(stop));
            }
        }
    }
    Err("No connected 5–10 km itinerary with a service counter and two walkable curbs".into())
}

pub(super) fn prepare_trip(
    world: &mut Sandbox,
    start: StartCandidate,
    goal: &RegionalLandmark,
    drive_route: LongHorizonRoute,
    mid_stop: Option<MidTownStopPlan>,
) -> Result<ExpeditionTourPlan, String> {
    let origin = drive_route.start;
    let curb = world
        .curb_access(origin, VehicleKind::Car)
        .ok_or("Inaccessible driver door")?;
    let arrival = mid_stop
        .as_ref()
        .map_or(drive_route.goal, |m| m.leg2_route.goal);
    let preferred = find_clean_walkable_entrance(world, arrival, goal.anchor, goal.arrival_portal);
    let entrance_goal_pt = if world.curb_serves(arrival, VehicleKind::Car, preferred) {
        preferred
    } else {
        [goal.arrival_portal, goal.anchor]
            .into_iter()
            .filter_map(|p| find_nearest_walkable_tile(world, p, 0, 24))
            .find(|&p| world.curb_serves(arrival, VehicleKind::Car, p))
            .ok_or("The arrival curb has no path to the landmark entrance")?
    };
    let mut plan = ExpeditionTourPlan {
        start_landmark: start.label,
        goal_landmark: goal.clone(),
        start_indoor_pt: start.indoor_pt,
        door_pt: start.door_pt,
        car_curb_pt: origin,
        car_facing: curb.facing,
        boarding_point: curb.pedestrian_exit,
        car_vehicle_id: 0,
        arrival_curb_pt: arrival,
        entrance_goal_pt,
        drive_route,
        mid_stop,
    };
    walking::stage_departure(world, &mut plan)?;
    Ok(plan)
}
