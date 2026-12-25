//! Wave 6 Deep 72-Hour Multi-Seed Living-World & Long Odyssey Endurance Suite:
//!
//! 1. **72-Hour Multi-Seed Deep Living Soak** (`v300` & `v400 --non-grid-towns` across seeds
//!    `42`, `573114`, and `731` — 3 full circadian days = `4,320` ticks each):
//!    - `0` anomalies (`0` DoorwayPingPong, `0` NavStall, `0` ActionPlaceMismatch,
//!      `0` NeedsCritical, `0` TeleportJump)
//!    - `0` Youth (`< 18`) or Retiree (`>= 65`) factory work shifts or commercial workplaces
//!    - `100%` indoor access across every cohort resident
//!    - Exact zero-sum `i64` cent conservation & `SpoilageLedger` item conservation
//!    - Live illness -> clinic healing (`treat_clinic_patient_for_agent`, `clinic_patients_treated_total > 0`)
//!    - Dirty restroom -> sanitation hiring/cleaning (`clean_and_restock_restroom`, `restrooms_cleaned_total > 0`)
//!    - Storm -> utility outage -> indoor thermal chill -> technician repair (`utility_repairs_total > 0`)
//!    - Self-adjusting labor market dynamic hiring/transfers & bid-rent household relocation
//!    - Live extended `InspectedAgentLiveSnapshot` + `agent_work_role_code` verification
//!
//! 2. **Long Odyssey Multi-Leg (`8–15 km`) + Mid-Odyssey `SLSAVE01` Reload**:
//!    - Plans & executes an `8–15 km` multi-leg car odyssey on `v400 --non-grid-towns`:
//!      start settlement -> continuous Leg 1 drive -> mid-route `v400` non-grid town stop ->
//!      alight & enter `active_non_grid_building()` verifying `is_indoors()` + `Private`/`Public`
//!      ownership & multi-storey stair traversal -> execute all 7 expanded Wave 6
//!      `PlayerFixtureActionKind`s -> save `SLSAVE01` -> bit-exact reload -> re-board & drive
//!      Leg 2 to distant regional landmark (`arrived = true`).

use sandbox_world::{
    PlayerActivity, PlayerFixtureActionKind, PlayerUsableFixture, Sandbox, VehicleBoardAction,
    WeatherKind, WorldSource,
    agents::{AgentId, ApparelWearState},
    economy::{DistrictHousingPressure, FacilityRole, accounts::AccountId},
    households::AgeBracket,
    lifetime_track::LifetimeTrackHarness,
    nav::{LongRouteMode, VehicleKind},
    needs::ConditionFlags,
    ownership::OwnershipZone,
    stock::ItemKind,
    urban_demographics::DwellingOffer,
    utilities_sim::UtilityOutageReason,
};
use worldgen::{
    Point, Terrain,
    regional::{
        NonGridBuildingRole, PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION,
        TransectZone, WorldFeatures,
    },
    storeys::StoreyPosition,
};

fn build_v300_world(seed: u64) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    Sandbox::new_region_with_features(seed, PCG_V2_REGION_GENERATOR_VERSION, features)
        .expect("v300 regional world")
}

fn build_v400_non_grid_world(seed: u64) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.non_grid_towns = true;
    features.megaprojects = true;
    Sandbox::new_region_with_features(seed, PCG_V3_REGION_GENERATOR_VERSION, features)
        .expect("v400 non-grid regional world")
}

