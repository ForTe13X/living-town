//! `v29c` Axiomatic Ontological Core (BFO / DOLCE + UN ISIC Rev.4 / ICATUS 2016 / COICOP 2018 /
//! WCO HS 2022 + Deleuze–Guattari Double-Pincer Assemblage Verification).
//!
//! Upgrades `sandbox_world::ontology` from passive observer telemetry into a formal,
//! machine-verifiable upper ontology enforcing eight structural axioms (`A01`–`A08`) over
//! every resident event, economic exchange, and 365-day trajectory anatomy without mutating
//! frozen `commonsense_v1.json` (`G3 = ebd7013af9c61d36`) or `atlas-42-v215.bin`.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::commonsense::{
    ActionClass, EvalInput, GarmentTraits, ObjectTraits, SpaceTraits, default_diagram,
};
use crate::ontology::{IcatusDivision, IsicSection};
use crate::survival_lisp::{
    CommonSenseContext, CommonSenseEvaluation, CompiledWorldBundle, ProgramAdjacencyRule,
};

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

// ============================================================================
// Wave 15 `P27a` — Unified Domain-Knowledge, Program-Adjacency & Causal Receipt Engine
// ============================================================================

/// Minimum clear passage width (`m`) for accessible interior corridors (`ADA / IBC`).
pub const MIN_CORRIDOR_CLEAR_WIDTH_M: f32 = 1.20;

/// Minimum clear passage width (`m`) for accessible interior doorways (`ADA / IBC`).
pub const MIN_DOORWAY_CLEAR_WIDTH_M: f32 = 0.90;

/// Structured causal failure taxonomy emitted whenever an architectural layout or live
/// common-sense decision violates `SLISP01` rules or `A01`–`A08` formal axioms.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum CausalFailureCode {
    BlockedDoorway,
    ClosedVenue,
    MissingCurbCut,
    InsolventBudget,
    AdjacencyViolation,
    VestibuleHygieneViolation,
    UnmetWeatherGear,
    CorridorWidthViolation,
}

/// Machine-readable diagnostic receipt explaining a causal planning or architectural failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CausalPlanFailureReceipt {
    pub actor_id: u32,
    pub failure_code: CausalFailureCode,
    pub blocking_axiom: OntologicalAxiom,
    pub location_xz: [f32; 2],
    pub detail: String,
    pub remediation: String,
}

/// Architectural room node inside a [`BuildingProgramGraph`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomNodeSpec {
    pub id: u32,
    /// Programmatic room tag (e.g. `"ward"`, `"nursing_station"`, `"kitchen"`, `"vestibule"`,
    /// `"restroom"`, `"loading_bay"`, `"arterial_freight"`, `"public_lobby"`, `"accessible_egress"`).
    pub room_tag: String,
    /// Centroid coordinates in building-local or world meters `[x, z]`.
    pub pos_xz: [f32; 2],
    /// True when this room functions as an intermediate vestibule/corridor hygiene buffer.
    pub is_vestibule_buffer: bool,
}

impl RoomNodeSpec {
    /// Construct a room node, automatically recognizing canonical vestibule/corridor buffers.
    pub fn new(id: u32, room_tag: impl Into<String>, pos_xz: [f32; 2]) -> Self {
        let room_tag = room_tag.into();
        let norm = room_tag.trim().to_ascii_lowercase();
        let is_vestibule_buffer = matches!(
            norm.as_str(),
            "vestibule"
                | "anteroom"
                | "airlock"
                | "corridor"
                | "hallway"
                | "foyer"
                | "mudroom"
                | "lobby"
                | "public_lobby"
                | "service_corridor"
        );
        Self {
            id,
            room_tag,
            pos_xz,
            is_vestibule_buffer,
        }
    }
}

/// Undirected navigable doorway or corridor segment connecting two [`RoomNodeSpec`] nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomPassageEdge {
    pub from_id: u32,
    pub to_id: u32,
    /// Centerline walking distance in meters (`> 0.0`; falls back to Euclidean distance if `<= 0`).
    pub length_m: f32,
    /// Clear unobstructed width in meters (`>= 1.20` for corridors, `>= 0.90` for doorways).
    pub clear_width_m: f32,
    /// `true` for a corridor edge (subject to [`MIN_CORRIDOR_CLEAR_WIDTH_M`]), `false` for doorway.
    pub is_corridor: bool,
    /// `true` if a fixture, locked barrier, or obstruction blocks this passage.
    pub blocked: bool,
}

impl RoomPassageEdge {
    pub const fn doorway(from_id: u32, to_id: u32, length_m: f32, clear_width_m: f32) -> Self {
        Self {
            from_id,
            to_id,
            length_m,
            clear_width_m,
            is_corridor: false,
            blocked: false,
        }
    }

    pub const fn corridor(from_id: u32, to_id: u32, length_m: f32, clear_width_m: f32) -> Self {
        Self {
            from_id,
            to_id,
            length_m,
            clear_width_m,
            is_corridor: true,
            blocked: false,
        }
    }
}

/// Architectural connectivity graph verified against compiled `SLISP01` [`ProgramAdjacencyRule`]s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildingProgramGraph {
    pub building_id: String,
    pub building_family: String,
    pub rooms: Vec<RoomNodeSpec>,
    pub passages: Vec<RoomPassageEdge>,
}

