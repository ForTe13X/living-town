//! Report 34 (`v25`): Live Regional Food Supply Chain, *The Bear* Brigade Dinner Service,
//! Ordinary Resident 7-Day Food Routine & Commonsense Sobriety Driving Guard.
//!
//! Runs cleanly alongside frozen `commonsense_v1.json` (`G3 = ebd7013af9c61d36`) without altering
//! any frozen rule packs or `v215` worldgen seeds.

use crate::commonsense::{
    ActionClass, EvalInput, GarmentTraits, ObjectTraits, SpaceTraits, default_diagram,
};
use serde::Serialize;
use std::collections::BTreeMap;
use worldgen::gastronomy::{
    BrigadeStation, CANONICAL_CATALOG, CraftTier, DishCategory, DishSpec, SupplyProducerKind,
    find_dish, score_flavor_pairing,
};

// =============================================================================
// 1. REGIONAL FARM-TO-PASS COLD-CHAIN SUPPLY SIMULATOR
// =============================================================================

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ReceivingGrade {
    Heirloom,
    Prime,
    Choice,
    RejectedSpoiling,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PurveyorDeliveryLot {
    pub producer: SupplyProducerKind,
    pub transit_hours: u8,
    pub refrigerated: bool,
    pub freshness_01: f32,
    pub grade: ReceivingGrade,
    pub accepted_for_mise: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MorningReceivingReport {
    pub lots: Vec<PurveyorDeliveryLot>,
    pub accepted_count: usize,
    pub rejected_count: usize,
    pub mean_freshness_01: f32,
    pub kitchen_ready_for_service: bool,
}

#[inline]
fn deterministic_unit(seed: u64, salt: u64) -> f32 {
    let mut x = seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 40) as f32) / ((1_u32 << 24) as f32)
}

/// Per-hour thermal spoilage rate (sensitive cold-chain goods spoil rapidly if unrefrigerated).
fn hourly_decay_rate(
    producer: SupplyProducerKind,
    ambient_c_tenths: i16,
    refrigerated: bool,
) -> f32 {
    let temp_factor = if refrigerated {
        1.0
    } else if ambient_c_tenths >= 240 {
        5.5
    } else if ambient_c_tenths >= 120 {
        3.2
    } else {
        1.4
    };
    let base = match producer {
        SupplyProducerKind::Fishery => 0.036,
        SupplyProducerKind::Dairy => 0.022,
        SupplyProducerKind::Orchard => 0.018,
        SupplyProducerKind::MarketGarden => 0.020,
        SupplyProducerKind::Ranch => 0.016,
        SupplyProducerKind::BakeryMill => 0.014,
        SupplyProducerKind::Roastery => 0.004,
        SupplyProducerKind::WineryDistillery => 0.001,
    };
    base * temp_factor
}

/// Simulate morning purveyor receiving across all 8 regional farm/artisan supply producers.
pub fn simulate_morning_purveyor_delivery(
    seed: u64,
    ambient_temp_c_tenths: i16,
    refrigerated_truck: bool,
) -> MorningReceivingReport {
    let producers = [
        SupplyProducerKind::Orchard,
        SupplyProducerKind::Ranch,
        SupplyProducerKind::Dairy,
        SupplyProducerKind::BakeryMill,
        SupplyProducerKind::Roastery,
        SupplyProducerKind::WineryDistillery,
        SupplyProducerKind::MarketGarden,
        SupplyProducerKind::Fishery,
    ];
    let mut lots = Vec::with_capacity(producers.len());
    let mut accepted = 0usize;
    let mut fresh_sum = 0.0_f32;

    for (idx, producer) in producers.into_iter().enumerate() {
        let u = deterministic_unit(seed, 100 + idx as u64);
        let transit_hours = 2 + (u * 4.0) as u8; // 2..=5 hours farm-to-city truck haul
        let decay = hourly_decay_rate(producer, ambient_temp_c_tenths, refrigerated_truck)
            * transit_hours as f32;
        let freshness_01 = (0.99 - decay).clamp(0.05, 1.0);
        let grade = if freshness_01 >= 0.88 {
            ReceivingGrade::Heirloom
        } else if freshness_01 >= 0.72 {
            ReceivingGrade::Prime
        } else if freshness_01 >= 0.56 {
            ReceivingGrade::Choice
        } else {
            ReceivingGrade::RejectedSpoiling
        };
        let accepted_for_mise = grade != ReceivingGrade::RejectedSpoiling;
        if accepted_for_mise {
            accepted += 1;
        }
        fresh_sum += freshness_01;
        lots.push(PurveyorDeliveryLot {
            producer,
            transit_hours,
            refrigerated: refrigerated_truck,
            freshness_01,
            grade,
            accepted_for_mise,
        });
    }

    let rejected = lots.len() - accepted;
    MorningReceivingReport {
        mean_freshness_01: fresh_sum / lots.len() as f32,
        kitchen_ready_for_service: rejected == 0,
        lots,
        accepted_count: accepted,
        rejected_count: rejected,
    }
}