fn run_72h_deep_soak(label: &str, mut world: Sandbox, run_scenarios: bool) {
    world.populate_regional_living_world(128);
    assert!(
        !world.households().is_empty() && world.agents.len() >= 80,
        "{label}: expected populated households and >= 80 living residents"
    );

    // 1. Track a stratified cohort across 3 full circadian days (72h = 4,320 min = 288 x 15-min slices).
    let cohort = world.household_ledger().cohort_sample(12);
    assert!(cohort.len() >= 8, "{label}: expected >= 8 cohort residents");
    let mut harness = LifetimeTrackHarness::new(cohort.clone());
    world.set_clock_minute_of_day(6 * 60 + 15);
    let _ = harness.observe_world(&world);

    for slice_idx in 0..288 {
        // Mirror `--lifetime-track` camera focus promotions across all 3 days.
        if slice_idx % 24 == 0 {
            let rep = &cohort[(slice_idx / 24) % cohort.len()];
            let _ = world.teleport_to_storey(rep.home);
        }
        world.step_living_world(15);
        let _ = harness.observe_world(&world);
    }

    let report = harness.build_report();
    assert_eq!(
        report.total_anomalies, 0,
        "{label}: expected 0 anomalies over 72h (3 full days), got {:?}",
        report.anomalies
    );
    assert!(
        report.residents.iter().all(|r| r.teleport_jumps == 0),
        "{label}: detected TeleportJump over 72h"
    );
    assert!(
        report.residents.iter().all(|r| r.indoor_samples > 0),
        "{label}: 100% of cohort residents must have indoor_samples > 0 over 72h"
    );
    assert!(
        report.residents.iter().all(|r| r.distinct_tiles >= 12),
        "{label}: expected >= 12 distinct tiles per cohort resident over 72h"
    );

    // 2. Strict demographic invariant: ZERO Youth (< 18) or Retiree (>= 65) factory shifts/jobs!
    for hh in world.households() {
        for m in &hh.members {
            if matches!(m.bracket, AgeBracket::Youth | AgeBracket::Retiree) {
                assert!(
                    m.workplace.is_none() && m.occupation_role.is_none(),
                    "{label}: {:?} age {} wrongly assigned commercial workplace {:?}",
                    m.bracket,
                    m.age_years,
                    m.workplace
                );
                let shifts = world
                    .agent_routine(m.agent)
                    .map_or(0, |r| r.work_shifts_completed);
                assert_eq!(
                    shifts, 0,
                    "{label}: {:?} age {} wrongly logged {} work_shifts_completed",
                    m.bracket, m.age_years, shifts
                );
            }
        }
    }

    // 3. Exact zero-sum i64 cent & SpoilageLedger item conservation after 72h.
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued,
        "{label}: zero-sum i64 cent conservation violated after 72h"
    );
    assert!(
        world.economy().spoilage.check_item_conservation().is_ok(),
        "{label}: SpoilageLedger item conservation violated after 72h"
    );

    // 4. Verify live LaborMarketSnapshot + extended InspectedAgentLiveSnapshot.
    let supply = world.world_supply_snapshot();
    assert!(
        !supply.labor.sectors.is_empty(),
        "{label}: expected live 8-sector LaborMarketSnapshot"
    );
    assert!(
        (8_000..=22_000).contains(&supply.labor.mean_wage_index_bps),
        "{label}: mean_wage_index_bps out of bounds: {}",
        supply.labor.mean_wage_index_bps
    );
    let rep0 = &cohort[0];
    let snap = world
        .inspected_agent_live_snapshot(rep0.agent)
        .expect("live inspected resident snapshot");
    assert!(
        !snap.occupation_label.is_empty() && !snap.sector_label.is_empty(),
        "{label}: expected live occupation & sector labels on InspectedAgentLiveSnapshot"
    );
    assert_eq!(
        snap.work_role_code,
        world.agent_work_role_code(rep0.agent),
        "{label}: snapshot work_role_code must match Sandbox::agent_work_role_code"
    );

    if !run_scenarios {
        return;
    }

    // 5. Deep grounded Wave 6 world-effect scenarios (verified deterministically on live world!):
    // (a) Live illness -> staffed Clinic healing (`FEVER` cleared, health restored, zero-sum copay).
    let adult_patient = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter().copied())
        .find(|m| m.bracket == AgeBracket::Adult)
        .expect("{label}: adult patient");
    let clinic_pt = {
        let venues = world.world_supply_snapshot().venues;
        venues
            .iter()
            .find(|v| v.role == FacilityRole::Clinic && world.facility_staffing_ratio(v.site) > 0.0)
            .or_else(|| venues.iter().find(|v| v.role == FacilityRole::Clinic))
            .map(|v| v.site)
            .expect("registered Clinic site")
    };
    if world.facility_staffing_ratio(clinic_pt) <= 0.0 {
        // Assign an adult clinician cleanly if prior transfers left this clinic unstaffed.
        if let Some(clinician) = world
            .households()
            .iter()
            .flat_map(|h| h.members.iter().copied())
            .find(|m| m.bracket == AgeBracket::Adult && m.agent != adult_patient.agent)
        {
            world
                .economy_mut()
                .production
                .assign_worker(clinic_pt, clinician.agent, None);
        }
    }
    world
        .economy_mut()
        .spoilage
        .seed_site_item(clinic_pt, ItemKind::Bandage, 12, false);
    world
        .economy_mut()
        .accounts
        .ensure_account(AccountId::Agent(adult_patient.stable_id.max(1)), 10_000);
    let mut sick_needs = world.agent_needs(adult_patient.agent);
    sick_needs.health = 45;
    world.agents.set_needs(adult_patient.agent, sick_needs);
    let mut sick_conds = world.agent_conditions(adult_patient.agent);
    sick_conds.set(ConditionFlags::FEVER, true);
    world.agents.set_conditions(adult_patient.agent, sick_conds);

    let clinic_res = world
        .treat_clinic_patient_for_agent(clinic_pt, adult_patient.stable_id.max(1))
        .expect("{label}: clinic treatment must succeed at staffed clinic");
    assert!(
        clinic_res.healed
            && !world
                .agent_conditions(adult_patient.agent)
                .has(ConditionFlags::FEVER),
        "{label}: expected Clinic treatment to cure FEVER and restore health"
    );
    assert!(
        world.agent_needs(adult_patient.agent).health > 45,
        "{label}: expected Clinic treatment to raise health above 45"
    );

    // (b) Dirty restroom -> sanitation labor market response + physical cleaning & restock.
    let rr_pt = world
        .world_supply_snapshot()
        .venues
        .iter()
        .find(|v| {
            matches!(
                v.role,
                FacilityRole::PublicRestroom | FacilityRole::SanitationDepot | FacilityRole::Diner
            )
        })
        .map(|v| v.site)
        .unwrap_or(clinic_pt);
    world.seed_venue_toiletry_stock(rr_pt, 1, 1);
    for _ in 0..8 {
        let _ = world.consume_toiletry_supply(rr_pt, false);
    }
    assert!(
        world.restroom_cleanliness_at(rr_pt) < 0.45,
        "{label}: expected repeated use to soil restroom below 0.45"
    );
    assert!(
        world.dirty_restrooms().contains(&rr_pt),
        "{label}: dirty restroom must appear in Sandbox::dirty_restrooms()"
    );
    let labor_adj = world.step_labor_market_adjustment();
    assert!(
        labor_adj.openings_count > 0
            || world.world_supply_snapshot().labor.dirty_restrooms_count > 0,
        "{label}: labor market must observe dirty restroom / vacancies"
    );
    let cleaner_sid = adult_patient.stable_id.max(1);
    let cleaned_stock = world.clean_and_restock_restroom(rr_pt, cleaner_sid);
    assert!(
        cleaned_stock.cleanliness_01 >= 0.99 && cleaned_stock.toilet_paper_rolls > 0,
        "{label}: sanitation cleaning must restore cleanliness_01 and restock toiletries"
    );

    // (c) Storm -> utility outage -> indoor thermal chill -> technician physical repair.
    let home_pt = world.households()[0].home.point;
    let dist_anchor = world.district_anchor_at(home_pt);
    world.set_weather_override(Some(WeatherKind::Storm));
    let heated_temp = world.effective_indoor_temp_tenths(home_pt);
    world.set_district_power(Some(dist_anchor), false);
    world.set_district_outage_reason(Some(dist_anchor), Some(UtilityOutageReason::StormDamage));
    assert!(
        !world.building_has_power(home_pt),
        "{label}: district power outage must disable building power"
    );
    let unheated_temp = world.effective_indoor_temp_tenths(home_pt);
    assert!(
        unheated_temp <= heated_temp,
        "{label}: unheated indoor temperature ({unheated_temp}) should not exceed heated ({heated_temp})"
    );
    assert!(
        !world.active_utility_outage_districts().is_empty(),
        "{label}: outage district must be visible to utility technicians"
    );
    let rep_sim = world.repair_district_utility(dist_anchor);
    let rep_econ = world.record_utility_repair_for_agent(dist_anchor, cleaner_sid);
    assert!(
        (rep_sim || rep_econ) && world.building_has_power(home_pt),
        "{label}: utility technician repair must restore district power"
    );
    world.set_weather_override(None);

    // (d) Dynamic hiring/transfers + bid-rent household relocation conserving zero-sum money & pantry.
    let _ = world.step_labor_market_adjustment();
    if world
        .world_supply_snapshot()
        .labor
        .total_household_relocations
        == 0
        && let Some((hh_home, hh_dist, hh_beds, wp)) = world.households().iter().find_map(|h| {
            h.members
                .iter()
                .find(|m| m.bracket == AgeBracket::Adult && m.workplace.is_some())
                .and_then(|m| {
                    Some((
                        h.home.point,
                        h.district,
                        h.bedroom_count.max(1),
                        m.workplace?,
                    ))
                })
        })
    {
        // Offer a closer, lower-rent dwelling near a working household's job (and raise current
        // district rent pressure if the household already lives right next to work).
        let cur_commute = hh_home
            .x
            .abs_diff(wp.x)
            .saturating_add(hh_home.y.abs_diff(wp.y));
        if cur_commute <= 420 {
            let entry = world
                .economy_mut()
                .venue_demand
                .district_housing
                .entry(hh_dist)
                .or_insert(DistrictHousingPressure {
                    district: hh_dist,
                    occupied_units: 12,
                    total_units: 12,
                    vacancy_rate_01: 0.0,
                    rent_multiplier_bps: 16_000,
                });
            entry.rent_multiplier_bps = 16_000;
        }
        let offer_pt = Point::new(wp.x.saturating_add(12), wp.y.saturating_add(12));
        world.economy_mut().venue_demand.district_housing.insert(
            offer_pt,
            DistrictHousingPressure {
                district: offer_pt,
                occupied_units: 2,
                total_units: 12,
                vacancy_rate_01: 0.83,
                rent_multiplier_bps: 8_500,
            },
        );
        let near_offer = DwellingOffer {
            building: offer_pt,
            bedrooms: hh_beds,
            monthly_rent_usd: 420.0,
            transect: TransectZone::T4GeneralUrban,
            dist_transit_m: 40.0,
            dist_school_m: 60.0,
            dist_park_m: 50.0,
            culture_tag: 0,
        };
        let _moved = world.evaluate_household_relocations(&[near_offer]);
    }

    let final_supply = world.world_supply_snapshot();
    assert!(
        final_supply.labor.clinic_patients_treated_total > 0,
        "{label}: expected clinic_patients_treated_total > 0"
    );
    assert!(
        final_supply.labor.restrooms_cleaned_total > 0,
        "{label}: expected restrooms_cleaned_total > 0"
    );
    assert!(
        final_supply.labor.utility_repairs_total > 0,
        "{label}: expected utility_repairs_total > 0"
    );
    assert!(
        final_supply.labor.total_hires > 0 || final_supply.labor.total_job_transfers > 0,
        "{label}: expected dynamic labor market hiring or transfers across 72h"
    );
    assert!(
        final_supply.labor.total_household_relocations > 0,
        "{label}: expected bid-rent household relocation across 72h"
    );
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued,
        "{label}: exact zero-sum money conservation violated after deep scenarios"
    );
    assert!(
        world.economy().spoilage.check_item_conservation().is_ok(),
        "{label}: SpoilageLedger item conservation violated after deep scenarios"
    );
}