/// Unified verification report emitted by [`audit_program_adjacencies`] and
/// [`audit_commonsense_decision`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DomainKnowledgeAuditReport {
    pub subject_id: String,
    pub rules_evaluated: usize,
    pub rules_passed: usize,
    pub ontological_verdict: Option<OntologicalAuditVerdict>,
    pub commonsense_evaluation: Option<CommonSenseEvaluation>,
    pub failures: Vec<CausalPlanFailureReceipt>,
    pub passed: bool,
}

impl DomainKnowledgeAuditReport {
    pub fn is_valid(&self) -> bool {
        self.passed && self.failures.is_empty()
    }

    pub fn has_failure(&self, code: CausalFailureCode) -> bool {
        self.failures.iter().any(|f| f.failure_code == code)
    }
}

fn dijkstra_shortest_paths_m(adj: &[Vec<(usize, f32)>], start: usize) -> Vec<Option<f32>> {
    let n = adj.len();
    let mut dist_um: Vec<u64> = vec![u64::MAX; n];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    dist_um[start] = 0;
    heap.push(Reverse((0, start)));

    while let Some(Reverse((d, u))) = heap.pop() {
        if d > dist_um[u] {
            continue;
        }
        for &(v, w_m) in &adj[u] {
            let step_um = (f64::from(w_m.max(0.0)) * 1_000_000.0).round() as u64;
            let cand = d.saturating_add(step_um);
            if cand < dist_um[v] {
                dist_um[v] = cand;
                heap.push(Reverse((cand, v)));
            }
        }
    }

    dist_um
        .into_iter()
        .map(|d| (d != u64::MAX).then_some((d as f64 / 1_000_000.0) as f32))
        .collect()
}

fn has_unbuffered_path(
    adj: &[Vec<(usize, f32)>],
    rooms: &[RoomNodeSpec],
    start: usize,
    goal: usize,
) -> bool {
    let mut visited = vec![false; rooms.len()];
    let mut queue = VecDeque::new();
    visited[start] = true;
    queue.push_back(start);

    while let Some(u) = queue.pop_front() {
        for &(v, _) in &adj[u] {
            if v == goal {
                return true;
            }
            if !visited[v] && !rooms[v].is_vestibule_buffer {
                visited[v] = true;
                queue.push_back(v);
            }
        }
    }
    false
}