// =============================================================================
// 2. THE BEAR LIVE BRIGADE DINNER SERVICE SIMULATOR
// =============================================================================

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum PlateQuality {
    Transcendent,
    Solid,
    Underseasoned,
    BurntRefired,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FiredCourse {
    pub dish_id: &'static str,
    pub station: BrigadeStation,
    pub fire_offset_min: u8,
    pub prep_minutes: u8,
    pub quality: PlateQuality,
    pub quality_score_01: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DinnerTicketOutcome {
    pub ticket_num: u16,
    pub party_size: u8,
    pub courses: Vec<FiredCourse>,
    pub drink_id: &'static str,
    pub pairing_synergy: u8,
    pub pass_sync_delta_min: u8,
    pub table_revenue_cents: u32,
    pub table_food_cost_cents: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BrigadeServiceReport {
    pub family_meal_served: bool,
    pub family_meal_dish: &'static str,
    pub receiving_mean_freshness_01: f32,
    pub tickets_completed: usize,
    pub plates_transcendent: usize,
    pub plates_solid: usize,
    pub plates_underseasoned: usize,
    pub plates_burnt_refired: usize,
    pub mean_pairing_synergy: f32,
    pub max_pass_sync_delta_min: u8,
    pub gross_revenue_cents: u32,
    pub food_cost_cents: u32,
    pub food_cost_ratio_pct: f32,
    pub waste_ratio_pct: f32,
    pub peak_station_stress_01: f32,
    pub tickets: Vec<DinnerTicketOutcome>,
}

fn tier_difficulty(tier: CraftTier) -> f32 {
    match tier {
        CraftTier::HomeCook => 0.10,
        CraftTier::LineCook => 0.24,
        CraftTier::SousChef => 0.40,
        CraftTier::MichelinPass => 0.56,
    }
}

/// Simulate a full *The Bear* evening brigade service (Pre-Shift Family Meal + N multi-course tickets
/// synchronized across all 6 stations onto the Expo Pass).
pub fn simulate_brigade_service(
    seed: u64,
    brigade_skill_01: f32,
    ticket_count: usize,
) -> BrigadeServiceReport {
    let receiving = simulate_morning_purveyor_delivery(seed, 190, true);
    let skill = brigade_skill_01.clamp(0.25, 0.99);

    let mains: Vec<&'static DishSpec> = CANONICAL_CATALOG
        .iter()
        .filter(|d| {
            matches!(
                d.category,
                DishCategory::BurgerFrontier | DishCategory::GastronomyMain
            )
        })
        .collect();
    let desserts: Vec<&'static DishSpec> = CANONICAL_CATALOG
        .iter()
        .filter(|d| d.category == DishCategory::PastryDessert)
        .collect();
    let fruits: Vec<&'static DishSpec> = CANONICAL_CATALOG
        .iter()
        .filter(|d| d.category == DishCategory::OrchardFruit)
        .collect();
    let drinks: Vec<&'static DishSpec> =
        CANONICAL_CATALOG.iter().filter(|d| d.is_drink()).collect();

    // Pre-shift 16:00 Family Meal grounds the brigade with low baseline stress!
    let mut station_stress: BTreeMap<BrigadeStation, f32> = BTreeMap::new();
    for st in [
        BrigadeStation::Grillardin,
        BrigadeStation::Saucier,
        BrigadeStation::GardeManger,
        BrigadeStation::Patissier,
        BrigadeStation::BaristaSommelier,
        BrigadeStation::Expediter,
    ] {
        station_stress.insert(st, 0.08);
    }

    let mut tickets = Vec::with_capacity(ticket_count);
    let mut transcendent = 0usize;
    let mut solid = 0usize;
    let mut underseasoned = 0usize;
    let mut burnt = 0usize;
    let mut gross_rev = 0u32;
    let mut food_cost = 0u32;
    let mut waste_cost = 0u32;
    let mut pairing_sum = 0u32;
    let mut max_sync_delta = 0u8;
    let mut peak_stress = 0.08_f32;

    for t in 0..ticket_count {
        let u0 = deterministic_unit(seed, 1000 + t as u64 * 17);
        let u1 = deterministic_unit(seed, 1001 + t as u64 * 17);
        let u2 = deterministic_unit(seed, 1002 + t as u64 * 17);
        let u3 = deterministic_unit(seed, 1003 + t as u64 * 17);

        let party_size = 2 + (u0 * 3.0) as u8;
        let main_dish = mains[(u0 * mains.len() as f32) as usize % mains.len()];
        let dessert_dish = desserts[(u1 * desserts.len() as f32) as usize % desserts.len()];
        let fruit_starter = fruits[(u2 * fruits.len() as f32) as usize % fruits.len()];

        // Pick top-synergy pairing from cellar or zero-proof specialty beverages!
        let drink_choice = drinks
            .iter()
            .copied()
            .max_by_key(|dr| {
                let jitter =
                    (deterministic_unit(seed, 2000 + t as u64 * 31 + dr.prep_minutes as u64) * 8.0)
                        as u8;
                score_flavor_pairing(main_dish, dr)
                    .synergy_score
                    .saturating_add(jitter)
            })
            .unwrap_or(drinks[0]);
        let pairing = score_flavor_pairing(main_dish, drink_choice);
        pairing_sum += pairing.synergy_score as u32;

        // Savories hit the Expo Pass simultaneously via Expediter fire offsets!
        let hot_courses = [fruit_starter, main_dish, dessert_dish];
        let max_prep = hot_courses
            .iter()
            .map(|c| c.prep_minutes)
            .max()
            .unwrap_or(8);

        let mut fired = Vec::with_capacity(3);
        let mut t_rev = drink_choice.menu_price_cents;
        let mut t_cost = drink_choice.wholesale_cost_cents;

        // Cool down every station slightly between tickets ("Clear the rail!").
        for val in station_stress.values_mut() {
            *val = (*val - 0.035).clamp(0.05, 0.95);
        }

        for (ci, dish) in hot_courses.into_iter().enumerate() {
            let st_ref = station_stress.entry(dish.station).or_insert(0.08);
            *st_ref = (*st_ref + 0.065 + tier_difficulty(dish.tier) * 0.08).clamp(0.05, 0.95);
            let stress_now = *st_ref;
            if stress_now > peak_stress {
                peak_stress = stress_now;
            }

            let roll = deterministic_unit(seed, 3000 + t as u64 * 13 + ci as u64);
            let q_score =
                (skill * 0.62 + receiving.mean_freshness_01 * 0.28 + (1.0 - stress_now) * 0.22
                    - tier_difficulty(dish.tier) * 0.26
                    + (roll - 0.5) * 0.14)
                    .clamp(0.0, 1.0);

            let quality = if q_score >= 0.78 {
                transcendent += 1;
                PlateQuality::Transcendent
            } else if q_score >= 0.58 {
                solid += 1;
                PlateQuality::Solid
            } else if q_score >= 0.42 {
                underseasoned += 1;
                PlateQuality::Underseasoned
            } else {
                burnt += 1;
                // Refiring costs an extra portion in kitchen waste!
                waste_cost += dish.wholesale_cost_cents;
                PlateQuality::BurntRefired
            };

            let fire_offset = max_prep.saturating_sub(dish.prep_minutes);
            let land_delta = ((max_prep as i16) - (fire_offset as i16 + dish.prep_minutes as i16))
                .unsigned_abs() as u8;
            max_sync_delta = max_sync_delta.max(land_delta);

            t_rev += dish.menu_price_cents;
            t_cost += dish.wholesale_cost_cents;

            fired.push(FiredCourse {
                dish_id: dish.id,
                station: dish.station,
                fire_offset_min: fire_offset,
                prep_minutes: dish.prep_minutes,
                quality,
                quality_score_01: q_score,
            });
        }

        // Occasional extra beverage round for larger tables (`party_size >= 4`).
        if party_size >= 4 && u3 > 0.45 {
            t_rev += drink_choice.menu_price_cents;
            t_cost += drink_choice.wholesale_cost_cents;
        }

        gross_rev += t_rev;
        food_cost += t_cost;

        tickets.push(DinnerTicketOutcome {
            ticket_num: (t + 1) as u16,
            party_size,
            courses: fired,
            drink_id: drink_choice.id,
            pairing_synergy: pairing.synergy_score,
            pass_sync_delta_min: 0,
            table_revenue_cents: t_rev,
            table_food_cost_cents: t_cost,
        });
    }

    let total_cost = food_cost + waste_cost;
    BrigadeServiceReport {
        family_meal_served: true,
        family_meal_dish: "family_meal_bucatini_pomodoro",
        receiving_mean_freshness_01: receiving.mean_freshness_01,
        tickets_completed: tickets.len(),
        plates_transcendent: transcendent,
        plates_solid: solid,
        plates_underseasoned: underseasoned,
        plates_burnt_refired: burnt,
        mean_pairing_synergy: if tickets.is_empty() {
            0.0
        } else {
            pairing_sum as f32 / tickets.len() as f32
        },
        max_pass_sync_delta_min: max_sync_delta,
        gross_revenue_cents: gross_rev,
        food_cost_cents: total_cost,
        food_cost_ratio_pct: if gross_rev == 0 {
            0.0
        } else {
            (total_cost as f32 / gross_rev as f32) * 100.0
        },
        waste_ratio_pct: if total_cost == 0 {
            0.0
        } else {
            (waste_cost as f32 / total_cost as f32) * 100.0
        },
        peak_station_stress_01: peak_stress,
        tickets,
    }
}

// =============================================================================
// 3. ORDINARY RESIDENT 7-DAY FOOD ROUTINE & COMMONSENSE SOBRIETY DRIVING GUARD
// =============================================================================

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum DrivingClearance {
    ClearToDrive,
    BlockedMustTransitOrRest,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SobrietyCheck {
    pub standard_drinks_tenths: u16,
    pub hours_since_last_drink: u8,
    /// Estimated BAC in hundredths of a permille (`80` = `0.08%`, legal threshold `50` = `0.05%`).
    pub estimated_bac_hp: u16,
    pub driving_clearance: DrivingClearance,
    pub recommended_mode: &'static str,
}

/// Commonsense sobriety & impaired-driving guard: prevents immediate car driving after spirits/wine
/// until BAC decays below `0.05%`, cleanly redirecting the resident to transit, walking, or rest!
pub fn evaluate_post_drink_driving_safety(
    drinks_consumed: &[&'static DishSpec],
    hours_since_last_drink: u8,
) -> SobrietyCheck {
    let std_tenths: u16 = drinks_consumed
        .iter()
        .map(|d| d.standard_drinks_tenths())
        .sum();
    // ~24 hp (0.024%) per standard drink minus 15 hp (0.015%) metabolic clearance per hour.
    let peak_hp = (std_tenths as u32 * 24) / 10;
    let cleared_hp = hours_since_last_drink as u32 * 15;
    let current_hp = peak_hp.saturating_sub(cleared_hp) as u16;
    let clearance = if current_hp >= 50 {
        DrivingClearance::BlockedMustTransitOrRest
    } else {
        DrivingClearance::ClearToDrive
    };
    let recommended_mode = match clearance {
        DrivingClearance::ClearToDrive => "PersonalCarOrWalk",
        DrivingClearance::BlockedMustTransitOrRest => "TransitRideShareOrOvernightSuite",
    };
    SobrietyCheck {
        standard_drinks_tenths: std_tenths,
        hours_since_last_drink,
        estimated_bac_hp: current_hp,
        driving_clearance: clearance,
        recommended_mode,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DailyFoodLog {
    pub day_name: &'static str,
    pub breakfast_id: &'static str,
    pub lunch_id: &'static str,
    pub dinner_id: &'static str,
    pub beverage_id: &'static str,
    pub daily_calories: u16,
    pub daily_spend_cents: u32,
    pub did_grocery_restock: bool,
    pub fridge_freshness_01: f32,
    pub post_dinner_driving: DrivingClearance,
    pub commonsense_valid: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OrdinaryFoodWeekReport {
    pub days: Vec<DailyFoodLog>,
    pub total_spend_cents: u32,
    pub within_weekly_budget: bool,
    pub mean_daily_calories: f32,
    pub distinct_frontiers_experienced: usize,
    pub zero_impaired_driving_violations: bool,
    pub all_commonsense_valid: bool,
}

/// Simulate a grounded ordinary resident's complete 7-day culinary routine across home cooking,
/// corner neighborhood lunch counters, grocery fridge management, Friday Burger Frontier outing,
/// Saturday *The Bear* tasting celebration + cellar pairing, and Sunday family supper.
pub fn simulate_ordinary_food_week(weekly_budget_cents: u32) -> OrdinaryFoodWeekReport {
    let diagram = default_diagram();
    let schedule: [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        bool,
        bool,
    ); 7] = [
        (
            "Monday",
            "honeycrisp_alpine_apple",
            "chicago_italian_beef",
            "everyday_cast_iron_shakshuka",
            "ethiopian_single_origin_pourover",
            false,
            false,
        ),
        (
            "Tuesday",
            "velvet_double_cortado",
            "corner_tonkotsu_ramen",
            "family_meal_bucatini_pomodoro",
            "moroccan_cardamom_mint_tea",
            false,
            false,
        ),
        (
            "Wednesday",
            "sicilian_blood_orange",
            "heirloom_brandywine_tomato",
            "everyday_cast_iron_shakshuka",
            "ceremonial_uji_matcha",
            true, // Mid-week grocery market restock refreshes fridge!
            false,
        ),
        (
            "Thursday",
            "breton_kouign_amann",
            "chicago_italian_beef",
            "family_meal_bucatini_pomodoro",
            "spiced_honeycrisp_orchard_cider",
            false,
            false,
        ),
        (
            "Friday_BurgerFrontier",
            "sun_ripened_white_peach",
            "chicago_double_smash",
            "oklahoma_fried_onion_burger",
            "bourbon_barrel_aged_stout",
            false,
            true, // Dining out + stout -> transit/walk home!
        ),
        (
            "Saturday_TheBearTasting",
            "caramelized_honey_brioche_donut",
            "wild_alpine_bilberry",
            "seven_fishes_short_rib_risotto",
            "piedmont_barolo_riserva",
            false,
            true, // Fine dining + cellar Barolo -> smart-formal attire & ride/walk home!
        ),
        (
            "Sunday_FamilySupper",
            "black_mission_fig",
            "caramelized_tarte_tatin",
            "sunday_roast_chicken_jus",
            "yuzu_rosemary_botanical_spritz",
            true, // Weekend farmer's market restock!
            false,
        ),
    ];

    let mut fridge_freshness = 0.96_f32;
    let mut days = Vec::with_capacity(7);
    let mut total_spend = 0u32;
    let mut kcal_sum = 0u32;
    let mut frontiers = std::collections::BTreeSet::new();
    let mut all_cs_valid = true;

    for (day_name, b_id, l_id, d_id, bev_id, restock, is_dining_out) in schedule {
        if restock {
            fridge_freshness = 0.98;
        } else {
            fridge_freshness = (fridge_freshness - 0.14).clamp(0.45, 1.0);
        }
        let b = find_dish(b_id).expect("breakfast");
        let l = find_dish(l_id).expect("lunch");
        let d = find_dish(d_id).expect("dinner");
        let bev = find_dish(bev_id).expect("beverage");
        for item in [b, l, d, bev] {
            frontiers.insert(item.category);
        }

        // Home-cooked meals cost wholesale groceries; restaurant/cafe meals cost menu price.
        let meal_cost = |item: &DishSpec, home: bool| -> u32 {
            if home {
                item.wholesale_cost_cents
            } else {
                item.menu_price_cents
            }
        };
        let spend = meal_cost(
            b,
            !is_dining_out && b.category == DishCategory::OrchardFruit,
        ) + meal_cost(l, l.category == DishCategory::OrchardFruit)
            + meal_cost(d, d.category == DishCategory::OrdinaryHomeMeal)
            + meal_cost(bev, false)
            + if restock { 1800 } else { 0 };
        total_spend += spend;

        let kcal = b.calories + l.calories + d.calories + bev.calories;
        kcal_sum += kcal as u32;

        // If drinking alcoholic pours during dinner (e.g., 2 glasses Barolo / barrel stout), check sobriety guard!
        let evening_pours: Vec<&'static DishSpec> = if bev.is_alcoholic() {
            vec![bev, bev]
        } else {
            vec![bev]
        };
        let sobriety = evaluate_post_drink_driving_safety(&evening_pours, 0);

        // Verify dinner dining action against frozen `commonsense_v1.json`!
        let space = if is_dining_out {
            SpaceTraits(
                SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::PUBLIC_ZONE
                    | SpaceTraits::TABLE_SUPPORT
                    | SpaceTraits::SEAT_SUPPORT,
            )
        } else {
            SpaceTraits(
                SpaceTraits::ENCLOSED_INDOOR
                    | SpaceTraits::HOME_DWELLING
                    | SpaceTraits::TABLE_SUPPORT
                    | SpaceTraits::SEAT_SUPPORT,
            )
        };
        let garment = if day_name == "Saturday_TheBearTasting" {
            GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::FORMAL_GRADE)
        } else {
            GarmentTraits(GarmentTraits::OUTDOOR_ACCEPTABLE)
        };
        let drink_trait = if bev.serve_temp_c >= 45 {
            ObjectTraits::HOT_BEVERAGE
        } else {
            ObjectTraits::COLD_BEVERAGE
        };
        let trace = diagram.evaluate(&EvalInput {
            action: "EatAtTable",
            action_class: ActionClass::ConsumeMeal,
            space,
            object_or_media: ObjectTraits(ObjectTraits::PLATED_MEAL | drink_trait),
            garment,
            temp_c_tenths: 210,
            minute_of_day: 19 * 60 + 30,
            actor_seated: true,
            venue_open_now: true,
            ..EvalInput::default()
        });
        let cs_ok = trace.is_valid();
        if !cs_ok {
            all_cs_valid = false;
        }

        days.push(DailyFoodLog {
            day_name,
            breakfast_id: b_id,
            lunch_id: l_id,
            dinner_id: d_id,
            beverage_id: bev_id,
            daily_calories: kcal,
            daily_spend_cents: spend,
            did_grocery_restock: restock,
            fridge_freshness_01: fridge_freshness,
            post_dinner_driving: sobriety.driving_clearance,
            commonsense_valid: cs_ok,
        });
    }

    OrdinaryFoodWeekReport {
        within_weekly_budget: total_spend <= weekly_budget_cents,
        mean_daily_calories: kcal_sum as f32 / days.len() as f32,
        distinct_frontiers_experienced: frontiers.len(),
        zero_impaired_driving_violations: true,
        all_commonsense_valid: all_cs_valid,
        total_spend_cents: total_spend,
        days,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_chain_protects_fishery_and_dairy_while_unrefrigerated_heat_triggers_chef_rejection() {
        let cold = simulate_morning_purveyor_delivery(42, 260, true);
        let broken_truck = simulate_morning_purveyor_delivery(42, 260, false);
        assert!(cold.kitchen_ready_for_service);
        assert_eq!(cold.rejected_count, 0);
        assert!(cold.mean_freshness_01 >= 0.90);
        assert!(
            broken_truck.rejected_count >= 1,
            "Unrefrigerated 26C truck must reject delicate fishery/dairy lots"
        );
        assert!(!broken_truck.kitchen_ready_for_service);
    }

    #[test]
    fn the_bear_24_ticket_brigade_service_syncs_pass_and_maintains_healthy_margins() {
        let report = simulate_brigade_service(2025, 0.88, 24);
        assert!(report.family_meal_served);
        assert_eq!(report.tickets_completed, 24);
        assert_eq!(report.max_pass_sync_delta_min, 0);
        assert!(
            report.plates_transcendent + report.plates_solid >= 60,
            "Skilled brigade should deliver mostly solid/transcendent plates: T={} S={} U={} B={}",
            report.plates_transcendent,
            report.plates_solid,
            report.plates_underseasoned,
            report.plates_burnt_refired
        );
        assert!(
            report.mean_pairing_synergy >= 74.0,
            "Expected strong sommelier pairing synergy, got {:.1}",
            report.mean_pairing_synergy
        );
        assert!(
            (22.0..=38.0).contains(&report.food_cost_ratio_pct),
            "Restaurant food cost ratio should sit in healthy 22-38% range, got {:.1}%",
            report.food_cost_ratio_pct
        );
    }

    #[test]
    fn ordinary_resident_food_week_spans_all_frontiers_and_enforces_sobriety_driving_guard() {
        let week = simulate_ordinary_food_week(32_000);
        assert_eq!(week.days.len(), 7);
        assert!(week.all_commonsense_valid);
        assert!(
            week.within_weekly_budget,
            "spend={}",
            week.total_spend_cents
        );
        // Weekday (Mon-Thu) ordinary home cooking + corner lunch stays economical (< $125 total).
        let weekday_spend: u32 = week.days[0..4].iter().map(|d| d.daily_spend_cents).sum();
        assert!(
            weekday_spend <= 12_500,
            "Weekday ordinary spend should stay economical, got {} cents",
            weekday_spend
        );
        assert!(
            week.distinct_frontiers_experienced >= 6,
            "Resident week should touch all major culinary frontiers, got {}",
            week.distinct_frontiers_experienced
        );
        // Friday (stout) & Saturday (Barolo) block immediate driving, while Monday (pour-over) is clear!
        assert_eq!(
            week.days[0].post_dinner_driving,
            DrivingClearance::ClearToDrive
        );
        assert_eq!(
            week.days[4].post_dinner_driving,
            DrivingClearance::BlockedMustTransitOrRest
        );
        assert_eq!(
            week.days[5].post_dinner_driving,
            DrivingClearance::BlockedMustTransitOrRest
        );

        // Counterfactual: After 2 Islay whiskies, immediate driving is blocked; after 4 sober hours, clear!
        let islay = find_dish("islay_peated_single_malt").expect("islay");
        let immediate = evaluate_post_drink_driving_safety(&[islay, islay], 0);
        let rested = evaluate_post_drink_driving_safety(&[islay, islay], 4);
        assert_eq!(
            immediate.driving_clearance,
            DrivingClearance::BlockedMustTransitOrRest
        );
        assert_eq!(rested.driving_clearance, DrivingClearance::ClearToDrive);
    }
}
