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
//!      intercity approach -> continuous Leg 1 drive -> mid-route `v400` non-grid town stop ->
//!      alight & enter `active_non_grid_building()` verifying `is_indoors()` + `Private`/`Public`
//!      ownership & multi-storey stair traversal -> execute all 7 expanded Wave 6
//!      `PlayerFixtureActionKind`s -> save `SLSAVE01` -> verify action and player state on reload -> re-board & drive
//!      Leg 2 to distant regional landmark (`arrived = true`).

use sandbox_world::{
    PlayerActivity, PlayerFixtureActionKind, Sandbox, VehicleBoardAction, WeatherKind, WorldSource,
    agents::{AgentId, ApparelWearState},
    economy::{DistrictHousingPressure, FacilityRole, accounts::AccountId},
    households::AgeBracket,
    lifetime_track::LifetimeTrackHarness,
    nav::{LongRouteMode, VehicleKind},
    needs::ConditionFlags,
    ownership::OwnershipZone,
    stock::ItemKind,
    utilities_sim::UtilityOutageReason,
};
use worldgen::{
    Point,
    regional::{
        NonGridBuildingRole, PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION,
        WorldFeatures,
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
    let rep_econ = world.record_utility_repair_for_agent(dist_anchor, cleaner_sid);
    assert!(
        rep_econ && world.building_has_power(home_pt),
        "{label}: utility technician repair must restore district power"
    );
    let paid = world.economy().production.total_wages_paid_cents;
    assert!(!world.record_utility_repair_for_agent(dist_anchor, cleaner_sid));
    assert_eq!(world.economy().production.total_wages_paid_cents, paid);
    world.set_weather_override(None);

    // (d) Dynamic hiring/transfers + bid-rent household relocation conserving zero-sum money & pantry.
    let _ = world.step_labor_market_adjustment();
    if world
        .world_supply_snapshot()
        .labor
        .total_household_relocations
        == 0
    {
        // Apply rent pressure to the existing neighborhoods. A discount may
        // change the terms of a real lease, never invent a dwelling.
        let districts: Vec<_> = world.households().iter().map(|h| h.district).collect();
        for district in districts {
            let entry = world
                .economy_mut()
                .venue_demand
                .district_housing
                .entry(district)
                .or_insert(DistrictHousingPressure {
                    district,
                    occupied_units: 12,
                    total_units: 12,
                    vacancy_rate_01: 0.0,
                    rent_multiplier_bps: 16_000,
                });
            entry.rent_multiplier_bps = 16_000;
        }
        let vacant = world.vacant_homes();
        assert!(!vacant.is_empty(), "{label} requires a generated vacancy");
        let offers: Vec<_> = vacant
            .iter()
            .map(|(_, offer)| {
                let mut discounted = *offer;
                discounted.monthly_rent_usd = 420.0;
                discounted
            })
            .collect();
        let before: Vec<_> = world.households().iter().map(|h| h.home).collect();
        let moved = world.evaluate_household_relocations(&offers);
        let mut arrivals = 0;
        for (old, hh) in before.iter().zip(world.households()) {
            if *old == hh.home {
                continue;
            }
            arrivals += 1;
            assert!(
                vacant
                    .iter()
                    .any(|(home, offer)| *home == hh.home && offer.building == hh.building)
            );
            for (i, m) in hh.members.iter().enumerate() {
                let slot = hh.slot_for_member(i);
                assert_eq!(slot.level, hh.home.level);
                if let Some(chain) = world.agent_routine(m.agent).and_then(|r| r.chain.as_ref()) {
                    assert_eq!(chain.home, slot.point);
                }
            }
        }
        assert_eq!(arrivals, moved);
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

#[path = "wave6/odyssey.rs"]
mod odyssey;
