//! `v29c` Axiomatic Ontological Core (BFO / DOLCE + UN ISIC Rev.4 / ICATUS 2016 / COICOP 2018 /
//! WCO HS 2022 + Deleuze–Guattari Double-Pincer Assemblage Verification).
//!
//! Upgrades `sandbox_world::ontology` from passive observer telemetry into a formal,
//! machine-verifiable upper ontology enforcing eight structural axioms (`A01`–`A08`) over
//! every resident event, economic exchange, and 365-day trajectory anatomy without mutating
//! frozen `commonsense_v1.json` (`G3 = ebd7013af9c61d36`) or `atlas-42-v215.bin`.

#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use crate::commonsense::{
    ActionClass, EvalInput, GarmentTraits, ObjectTraits, SpaceTraits, default_diagram,
};
use crate::ontology::{IcatusDivision, IsicSection};

/// Basic Formal Ontology (BFO 2020) / DOLCE upper-level entity partition.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum UpperCategory {
    /// Enduring physical entity: Agent, Artifact, Building, Biome.
    IndependentContinuant,
    /// Inhering quality, role, disposition, skill, norm, or psychic drive.
    SpecificallyDependentContinuant,
    /// Process unfolding in time: Cooking, Commuting, Sleeping, Trading, Ritual.
    OccurrentProcess,
    /// Bounded temporal interval: Circadian slot, Day, Season, Biographical Epoch.
    TemporalRegion,
}

/// UN COICOP 2018 household individual consumption divisions (`01`–`13`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum CoicopDivision {
    FoodAndNonAlcoholicBeverages = 1,
    AlcoholicBeveragesAndTobacco = 2,
    ClothingAndFootwear = 3,
    HousingWaterElectricityGas = 4,
    FurnishingsHouseholdEquipment = 5,
    Health = 6,
    Transport = 7,
    InformationAndCommunication = 8,
    RecreationSportAndCulture = 9,
    EducationServices = 10,
    RestaurantsAndAccommodation = 11,
    InsuranceAndFinancialServices = 12,
    PersonalCareSocialProtection = 13,
}

impl CoicopDivision {
    pub const ALL: [Self; 13] = [
        Self::FoodAndNonAlcoholicBeverages,
        Self::AlcoholicBeveragesAndTobacco,
        Self::ClothingAndFootwear,
        Self::HousingWaterElectricityGas,
        Self::FurnishingsHouseholdEquipment,
        Self::Health,
        Self::Transport,
        Self::InformationAndCommunication,
        Self::RecreationSportAndCulture,
        Self::EducationServices,
        Self::RestaurantsAndAccommodation,
        Self::InsuranceAndFinancialServices,
        Self::PersonalCareSocialProtection,
    ];

    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FoodAndNonAlcoholicBeverages => "01 Food and non-alcoholic beverages",
            Self::AlcoholicBeveragesAndTobacco => "02 Alcoholic beverages and tobacco",
            Self::ClothingAndFootwear => "03 Clothing and footwear",
            Self::HousingWaterElectricityGas => "04 Housing, water, electricity, gas and fuels",
            Self::FurnishingsHouseholdEquipment => "05 Furnishings and household equipment",
            Self::Health => "06 Health",
            Self::Transport => "07 Transport",
            Self::InformationAndCommunication => "08 Information and communication",
            Self::RecreationSportAndCulture => "09 Recreation, sport and culture",
            Self::EducationServices => "10 Education services",
            Self::RestaurantsAndAccommodation => "11 Restaurants and accommodation services",
            Self::InsuranceAndFinancialServices => "12 Insurance and financial services",
            Self::PersonalCareSocialProtection => "13 Personal care and miscellaneous services",
        }
    }
}

/// Complete 4-standard UN classification tag for any simulated socio-economic event.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct UnClassificationQuad {
    pub isic: IsicSection,
    pub icatus: IcatusDivision,
    pub coicop: CoicopDivision,
    /// WCO Harmonized System 2-digit chapter (`1..=99`, e.g., `09` coffee/spices, `22` beverages, `49` books).
    pub wco_hs_chapter: u8,
}