/// Audit an architectural [`BuildingProgramGraph`] against compiled `SLISP01`
/// [`ProgramAdjacencyRule`]s, verifying shortest walking distances, vestibule hygiene separation,
/// unblocked doorways, and accessible corridor widths, emitting [`CausalPlanFailureReceipt`]s for
/// every violation.
pub fn audit_program_adjacencies(
    rules: &[ProgramAdjacencyRule],
    graph: &BuildingProgramGraph,
) -> DomainKnowledgeAuditReport {
    let mut failures = Vec::new();
    let graph_family = graph.building_family.trim().to_ascii_lowercase();

    if graph.rooms.is_empty() {
        failures.push(CausalPlanFailureReceipt {
            actor_id: 0,
            failure_code: CausalFailureCode::AdjacencyViolation,
            blocking_axiom: OntologicalAxiom::A02SpatialColocation,
            location_xz: [0.0, 0.0],
            detail: format!(
                "Building '{}' ({}) has zero rooms to satisfy SLISP01 program rules",
                graph.building_id, graph.building_family
            ),
            remediation: "Generate at least the required program rooms for this building family"
                .to_string(),
        });
        return DomainKnowledgeAuditReport {
            subject_id: graph.building_id.clone(),
            rules_evaluated: 0,
            rules_passed: 0,
            ontological_verdict: None,
            commonsense_evaluation: None,
            failures,
            passed: false,
        };
    }

    let mut id_to_idx: HashMap<u32, usize> = HashMap::with_capacity(graph.rooms.len());
    for (idx, room) in graph.rooms.iter().enumerate() {
        id_to_idx.insert(room.id, idx);
    }

    let n = graph.rooms.len();
    let mut raw_adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut walkable_adj: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n];

    for edge in &graph.passages {
        let (Some(&u), Some(&v)) = (id_to_idx.get(&edge.from_id), id_to_idx.get(&edge.to_id))
        else {
            failures.push(CausalPlanFailureReceipt {
                actor_id: 0,
                failure_code: CausalFailureCode::AdjacencyViolation,
                blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                location_xz: [0.0, 0.0],
                detail: format!(
                    "Building '{}' passage ({} <-> {}) references unknown room id",
                    graph.building_id, edge.from_id, edge.to_id
                ),
                remediation: "Ensure every RoomPassageEdge connects existing RoomNodeSpec IDs"
                    .to_string(),
            });
            continue;
        };

        let pu = graph.rooms[u].pos_xz;
        let pv = graph.rooms[v].pos_xz;
        let mid_xz = [(pu[0] + pv[0]) * 0.5, (pu[1] + pv[1]) * 0.5];

        raw_adj[u].push(v);
        raw_adj[v].push(u);

        if edge.blocked {
            failures.push(CausalPlanFailureReceipt {
                actor_id: 0,
                failure_code: CausalFailureCode::BlockedDoorway,
                blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                location_xz: mid_xz,
                detail: format!(
                    "Blocked doorway/passage between '{}' (id={}) and '{}' (id={}) in '{}'",
                    graph.rooms[u].room_tag,
                    edge.from_id,
                    graph.rooms[v].room_tag,
                    edge.to_id,
                    graph.building_id
                ),
                remediation: format!(
                    "Clear fixture obstruction or unlock doorway between rooms {} and {}",
                    edge.from_id, edge.to_id
                ),
            });
            continue;
        }

        let min_width = if edge.is_corridor {
            MIN_CORRIDOR_CLEAR_WIDTH_M
        } else {
            MIN_DOORWAY_CLEAR_WIDTH_M
        };
        if !edge.clear_width_m.is_finite() || edge.clear_width_m < min_width {
            failures.push(CausalPlanFailureReceipt {
                actor_id: 0,
                failure_code: CausalFailureCode::CorridorWidthViolation,
                blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                location_xz: mid_xz,
                detail: format!(
                    "{} between '{}' (id={}) and '{}' (id={}) has clear width {:.2} m < required {:.2} m",
                    if edge.is_corridor {
                        "Corridor"
                    } else {
                        "Doorway"
                    },
                    graph.rooms[u].room_tag,
                    edge.from_id,
                    graph.rooms[v].room_tag,
                    edge.to_id,
                    edge.clear_width_m,
                    min_width
                ),
                remediation: format!(
                    "Widen {} clear opening to at least {:.2} m for accessible passage",
                    if edge.is_corridor {
                        "corridor"
                    } else {
                        "doorway"
                    },
                    min_width
                ),
            });
        }

        let eff_len = if edge.length_m.is_finite() && edge.length_m > 0.0 {
            edge.length_m
        } else {
            let dx = pu[0] - pv[0];
            let dz = pu[1] - pv[1];
            (dx * dx + dz * dz).sqrt().max(0.1)
        };
        walkable_adj[u].push((v, eff_len));
        walkable_adj[v].push((u, eff_len));
    }

    let mut matching_family_rules = 0usize;
    let mut rules_evaluated = 0usize;
    let mut rules_passed = 0usize;

    for rule in rules {
        if !rule.building_family.eq_ignore_ascii_case(&graph_family) {
            continue;
        }
        matching_family_rules += 1;

        let from_nodes: Vec<usize> = graph
            .rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| r.room_tag.trim().eq_ignore_ascii_case(&rule.from_room))
            .map(|(idx, _)| idx)
            .collect();
        let to_nodes: Vec<usize> = graph
            .rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| r.room_tag.trim().eq_ignore_ascii_case(&rule.to_room))
            .map(|(idx, _)| idx)
            .collect();

        if from_nodes.is_empty() && to_nodes.is_empty() {
            continue;
        }

        rules_evaluated += 1;
        let mut rule_ok = true;

        if from_nodes.is_empty() || to_nodes.is_empty() {
            let anchor = from_nodes
                .first()
                .or_else(|| to_nodes.first())
                .map(|&i| graph.rooms[i].pos_xz)
                .unwrap_or([0.0, 0.0]);
            failures.push(CausalPlanFailureReceipt {
                actor_id: 0,
                failure_code: CausalFailureCode::AdjacencyViolation,
                blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                location_xz: anchor,
                detail: format!(
                    "Building '{}' ({}) is missing required counterpart room for SLISP01 rule '{}' <-> '{}'",
                    graph.building_id, graph_family, rule.from_room, rule.to_room
                ),
                remediation: format!(
                    "Provision both '{}' and '{}' rooms within {:.1} m in '{}'",
                    rule.from_room, rule.to_room, rule.max_dist_m, graph.building_id
                ),
            });
            continue;
        }

        // 1. Hygiene vestibule separation verification (no direct opening & must traverse a buffer).
        if rule.require_vestibule_sep {
            for &u in &from_nodes {
                for &v in &to_nodes {
                    let direct_open = raw_adj[u].contains(&v);
                    if direct_open {
                        let pu = graph.rooms[u].pos_xz;
                        let pv = graph.rooms[v].pos_xz;
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: 0,
                            failure_code: CausalFailureCode::VestibuleHygieneViolation,
                            blocking_axiom: OntologicalAxiom::A05AffordanceCommonsenseMatch,
                            location_xz: [(pu[0] + pv[0]) * 0.5, (pu[1] + pv[1]) * 0.5],
                            detail: format!(
                                "Direct opening between '{}' (id={}) and '{}' (id={}) violates SLISP01 vestibule hygiene separation in '{}'",
                                graph.rooms[u].room_tag,
                                graph.rooms[u].id,
                                graph.rooms[v].room_tag,
                                graph.rooms[v].id,
                                graph.building_id
                            ),
                            remediation: format!(
                                "Insert an intervening vestibule or corridor buffer between '{}' and '{}'",
                                rule.from_room, rule.to_room
                            ),
                        });
                        rule_ok = false;
                    } else if has_unbuffered_path(&walkable_adj, &graph.rooms, u, v) {
                        let pu = graph.rooms[u].pos_xz;
                        let pv = graph.rooms[v].pos_xz;
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: 0,
                            failure_code: CausalFailureCode::VestibuleHygieneViolation,
                            blocking_axiom: OntologicalAxiom::A05AffordanceCommonsenseMatch,
                            location_xz: [(pu[0] + pv[0]) * 0.5, (pu[1] + pv[1]) * 0.5],
                            detail: format!(
                                "Walkable path between '{}' (id={}) and '{}' (id={}) bypasses any vestibule/corridor hygiene buffer in '{}'",
                                graph.rooms[u].room_tag,
                                graph.rooms[u].id,
                                graph.rooms[v].room_tag,
                                graph.rooms[v].id,
                                graph.building_id
                            ),
                            remediation: format!(
                                "Route access between '{}' and '{}' exclusively through a vestibule or corridor buffer",
                                rule.from_room, rule.to_room
                            ),
                        });
                        rule_ok = false;
                    }
                }
            }
        }

        // 2. Shortest walkable path distance verification via deterministic Dijkstra.
        for &u in &from_nodes {
            let dists = dijkstra_shortest_paths_m(&walkable_adj, u);
            let mut best_dist: Option<f32> = None;
            for &v in &to_nodes {
                if let Some(d) = dists[v] {
                    best_dist = Some(match best_dist {
                        Some(prev) if prev <= d => prev,
                        _ => d,
                    });
                }
            }
            match best_dist {
                None => {
                    failures.push(CausalPlanFailureReceipt {
                        actor_id: 0,
                        failure_code: CausalFailureCode::AdjacencyViolation,
                        blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                        location_xz: graph.rooms[u].pos_xz,
                        detail: format!(
                            "Room '{}' (id={}) has no walkable path to any '{}' in '{}'",
                            graph.rooms[u].room_tag,
                            graph.rooms[u].id,
                            rule.to_room,
                            graph.building_id
                        ),
                        remediation: format!(
                            "Connect '{}' (id={}) to '{}' via an unobstructed corridor <= {:.1} m",
                            rule.from_room, graph.rooms[u].id, rule.to_room, rule.max_dist_m
                        ),
                    });
                    rule_ok = false;
                }
                Some(d) if d > rule.max_dist_m + 1e-4 => {
                    failures.push(CausalPlanFailureReceipt {
                        actor_id: 0,
                        failure_code: CausalFailureCode::AdjacencyViolation,
                        blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                        location_xz: graph.rooms[u].pos_xz,
                        detail: format!(
                            "Shortest path from '{}' (id={}) to '{}' is {:.2} m > SLISP01 max {:.2} m in '{}'",
                            graph.rooms[u].room_tag,
                            graph.rooms[u].id,
                            rule.to_room,
                            d,
                            rule.max_dist_m,
                            graph.building_id
                        ),
                        remediation: format!(
                            "Shorten circulation between '{}' and '{}' to <= {:.1} m",
                            rule.from_room, rule.to_room, rule.max_dist_m
                        ),
                    });
                    rule_ok = false;
                }
                Some(_) => {}
            }
        }

        if rule_ok {
            rules_passed += 1;
        }
    }

    if matching_family_rules > 0 && rules_evaluated == 0 {
        failures.push(CausalPlanFailureReceipt {
            actor_id: 0,
            failure_code: CausalFailureCode::AdjacencyViolation,
            blocking_axiom: OntologicalAxiom::A02SpatialColocation,
            location_xz: graph.rooms[0].pos_xz,
            detail: format!(
                "Building '{}' ({}) matched 0 of {matching_family_rules} SLISP01 program rules (unrecognized room tags)",
                graph.building_id, graph_family
            ),
            remediation: format!(
                "Assign canonical program room tags for '{}' buildings",
                graph_family
            ),
        });
    }

    let passed = failures.is_empty();
    DomainKnowledgeAuditReport {
        subject_id: graph.building_id.clone(),
        rules_evaluated,
        rules_passed,
        ontological_verdict: None,
        commonsense_evaluation: None,
        failures,
        passed,
    }
}

