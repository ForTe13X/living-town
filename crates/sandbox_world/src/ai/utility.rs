//! Layer 1 reactive interrupts + Layer 2 `UtilityScorer` with `+25%` commitment hysteresis.

#![warn(clippy::unwrap_used)]

use super::OpenVenueAvailability;
use super::affordances::AffordanceKind;
use super::traits::Traits;
use crate::agents::ApparelWearState;
use crate::clock::{ShiftTemplate, WorldClock};
use crate::needs::{CharacterDrivesPacked, ConditionFlags, DesireTag, NeedsPacked};
use serde::{Deserialize, Serialize};

/// `+25%` commitment hysteresis (`score * 5 / 4`) preventing AI goal flip-flopping.
pub const COMMITMENT_HYSTERESIS_NUM: i32 = 5;
pub const COMMITMENT_HYSTERESIS_DEN: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmergencyInterrupt {
    CriticalStarvation,
    CriticalDehydration,
    CriticalFatigue,
    Hypothermia,
    MedicalEmergency,
    AlarmTriggered,
    CriticalBladder,
    SevereExposure,
    SevereStress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntertainmentVenue {
    Cinema,
    Arcade,
    Bar,
    Cafe,
    Park,
    Library,
    Gym,
}

impl EntertainmentVenue {
    pub const ALL: [Self; 7] = [
        Self::Cinema,
        Self::Arcade,
        Self::Bar,
        Self::Cafe,
        Self::Park,
        Self::Library,
        Self::Gym,
    ];

    pub const fn to_affordance(self) -> AffordanceKind {
        match self {
            Self::Cinema => AffordanceKind::CinemaSeat,
            Self::Arcade => AffordanceKind::ArcadeCabinet,
            Self::Bar => AffordanceKind::BarCounter,
            Self::Cafe => AffordanceKind::CafeTable,
            Self::Park => AffordanceKind::ParkBench,
            Self::Library => AffordanceKind::Bookcase,
            Self::Gym => AffordanceKind::GymEquipment,
        }
    }

    pub const fn to_leisure_activity(self) -> LeisureActivity {
        match self {
            Self::Cinema | Self::Cafe => LeisureActivity::Restaurants,
            Self::Arcade => LeisureActivity::Gaming,
            Self::Bar => LeisureActivity::Partying,
            Self::Park => LeisureActivity::Sports,
            Self::Library => LeisureActivity::Reading,
            Self::Gym => LeisureActivity::Gyms,
        }
    }

    pub const fn typical_cost_cents(self) -> i64 {
        match self {
            Self::Cinema => 1_400,
            Self::Arcade => 800,
            Self::Bar => 1_800,
            Self::Cafe => 700,
            Self::Park => 0,
            Self::Library => 0,
            Self::Gym => 1_000,
        }
    }

    pub const fn is_open(self, venues: OpenVenueAvailability) -> bool {
        match self {
            Self::Cinema => venues.has_cinema,
            Self::Arcade => venues.has_arcade,
            Self::Bar => venues.has_bar,
            Self::Cafe => venues.has_cafe,
            Self::Park => venues.has_park,
            Self::Library => venues.has_library,
            Self::Gym => venues.has_gym,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeisureActivity {
    Gaming,
    Partying,
    Reading,
    Sports,
    Gyms,
    Shopping,
    Karaoke,
    Restaurants,
}

impl LeisureActivity {
    pub const ALL: [Self; 8] = [
        Self::Gaming,
        Self::Partying,
        Self::Reading,
        Self::Sports,
        Self::Gyms,
        Self::Shopping,
        Self::Karaoke,
        Self::Restaurants,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiGoal {
    Idle,
    MorningRoutine,
    PrepareBreakfast,
    EatMeal,
    CommuteToWork,
    WorkShift,
    BlackboardJob(u64),
    EveningLeisure(LeisureActivity),
    BedtimeRoutine,
    Sleep,
    SeekWarmth,
    SeekMedical,
    DrinkWater,
    UseRestroom,
    WashUp,
    SeekEntertainment(EntertainmentVenue),
    Socialize,
    ShopGroceries,
    ShopToiletries,
    DineOut,
    RelieveStress,
    DoLaundry,
    BuyApparel,
    AttendSchool,
    VisitLibrary,
    CivicErrand,
    CleanRestroom,
    RepairUtility,
    RestockShelf,
    TreatPatient,
    DispatchFreight,
    ReturnHome,
}

impl AiGoal {
    pub const fn to_desire_tag(self) -> DesireTag {
        match self {
            Self::Idle | Self::BedtimeRoutine | Self::Sleep => DesireTag::Rest,
            Self::SeekWarmth => DesireTag::SeekWarmth,
            Self::SeekMedical => DesireTag::SeekMedical,
            Self::RelieveStress => DesireTag::RelieveStress,
            Self::DoLaundry => DesireTag::DoLaundry,
            Self::BuyApparel => DesireTag::BuyApparel,
            Self::AttendSchool => DesireTag::AttendSchool,
            Self::VisitLibrary => DesireTag::VisitLibrary,
            Self::CivicErrand => DesireTag::CivicErrand,
            Self::CleanRestroom => DesireTag::CleanRestroom,
            Self::RepairUtility => DesireTag::RepairUtility,
            Self::RestockShelf => DesireTag::RestockShelf,
            Self::TreatPatient => DesireTag::TreatPatient,
            Self::DispatchFreight => DesireTag::DispatchFreight,
            Self::MorningRoutine | Self::WashUp => DesireTag::Wash,
            Self::PrepareBreakfast | Self::EatMeal => DesireTag::Eat,
            Self::DrinkWater => DesireTag::Drink,
            Self::UseRestroom => DesireTag::Restroom,
            Self::CommuteToWork | Self::ReturnHome => DesireTag::Commute,
            Self::WorkShift | Self::BlackboardJob(_) => DesireTag::Work,
            Self::ShopGroceries => DesireTag::ShopFood,
            Self::ShopToiletries => DesireTag::ShopToiletry,
            Self::DineOut | Self::EveningLeisure(LeisureActivity::Restaurants) => {
                DesireTag::DineOut
            }
            Self::EveningLeisure(LeisureActivity::Shopping) => DesireTag::ShopFood,
            Self::EveningLeisure(LeisureActivity::Partying) | Self::Socialize => {
                DesireTag::Socialize
            }
            Self::EveningLeisure(_) | Self::SeekEntertainment(_) => DesireTag::Entertainment,
        }
    }
}

/// Optional Wave 6 demographic, apparel, service availability, and active labor-duty context
/// passed to [`UtilityScorer::select_goal_with_profile`] without breaking legacy `UtilityContext`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UtilityProfileExt {
    pub age_years: u8,
    pub apparel: ApparelWearState,
    pub has_clinic: bool,
    pub has_laundromat: bool,
    pub has_clothing_shop: bool,
    pub has_school: bool,
    pub has_civic_bank_post: bool,
    pub has_dirty_restroom_duty: bool,
    pub has_utility_fault_duty: bool,
    pub has_freight_duty: bool,
    pub has_restock_duty: bool,
    pub has_clinic_staff_duty: bool,
    /// A signed shift can put the employee's weekend on different days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest_day: Option<bool>,
}

impl Default for UtilityProfileExt {
    fn default() -> Self {
        Self {
            age_years: 30,
            apparel: ApparelWearState::default(),
            has_clinic: true,
            has_laundromat: true,
            has_clothing_shop: true,
            has_school: true,
            has_civic_bank_post: true,
            has_dirty_restroom_duty: false,
            has_utility_fault_duty: false,
            has_freight_duty: false,
            has_restock_duty: false,
            has_clinic_staff_duty: false,
            rest_day: None,
        }
    }
}

impl UtilityProfileExt {
    pub fn from_drives(drives: CharacterDrivesPacked, open_venues: OpenVenueAvailability) -> Self {
        let mut apparel = ApparelWearState::default();
        if drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED) {
            apparel.soil_01 = 0.80;
        }
        if drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED) {
            apparel.wear_01 = 0.85;
        }
        Self {
            age_years: 30,
            apparel,
            has_clinic: true,
            has_laundromat: true,
            has_clothing_shop: open_venues.has_grocery || open_venues.has_toiletry_shop,
            has_school: open_venues.has_library,
            has_civic_bank_post: true,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtilityContext {
    pub clock: WorldClock,
    pub shift: ShiftTemplate,
    pub has_open_blackboard_job: Option<u64>,
    pub pantry_low: bool,
    pub alarm_ringing: bool,
    pub has_workplace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoredDecision {
    pub goal: AiGoal,
    pub score: i32,
    pub interrupt: Option<EmergencyInterrupt>,
    pub switched: bool,
}

pub struct UtilityScorer;

impl UtilityScorer {
    /// Layer 1 reactive interrupts check physiological emergencies and alarms before utility scoring.
    pub fn check_layer1_interrupt(
        needs: NeedsPacked,
        conditions: ConditionFlags,
        alarm_ringing: bool,
    ) -> Option<EmergencyInterrupt> {
        if needs.health <= 20 || conditions.has(ConditionFlags::FEVER) {
            Some(EmergencyInterrupt::MedicalEmergency)
        } else if needs.warmth <= 12 {
            Some(EmergencyInterrupt::Hypothermia)
        } else if needs.thirst >= 92 {
            Some(EmergencyInterrupt::CriticalDehydration)
        } else if needs.hunger >= 92 {
            Some(EmergencyInterrupt::CriticalStarvation)
        } else if needs.fatigue >= 96 {
            Some(EmergencyInterrupt::CriticalFatigue)
        } else if alarm_ringing {
            Some(EmergencyInterrupt::AlarmTriggered)
        } else {
            None
        }
    }

    /// Extended Layer 1 reactive interrupts including `CharacterDrivesPacked::bladder_critical()`.
    pub fn check_layer1_interrupt_with_drives(
        needs: NeedsPacked,
        drives: CharacterDrivesPacked,
        conditions: ConditionFlags,
        alarm_ringing: bool,
    ) -> Option<EmergencyInterrupt> {
        if needs.health <= 20 || conditions.has(ConditionFlags::FEVER) {
            Some(EmergencyInterrupt::MedicalEmergency)
        } else if needs.warmth <= 12 {
            Some(EmergencyInterrupt::Hypothermia)
        } else if drives.bladder_critical() {
            Some(EmergencyInterrupt::CriticalBladder)
        } else if needs.thirst >= 92 {
            Some(EmergencyInterrupt::CriticalDehydration)
        } else if needs.hunger >= 92 {
            Some(EmergencyInterrupt::CriticalStarvation)
        } else if needs.fatigue >= 96 {
            Some(EmergencyInterrupt::CriticalFatigue)
        } else if conditions.has(ConditionFlags::WET)
            && conditions.has(ConditionFlags::COLD)
            && needs.warmth <= 24
        {
            Some(EmergencyInterrupt::SevereExposure)
        } else if needs.stress >= 95 {
            Some(EmergencyInterrupt::SevereStress)
        } else if alarm_ringing {
            Some(EmergencyInterrupt::AlarmTriggered)
        } else {
            None
        }
    }

    pub fn score_leisure(
        activity: LeisureActivity,
        needs: NeedsPacked,
        traits: Traits,
        pantry_low: bool,
    ) -> i32 {
        let base = 400;
        let morale_need = i32::from(100u8.saturating_sub(needs.morale)) * 2;
        let stress_need = i32::from(needs.stress) * 2;
        match activity {
            LeisureActivity::Gaming => {
                base + morale_need + stress_need + Traits::bonus(traits.curiosity, 120)
                    - Traits::bonus(traits.sociability, 60)
            }
            LeisureActivity::Partying => {
                base + morale_need + Traits::bonus(traits.sociability, 160)
                    - Traits::bonus(traits.frugality, 50)
            }
            LeisureActivity::Reading => {
                base + stress_need
                    + Traits::bonus(traits.curiosity, 140)
                    + Traits::bonus(traits.frugality, 60)
            }
            LeisureActivity::Sports => {
                base + morale_need
                    + Traits::bonus(traits.health_conscious, 130)
                    + Traits::bonus(traits.sociability, 60)
                    - i32::from(needs.fatigue) * 3
            }
            LeisureActivity::Gyms => {
                base + Traits::bonus(traits.health_conscious, 160) + stress_need / 2
                    - i32::from(needs.fatigue) * 3
            }
            LeisureActivity::Shopping => {
                base + if pantry_low { 450 } else { 0 } - Traits::bonus(traits.frugality, 90)
                    + Traits::bonus(traits.sociability, 40)
            }
            LeisureActivity::Karaoke => {
                base + morale_need
                    + Traits::bonus(traits.sociability, 140)
                    + Traits::bonus(traits.night_owl, 80)
            }
            LeisureActivity::Restaurants => {
                base + i32::from(needs.hunger) * 4 + Traits::bonus(traits.sociability, 90)
                    - Traits::bonus(traits.frugality, 130)
            }
        }
    }

    /// Score all candidate goals and apply `+25%` commitment hysteresis to `current_goal`
    /// unless a Layer 1 interrupt forces immediate preemption.
    pub fn select_goal(
        current_goal: AiGoal,
        needs: NeedsPacked,
        conditions: ConditionFlags,
        traits: Traits,
        ctx: UtilityContext,
    ) -> ScoredDecision {
        if let Some(interrupt) = Self::check_layer1_interrupt(needs, conditions, ctx.alarm_ringing)
        {
            let goal = match interrupt {
                EmergencyInterrupt::CriticalStarvation => AiGoal::EatMeal,
                EmergencyInterrupt::CriticalDehydration => AiGoal::DrinkWater,
                EmergencyInterrupt::CriticalFatigue => AiGoal::Sleep,
                EmergencyInterrupt::Hypothermia | EmergencyInterrupt::SevereExposure => {
                    AiGoal::SeekWarmth
                }
                EmergencyInterrupt::MedicalEmergency => AiGoal::SeekMedical,
                EmergencyInterrupt::AlarmTriggered => AiGoal::MorningRoutine,
                EmergencyInterrupt::CriticalBladder => AiGoal::UseRestroom,
                EmergencyInterrupt::SevereStress => AiGoal::RelieveStress,
            };
            return ScoredDecision {
                goal,
                score: 10_000,
                interrupt: Some(interrupt),
                switched: goal != current_goal,
            };
        }

        let m = ctx.clock.minute_of_day;
        let wake_m = ctx.shift.wake_minute();
        let bed_m = ctx.shift.bedtime_minute();
        let is_weekend = ctx.clock.is_weekend();
        let in_work_window = !is_weekend && ctx.has_workplace && ctx.shift.is_work_window(m);
        let in_morning_window = (wake_m..wake_m.saturating_add(90)).contains(&m);
        let in_evening_window = (18 * 60..22 * 60 + 30).contains(&m)
            || (is_weekend && (9 * 60..22 * 60 + 30).contains(&m));
        let near_bedtime = m >= bed_m || m < wake_m;

        let mut candidates: Vec<(AiGoal, i32)> = Vec::with_capacity(14);
        candidates.push((AiGoal::Idle, 100));

        // Hunger / Meal
        let hunger_score = i32::from(needs.hunger) * 11 + if in_morning_window { 220 } else { 0 };
        candidates.push((AiGoal::EatMeal, hunger_score));

        // Thirst
        let thirst_score = i32::from(needs.thirst) * 10;
        candidates.push((AiGoal::DrinkWater, thirst_score));

        // Sleep / Fatigue / Bedtime
        let sleep_score = i32::from(needs.fatigue) * 10
            + if near_bedtime {
                450 - Traits::bonus(traits.night_owl, 80)
            } else {
                0
            };
        candidates.push((AiGoal::Sleep, sleep_score));

        if near_bedtime && needs.fatigue >= 40 {
            candidates.push((
                AiGoal::BedtimeRoutine,
                520 + i32::from(needs.fatigue) * 4 - Traits::bonus(traits.night_owl, 60),
            ));
        }

        // Morning routine
        if in_morning_window {
            let hygiene_need = i32::from(100u8.saturating_sub(needs.hygiene)) * 5;
            candidates.push((
                AiGoal::MorningRoutine,
                600 + hygiene_need + Traits::bonus(traits.health_conscious, 80),
            ));
            candidates.push((AiGoal::PrepareBreakfast, 580 + i32::from(needs.hunger) * 6));
        }

        // Work / Blackboard
        if in_work_window {
            let work_score = 720 + Traits::bonus(traits.industriousness, 120);
            candidates.push((AiGoal::WorkShift, work_score));
            if let Some(ticket_id) = ctx.has_open_blackboard_job {
                candidates.push((AiGoal::BlackboardJob(ticket_id), work_score + 80));
            }
        }

        // Warmth
        if needs.warmth < 30 {
            candidates.push((AiGoal::SeekWarmth, i32::from(50 - needs.warmth) * 18));
        }

        // Medical
        if conditions.any_medical() {
            candidates.push((AiGoal::SeekMedical, 900));
        }

        // Evening & Weekend Leisure across all 8 venues
        if in_evening_window {
            for activity in LeisureActivity::ALL {
                let s = Self::score_leisure(activity, needs, traits, ctx.pantry_low);
                candidates.push((AiGoal::EveningLeisure(activity), s));
            }
        }

        // Apply +25% commitment hysteresis to the active goal!
        let mut best_goal = AiGoal::Idle;
        let mut best_effective = i32::MIN;
        let mut best_raw = 0;

        for (goal, raw_score) in candidates {
            let effective = if goal == current_goal {
                (raw_score * COMMITMENT_HYSTERESIS_NUM) / COMMITMENT_HYSTERESIS_DEN
            } else {
                raw_score
            };
            if effective > best_effective {
                best_effective = effective;
                best_goal = goal;
                best_raw = raw_score;
            }
        }

        ScoredDecision {
            goal: best_goal,
            score: best_raw,
            interrupt: None,
            switched: best_goal != current_goal,
        }
    }

    /// Drive- & desire-aware Layer 1 + Layer 2 selector integrating `CharacterDrivesPacked`,
    /// personal wallet affordability, live venue availability, and `DesiringMachine` novelty decay
    /// while preserving `+25%` commitment hysteresis against goal flip-flopping.
    #[allow(clippy::too_many_arguments)]
    pub fn select_goal_with_drives(
        current_goal: AiGoal,
        needs: NeedsPacked,
        drives: CharacterDrivesPacked,
        conditions: ConditionFlags,
        traits: Traits,
        ctx: UtilityContext,
        wallet_cents: i64,
        open_venues: OpenVenueAvailability,
    ) -> ScoredDecision {
        let ext = UtilityProfileExt::from_drives(drives, open_venues);
        Self::select_goal_with_profile(
            current_goal,
            needs,
            drives,
            conditions,
            traits,
            ctx,
            wallet_cents,
            open_venues,
            ext,
        )
    }

    /// Full Wave 6 Layer 1 + Layer 2 utility scorer incorporating health/conditions (`SeekMedical`),
    /// `COLD`/`WET` exposure (`SeekWarmth`), daytime hygiene (`WashUp`), stress/comfort recovery
    /// (`RelieveStress`), soiled/worn apparel (`DoLaundry`/`BuyApparel`), age-stratified schooling
    /// & retiree civic life (`AttendSchool`/`VisitLibrary`/`CivicErrand`), and active labor duties.
    #[allow(clippy::too_many_arguments)]
    pub fn select_goal_with_profile(
        current_goal: AiGoal,
        needs: NeedsPacked,
        drives: CharacterDrivesPacked,
        conditions: ConditionFlags,
        traits: Traits,
        ctx: UtilityContext,
        wallet_cents: i64,
        open_venues: OpenVenueAvailability,
        ext: UtilityProfileExt,
    ) -> ScoredDecision {
        if let Some(interrupt) =
            Self::check_layer1_interrupt_with_drives(needs, drives, conditions, ctx.alarm_ringing)
        {
            let goal = match interrupt {
                EmergencyInterrupt::CriticalStarvation => AiGoal::EatMeal,
                EmergencyInterrupt::CriticalDehydration => AiGoal::DrinkWater,
                EmergencyInterrupt::CriticalFatigue => AiGoal::Sleep,
                EmergencyInterrupt::Hypothermia | EmergencyInterrupt::SevereExposure => {
                    AiGoal::SeekWarmth
                }
                EmergencyInterrupt::MedicalEmergency => AiGoal::SeekMedical,
                EmergencyInterrupt::AlarmTriggered => AiGoal::MorningRoutine,
                EmergencyInterrupt::CriticalBladder => AiGoal::UseRestroom,
                EmergencyInterrupt::SevereStress => AiGoal::RelieveStress,
            };
            return ScoredDecision {
                goal,
                score: 10_000,
                interrupt: Some(interrupt),
                switched: goal != current_goal,
            };
        }

        let m = ctx.clock.minute_of_day;
        let hour = (m / 60).min(23) as u8;
        let wake_m = ctx.shift.wake_minute();
        let bed_m = ctx.shift.bedtime_minute();
        let is_weekend = ext.rest_day.unwrap_or_else(|| ctx.clock.is_weekend());
        let is_youth = ext.age_years < 18;
        let is_retiree = ext.age_years >= 65;
        let in_work_window = !is_weekend
            && !is_youth
            && !is_retiree
            && ctx.has_workplace
            && ctx.shift.is_work_window(m);
        let in_morning_window = (wake_m..wake_m.saturating_add(90)).contains(&m);
        let in_evening_window = (17 * 60 + 30..22 * 60 + 30).contains(&m)
            || (is_weekend && (9 * 60..22 * 60 + 30).contains(&m));
        let near_bedtime = m >= bed_m || m < wake_m;

        let mut candidates: Vec<(AiGoal, i32)> = Vec::with_capacity(28);
        candidates.push((AiGoal::Idle, 100));

        // Restroom urgency before reaching critical threshold.
        if drives.bladder >= 55 {
            candidates.push((AiGoal::UseRestroom, i32::from(drives.bladder) * 12));
        }

        // Medical care for active clinical conditions (`FEVER`/`CUT`/`SPRAIN`) or depleted health.
        if (conditions.any_medical() || needs.health <= 60)
            && (ext.has_clinic || conditions.any_medical())
        {
            let health_deficit = i32::from(100u8.saturating_sub(needs.health));
            let cond_bonus = if conditions.any_medical() { 260 } else { 0 };
            candidates.push((AiGoal::SeekMedical, 880 + health_deficit * 7 + cond_bonus));
        }

        // Thermal shelter / drying for `COLD`, `WET`, or low warmth.
        if conditions.has(ConditionFlags::COLD)
            || conditions.has(ConditionFlags::WET)
            || needs.warmth < 35
        {
            let cold_deficit = i32::from(50u8.saturating_sub(needs.warmth));
            let mut warmth_score = cold_deficit * 18;
            if conditions.has(ConditionFlags::COLD) {
                warmth_score += 340;
            }
            if conditions.has(ConditionFlags::WET) {
                warmth_score += 280;
            }
            candidates.push((AiGoal::SeekWarmth, warmth_score.max(760)));
        }

        // Daytime hygiene / washing up (`hygiene < 45` strongly triggers WashUp during the day).
        let hygiene_deficit = i32::from(100u8.saturating_sub(needs.hygiene));
        if needs.hygiene < 45 && !near_bedtime {
            candidates.push((
                AiGoal::WashUp,
                680 + hygiene_deficit * 8 + Traits::bonus(traits.health_conscious, 80),
            ));
        } else if needs.hygiene < 55 {
            candidates.push((
                AiGoal::WashUp,
                hygiene_deficit * 9 + Traits::bonus(traits.health_conscious, 80),
            ));
        }

        // Stress & comfort recovery (`stress >= 68` or `comfort <= 30`).
        if needs.stress >= 68 || drives.comfort <= 30 {
            let stress_part = i32::from(needs.stress.saturating_sub(50)) * 12;
            let comfort_part = i32::from(50u8.saturating_sub(drives.comfort)) * 10;
            candidates.push((
                AiGoal::RelieveStress,
                640 + stress_part + comfort_part + Traits::bonus(traits.health_conscious, 40),
            ));
        }

        // Soiled garments -> DoLaundry; worn garments -> BuyApparel.
        let laundry_due = ext.apparel.needs_laundry()
            || drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED);
        if laundry_due && !near_bedtime && ext.has_laundromat {
            let soil_pct = ((ext.apparel.soil_01.clamp(0.0, 1.0) * 100.0) as i32).max(70);
            candidates.push((AiGoal::DoLaundry, 660 + soil_pct * 3));
        }
        let apparel_due = ext.apparel.needs_replacement()
            || drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED);
        if apparel_due && !near_bedtime && ext.has_clothing_shop && wallet_cents >= 1_200 {
            let wear_pct = ((ext.apparel.wear_01.clamp(0.0, 1.0) * 100.0) as i32).max(75);
            candidates.push((AiGoal::BuyApparel, 640 + wear_pct * 3));
        }

        // Hunger / Meal / Dining out.
        let hunger_score = i32::from(needs.hunger) * 11 + if in_morning_window { 220 } else { 0 };
        candidates.push((AiGoal::EatMeal, hunger_score));
        if open_venues.has_diner
            && wallet_cents >= 1_500
            && needs.hunger >= 45
            && (in_evening_window || (11 * 60 + 30..14 * 60).contains(&m))
        {
            let dine_score = i32::from(needs.hunger) * 10
                + i32::from(100u8.saturating_sub(drives.social)) * 3
                + Traits::bonus(traits.sociability, 110)
                - Traits::bonus(traits.frugality, 130);
            candidates.push((AiGoal::DineOut, dine_score));
        }

        // Thirst.
        candidates.push((AiGoal::DrinkWater, i32::from(needs.thirst) * 10));

        // Shopping (groceries & toiletries) when needed, open, and affordable.
        if ctx.pantry_low && open_venues.has_grocery && wallet_cents >= 800 && !near_bedtime {
            candidates.push((AiGoal::ShopGroceries, 760 + i32::from(needs.hunger) * 3));
        }
        if (drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_SHOPPING_NEEDED)
            || needs.hygiene < 40)
            && open_venues.has_toiletry_shop
            && wallet_cents >= 500
            && !near_bedtime
        {
            candidates.push((AiGoal::ShopToiletries, 700 + hygiene_deficit * 3));
        }

        // Sleep / Fatigue / Bedtime modulated by cumulative sleep_debt.
        let sleep_score = i32::from(needs.fatigue) * 10
            + i32::from(drives.sleep_debt) * 2
            + if near_bedtime {
                450 - Traits::bonus(traits.night_owl, 80)
            } else {
                0
            };
        candidates.push((AiGoal::Sleep, sleep_score));

        if near_bedtime && needs.fatigue >= 40 {
            candidates.push((
                AiGoal::BedtimeRoutine,
                520 + i32::from(needs.fatigue) * 4 - Traits::bonus(traits.night_owl, 60),
            ));
        }

        // Morning routine.
        if in_morning_window {
            candidates.push((
                AiGoal::MorningRoutine,
                600 + hygiene_deficit * 5 + Traits::bonus(traits.health_conscious, 80),
            ));
            candidates.push((AiGoal::PrepareBreakfast, 580 + i32::from(needs.hunger) * 6));
        }

        // Demographic daytime tracks: Youth -> School/Library (0 factory shifts),
        // Retirees -> CivicErrand/VisitLibrary (0 factory shifts), Adults -> Work & Labor duties.
        if is_youth {
            if !is_weekend && (8 * 60..15 * 60).contains(&m) && ext.has_school {
                candidates.push((
                    AiGoal::AttendSchool,
                    820 + Traits::bonus(traits.curiosity, 90),
                ));
            } else if ((15 * 60..20 * 60).contains(&m)
                || (is_weekend && (10 * 60..19 * 60).contains(&m)))
                && open_venues.has_library
            {
                candidates.push((
                    AiGoal::VisitLibrary,
                    580 + Traits::bonus(traits.curiosity, 130),
                ));
            }
        } else if is_retiree {
            if (9 * 60..17 * 60).contains(&m) {
                if ext.has_civic_bank_post {
                    candidates.push((
                        AiGoal::CivicErrand,
                        560 + Traits::bonus(traits.frugality, 80),
                    ));
                }
                if open_venues.has_library {
                    candidates.push((
                        AiGoal::VisitLibrary,
                        550 + Traits::bonus(traits.curiosity, 120),
                    ));
                }
            }
        } else if in_work_window {
            let work_score = 720 + Traits::bonus(traits.industriousness, 120);
            candidates.push((AiGoal::WorkShift, work_score));
            if let Some(ticket_id) = ctx.has_open_blackboard_job {
                candidates.push((AiGoal::BlackboardJob(ticket_id), work_score + 80));
            }
            if ext.has_clinic_staff_duty {
                candidates.push((AiGoal::TreatPatient, work_score + 160));
            }
            if ext.has_utility_fault_duty {
                candidates.push((AiGoal::RepairUtility, work_score + 150));
            }
            if ext.has_dirty_restroom_duty {
                candidates.push((AiGoal::CleanRestroom, work_score + 130));
            }
            if ext.has_freight_duty {
                candidates.push((AiGoal::DispatchFreight, work_score + 120));
            }
            if ext.has_restock_duty {
                candidates.push((AiGoal::RestockShelf, work_score + 110));
            }
        } else if (9 * 60..17 * 60).contains(&m) && !near_bedtime {
            if ext.has_civic_bank_post {
                candidates.push((
                    AiGoal::CivicErrand,
                    430 + Traits::bonus(traits.frugality, 70),
                ));
            }
            if open_venues.has_library {
                candidates.push((
                    AiGoal::VisitLibrary,
                    420 + Traits::bonus(traits.curiosity, 110),
                ));
            }
        }

        // Evening & Weekend Desiring-Machine Entertainment & Socializing.
        if in_evening_window && !near_bedtime {
            let desire_pick = super::evaluate_agent_desire(
                needs,
                drives,
                wallet_cents,
                hour,
                traits,
                open_venues,
            );
            candidates.push((desire_pick.goal, desire_pick.score));

            let loneliness = i32::from(100u8.saturating_sub(drives.social));
            if loneliness >= 25
                && (open_venues.has_cafe || open_venues.has_bar || open_venues.has_park)
            {
                candidates.push((
                    AiGoal::Socialize,
                    380 + loneliness * 6 + Traits::bonus(traits.sociability, 150),
                ));
            }
        }

        // Apply +25% commitment hysteresis to the active goal!
        let mut best_goal = AiGoal::Idle;
        let mut best_effective = i32::MIN;
        let mut best_raw = 0;

        for (goal, raw_score) in candidates {
            let effective = if goal == current_goal {
                (raw_score * COMMITMENT_HYSTERESIS_NUM) / COMMITMENT_HYSTERESIS_DEN
            } else {
                raw_score
            };
            if effective > best_effective {
                best_effective = effective;
                best_goal = goal;
                best_raw = raw_score;
            }
        }

        ScoredDecision {
            goal: best_goal,
            score: best_raw,
            interrupt: None,
            switched: best_goal != current_goal,
        }
    }
}