/// The 8 formal executable axioms of the ontological core (`A01`–`A08`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum OntologicalAxiom {
    /// A01: Finite supply & household solvency (no unbacked ex-nihilo consumption).
    A01MassAndBudgetConservation,
    /// A02: Physical colocation of actor, space, and manipulated artifact.
    A02SpatialColocation,
    /// A03: Institutional authorization (open venue hours, non-incapacitated eligibility).
    A03InstitutionalAuthorization,
    /// A04: Exact 24.000h non-negative ICATUS circadian time partition.
    A04TemporalIcatusPartition,
    /// A05: Affordance-disposition grounding against frozen `commonsense_v1.json`.
    A05AffordanceCommonsenseMatch,
    /// A06: Deleuze–Guattari Double-Pincer coherence (Form of Content <-> Form of Expression).
    A06DoublePincerCoherence,
    /// A07: Causal monotonicity of Bergsonian episodic MemoryCone (`mem_day <= current_day`).
    A07CausalMemoryMonotonicity,
    /// A08: Physiological homeostasis state bounds (sleep debt, burnout, immunity, BAC, conatus).
    A08PhysiologicalBoundedness,
}

/// Snapshot of a lived resident process submitted to the axiomatic verifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OntologicalEventSnapshot {
    pub day: u16,
    pub actor_id: u32,
    pub space_tag: String,
    pub expression_tag: String,
    pub upper_category: UpperCategory,
    pub un_quad: UnClassificationQuad,
    // A01: Economic & commodity balance
    pub spend_usd: f32,
    pub available_liquidity_usd: f32,
    pub supply_units_consumed: f32,
    pub supply_units_available: f32,
    // A02 & A03: Spatial & institutional grounding
    pub actor_colocated_with_target: bool,
    pub venue_open_now: bool,
    pub actor_incapacitated: bool,
    pub action_requires_healthy: bool,
    // A04: 24h circadian partition (`[sleep, work, food, chores, leisure, care]`)
    pub icatus_day_hours: [f32; 6],
    // A05: Commonsense trait grounding
    pub action_name: String,
    pub action_class: ActionClass,
    pub space_traits: u64,
    pub object_traits: u64,
    pub garment_traits: u32,
    pub actor_seated: bool,
    pub minute_of_day: u16,
    pub temp_c_tenths: i16,
    // A07: Causal Bergson memory cone max recorded day
    pub max_memory_day: u16,
    // A08: Physiological bounds
    pub sleep_debt_h: f32,
    pub burnout_01: f32,
    pub immune_01: f32,
    pub conatus_01: f32,
    pub bac_hp: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OntologicalAuditVerdict {
    pub axioms_checked: u8,
    pub violations: Vec<OntologicalAxiom>,
}