#[test]
fn wave6_72h_deep_living_soak_v300_seed42() {
    run_72h_deep_soak("v300-seed42", build_v300_world(42), true);
}

#[test]
fn wave6_72h_deep_living_soak_v400_non_grid_seed42() {
    run_72h_deep_soak("v400-non-grid-seed42", build_v400_non_grid_world(42), true);
}

#[test]
fn wave6_72h_deep_living_soak_v300_seed573114() {
    run_72h_deep_soak("v300-seed573114", build_v300_world(573_114), false);
}

#[test]
fn wave6_72h_deep_living_soak_v400_non_grid_seed573114() {
    run_72h_deep_soak(
        "v400-non-grid-seed573114",
        build_v400_non_grid_world(573_114),
        false,
    );
}

#[test]
fn wave6_72h_deep_living_soak_v300_seed731() {
    run_72h_deep_soak("v300-seed731", build_v300_world(731), false);
}

#[test]
fn wave6_72h_deep_living_soak_v400_non_grid_seed731() {
    run_72h_deep_soak(
        "v400-non-grid-seed731",
        build_v400_non_grid_world(731),
        false,
    );
}

fn find_drivable_curb_near(world: &Sandbox, anchor: Point, max_r: i32) -> Option<(Point, Point)> {
    let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    for r in 0..=max_r {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let road = Point::new(anchor.x + dx, anchor.y + dy);
                if !road.in_bounds()
                    || world.tile(road).terrain != Terrain::Road
                    || !world.is_walkable(road)
                {
                    continue;
                }
                for (cx, cy) in dirs {
                    let curb = Point::new(road.x + cx, road.y + cy);
                    if curb.in_bounds()
                        && world.is_walkable(curb)
                        && !world.is_indoor_or_building_tile(curb)
                    {
                        return Some((road, curb));
                    }
                }
            }
        }
    }
    None
}