/// Audit a live resident decision against compiled `SLISP01` common-sense rules AND all eight
/// formal ontological axioms (`A01`–`A08`), producing structured [`CausalPlanFailureReceipt`]s
/// whenever either layer is violated.
pub fn audit_commonsense_decision(
    bundle: &CompiledWorldBundle,
    ctx: &CommonSenseContext,
    chosen_action: &str,
    snapshot: &OntologicalEventSnapshot,
) -> DomainKnowledgeAuditReport {
    let cs_eval = bundle.evaluate_commonsense_bias(ctx);
    let onto_verdict = verify_ontological_event(snapshot);
    let mut failures = Vec::new();

    let space = SpaceTraits(snapshot.space_traits);
    let objects = ObjectTraits(snapshot.object_traits);
    let garment = GarmentTraits(snapshot.garment_traits);
    let is_sheltered =
        space.has(SpaceTraits::ENCLOSED_INDOOR) || space.has(SpaceTraits::OVERHEAD_SHELTER);
    let chosen_norm = chosen_action.trim().to_ascii_lowercase();

    // 1. Translate A01-A08 ontological axiom breaches into structured causal receipts.
    for &axiom in &onto_verdict.violations {
        let (code, detail, remediation) = match axiom {
            OntologicalAxiom::A01MassAndBudgetConservation => (
                CausalFailureCode::InsolventBudget,
                format!(
                    "Actor {} violated A01 solvency/supply (spend=${:.2}, liquidity=${:.2}, consumed={:.2}/{:.2})",
                    snapshot.actor_id,
                    snapshot.spend_usd,
                    snapshot.available_liquidity_usd,
                    snapshot.supply_units_consumed,
                    snapshot.supply_units_available
                ),
                "Select an affordable venue or defer consumption until household liquidity and stock recover".to_string(),
            ),
            OntologicalAxiom::A02SpatialColocation => (
                CausalFailureCode::BlockedDoorway,
                format!(
                    "Actor {} violated A02 spatial colocation at space '{}'",
                    snapshot.actor_id, snapshot.space_tag
                ),
                "Navigate actor to the target room/fixture through an unblocked passage before acting".to_string(),
            ),
            OntologicalAxiom::A03InstitutionalAuthorization => (
                CausalFailureCode::ClosedVenue,
                format!(
                    "Actor {} violated A03 institutional authorization (venue_open={}, incapacitated={})",
                    snapshot.actor_id, snapshot.venue_open_now, snapshot.actor_incapacitated
                ),
                "Wait for posted venue opening hours or route to an open alternative facility"
                    .to_string(),
            ),
            OntologicalAxiom::A04TemporalIcatusPartition => (
                CausalFailureCode::AdjacencyViolation,
                format!(
                    "Actor {} violated A04 24.0h ICATUS circadian time conservation",
                    snapshot.actor_id
                ),
                "Rebalance daily activity durations so ICATUS buckets sum to 24.000 h".to_string(),
            ),
            OntologicalAxiom::A05AffordanceCommonsenseMatch => {
                let weather_hazard =
                    !is_sheltered && (ctx.rain_intensity >= 0.25 || ctx.temp_c < 4.0);
                (
                    if weather_hazard {
                        CausalFailureCode::UnmetWeatherGear
                    } else {
                        CausalFailureCode::BlockedDoorway
                    },
                    format!(
                        "Actor {} action '{}' failed A05 commonsense_v1 affordance match in '{}'",
                        snapshot.actor_id, snapshot.action_name, snapshot.space_tag
                    ),
                    "Match action requirements to space/object/garment traits before executing"
                        .to_string(),
                )
            }
            OntologicalAxiom::A06DoublePincerCoherence => (
                CausalFailureCode::AdjacencyViolation,
                format!(
                    "Actor {} failed A06 Double-Pincer coherence (space='{}', expr='{}', hs={})",
                    snapshot.actor_id,
                    snapshot.space_tag,
                    snapshot.expression_tag,
                    snapshot.un_quad.wco_hs_chapter
                ),
                "Bind both a valid spatial Form of Content and non-empty Form of Expression"
                    .to_string(),
            ),
            OntologicalAxiom::A07CausalMemoryMonotonicity => (
                CausalFailureCode::AdjacencyViolation,
                format!(
                    "Actor {} failed A07 causal memory monotonicity (max_memory_day={} > day={})",
                    snapshot.actor_id, snapshot.max_memory_day, snapshot.day
                ),
                "Clamp episodic memory timestamps to <= current simulation day".to_string(),
            ),
            OntologicalAxiom::A08PhysiologicalBoundedness => (
                CausalFailureCode::UnmetWeatherGear,
                format!(
                    "Actor {} violated A08 physiological homeostasis bounds (sleep_debt={:.2}h, burnout={:.2})",
                    snapshot.actor_id, snapshot.sleep_debt_h, snapshot.burnout_01
                ),
                "Trigger restorative rest/shelter recovery and keep physiological metrics in bounds"
                    .to_string(),
            ),
        };
        failures.push(CausalPlanFailureReceipt {
            actor_id: snapshot.actor_id,
            failure_code: code,
            blocking_axiom: axiom,
            location_xz: [0.0, 0.0],
            detail,
            remediation,
        });
    }

    // 2. Enforce triggered SLISP01 common-sense biases coupled to live traits and chosen_action.
    let mut rules_evaluated = usize::from(onto_verdict.axioms_checked);
    let mut rules_passed =
        usize::from(onto_verdict.axioms_checked).saturating_sub(onto_verdict.violations.len());

    for entry in cs_eval.action_biases() {
        rules_evaluated += 1;
        let tag = entry.action_tag.as_str();
        let mut entry_ok = true;

        if entry.utility_bias > 0.0 {
            match tag {
                "equip_umbrella" => {
                    let protected = chosen_norm == "equip_umbrella"
                        || is_sheltered
                        || objects.has(ObjectTraits::RAIN_SHIELD)
                        || garment.has(GarmentTraits::WATER_RESISTANT);
                    if !protected {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::UnmetWeatherGear,
                            blocking_axiom: OntologicalAxiom::A05AffordanceCommonsenseMatch,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 active bias +{:.2} for 'equip_umbrella' (rain_intensity={:.2}), but actor {} chose '{}' outdoors without rain protection",
                                entry.utility_bias, ctx.rain_intensity, snapshot.actor_id, chosen_action
                            ),
                            remediation: "Equip an umbrella (ObjectTraits::RAIN_SHIELD), wear waterproof gear, or seek overhead shelter".to_string(),
                        });
                        entry_ok = false;
                    }
                }
                "seek_warm_venue" => {
                    let protected = chosen_norm == "seek_warm_venue"
                        || is_sheltered
                        || garment.has(GarmentTraits::INSULATED);
                    if !protected {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::UnmetWeatherGear,
                            blocking_axiom: OntologicalAxiom::A08PhysiologicalBoundedness,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 active bias +{:.2} for 'seek_warm_venue' (temp={:.1} C), but actor {} chose '{}' outdoors without insulation",
                                entry.utility_bias, ctx.temp_c, snapshot.actor_id, chosen_action
                            ),
                            remediation: "Route actor to an open heated indoor venue or equip insulated outerwear".to_string(),
                        });
                        entry_ok = false;
                    }
                }
                "use_curb_cut_ramp" => {
                    let compliant = chosen_norm == "use_curb_cut_ramp"
                        || chosen_norm.contains("curb_cut")
                        || chosen_norm.contains("ramp")
                        || is_sheltered;
                    if !compliant {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::MissingCurbCut,
                            blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 active bias +{:.2} for 'use_curb_cut_ramp' (cargo={:.1} kg), but actor {} chose '{}' without curb-cut ramp access",
                                entry.utility_bias, ctx.cargo_kg, snapshot.actor_id, chosen_action
                            ),
                            remediation: "Route heavy cart/cargo through an ADA tactile curb-cut ramp (slope <= 8.33%)".to_string(),
                        });
                        entry_ok = false;
                    }
                }
                "prefer_lit_arterial" => {
                    let compliant = chosen_norm == "prefer_lit_arterial"
                        || is_sheltered
                        || objects.has(ObjectTraits::LIGHT_SOURCE)
                        || space.has(SpaceTraits::POWERED);
                    if !compliant {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::AdjacencyViolation,
                            blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 active bias +{:.2} for 'prefer_lit_arterial' (hour={:.1}h), but actor {} chose '{}' on an unlit outdoor route",
                                entry.utility_bias, ctx.hour_of_day, snapshot.actor_id, chosen_action
                            ),
                            remediation: "Reroute nocturnal travel onto a streetlamp-lit arterial or carry a light source".to_string(),
                        });
                        entry_ok = false;
                    }
                }
                "yield_shoulder_corridor" => {
                    let compliant = chosen_norm == "yield_shoulder_corridor"
                        || chosen_norm.contains("yield")
                        || is_sheltered;
                    if !compliant {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::CorridorWidthViolation,
                            blocking_axiom: OntologicalAxiom::A02SpatialColocation,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 active bias +{:.2} for 'yield_shoulder_corridor' (crowd_density={:.2}), but actor {} chose '{}' obstructing pedestrian flow",
                                entry.utility_bias, ctx.crowd_density, snapshot.actor_id, chosen_action
                            ),
                            remediation: "Step into the shoulder corridor lane to preserve >= 1.50 m pedestrian clear width".to_string(),
                        });
                        entry_ok = false;
                    }
                }
                _ => {
                    if entry.utility_bias >= 1.0 && chosen_norm != tag {
                        failures.push(CausalPlanFailureReceipt {
                            actor_id: snapshot.actor_id,
                            failure_code: CausalFailureCode::AdjacencyViolation,
                            blocking_axiom: OntologicalAxiom::A05AffordanceCommonsenseMatch,
                            location_xz: [0.0, 0.0],
                            detail: format!(
                                "SLISP01 strong bias +{:.2} requires '{tag}', but actor {} chose '{}'",
                                entry.utility_bias, snapshot.actor_id, chosen_action
                            ),
                            remediation: format!("Adopt SLISP01 recommended action '{tag}'"),
                        });
                        entry_ok = false;
                    }
                }
            }
        } else if entry.utility_bias <= -1.0 && chosen_norm == tag {
            failures.push(CausalPlanFailureReceipt {
                actor_id: snapshot.actor_id,
                failure_code: CausalFailureCode::AdjacencyViolation,
                blocking_axiom: OntologicalAxiom::A05AffordanceCommonsenseMatch,
                location_xz: [0.0, 0.0],
                detail: format!(
                    "SLISP01 strongly discourages '{tag}' (bias={:.2}), yet actor {} executed it",
                    entry.utility_bias, snapshot.actor_id
                ),
                remediation: format!("Avoid penalized action '{tag}' under current context"),
            });
            entry_ok = false;
        }

        if entry_ok {
            rules_passed += 1;
        }
    }

    let passed = failures.is_empty();
    DomainKnowledgeAuditReport {
        subject_id: format!("actor:{}:{}", snapshot.actor_id, chosen_action),
        rules_evaluated,
        rules_passed,
        ontological_verdict: Some(onto_verdict),
        commonsense_evaluation: Some(cs_eval),
        failures,
        passed,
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

    #[test]
    fn positive_hospital_hotel_factory_apartment_graphs_pass_100pct_of_canonical_slisp_rules() {
        let bundle =
            crate::survival_lisp::compile_canonical_linden_bundle().expect("canonical SLISP01");

        let hospital = BuildingProgramGraph {
            building_id: "linden_general_hospital".into(),
            building_family: "hospital".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [8.0, 0.0]),
                RoomNodeSpec::new(3, "corridor", [0.0, 8.0]),
                RoomNodeSpec::new(4, "nursing_station", [4.0, 10.0]),
                RoomNodeSpec::new(5, "ward", [10.0, 10.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 8.0, 2.2),
                RoomPassageEdge::corridor(1, 3, 8.0, 2.0),
                RoomPassageEdge::corridor(3, 4, 4.5, 1.8),
                RoomPassageEdge::corridor(4, 5, 11.5, 1.8),
            ],
        };

        let hotel = BuildingProgramGraph {
            building_id: "linden_grand_hotel".into(),
            building_family: "hotel".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [12.0, 0.0]),
                RoomNodeSpec::new(3, "kitchen", [0.0, 12.0]),
                RoomNodeSpec::new(4, "vestibule", [5.0, 12.0]),
                RoomNodeSpec::new(5, "restroom", [9.0, 12.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 12.0, 2.4),
                RoomPassageEdge::corridor(1, 4, 13.0, 1.6),
                RoomPassageEdge::doorway(3, 4, 5.0, 1.05),
                RoomPassageEdge::doorway(4, 5, 4.0, 1.00),
            ],
        };

        let factory = BuildingProgramGraph {
            building_id: "linden_textile_mill".into(),
            building_family: "factory".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [14.0, 0.0]),
                RoomNodeSpec::new(3, "loading_bay", [20.0, 15.0]),
                RoomNodeSpec::new(4, "arterial_freight", [36.0, 15.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 14.0, 2.0),
                RoomPassageEdge::corridor(3, 4, 16.0, 3.6),
            ],
        };

        let apartment = BuildingProgramGraph {
            building_id: "linden_courtyard_apts".into(),
            building_family: "apartment".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [10.0, 0.0]),
                RoomNodeSpec::new(3, "kitchen", [4.0, 8.0]),
                RoomNodeSpec::new(4, "hallway", [8.0, 8.0]),
                RoomNodeSpec::new(5, "restroom", [12.0, 8.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 10.0, 1.8),
                RoomPassageEdge::corridor(1, 4, 9.5, 1.5),
                RoomPassageEdge::doorway(3, 4, 4.0, 0.95),
                RoomPassageEdge::doorway(4, 5, 4.0, 0.95),
            ],
        };

        for graph in [hospital, hotel, factory, apartment] {
            let report = audit_program_adjacencies(&bundle.program_adjacencies, &graph);
            assert!(
                report.is_valid(),
                "building '{}' should pass 100% of canonical SLISP01 rules, got failures: {:?}",
                graph.building_id,
                report.failures
            );
            assert_eq!(report.rules_evaluated, 2);
            assert_eq!(report.rules_passed, 2);
        }
    }

    #[test]
    fn flawed_layouts_emit_exact_causal_plan_failure_receipts() {
        let bundle =
            crate::survival_lisp::compile_canonical_linden_bundle().expect("canonical SLISP01");

        // 1. Kitchen directly opening into restroom with NO vestibule -> VestibuleHygieneViolation
        let flawed_hotel = BuildingProgramGraph {
            building_id: "flawed_hygiene_hotel".into(),
            building_family: "hotel".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [8.0, 0.0]),
                RoomNodeSpec::new(3, "kitchen", [4.0, 10.0]),
                RoomNodeSpec::new(4, "restroom", [8.0, 10.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 8.0, 1.8),
                RoomPassageEdge::doorway(3, 4, 4.0, 0.95),
            ],
        };
        let hotel_report = audit_program_adjacencies(&bundle.program_adjacencies, &flawed_hotel);
        assert!(!hotel_report.is_valid());
        assert!(hotel_report.has_failure(CausalFailureCode::VestibuleHygieneViolation));
        let hygiene_rcpt = hotel_report
            .failures
            .iter()
            .find(|f| f.failure_code == CausalFailureCode::VestibuleHygieneViolation)
            .expect("VestibuleHygieneViolation receipt emitted");
        assert_eq!(
            hygiene_rcpt.blocking_axiom,
            OntologicalAxiom::A05AffordanceCommonsenseMatch
        );
        assert_eq!(hygiene_rcpt.location_xz, [6.0, 10.0]);

        // 2. Hospital nursing station 35 m from ward (> 18.0 m limit) -> AdjacencyViolation
        let flawed_hospital = BuildingProgramGraph {
            building_id: "flawed_far_nurse_hospital".into(),
            building_family: "hospital".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [10.0, 0.0]),
                RoomNodeSpec::new(3, "ward", [0.0, 12.0]),
                RoomNodeSpec::new(4, "nursing_station", [35.0, 12.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 10.0, 2.0),
                RoomPassageEdge::corridor(3, 4, 35.0, 1.8),
            ],
        };
        let hosp_report = audit_program_adjacencies(&bundle.program_adjacencies, &flawed_hospital);
        assert!(!hosp_report.is_valid());
        assert!(hosp_report.has_failure(CausalFailureCode::AdjacencyViolation));
        let adj_rcpt = hosp_report
            .failures
            .iter()
            .find(|f| f.failure_code == CausalFailureCode::AdjacencyViolation)
            .expect("AdjacencyViolation receipt emitted");
        assert_eq!(
            adj_rcpt.blocking_axiom,
            OntologicalAxiom::A02SpatialColocation
        );
        assert!(adj_rcpt.detail.contains("35.00 m"));

        // 3. Blocked doorway + narrow corridor -> BlockedDoorway & CorridorWidthViolation
        let flawed_corridor = BuildingProgramGraph {
            building_id: "flawed_blocked_factory".into(),
            building_family: "factory".into(),
            rooms: vec![
                RoomNodeSpec::new(1, "public_lobby", [0.0, 0.0]),
                RoomNodeSpec::new(2, "accessible_egress", [10.0, 0.0]),
                RoomNodeSpec::new(3, "loading_bay", [0.0, 10.0]),
                RoomNodeSpec::new(4, "arterial_freight", [12.0, 10.0]),
            ],
            passages: vec![
                RoomPassageEdge::corridor(1, 2, 10.0, 0.85), // < 1.20 m
                RoomPassageEdge {
                    from_id: 3,
                    to_id: 4,
                    length_m: 12.0,
                    clear_width_m: 2.5,
                    is_corridor: true,
                    blocked: true,
                },
            ],
        };
        let fac_report = audit_program_adjacencies(&bundle.program_adjacencies, &flawed_corridor);
        assert!(!fac_report.is_valid());
        assert!(fac_report.has_failure(CausalFailureCode::CorridorWidthViolation));
        assert!(fac_report.has_failure(CausalFailureCode::BlockedDoorway));
        assert!(fac_report.has_failure(CausalFailureCode::AdjacencyViolation));
    }

    #[test]
    fn commonsense_decision_audit_couples_slisp01_rules_with_a01_to_a08_axioms() {
        let bundle =
            crate::survival_lisp::compile_canonical_linden_bundle().expect("canonical SLISP01");

        // 1. Positive rainy outdoor commute choosing `equip_umbrella` with valid A01-A08 state.
        let mut outdoor_walk = valid_feast_event();
        outdoor_walk.space_tag = "linden_arterial_sidewalk".into();
        outdoor_walk.action_name = "WalkSidewalk".into();
        outdoor_walk.action_class = ActionClass::Commute;
        outdoor_walk.space_traits = SpaceTraits::PUBLIC_ZONE | SpaceTraits::POWERED;
        outdoor_walk.object_traits = ObjectTraits::RAIN_SHIELD;
        outdoor_walk.garment_traits = GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED;
        outdoor_walk.actor_seated = false;

        let rainy_ctx = CommonSenseContext {
            rain_intensity: 0.70,
            temp_c: 12.0,
            hour_of_day: 17.5,
            cargo_kg: 4.0,
            crowd_density: 0.25,
        };
        let ok_rain =
            audit_commonsense_decision(&bundle, &rainy_ctx, "equip_umbrella", &outdoor_walk);
        assert!(
            ok_rain.is_valid(),
            "compliant umbrella choice should pass: {:?}",
            ok_rain.failures
        );
        let eval = ok_rain
            .commonsense_evaluation
            .expect("commonsense evaluation attached");
        assert!((eval.bias_for("equip_umbrella") - 1.35).abs() < 1e-6);

        // 2. Unprotected actor ignoring rain -> UnmetWeatherGear (A05)
        let mut unprotected = outdoor_walk.clone();
        unprotected.object_traits = 0;
        let bad_rain =
            audit_commonsense_decision(&bundle, &rainy_ctx, "stroll_bareheaded", &unprotected);
        assert!(!bad_rain.is_valid());
        assert!(bad_rain.has_failure(CausalFailureCode::UnmetWeatherGear));

        // 3. Heavy cargo (>= 15 kg) ignoring curb-cut ramp -> MissingCurbCut (A02)
        let cargo_ctx = CommonSenseContext {
            rain_intensity: 0.0,
            temp_c: 16.0,
            hour_of_day: 10.0,
            cargo_kg: 24.0,
            crowd_density: 0.2,
        };
        let bad_cargo =
            audit_commonsense_decision(&bundle, &cargo_ctx, "lift_over_curb", &outdoor_walk);
        assert!(!bad_cargo.is_valid());
        assert!(bad_cargo.has_failure(CausalFailureCode::MissingCurbCut));
        let ok_cargo =
            audit_commonsense_decision(&bundle, &cargo_ctx, "use_curb_cut_ramp", &outdoor_walk);
        assert!(ok_cargo.is_valid());

        // 4. Freezing night + closed venue + insolvent budget -> ClosedVenue (A03) + InsolventBudget (A01) + UnmetWeatherGear (A08)
        let mut crisis_snap = outdoor_walk.clone();
        crisis_snap.venue_open_now = false;
        crisis_snap.spend_usd = 4_200.0;
        crisis_snap.garment_traits = GarmentTraits::OUTDOOR_ACCEPTABLE;
        let freezing_night = CommonSenseContext {
            rain_intensity: 0.0,
            temp_c: -3.5,
            hour_of_day: 23.0,
            cargo_kg: 0.0,
            crowd_density: 0.1,
        };
        let bad_crisis =
            audit_commonsense_decision(&bundle, &freezing_night, "loiter_outside", &crisis_snap);
        assert!(!bad_crisis.is_valid());
        assert!(bad_crisis.has_failure(CausalFailureCode::InsolventBudget));
        assert!(bad_crisis.has_failure(CausalFailureCode::ClosedVenue));
        assert!(bad_crisis.has_failure(CausalFailureCode::UnmetWeatherGear));
        let onto = bad_crisis
            .ontological_verdict
            .expect("ontological verdict attached");
        assert!(
            onto.violations
                .contains(&OntologicalAxiom::A01MassAndBudgetConservation)
        );
        assert!(
            onto.violations
                .contains(&OntologicalAxiom::A03InstitutionalAuthorization)
        );
    }
}