impl OntologicalAuditVerdict {
    pub fn is_valid(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Deterministically verify all 8 formal ontological axioms (`A01`–`A08`) on an event snapshot.
pub fn verify_ontological_event(ev: &OntologicalEventSnapshot) -> OntologicalAuditVerdict {
    let mut violations = Vec::new();

    // A01: Mass & budget conservation (allow a realistic small overdraft cushion of $250 for rent/food).
    let budget_ok = ev.spend_usd.is_finite()
        && ev.spend_usd >= 0.0
        && ev.available_liquidity_usd.is_finite()
        && (ev.spend_usd <= ev.available_liquidity_usd + 250.0 || ev.spend_usd <= 0.01);
    let mass_ok = ev.supply_units_consumed.is_finite()
        && ev.supply_units_available.is_finite()
        && ev.supply_units_consumed >= 0.0
        && ev.supply_units_consumed <= ev.supply_units_available + 1e-4;
    if !budget_ok || !mass_ok {
        violations.push(OntologicalAxiom::A01MassAndBudgetConservation);
    }

    // A02: Physical spatial colocation.
    if !ev.actor_colocated_with_target || ev.space_tag.trim().is_empty() {
        violations.push(OntologicalAxiom::A02SpatialColocation);
    }

    // A03: Institutional authorization (open hours & non-incapacitated eligibility).
    if !ev.venue_open_now || (ev.action_requires_healthy && ev.actor_incapacitated) {
        violations.push(OntologicalAxiom::A03InstitutionalAuthorization);
    }

    // A04: Exact 24.000 h non-negative ICATUS partition.
    let all_non_neg = ev
        .icatus_day_hours
        .iter()
        .all(|&h| h.is_finite() && (0.0..=24.0).contains(&h));
    let sum_h: f32 = ev.icatus_day_hours.iter().sum();
    if !all_non_neg || (sum_h - 24.0).abs() > 0.02 {
        violations.push(OntologicalAxiom::A04TemporalIcatusPartition);
    }

    // A05: Affordance-disposition grounding via frozen `commonsense_v1.json`.
    let cs_trace = default_diagram().evaluate(&EvalInput {
        action: ev.action_name.as_str(),
        action_class: ev.action_class,
        space: SpaceTraits(ev.space_traits),
        object_or_media: ObjectTraits(ev.object_traits),
        garment: GarmentTraits(ev.garment_traits),
        temp_c_tenths: ev.temp_c_tenths,
        minute_of_day: ev.minute_of_day,
        actor_seated: ev.actor_seated,
        venue_open_now: ev.venue_open_now,
        ..EvalInput::default()
    });
    if !cs_trace.is_valid() {
        violations.push(OntologicalAxiom::A05AffordanceCommonsenseMatch);
    }

    // A06: Double-Pincer coherence (Form of Content <-> Form of Expression + valid WCO HS chapter).
    if ev.space_tag.trim().is_empty()
        || ev.expression_tag.trim().is_empty()
        || !(1..=99).contains(&ev.un_quad.wco_hs_chapter)
    {
        violations.push(OntologicalAxiom::A06DoublePincerCoherence);
    }

    // A07: Causal monotonicity of Bergsonian MemoryCone.
    if ev.max_memory_day > ev.day {
        violations.push(OntologicalAxiom::A07CausalMemoryMonotonicity);
    }

    // A08: Physiological boundedness.
    let phys_ok = ev.sleep_debt_h.is_finite()
        && (0.0..=24.0).contains(&ev.sleep_debt_h)
        && ev.burnout_01.is_finite()
        && (0.0..=1.0).contains(&ev.burnout_01)
        && ev.immune_01.is_finite()
        && (0.0..=1.0).contains(&ev.immune_01)
        && ev.conatus_01.is_finite()
        && (0.0..=1.0).contains(&ev.conatus_01)
        && ev.bac_hp <= 600;
    if !phys_ok {
        violations.push(OntologicalAxiom::A08PhysiologicalBoundedness);
    }

    OntologicalAuditVerdict {
        axioms_checked: 8,
        violations,
    }
}

/// Canonical UN 4-standard mapping for each of the 7 `desiring_machine` assemblage kinds (`0..7`).
pub const fn assemblage_un_quad(assemblage_kind_idx: usize) -> UnClassificationQuad {
    match assemblage_kind_idx {
        // 0: MatterShapingCraft (Culinary / Atelier production)
        0 => UnClassificationQuad {
            isic: IsicSection::C,
            icatus: IcatusDivision::OwnUseProduction,
            coicop: CoicopDivision::FoodAndNonAlcoholicBeverages,
            wco_hs_chapter: 9,
        },
        // 1: CareOfTheSelfRest (Spa / Restorative personal care)
        1 => UnClassificationQuad {
            isic: IsicSection::S,
            icatus: IcatusDivision::SelfCareMaintenance,
            coicop: CoicopDivision::PersonalCareSocialProtection,
            wco_hs_chapter: 33,
        },
        // 2: PrestigeTrophyChase (Formal gala / hospitality status venue)
        2 => UnClassificationQuad {
            isic: IsicSection::I,
            icatus: IcatusDivision::SocializingCommunity,
            coicop: CoicopDivision::RestaurantsAndAccommodation,
            wco_hs_chapter: 22,
        },
        // 3: AmorFatiSelfOvercoming (Mountain / craft endurance & learning)
        3 => UnClassificationQuad {
            isic: IsicSection::R,
            icatus: IcatusDivision::Learning,
            coicop: CoicopDivision::RecreationSportAndCulture,
            wco_hs_chapter: 95,
        },
        // 4: RessentimentIntrigue (Rival networking / brokerage)
        4 => UnClassificationQuad {
            isic: IsicSection::K,
            icatus: IcatusDivision::SocializingCommunity,
            coicop: CoicopDivision::InsuranceAndFinancialServices,
            wco_hs_chapter: 49,
        },
        // 5: SensoryCampImmersion (Avant-garde supper / vinyl salon / culture)
        5 => UnClassificationQuad {
            isic: IsicSection::R,
            icatus: IcatusDivision::CultureLeisureMediaSports,
            coicop: CoicopDivision::RecreationSportAndCulture,
            wco_hs_chapter: 22,
        },
        // 6: MutualRecognitionFeast (Shared neighborhood hearth dining)
        _ => UnClassificationQuad {
            isic: IsicSection::I,
            icatus: IcatusDivision::SocializingCommunity,
            coicop: CoicopDivision::RestaurantsAndAccommodation,
            wco_hs_chapter: 19,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_feast_event() -> OntologicalEventSnapshot {
        OntologicalEventSnapshot {
            day: 42,
            actor_id: 7,
            space_tag: "neighborhood_bistro_dining_room".to_string(),
            expression_tag: "MutualRecognitionFeast:SpinozaActiveJoy".to_string(),
            upper_category: UpperCategory::OccurrentProcess,
            un_quad: assemblage_un_quad(6),
            spend_usd: 32.0,
            available_liquidity_usd: 840.0,
            supply_units_consumed: 1.0,
            supply_units_available: 12.0,
            actor_colocated_with_target: true,
            venue_open_now: true,
            actor_incapacitated: false,
            action_requires_healthy: false,
            icatus_day_hours: [7.8, 8.2, 1.4, 2.0, 3.1, 1.5],
            action_name: "EatAtTable".to_string(),
            action_class: ActionClass::ConsumeMeal,
            space_traits: SpaceTraits::ENCLOSED_INDOOR
                | SpaceTraits::PUBLIC_ZONE
                | SpaceTraits::TABLE_SUPPORT
                | SpaceTraits::SEAT_SUPPORT,
            object_traits: ObjectTraits::PLATED_MEAL,
            garment_traits: GarmentTraits::OUTDOOR_ACCEPTABLE,
            actor_seated: true,
            minute_of_day: 19 * 60,
            temp_c_tenths: 210,
            max_memory_day: 42,
            sleep_debt_h: 1.8,
            burnout_01: 0.24,
            immune_01: 0.88,
            conatus_01: 0.76,
            bac_hp: 10,
        }
    }

    #[test]
    fn valid_double_pincer_assemblage_passes_all_eight_axioms() {
        let verdict = verify_ontological_event(&valid_feast_event());
        assert_eq!(verdict.axioms_checked, 8);
        assert!(
            verdict.is_valid(),
            "unexpected violations: {:?}",
            verdict.violations
        );
    }

    #[test]
    fn counterfactual_violations_are_caught_by_exact_ontological_axiom() {
        let mut bad = valid_feast_event();
        bad.spend_usd = 5_000.0; // A01 budget breach
        bad.actor_colocated_with_target = false; // A02 spatial breach
        bad.venue_open_now = false; // A03 institutional breach
        bad.icatus_day_hours[0] = 12.0; // A04 28.2h > 24.0h breach
        bad.space_traits = 0; // A05 commonsense EatAtTable without table/seat/indoor
        bad.expression_tag.clear(); // A06 missing Form of Expression
        bad.max_memory_day = 99; // A07 non-causal future memory
        bad.burnout_01 = 1.45; // A08 out-of-bounds burnout

        let verdict = verify_ontological_event(&bad);
        assert_eq!(verdict.violations.len(), 8);
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A01MassAndBudgetConservation)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A02SpatialColocation)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A03InstitutionalAuthorization)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A04TemporalIcatusPartition)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A05AffordanceCommonsenseMatch)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A06DoublePincerCoherence)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A07CausalMemoryMonotonicity)
        );
        assert!(
            verdict
                .violations
                .contains(&OntologicalAxiom::A08PhysiologicalBoundedness)
        );
    }
}