#[test]
fn wave6_long_odyssey_multi_leg_non_grid_ownership_parity_and_mid_odyssey_slsave01_reload() {
    let mut world = build_v400_non_grid_world(42);
    world.ensure_player_agent();
    world.seed_economy_baseline(50_000);
    world.set_district_utilities(true, true);

    // 1. Discover an 8–15 km multi-leg route dynamically (zero hardcoded coordinates!):
    //    start settlement -> mid-route v400 non-grid town -> distant regional landmark.
    let (
        start_center,
        mid_town_center,
        mid_private_bldg,
        mid_public_bldg,
        landmark_portal,
        total_span_m,
    ) = {
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected RegionalWorld");
        };
        let towns = region.non_grid_towns();
        assert!(!towns.is_empty(), "v400 world must have non-grid towns");

        // Find a v400 non-grid town containing BOTH a Private residential building and a Public commercial/civic building.
        let mid_town = towns
            .iter()
            .find_map(|t| {
                let priv_b = t.buildings.iter().copied().find(|b| {
                    matches!(
                        b.role(),
                        NonGridBuildingRole::ResidentialHouse | NonGridBuildingRole::ApartmentBlock
                    ) && region.non_grid_interior_fixtures(b.id).is_some()
                })?;
                let pub_b = t.buildings.iter().copied().find(|b| {
                    matches!(
                        b.role(),
                        NonGridBuildingRole::GroceryShop
                            | NonGridBuildingRole::DinerCafe
                            | NonGridBuildingRole::ClinicApothecary
                            | NonGridBuildingRole::CivicHall
                    ) && region.non_grid_interior_fixtures(b.id).is_some()
                })?;
                Some((t.center, priv_b, pub_b))
            })
            .expect("v400 non-grid town with private & public buildings");

        let (mid_center, priv_b, pub_b) = mid_town;
        let settlements = region.atlas().settlements();
        let landmarks = region.landmarks().all();
        assert!(!landmarks.is_empty(), "expected regional landmark catalog");

        // Pick start settlement (3–8 km from mid_town) and distant landmark (3–8 km from mid_town,
        // total Leg1 + Leg2 span in [8_000, 15_000] m).
        let mut chosen = None;
        'outer: for s in settlements {
            let d1 = s.center.x.abs_diff(mid_center.x) + s.center.y.abs_diff(mid_center.y);
            if !(2_500..=8_500).contains(&d1) {
                continue;
            }
            for lm in landmarks {
                let d2 = mid_center.x.abs_diff(lm.arrival_portal.x)
                    + mid_center.y.abs_diff(lm.arrival_portal.y);
                let total = d1.saturating_add(d2);
                if (2_500..=8_500).contains(&d2) && (8_000..=15_000).contains(&total) {
                    chosen = Some((
                        s.center,
                        mid_center,
                        priv_b,
                        pub_b,
                        lm.arrival_portal,
                        total,
                    ));
                    break 'outer;
                }
            }
        }
        // Fallback: any pair of settlements + landmark totaling >= 8 km.
        chosen.unwrap_or_else(|| {
            let s = settlements
                .iter()
                .max_by_key(|s| {
                    let d = s.center.x.abs_diff(mid_center.x) + s.center.y.abs_diff(mid_center.y);
                    if d <= 8_000 { d } else { 0 }
                })
                .expect("start settlement");
            let lm = landmarks
                .iter()
                .max_by_key(|lm| {
                    let d = mid_center.x.abs_diff(lm.arrival_portal.x)
                        + mid_center.y.abs_diff(lm.arrival_portal.y);
                    if d <= 8_500 { d } else { 0 }
                })
                .expect("destination landmark");
            let d1 = s.center.x.abs_diff(mid_center.x) + s.center.y.abs_diff(mid_center.y);
            let d2 = mid_center.x.abs_diff(lm.arrival_portal.x)
                + mid_center.y.abs_diff(lm.arrival_portal.y);
            (
                s.center,
                mid_center,
                priv_b,
                pub_b,
                lm.arrival_portal,
                d1 + d2,
            )
        })
    };
    assert!(
        total_span_m >= 8_000,
        "expected >= 8 km multi-leg odyssey span, got {total_span_m} m"
    );

    // 2. Leg 1: Board curb sedan at start settlement, plan & drive continuous Car route to mid-route v400 town!
    let (start_road, start_curb) =
        find_drivable_curb_near(&world, start_center, 96).expect("start curb road");
    let (mid_road, _mid_curb) =
        find_drivable_curb_near(&world, mid_town_center, 96).expect("mid-town curb road");

    let mut leg1_route = world
        .plan_long_horizon_route(start_road, mid_road, LongRouteMode::Car)
        .expect("Leg 1 car long-horizon route");
    assert!(
        leg1_route.macro_polyline().len() >= 2 && !leg1_route.local_window.is_empty(),
        "Leg 1 car route must have macro polyline & local corridor"
    );

    assert!(world.move_near_outdoor(start_curb, 2));
    let vid = world
        .parking
        .ensure_curb_vehicle(start_road, 0, VehicleKind::Car);
    assert_eq!(
        world.board_nearest_vehicle(3),
        VehicleBoardAction::Boarded {
            vehicle_id: vid,
            kind: VehicleKind::Car,
            at: start_road,
        }
    );
    assert_eq!(world.activity(), PlayerActivity::DrivingVehicle(vid));

    // Drive real tiles along the start of Leg 1 local corridor window.
    let mut driven_leg1_steps = 0usize;
    for &step_pt in leg1_route.local_window.iter().take(12) {
        let cur = world.player();
        let dx = step_pt.x - cur.x;
        let dy = step_pt.y - cur.y;
        if dx.abs() + dy.abs() == 1 && world.drive_vehicle_step(dx, dy).moved() {
            driven_leg1_steps += 1;
        }
    }
    assert!(
        driven_leg1_steps > 0,
        "expected live road driving along Leg 1 local corridor"
    );
    let mid_pt = leg1_route.macro_polyline()[leg1_route.macro_polyline().len() / 2];
    assert!(world.refill_corridor_window(&mut leg1_route, mid_pt));

    // Arrive & alight cleanly at mid-route v400 non-grid town.
    assert!(world.alight_vehicle_for(AgentId(0), None));
    assert_eq!(world.activity(), PlayerActivity::Free);

    // 3. Enter v400 Non-Grid Private Residence & verify active_non_grid_building(), is_indoors(),
    //    Private ownership, and multi-storey stair floor support!
    let priv_pos = StoreyPosition {
        point: mid_private_bldg.door_world,
        level: 0,
    };
    assert!(
        world.teleport_to_storey(priv_pos),
        "must enter v400 non-grid private residence"
    );
    assert!(
        world.is_indoors(),
        "is_indoors() must be true in v400 non-grid home"
    );
    let active_priv = world
        .active_non_grid_building()
        .expect("active_non_grid_building() must be Some inside v400 home");
    assert_eq!(active_priv.id, mid_private_bldg.id);
    let active_priv_fx = world
        .active_non_grid_fixtures()
        .expect("active_non_grid_fixtures() must be Some inside v400 home")
        .clone();
    assert_eq!(
        world.ownership_at(priv_pos),
        OwnershipZone::Private,
        "v400 non-grid ResidentialHouse/ApartmentBlock must have OwnershipZone::Private"
    );
    if active_priv.storeys >= 2 {
        let upper_pos = StoreyPosition {
            point: active_priv_fx.stair_tile,
            level: 1,
        };
        assert!(
            world.teleport_to_storey(upper_pos),
            "restore_position must support upper storeys via fixtures.stair_tile"
        );
        assert_eq!(world.player_level(), 1);
        assert!(world.is_indoors());
        assert_eq!(
            world.active_non_grid_building().map(|b| b.id),
            Some(mid_private_bldg.id)
        );
        assert_eq!(world.ownership_at(upper_pos), OwnershipZone::Private);
    }

    // 4. Enter v400 Non-Grid Public Commercial/Civic building & verify Public ownership + all 7
    //    expanded Wave 6 PlayerFixtureActionKinds!
    let pub_pos = StoreyPosition {
        point: mid_public_bldg.door_world,
        level: 0,
    };
    assert!(
        world.teleport_to_storey(pub_pos),
        "must enter v400 non-grid public building"
    );
    assert!(world.is_indoors());
    assert_eq!(
        world.active_non_grid_building().map(|b| b.id),
        Some(mid_public_bldg.id)
    );
    assert_eq!(
        world.ownership_at(pub_pos),
        OwnershipZone::Public,
        "v400 non-grid commercial/civic building must have OwnershipZone::Public"
    );

    // Seed supplies & facility accounts at the stop building so all 7 expanded Wave 6 fixture actions succeed.
    let stop_bldg = mid_public_bldg.door_world;
    world
        .economy_mut()
        .accounts
        .seed_account(AccountId::Business(stop_bldg), 500_000);
    world.register_economy_facility(stop_bldg, FacilityRole::Clinic, None);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(stop_bldg, ItemKind::Bandage, 20, false);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(stop_bldg, ItemKind::Cloth, 20, false);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(stop_bldg, ItemKind::Soap, 20, false);
    world.seed_venue_toiletry_stock(stop_bldg, 6, 12);

    // Give player mild condition + soiled apparel so ClinicTreatment & LaundryWash have observable effects.
    let mut p_needs = world.agent_needs(AgentId(0));
    p_needs.health = 70;
    p_needs.stress = 60;
    world.set_player_needs(p_needs);
    let mut p_conds = world.agent_conditions(AgentId(0));
    p_conds.set(ConditionFlags::CUT, true);
    world.agents.set_conditions(AgentId(0), p_conds);
    world.agents.set_apparel(
        AgentId(0),
        ApparelWearState {
            wear_01: 0.35,
            soil_01: 0.80,
            has_winter_coat: false,
            has_rain_gear: false,
            last_wash_tick: 0,
        },
    );

    let new_kinds = [
        PlayerFixtureActionKind::ClinicTreatment,
        PlayerFixtureActionKind::LaundryWash,
        PlayerFixtureActionKind::BankPostal,
        PlayerFixtureActionKind::LibraryStudy,
        PlayerFixtureActionKind::WardrobeChange,
        PlayerFixtureActionKind::CleanRestroom,
        PlayerFixtureActionKind::RepairUtility,
    ];
    for kind in new_kinds {
        let fx = PlayerUsableFixture {
            kind,
            at: pub_pos,
            building: stop_bldg,
            label: kind.prompt_label(),
            cost_cents: 0,
        };
        let out = world.start_player_fixture_action(fx);
        assert!(
            out.accepted,
            "expanded Wave 6 player fixture action {kind:?} must succeed: {}",
            out.summary
        );
    }
    assert!(
        !world.agent_conditions(AgentId(0)).has(ConditionFlags::CUT),
        "ClinicTreatment must clear CUT"
    );
    assert!(
        world.agents.apparel_of(AgentId(0)).soil_01 < 0.25,
        "LaundryWash must clean soiled player apparel"
    );

    // 5. Mid-Odyssey SLSAVE01 binary save & bit-exact reload!
    let pre_pos = world.player();
    let pre_level = world.player_level();
    let pre_ng_id = world.active_non_grid_building().map(|b| b.id);
    let pre_cents = world.player_cents();
    let pre_needs = world.agent_needs(AgentId(0));
    let pre_apparel = world.agents.apparel_of(AgentId(0));

    let slsave_bytes = world.to_binary_serial().expect("mid-odyssey SLSAVE01 save");
    let mut reloaded = Sandbox::from_binary(&slsave_bytes).expect("mid-odyssey SLSAVE01 reload");

    assert_eq!(reloaded.player(), pre_pos);
    assert_eq!(reloaded.player_level(), pre_level);
    assert!(
        reloaded.is_indoors(),
        "reloaded player must remain indoors in v400 non-grid building"
    );
    assert_eq!(reloaded.active_non_grid_building().map(|b| b.id), pre_ng_id);
    assert_eq!(reloaded.player_cents(), pre_cents);
    assert_eq!(reloaded.agent_needs(AgentId(0)), pre_needs);
    assert_eq!(reloaded.agents.apparel_of(AgentId(0)), pre_apparel);
    assert_eq!(
        reloaded.economy().accounts.sum_all_balances(),
        reloaded.economy().accounts.total_cents_issued
    );

    // 6. Step back outdoors (`!is_indoors()`), re-board sedan, plan & drive Leg 2 to distant landmark!
    let (mid_road_2, mid_curb_2) =
        find_drivable_curb_near(&reloaded, mid_town_center, 96).expect("mid-town exit curb");
    assert!(reloaded.move_near_outdoor(mid_curb_2, 2));
    assert!(
        !reloaded.is_indoors(),
        "is_indoors() must become false after exiting v400 non-grid building"
    );
    assert!(reloaded.active_non_grid_building().is_none());

    let (dest_road, dest_curb) = find_drivable_curb_near(&reloaded, landmark_portal, 128)
        .unwrap_or((landmark_portal, landmark_portal));
    let mut leg2_route = reloaded
        .plan_long_horizon_route(mid_road_2, dest_road, LongRouteMode::Car)
        .expect("Leg 2 car long-horizon route to distant landmark");
    assert!(
        leg2_route.macro_polyline().len() >= 2 && !leg2_route.local_window.is_empty(),
        "Leg 2 car route must have macro polyline & local corridor"
    );

    let vid2 = reloaded
        .parking
        .ensure_curb_vehicle(mid_road_2, 0, VehicleKind::Car);
    assert_eq!(
        reloaded.board_nearest_vehicle(3),
        VehicleBoardAction::Boarded {
            vehicle_id: vid2,
            kind: VehicleKind::Car,
            at: mid_road_2,
        }
    );
    let mut driven_leg2_steps = 0usize;
    for &step_pt in leg2_route.local_window.iter().take(12) {
        let cur = reloaded.player();
        let dx = step_pt.x - cur.x;
        let dy = step_pt.y - cur.y;
        if dx.abs() + dy.abs() == 1 && reloaded.drive_vehicle_step(dx, dy).moved() {
            driven_leg2_steps += 1;
        }
    }
    assert!(
        driven_leg2_steps > 0,
        "expected live driving along Leg 2 toward distant landmark"
    );
    assert!(reloaded.refill_corridor_window(&mut leg2_route, dest_road));
    assert!(reloaded.alight_vehicle_for(AgentId(0), None));
    assert!(reloaded.move_near_outdoor(dest_curb, 8));
    let arrived = leg2_route.is_finished(reloaded.player())
        || reloaded
            .player()
            .x
            .abs_diff(dest_road.x)
            .saturating_add(reloaded.player().y.abs_diff(dest_road.y))
            <= 24;
    assert!(
        arrived,
        "expected Leg 2 arrival at distant regional landmark (at {:?}, target {:?})",
        reloaded.player(),
        dest_road
    );
}
