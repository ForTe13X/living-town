//! The town journal. F12 toggles the panel, Ctrl+F12 captures a frame.
//! The separate --gameplay-panel walkthrough on a fresh world may set up a
//! sample household. Browsing during ordinary play must preserve the save.
//! Read input once after world controls and draw after the map and inspector.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use sandbox_world::{
    EmbargoCause, EmbargoStatus, HiDpiPanelLayout, InterTownTradeTreatyKind, Sandbox,
    agents::AgentId,
    ai::social_acting::{
        DialogueProvenance, DialogueWorldContext, MultiTurnDialogueSession, WorldFactKind,
    },
    compose_civic_crisis_or_freight_utterance, compose_coop_guild_or_election_utterance,
    compose_intertown_diplomacy_utterance, evaluate_multi_aspect_hidpi_layout,
    gameplay_loop::{
        AdaptivePacingBand, CareerTier, CivicCrisisKind, CivicCrisisStage, CoOpGuildKind,
        FreightCustodyStage, HousingStanding, HousingTenure, HousingTier, MunicipalOrdinanceKind,
        QUEST_TEMPLATE_CATALOG, QuestDomain, QuestObjectiveKind, QuestStatus,
    },
    stock::ItemKind,
};

use crate::{
    Expedition, PANEL_SHADOW, SimSet,
    hud::print::{
        self, HAZE as MUTED, IVORY as INK, RULE as PANEL_DIVIDER, SEA as ACCENT, SUN as ACCENT_WARM,
    },
    life_sim_hud::LifeSimHudState,
};

pub const SECTION_COUNT: usize = 5;
const PROGRESS_CELLS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GameplaySection {
    #[default]
    Housing,
    Career,
    Quests,
    Dialogue,
    CoOpCouncil,
}

impl GameplaySection {
    pub const ALL: [Self; SECTION_COUNT] = [
        Self::Housing,
        Self::Career,
        Self::Quests,
        Self::Dialogue,
        Self::CoOpCouncil,
    ];

    pub const fn from_index(idx: usize) -> Self {
        match idx % SECTION_COUNT {
            0 => Self::Housing,
            1 => Self::Career,
            2 => Self::Quests,
            3 => Self::Dialogue,
            _ => Self::CoOpCouncil,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Housing => 0,
            Self::Career => 1,
            Self::Quests => 2,
            Self::Dialogue => 3,
            Self::CoOpCouncil => 4,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Housing => "1 Home",
            Self::Career => "2 Work",
            Self::Quests => "3 Notices",
            Self::Dialogue => "4 People",
            Self::CoOpCouncil => "5 Guilds",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Housing => "Home & mortgage",
            Self::Career => "Work & standing",
            Self::Quests => "Town noticeboard",
            Self::Dialogue => "People nearby",
            Self::CoOpCouncil => "Co-op guilds & ballot",
        }
    }

    pub const fn accent_color(self) -> Color {
        match self {
            Self::Housing => ACCENT,
            Self::Career => ACCENT_WARM,
            Self::Quests => Color::srgb(0.62, 0.81, 0.88),
            Self::Dialogue => Color::srgb(1.0, 0.72, 0.62),
            Self::CoOpCouncil => Color::srgb(0.56, 0.84, 0.66),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameplayPanelAction {
    SelectSection(GameplaySection),
    CycleNextSection,
    ClosePanel,
    LeaseHousingNext,
    TakeMortgageNext,
    PayMortgageOrArrears,
    SettleWeek,
    EvaluatePromotion,
    ContributeCivicCrisis,
    AdvanceShelteredDay,
    CycleQuestDomain,
    NextQuest,
    AcceptSelectedQuest,
    CompleteSelectedQuest,
    AdvanceRegionalFreight,
    StartNextDialogue,
    DialogueReply(usize),
    CycleCoOpGuild,
    EnrollOrEscrowCoOpGuild,
    CastOrOpenMunicipalBallot,
    TallyMunicipalElection,
    ToggleDiplomacySubpage,
    CycleTreatyKind,
    CyclePartnerTown,
    SignOrDissolveInterTownTreaty,
    DeclareOrCounterRivalEmbargo,
    ArbitrateRivalEmbargo,
}

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct GameplayPanelLaunch {
    pub open_on_start: bool,
    pub initial_section: usize,
    pub seed_showcase_state: bool,
    pub open_diplomacy_subpage: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameplayPanelSnapshot {
    pub showcase: bool,
    pub cash_usd: f64,
    pub reputation: i16,
    pub current_week: u32,
    pub days_elapsed: u32,
    pub mode_badge: &'static str,
    // Housing & Mortgage
    pub housing_tier: HousingTier,
    pub housing_tenure: HousingTenure,
    pub housing_standing: HousingStanding,
    pub mortgage_principal_usd: f64,
    pub housing_equity_usd: f64,
    pub housing_arrears_usd: f64,
    pub housing_weekly_cost_usd: f64,
    pub housing_paid_total_usd: f64,
    // Career
    pub career_tier: CareerTier,
    pub career_weeks_served: u32,
    pub career_promotions: u32,
    pub completed_commissions: u32,
    pub domain_counts: [u32; 6],
    // Quest Board
    pub quests_total: usize,
    pub quests_active: usize,
    pub quests_completed: usize,
    pub filtered_quest_count: usize,
    pub selected_quest_id: Option<u32>,
    pub selected_quest_title: String,
    pub selected_quest_domain: &'static str,
    pub selected_quest_status: &'static str,
    pub selected_quest_reward_usd: f64,
    pub selected_quest_rep: i16,
    pub selected_quest_min_tier: &'static str,
    pub selected_quest_objective: String,
    pub active_hazard: &'static str,
    pub mutual_aid_tier: u8,
    // v51 Civic-Crisis & 4-Stage Regional Freight
    pub active_crisis_id: Option<u32>,
    pub active_crisis_kind: &'static str,
    pub active_crisis_stage: &'static str,
    pub active_crisis_progress: String,
    pub crises_resolved: u32,
    pub active_freight_id: Option<u32>,
    pub active_freight_commodity: &'static str,
    pub active_freight_units: u16,
    pub active_freight_stage: &'static str,
    pub active_freight_custody: String,
    pub freight_delivered: u32,
    pub freight_conserved: bool,
    pub crisis_freight_brief: Option<String>,
    // Multi-turn provenanced dialogue
    pub dialogue_npc: String,
    pub dialogue_npc_stable_id: u64,
    pub dialogue_stage: &'static str,
    pub dialogue_turn: u8,
    pub dialogue_finished: bool,
    pub dialogue_utterance: String,
    pub dialogue_provenance_summary: String,
    pub dialogue_trust_delta: i16,
    pub dialogue_affection_delta: i16,
    pub dialogue_discount_bps: i16,
    pub dialogue_choices: Vec<String>,
    pub dialogue_memories_count: usize,
    // v52 Co-Op Guild Governance, Municipal Election Ballot & Adaptive Pacing
    pub selected_guild: CoOpGuildKind,
    pub guild_enrolled: bool,
    pub guild_households: usize,
    pub guild_escrow_usd: f64,
    pub guild_dividends_usd: f64,
    pub guilds_enrolled_count: usize,
    pub active_election_id: Option<u32>,
    pub election_ballots_open: bool,
    pub election_households: u32,
    pub player_vote_label: &'static str,
    pub active_ordinance_label: &'static str,
    pub elections_concluded: u32,
    pub pacing_band_label: &'static str,
    pub pacing_difficulty_bps: u16,
    pub pacing_reward_bps: u16,
    pub coop_election_brief: Option<String>,
    // v53 Inter-Town Trade Treaties & Rival Guild Embargoes
    pub diplomacy_subpage: bool,
    pub selected_treaty_kind: InterTownTradeTreatyKind,
    pub selected_partner_town: u32,
    pub selected_treaty_active_id: Option<u32>,
    pub active_treaties_count: usize,
    pub treaty_escrow_total_usd: f64,
    pub latest_treaty_summary: String,
    pub active_embargo_id: Option<u32>,
    pub active_embargo_status: &'static str,
    pub active_embargo_spread_bps: u32,
    pub active_embargo_counter_bps: Option<u32>,
    pub active_embargo_guild: &'static str,
    pub embargoes_settled_count: usize,
    pub diplomacy_speaker: Option<String>,
    pub diplomacy_utterance: Option<String>,
    pub diplomacy_provenance: Option<String>,
}

impl Default for GameplayPanelSnapshot {
    fn default() -> Self {
        Self {
            showcase: false,
            cash_usd: 120.0,
            reputation: 0,
            current_week: 0,
            days_elapsed: 0,
            mode_badge: "ISO (PZ)",
            housing_tier: HousingTier::SharedRoom,
            housing_tenure: HousingTenure::Rented,
            housing_standing: HousingStanding::Current,
            mortgage_principal_usd: 0.0,
            housing_equity_usd: 0.0,
            housing_arrears_usd: 0.0,
            housing_weekly_cost_usd: HousingTier::SharedRoom.weekly_rent_cents() as f64 / 100.0,
            housing_paid_total_usd: 0.0,
            career_tier: CareerTier::Apprentice,
            career_weeks_served: 0,
            career_promotions: 0,
            completed_commissions: 0,
            domain_counts: [0; 6],
            quests_total: 0,
            quests_active: 0,
            quests_completed: 0,
            filtered_quest_count: 0,
            selected_quest_id: None,
            selected_quest_title: QUEST_TEMPLATE_CATALOG[0].title.to_string(),
            selected_quest_domain: short_domain(QUEST_TEMPLATE_CATALOG[0].domain),
            selected_quest_status: "Available",
            selected_quest_reward_usd: QUEST_TEMPLATE_CATALOG[0].base_reward_cents as f64 / 100.0,
            selected_quest_rep: QUEST_TEMPLATE_CATALOG[0].base_reputation,
            selected_quest_min_tier: QUEST_TEMPLATE_CATALOG[0].min_career_tier.label(),
            selected_quest_objective: "Populate 54-quest board to accept".to_string(),
            active_hazard: "Clear",
            mutual_aid_tier: 0,
            active_crisis_id: None,
            active_crisis_kind: CivicCrisisKind::WinterGridBrownout.label(),
            active_crisis_stage: "Standby",
            active_crisis_progress: "0/2 Timber, 0h vol".to_string(),
            crises_resolved: 0,
            active_freight_id: None,
            active_freight_commodity: ItemKind::Beans.label(),
            active_freight_units: 0,
            active_freight_stage: "Standby",
            active_freight_custody: "Farm->Granary->Depot->Retail".to_string(),
            freight_delivered: 0,
            freight_conserved: true,
            crisis_freight_brief: None,
            dialogue_npc: "Neighborhood Resident".to_string(),
            dialogue_npc_stable_id: 0,
            dialogue_stage: "Ready",
            dialogue_turn: 0,
            dialogue_finished: false,
            dialogue_utterance:
                "Click [Start Talk] or press [Enter] for grounded 3-5 turn NPC dialogue."
                    .to_string(),
            dialogue_provenance_summary: "0 verified citations (ready)".to_string(),
            dialogue_trust_delta: 0,
            dialogue_affection_delta: 0,
            dialogue_discount_bps: 0,
            dialogue_choices: Vec::new(),
            dialogue_memories_count: 0,
            selected_guild: CoOpGuildKind::FarmersGranaryCoOp,
            guild_enrolled: false,
            guild_households: 0,
            guild_escrow_usd: 0.0,
            guild_dividends_usd: 0.0,
            guilds_enrolled_count: 0,
            active_election_id: None,
            election_ballots_open: false,
            election_households: 0,
            player_vote_label: "Uncommitted",
            active_ordinance_label: "None enacted",
            elections_concluded: 0,
            pacing_band_label: "Balanced Flow",
            pacing_difficulty_bps: 10_000,
            pacing_reward_bps: 10_000,
            coop_election_brief: None,
            diplomacy_subpage: false,
            selected_treaty_kind: InterTownTradeTreatyKind::MutualGrainCorridor,
            selected_partner_town: 1,
            selected_treaty_active_id: None,
            active_treaties_count: 0,
            treaty_escrow_total_usd: 0.0,
            latest_treaty_summary: "No active inter-town treaties signed yet".to_string(),
            active_embargo_id: None,
            active_embargo_status: "Clear",
            active_embargo_spread_bps: 0,
            active_embargo_counter_bps: None,
            active_embargo_guild: "None",
            embargoes_settled_count: 0,
            diplomacy_speaker: None,
            diplomacy_utterance: None,
            diplomacy_provenance: None,
        }
    }
}

#[derive(Resource, Debug)]
pub struct GameplayPanelState {
    pub visible: bool,
    pub section: GameplaySection,
    pub diplomacy_subpage: bool,
    pub quest_domain_filter: Option<QuestDomain>,
    pub selected_quest_idx: usize,
    pub selected_guild_idx: usize,
    pub selected_treaty_idx: usize,
    pub selected_partner_town: Option<u32>,
    pub hidpi_layout: HiDpiPanelLayout,
    pub active_dialogue: Option<MultiTurnDialogueSession>,
    pub dialogue_turn_elapsed_s: f32,
    pub dialogue_npc_cursor: usize,
    pub last_feedback: String,
    pub actions_executed: u32,
    pub seeded_once: bool,
    /// A journal reply is audible only while this journal owns the view.
    pub(crate) speaking: bool,
    pub(crate) turn_id: u64,
    pub focused_action_slot: Option<usize>,
    pub dirty: bool,
    pub snap: GameplayPanelSnapshot,
}

impl GameplayPanelState {
    pub fn new(open_on_start: bool, initial_section: usize) -> Self {
        Self {
            visible: open_on_start,
            section: GameplaySection::from_index(initial_section),
            diplomacy_subpage: false,
            quest_domain_filter: None,
            selected_quest_idx: 0,
            selected_guild_idx: 0,
            selected_treaty_idx: 0,
            selected_partner_town: None,
            hidpi_layout: evaluate_multi_aspect_hidpi_layout(1_440, 900, 1.0),
            active_dialogue: None,
            dialogue_turn_elapsed_s: 0.0,
            dialogue_npc_cursor: 0,
            last_feedback: "Choose a page. F12 closes the town journal.".to_string(),
            actions_executed: 0,
            seeded_once: false,
            speaking: false,
            turn_id: 0,
            focused_action_slot: None,
            dirty: true,
            snap: GameplayPanelSnapshot::default(),
        }
    }

    /// Resolve the active partner town (`1..=23`) for bilateral inter-town diplomacy.
    pub fn resolved_partner_town(&self) -> u32 {
        let max_partner = (sandbox_world::intertown_v53::INTERTOWN_TOWN_COUNT as u32)
            .saturating_sub(1)
            .max(1);
        self.selected_partner_town
            .map(|t| t.clamp(1, max_partner))
            .unwrap_or_else(|| (self.selected_treaty_idx as u32 % max_partner) + 1)
    }

    /// Expose active NPC utterance & elapsed turn time for live 24-channel ARKit FACS lip-sync.
    pub fn active_lipsync_utterance(&self) -> Option<(u64, &str, f32)> {
        let dlg = self.active_dialogue.as_ref()?;
        let turn = dlg.history.last()?;
        Some((
            dlg.context.npc_stable_id,
            turn.npc_utterance.as_str(),
            self.dialogue_turn_elapsed_s,
        ))
    }
}

/// Speech and the face rig consume the same visible turn. The journal
/// mirrors a dialogue into the inspector for reading. It is still one
/// conversation and it falls silent when hidden, covered or at the shop.
pub(crate) fn spoken_line<'a>(
    at_counter: bool,
    panel: Option<&'a GameplayPanelState>,
    inspector: Option<&'a LifeSimHudState>,
) -> Option<(u64, &'a str, Option<f32>)> {
    if at_counter {
        return None;
    }
    if let Some(panel) = panel {
        if !panel.speaking || !panel.visible || panel.section != GameplaySection::Dialogue {
            return None;
        }
        let (id, text, age) = panel.active_lipsync_utterance()?;
        return Some((id, text, Some(age)));
    }
    let hud = inspector.filter(|h| h.visible && h.active_tab == 4)?;
    let dlg = hud.active_dialogue.as_ref()?;
    let turn = dlg.history.last()?;
    Some((dlg.context.npc_stable_id, turn.npc_utterance.as_str(), None))
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GameplayPanelInputSet;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GameplayPanelHudSet;

#[derive(Component)]
pub struct GameplayPanelRoot;

#[derive(Component, Clone, Copy)]
pub struct PanelTabChip(pub GameplaySection);

#[derive(Component, Clone, Copy)]
pub struct PanelActionButton(pub usize);

#[derive(Component)]
struct PanelActionButtonLabel(usize);

#[derive(Component)]
struct PanelCloseButton;

#[derive(Component)]
pub struct PanelDiplomacyButton;

#[derive(Component)]
struct PanelDiplomacyButtonLabel;

#[derive(Component)]
enum PanelTextSlot {
    SectionTitle,
    TopSummary,
    BodyPrimary,
    BodySecondary,
    MeterCaption,
    FeedbackLine,
}

#[derive(Component)]
struct PanelMeterCell(usize);

#[derive(Default, Clone, Copy, Debug)]
pub struct GameplayPanelPlugin;

impl Plugin for GameplayPanelPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GameplayPanelState::new(false, 0))
            .add_systems(Startup, initialize_gameplay_panel)
            .add_systems(
                Update,
                handle_gameplay_panel_input
                    .in_set(GameplayPanelInputSet)
                    .in_set(SimSet::Input)
                    .after(crate::input),
            )
            .add_systems(
                Update,
                (
                    setup_gameplay_panel.run_if(crate::hud::needs_panel::<
                        GameplayPanelState,
                        GameplayPanelRoot,
                    >(|s| s.visible)),
                    sync_gameplay_panel_hidpi_layout,
                    refresh_gameplay_panel,
                )
                    .chain()
                    .in_set(GameplayPanelHudSet)
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(crate::hud::toggle_hud)
                    .after(crate::life_sim_hud::LifeSimHudSet),
            );
    }
}

fn ascii_clean(raw: &str, max_chars: usize) -> String {
    let cleaned = raw
        .replace('\u{2014}', " - ")
        .replace('\u{2013}', "-")
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"");
    let count = cleaned.chars().count();
    if count <= max_chars {
        cleaned
    } else {
        let take = max_chars.saturating_sub(3);
        let mut out: String = cleaned.chars().take(take).collect();
        out.push_str("...");
        out
    }
}

fn short_domain(d: QuestDomain) -> &'static str {
    match d {
        QuestDomain::CulinaryGastronomy => "Culinary",
        QuestDomain::SupplyShockLogistics => "Logistics",
        QuestDomain::MedicalCareEscort => "Medical",
        QuestDomain::CraftRepair => "Craft",
        QuestDomain::CulturalSalonPerformance => "Salon",
        QuestDomain::RuralVillageTrade => "RuralTrade",
    }
}

fn tenure_label(t: HousingTenure) -> &'static str {
    match t {
        HousingTenure::Rented => "Rented",
        HousingTenure::Mortgaged => "Mortgaged",
        HousingTenure::OwnedOutright => "Owned",
    }
}

fn standing_label(s: HousingStanding) -> &'static str {
    match s {
        HousingStanding::Current => "Current",
        HousingStanding::GraceWarning => "Grace Warn",
        HousingStanding::FinalNotice => "Final Notice",
        HousingStanding::DelinquentShelter => "Delinquent",
        HousingStanding::EvictedDowngraded => "Downgraded",
    }
}

fn quest_status_label(s: QuestStatus) -> &'static str {
    match s {
        QuestStatus::Available => "Available",
        QuestStatus::Active => "Active",
        QuestStatus::Completed => "Completed",
        QuestStatus::Expired => "Expired",
    }
}

fn crisis_stage_label(s: CivicCrisisStage) -> &'static str {
    match s {
        CivicCrisisStage::AlertMobilization => "1/3 Alert",
        CivicCrisisStage::FieldMitigation => "2/3 Mitigation",
        CivicCrisisStage::StabilizationAudit => "3/3 Audit",
        CivicCrisisStage::Resolved => "Resolved",
        CivicCrisisStage::FailedEscalated => "Escalated",
    }
}

fn freight_stage_label(s: FreightCustodyStage) -> &'static str {
    match s {
        FreightCustodyStage::AtOriginFarm => "1/4 Farm",
        FreightCustodyStage::AtGranaryWarehouse => "2/4 Granary",
        FreightCustodyStage::AtRegionalDepot => "3/4 Depot",
        FreightCustodyStage::DeliveredToRetailMerchant => "4/4 Retail",
    }
}

fn pacing_band_label(b: AdaptivePacingBand) -> &'static str {
    match b {
        AdaptivePacingBand::RecoveryCushion => "Recovery Cushion",
        AdaptivePacingBand::BalancedFlow => "Balanced Flow",
        AdaptivePacingBand::MasteryChallenge => "Mastery Challenge",
    }
}

fn short_ordinance_label(o: MunicipalOrdinanceKind) -> &'static str {
    match o {
        MunicipalOrdinanceKind::GranaryDividendCharter => "Granary Dividend",
        MunicipalOrdinanceKind::WinterFuelMutualAid => "Winter Fuel Aid",
        MunicipalOrdinanceKind::RegionalFreightTollRelief => "Freight Toll Relief",
    }
}

fn next_housing_tier(tier: HousingTier) -> HousingTier {
    match tier {
        HousingTier::SharedRoom => HousingTier::StudioFlat,
        HousingTier::StudioFlat => HousingTier::Townhouse,
        HousingTier::Townhouse => HousingTier::AtelierLoft,
        HousingTier::AtelierLoft => HousingTier::SharedRoom,
    }
}

fn next_mortgage_tier(tier: HousingTier, tenure: HousingTenure) -> HousingTier {
    match (tier, tenure) {
        (HousingTier::SharedRoom, _) => HousingTier::StudioFlat,
        (HousingTier::StudioFlat, HousingTenure::Rented) => HousingTier::StudioFlat,
        (HousingTier::StudioFlat, _) => HousingTier::Townhouse,
        (HousingTier::Townhouse, HousingTenure::Rented) => HousingTier::Townhouse,
        (HousingTier::Townhouse, _) => HousingTier::AtelierLoft,
        (HousingTier::AtelierLoft, _) => HousingTier::AtelierLoft,
    }
}

fn format_objective(obj: QuestObjectiveKind) -> String {
    match obj {
        QuestObjectiveKind::DeliverItem { item, qty } => {
            format!("Deliver {qty}x {}", item.label())
        }
        QuestObjectiveKind::CookAndShareMeals {
            ingredient,
            meals_required,
            min_citizens_fed,
        } => format!(
            "Cook {meals_required}x {} & feed {min_citizens_fed}+ citizens",
            ingredient.label()
        ),
        QuestObjectiveKind::ResolveSupplyShock { restock_units } => {
            format!("Clear supply shock (+{restock_units} restock)")
        }
        QuestObjectiveKind::MedicalCareAid {
            patients_required,
            requires_bandage,
        } => {
            if requires_bandage {
                format!("Treat {patients_required} patient(s) w/ Bandage")
            } else {
                format!("Escort/assist {patients_required} patient(s)")
            }
        }
        QuestObjectiveKind::CraftAndDeliver {
            input_item,
            output_item,
            qty,
        } => format!(
            "Craft {qty}x {} -> {}",
            input_item.label(),
            output_item.label()
        ),
        QuestObjectiveKind::HostCulturalSalon {
            refreshment,
            qty,
            min_attendees,
        } => format!(
            "Host salon ({qty}x {}, {min_attendees}+ guests)",
            refreshment.label()
        ),
        QuestObjectiveKind::RuralCaravanTrade {
            export_item,
            import_item,
            qty,
        } => format!(
            "Trade {qty}x {} <-> {}",
            export_item.label(),
            import_item.label()
        ),
    }
}

fn format_provenance(prov: &[DialogueProvenance]) -> String {
    if prov.is_empty() {
        return "0 citations (0 hallucinations)".to_string();
    }
    let mut tags = Vec::new();
    for p in prov.iter().take(3) {
        match *p {
            DialogueProvenance::WitnessedMemory { gossip_hops, .. } => {
                tags.push(format!("Witnessed(hop={gossip_hops})"));
            }
            DialogueProvenance::VerifiedWorldFact(WorldFactKind::PlayerCareerTier(tier)) => {
                tags.push(format!("Career({})", tier.label()));
            }
            DialogueProvenance::VerifiedWorldFact(WorldFactKind::SharedMealHistory(n)) => {
                tags.push(format!("Meals({n})"));
            }
            DialogueProvenance::VerifiedWorldFact(WorldFactKind::ActiveWeatherHazard(h)) => {
                tags.push(format!("Hazard({})", h.label()));
            }
            DialogueProvenance::VerifiedWorldFact(WorldFactKind::ActiveLocalShortage) => {
                tags.push("Shortage".to_string());
            }
            DialogueProvenance::VerifiedWorldFact(WorldFactKind::RelationshipStanding {
                familiarity,
                trust,
                ..
            }) => {
                tags.push(format!("Rel(f{familiarity}/t{trust:+})"));
            }
            DialogueProvenance::DirectDialogueHistory {
                conversations_held, ..
            } => {
                tags.push(format!("History({conversations_held})"));
            }
        }
    }
    format!("{} verified: {}", prov.len(), tags.join(", "))
}

// The journal may introduce an adjacent resident. The counter owns shop
// conversations so that a rebuff, an unreturned greeting or a boundary
// cannot be bypassed by asking through a second UI.
fn journal_invitation(world: &Sandbox) -> &'static str {
    if world.active_building_kind() == Some(worldgen::BuildingKind::Shop) {
        "Close the journal. Stand beside someone and press A or Enter."
    } else {
        "Stand beside someone and choose Next person."
    }
}

fn journal_listener(world: &Sandbox, cursor: usize) -> Option<MultiTurnDialogueSession> {
    if world.active_building_kind() == Some(worldgen::BuildingKind::Shop) {
        return None;
    }
    let mut nearby = world.nearby_interactable_npcs(1);
    nearby.retain(|(_, _, at)| *at != world.player());
    let (who, _, _) = nearby.get(cursor % nearby.len().max(1))?;
    world.start_npc_dialogue_session(*who)
}

fn still_beside(world: &Sandbox, id: u64) -> bool {
    if world.active_building_kind() == Some(worldgen::BuildingKind::Shop) {
        return false;
    }
    let agents = world.agent_store();
    let Some(slot) = agents.slot_for_stable_id(id) else {
        return false;
    };
    if slot == world.active_protagonist_id() || !agents.is_alive(slot) {
        return false;
    }
    let pos = world.agent_position(slot);
    let p = world.player();
    pos.level == world.player_level()
        && pos
            .point
            .x
            .abs_diff(p.x)
            .saturating_add(pos.point.y.abs_diff(p.y))
            == 1
}

fn retire_distant_listener(
    world: &Sandbox,
    state: &mut GameplayPanelState,
    life: Option<&mut LifeSimHudState>,
) {
    if state.seeded_once {
        return;
    }
    let Some(id) = state
        .active_dialogue
        .as_ref()
        .map(|d| d.context.npc_stable_id)
    else {
        return;
    };
    if still_beside(world, id) {
        return;
    }
    state.active_dialogue = None;
    state.dirty = true;
    state.last_feedback = "You are out of earshot.".to_string();
    if let Some(life) = life
        && life
            .active_dialogue
            .as_ref()
            .is_some_and(|d| d.context.npc_stable_id == id)
    {
        life.active_dialogue = None;
        life.dirty = true;
    }
}

fn start_showcase_dialogue(world: &Sandbox, npc_cursor: usize) -> MultiTurnDialogueSession {
    let mut live_ids: Vec<AgentId> = world
        .nearby_interactable_npcs(48)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    if live_ids.is_empty() {
        let active_id = world.active_protagonist_id();
        for idx in 0..world.agent_store().len().min(32) {
            let id = AgentId(idx as u32);
            if id != active_id && world.agent_store().is_alive(id) {
                live_ids.push(id);
            }
        }
    }
    if !live_ids.is_empty() {
        let pick = live_ids[npc_cursor % live_ids.len()];
        if let Some(session) = world.start_npc_dialogue_session(pick) {
            return session;
        }
    }
    let gl = world.gameplay_loop();
    let roster: &[(u64, &str)] = &[
        (10_042, "Claire Moreau"),
        (10_077, "Julien Lefevre"),
        (10_113, "Elena Vance"),
        (10_188, "Marcus Brenner"),
    ];
    let (npc_id, npc_name) = roster[npc_cursor % roster.len()];
    let prev_mem = gl.npc_dialogue_memories.get(&npc_id);
    let ctx = DialogueWorldContext {
        npc_stable_id: npc_id,
        npc_name: npc_name.to_string(),
        player_stable_id: world.protagonist_economy_id(),
        tick: world.inhabitant_tick(),
        player_career_tier: gl.career.tier,
        active_hazard: gl.hazard.active_hazard,
        local_shortage_active: gl.supply_shock_active,
        community_meals_shared: gl.meals_shared,
        shared_meals_with_npc: prev_mem.map_or(0, |m| m.shared_meals_remembered),
        player_reputation: world.player_reputation_at(None),
        npc_needs: sandbox_world::needs::NeedsPacked::default(),
        npc_traits: sandbox_world::ai::traits::Traits::default(),
        npc_temperament: sandbox_world::inhabitants::Temperament::Steady,
    };
    MultiTurnDialogueSession::start(ctx, None, world.social_ledger(), prev_mem)
}

/// Seed a sample noticeboard + market stock + opening grounded multi-turn dialogue
/// only on explicit showcase launch in a fresh world.
pub fn seed_gameplay_panel_session(
    world: &mut Sandbox,
    state: &mut GameplayPanelState,
    life_hud: Option<&mut LifeSimHudState>,
) {
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    if world.gameplay_loop().quests.len() < 64 {
        let need = 68_usize.saturating_sub(world.gameplay_loop().quests.len());
        let _ = world.populate_quest_board(need);
    }
    if world.gameplay_loop().civic_crises.is_empty() {
        let _ = world.start_civic_crisis_arc(CivicCrisisKind::WinterGridBrownout, shop);
    }
    if world.gameplay_loop().freight_contracts.is_empty() {
        let corridor = world.seed_v300_regional_freight_corridor();
        let _ = world.dispatch_regional_freight_contract(ItemKind::Beans, 8, corridor);
    }
    let _ = world.seed_coop_guilds();
    if world.gameplay_loop().election_cycles.is_empty() {
        let cyc = world.open_municipal_election_cycle();
        let _ = world.cast_player_municipal_ballot(
            cyc.election_id,
            MunicipalOrdinanceKind::GranaryDividendCharter,
        );
    }
    let _ = world.update_adaptive_pacing_tuner();
    if state.section == GameplaySection::CoOpCouncil {
        let _ = world.enroll_player_in_coop_guild(CoOpGuildKind::FarmersGranaryCoOp);
    }
    if state.diplomacy_subpage {
        if world.gameplay_loop().intertown_treaties.is_empty() {
            let _ = world.sign_intertown_trade_treaty(
                InterTownTradeTreatyKind::MutualGrainCorridor,
                0,
                1,
            );
        }
        if world.gameplay_loop().guild_embargoes.is_empty() {
            let _ = world.declare_rival_guild_embargo(
                CoOpGuildKind::MerchantsMutualExchange,
                2,
                0,
                EmbargoCause::TariffRetaliation,
                1_800,
            );
            if let Some(eid) = world
                .gameplay_loop()
                .guild_embargoes
                .last()
                .map(|e| e.embargo_id)
            {
                let _ = world.table_embargo_counter_offer(eid, 900);
            }
        }
    }
    if state.active_dialogue.is_none() {
        let dlg = start_showcase_dialogue(world, state.dialogue_npc_cursor);
        if let Some(lh) = life_hud {
            lh.active_dialogue = Some(dlg.clone());
            lh.dirty = true;
        }
        state.active_dialogue = Some(dlg);
        state.dialogue_turn_elapsed_s = 0.0;
        state.turn_id = state.turn_id.wrapping_add(1);
    }
    state.seeded_once = true;
    state.dirty = true;
}

fn filtered_quest_indices(world: &Sandbox, domain_filter: Option<QuestDomain>) -> Vec<usize> {
    world
        .gameplay_loop()
        .quests
        .iter()
        .enumerate()
        .filter(|(_, q)| domain_filter.is_none_or(|d| q.domain == d))
        .map(|(i, _)| i)
        .collect()
}

/// Execute one journal action. Only successful operations advance the action counter.
pub fn execute_gameplay_panel_action(
    world: &mut Sandbox,
    state: &mut GameplayPanelState,
    life_hud: Option<&mut LifeSimHudState>,
    action: GameplayPanelAction,
) -> String {
    // Browsing is entirely local. In particular it must not bootstrap
    // a remote shop, fabricate inventory, or trigger an outdoor handoff.
    let mut life_hud = life_hud;
    retire_distant_listener(world, state, life_hud.as_deref_mut());
    let mut performed = false;
    let msg = match action {
        GameplayPanelAction::SelectSection(sec) => {
            state.section = sec;
            if sec != GameplaySection::CoOpCouncil {
                state.diplomacy_subpage = false;
            }
            format!("Viewing {}.", sec.short_label())
        }
        GameplayPanelAction::CycleNextSection => {
            state.section = GameplaySection::from_index(state.section.index() + 1);
            state.diplomacy_subpage = false;
            format!("Viewing {}.", state.section.short_label())
        }
        GameplayPanelAction::ToggleDiplomacySubpage => {
            if state.section != GameplaySection::CoOpCouncil {
                state.section = GameplaySection::CoOpCouncil;
                state.diplomacy_subpage = true;
            } else {
                state.diplomacy_subpage = !state.diplomacy_subpage;
            }
            if state.diplomacy_subpage {
                "Viewing Inter-Town Treaties & Rival Embargoes.".to_string()
            } else {
                "Viewing Co-op guilds & ballot.".to_string()
            }
        }
        GameplayPanelAction::CycleTreatyKind => {
            state.selected_treaty_idx =
                (state.selected_treaty_idx + 1) % InterTownTradeTreatyKind::ALL.len();
            let k = InterTownTradeTreatyKind::ALL[state.selected_treaty_idx];
            let partner_town = state.resolved_partner_town();
            format!(
                "Selected {} (Towns 0<->{partner_town}, -{:.1}% tariff, ${:.0} bond).",
                k.label(),
                f64::from(k.tariff_relief_bps()) / 100.0,
                k.escrow_bond_cents() as f64 / 100.0
            )
        }
        GameplayPanelAction::CyclePartnerTown => {
            let max_partner = (sandbox_world::intertown_v53::INTERTOWN_TOWN_COUNT as u32)
                .saturating_sub(1)
                .max(1);
            let next = (state.resolved_partner_town() % max_partner) + 1;
            state.selected_partner_town = Some(next);
            let k = InterTownTradeTreatyKind::ALL
                [state.selected_treaty_idx % InterTownTradeTreatyKind::ALL.len()];
            format!(
                "Selected partner Town #{next} for {} (Towns 0<->{next}).",
                k.label()
            )
        }
        GameplayPanelAction::SignOrDissolveInterTownTreaty => {
            let k = InterTownTradeTreatyKind::ALL
                [state.selected_treaty_idx % InterTownTradeTreatyKind::ALL.len()];
            let partner_town = state.resolved_partner_town();
            let existing_id = world
                .gameplay_loop()
                .intertown_treaties
                .iter()
                .find(|t| t.active && t.kind == k && t.town_a == 0 && t.town_b == partner_town)
                .map(|t| t.treaty_id);
            if let Some(tid) = existing_id {
                match world.dissolve_intertown_trade_treaty(tid) {
                    Ok(refund) => {
                        performed = true;
                        format!(
                            "Dissolved Treaty #{tid} ({}) · refunded ${:.2} escrow.",
                            k.label(),
                            refund as f64 / 100.0
                        )
                    }
                    Err(e) => format!("Cannot dissolve Treaty #{tid}: {e:?}."),
                }
            } else {
                match world.sign_intertown_trade_treaty(k, 0, partner_town) {
                    Ok(t) => {
                        performed = true;
                        format!(
                            "Signed Treaty #{} {} (Towns 0<->{partner_town}, -${:.2} escrow, -{:.1}% tariff).",
                            t.treaty_id,
                            k.label(),
                            t.escrow_bond_cents as f64 / 100.0,
                            f64::from(t.tariff_relief_bps) / 100.0
                        )
                    }
                    Err(e) => format!("Treaty {} declined ({e:?}).", k.label()),
                }
            }
        }
        GameplayPanelAction::DeclareOrCounterRivalEmbargo => {
            let open_emb = world
                .gameplay_loop()
                .guild_embargoes
                .iter()
                .rev()
                .find(|e| !e.settled)
                .cloned();
            if let Some(emb) = open_emb {
                let next_counter = emb
                    .counter_offer_bps
                    .map_or(emb.tariff_spread_bps / 2, |c| (c / 2).max(300));
                match world.table_embargo_counter_offer(emb.embargo_id, next_counter) {
                    Ok(()) => {
                        performed = true;
                        format!(
                            "Embargo #{}: tabled {:.1}% counter-offer to {}.",
                            emb.embargo_id,
                            f64::from(next_counter) / 100.0,
                            emb.rival_guild.label()
                        )
                    }
                    Err(e) => format!("Counter-offer on #{} failed: {e:?}.", emb.embargo_id),
                }
            } else if state.seeded_once
                || world
                    .economy()
                    .accounts
                    .balance(sandbox_world::economy::accounts::AccountId::Municipality)
                    >= 5_000
            {
                let idx = world.gameplay_loop().guild_embargoes.len();
                let rival = CoOpGuildKind::ALL[(idx + 2) % CoOpGuildKind::ALL.len()];
                let cause = EmbargoCause::ALL[idx % EmbargoCause::ALL.len()];
                let origin = ((idx as u32) % 22) + 2;
                match world.declare_rival_guild_embargo(rival, origin, 0, cause, 1_800) {
                    Ok(emb) => {
                        performed = true;
                        format!(
                            "Embargo #{} declared by {} (Town {origin}->0, +18.0% spread, ${:.2} escrow).",
                            emb.embargo_id,
                            rival.label(),
                            emb.escrowed_penalty_cents as f64 / 100.0
                        )
                    }
                    Err(e) => format!("Embargo notice declined ({e:?})."),
                }
            } else {
                "No open guild embargo on the corridor.".to_string()
            }
        }
        GameplayPanelAction::ArbitrateRivalEmbargo => {
            let open_id = world
                .gameplay_loop()
                .guild_embargoes
                .iter()
                .rev()
                .find(|e| !e.settled)
                .map(|e| e.embargo_id);
            if !current_terms(world, &state.snap, action) {
                "The embargo docket changed. Review terms before arbitrating.".to_string()
            } else if let Some(eid) = open_id {
                match world.arbitrate_rival_guild_embargo(eid) {
                    Ok(out) => {
                        performed = true;
                        format!(
                            "Arbitrated Embargo #{eid} at {:.1}% (refund ${:.2}, damages ${:.2}).",
                            f64::from(out.final_tariff_spread_bps) / 100.0,
                            out.refund_to_origin_cents as f64 / 100.0,
                            out.damages_to_target_cents as f64 / 100.0
                        )
                    }
                    Err(e) => format!("Embargo #{eid} arbitration failed: {e:?}."),
                }
            } else {
                "No open guild embargo awaits arbitration.".to_string()
            }
        }
        GameplayPanelAction::ClosePanel => {
            state.visible = false;
            "Press F12 to open the town journal.".to_string()
        }
        GameplayPanelAction::LeaseHousingNext => {
            let next = next_housing_tier(world.gameplay_loop().housing.tier);
            match world.player_lease_housing(next) {
                Ok(deposit) => {
                    performed = true;
                    format!(
                        "Leased {} (-${:.2} conserved rent deposit).",
                        next.label(),
                        deposit as f64 / 100.0
                    )
                }
                Err(e) => format!("Lease {} unavailable: {e:?}.", next.label()),
            }
        }
        GameplayPanelAction::TakeMortgageNext => {
            let h = &world.gameplay_loop().housing;
            let target = next_mortgage_tier(h.tier, h.tenure);
            match world.player_take_mortgage(target) {
                Ok(down) => {
                    performed = true;
                    format!(
                        "Opened {} mortgage (-${:.2} down, ${:.2} principal).",
                        target.label(),
                        down as f64 / 100.0,
                        world.gameplay_loop().housing.mortgage_principal_cents as f64 / 100.0
                    )
                }
                Err(e) => format!(
                    "Mortgage {} needs ${:.2} down ({e:?}).",
                    target.label(),
                    target.down_payment_cents() as f64 / 100.0
                ),
            }
        }
        GameplayPanelAction::PayMortgageOrArrears => {
            let arrears = world.gameplay_loop().housing.arrears_cents;
            if arrears > 0 {
                match world.player_pay_housing_arrears(arrears) {
                    Ok(paid) => {
                        performed = true;
                        format!("Cleared ${:.2} housing arrears.", paid as f64 / 100.0)
                    }
                    Err(e) => format!("Arrears payment declined: {e:?}."),
                }
            } else {
                match world.player_pay_extra_mortgage_principal(2_000) {
                    Ok(paid) => {
                        performed = true;
                        format!(
                            "Prepaid ${:.2} mortgage principal (rem ${:.2}).",
                            paid as f64 / 100.0,
                            world.gameplay_loop().housing.mortgage_principal_cents as f64 / 100.0
                        )
                    }
                    Err(_) => "No active mortgage principal or arrears to pay.".to_string(),
                }
            }
        }
        GameplayPanelAction::SettleWeek => {
            let out = world.process_weekly_housing_and_career();
            performed = true;
            if let Some(promo) = out.promoted_to {
                format!(
                    "Week {}: stipend +${:.2}, housing -${:.2}, PROMOTED to {}!",
                    out.week_number,
                    out.stipend_paid_cents as f64 / 100.0,
                    out.housing_paid_cents as f64 / 100.0,
                    promo.label()
                )
            } else {
                format!(
                    "Week {}: stipend +${:.2}, housing -${:.2} ({}).",
                    out.week_number,
                    out.stipend_paid_cents as f64 / 100.0,
                    out.housing_paid_cents as f64 / 100.0,
                    standing_label(out.standing)
                )
            }
        }
        GameplayPanelAction::EvaluatePromotion => {
            if let Some(tier) = world.evaluate_career_promotion() {
                performed = true;
                format!(
                    "Promoted to {} (+${:.2}/wk stipend)!",
                    tier.label(),
                    tier.weekly_stipend_cents() as f64 / 100.0
                )
            } else if let Some(next) = world.gameplay_loop().career.tier.next() {
                let done = world.gameplay_loop().completed_commissions;
                let rep = world.player_reputation_at(None);
                format!(
                    "Next tier {} needs {}/{} commissions & {}/{} rep.",
                    next.label(),
                    done,
                    next.min_completed_commissions(),
                    rep,
                    next.min_reputation()
                )
            } else {
                "Civic Steward (max 4/4 tier) already attained.".to_string()
            }
        }
        GameplayPanelAction::ContributeCivicCrisis => {
            let active = world
                .gameplay_loop()
                .civic_crises
                .iter()
                .rev()
                .find(|c| !c.stage.is_terminal());
            if !current_terms(world, &state.snap, action) {
                "The relief roster changed. Check the current call.".to_owned()
            } else if let Some(arc) = active {
                let id = arc.crisis_id;
                // The button explicitly offers time. Never purchase materials,
                // spend the player's stock or start another emergency here.
                match world.contribute_to_civic_crisis_arc(id, None, 8) {
                    Ok(out) => {
                        performed = true;
                        format!(
                            "Crisis #{id} · {} · 8 hours volunteered · +${:.2}",
                            crisis_stage_label(out.stage_after),
                            out.grant_paid_cents as f64 / 100.
                        )
                    }
                    Err(e) => format!("Unable to volunteer for #{id} ({e:?})."),
                }
            } else if state.seeded_once {
                let kinds = CivicCrisisKind::ALL;
                let next = kinds[world.gameplay_loop().civic_crises.len() % kinds.len()];
                let shop = world.ensure_playable_town_loop_seeded();
                let arc = world.start_civic_crisis_arc(next, shop);
                performed = true;
                format!("Practice call #{} · {}", arc.crisis_id, next.label())
            } else {
                "No volunteer shifts are open.".to_owned()
            }
        }
        GameplayPanelAction::AdvanceShelteredDay => {
            let sum = world.advance_gameplay_day(24);
            performed = true;
            if let Some(wk) = sum.weekly_settlement {
                format!(
                    "Day {} settled Week {} (stipend +${:.2}, housing -${:.2}).",
                    sum.days_elapsed,
                    wk.week_number,
                    wk.stipend_paid_cents as f64 / 100.0,
                    wk.housing_paid_cents as f64 / 100.0
                )
            } else {
                format!(
                    "Advanced to Day {} (Week {}, Warmth {}, Fatigue {}).",
                    sum.days_elapsed,
                    sum.current_week,
                    sum.hazard_outcome.player_warmth_after,
                    sum.hazard_outcome.player_fatigue_after
                )
            }
        }
        GameplayPanelAction::CycleQuestDomain => {
            state.quest_domain_filter = match state.quest_domain_filter {
                None => Some(QuestDomain::ALL[0]),
                Some(cur) => {
                    let pos = QuestDomain::ALL.iter().position(|&d| d == cur).unwrap_or(0);
                    if pos + 1 < QuestDomain::ALL.len() {
                        Some(QuestDomain::ALL[pos + 1])
                    } else {
                        None
                    }
                }
            };
            state.selected_quest_idx = 0;
            let label = state
                .quest_domain_filter
                .map_or("All notices", short_domain);
            format!("Quest filter: {label}.")
        }
        GameplayPanelAction::NextQuest => {
            let indices = filtered_quest_indices(world, state.quest_domain_filter);
            if indices.is_empty() {
                "No quests match current domain filter.".to_string()
            } else {
                state.selected_quest_idx = (state.selected_quest_idx + 1) % indices.len();
                let q = &world.gameplay_loop().quests[indices[state.selected_quest_idx]];
                format!(
                    "Selected #{} {} [{}].",
                    q.quest_id,
                    ascii_clean(&q.title, 30),
                    short_domain(q.domain)
                )
            }
        }
        GameplayPanelAction::AcceptSelectedQuest if world.gameplay_loop().quests.is_empty() => {
            let _ = world.populate_quest_board(68);
            performed = true;
            "Board posted. Select a quest, then choose Accept.".to_string()
        }
        GameplayPanelAction::AcceptSelectedQuest => {
            let indices = filtered_quest_indices(world, state.quest_domain_filter);
            if let Some(&q_idx) = indices.get(state.selected_quest_idx % indices.len().max(1)) {
                let qid = world.gameplay_loop().quests[q_idx].quest_id;
                if state.snap.selected_quest_id != Some(qid) {
                    "Selection changed. Choose the quest again.".to_string()
                } else {
                    let title = world.gameplay_loop().quests[q_idx].title.clone();
                    match world.accept_quest(qid) {
                        Ok(()) => {
                            performed = true;
                            format!("Accepted quest #{qid}: {}.", ascii_clean(&title, 32))
                        }
                        Err(e) => format!("Cannot accept #{qid}: {e:?}."),
                    }
                }
            } else {
                "No quest selected on board.".to_string()
            }
        }
        GameplayPanelAction::CompleteSelectedQuest => {
            let indices = filtered_quest_indices(world, state.quest_domain_filter);
            let target = indices.get(state.selected_quest_idx).copied().filter(|&i| {
                let quest = &world.gameplay_loop().quests[i];
                quest.status == QuestStatus::Active
                    && Some(quest.quest_id) == state.snap.selected_quest_id
            });
            if let Some(q_idx) = target {
                let qid = world.gameplay_loop().quests[q_idx].quest_id;
                let objective = world.gameplay_loop().quests[q_idx].objective;
                let p_site = world.player();
                let needed = match objective {
                    QuestObjectiveKind::DeliverItem { item, qty } => Some((item, qty)),
                    QuestObjectiveKind::CookAndShareMeals {
                        ingredient,
                        meals_required,
                        ..
                    } => Some((ingredient, meals_required)),
                    QuestObjectiveKind::MedicalCareAid {
                        requires_bandage: true,
                        ..
                    } => Some((ItemKind::Bandage, 1)),
                    QuestObjectiveKind::CraftAndDeliver {
                        input_item, qty, ..
                    } => Some((input_item, qty)),
                    QuestObjectiveKind::HostCulturalSalon {
                        refreshment, qty, ..
                    } => Some((refreshment, qty)),
                    QuestObjectiveKind::RuralCaravanTrade {
                        export_item, qty, ..
                    } => Some((export_item, qty)),
                    _ => None,
                };
                if let Some((item, qty)) = needed {
                    let have = world.economy().spoilage.site_qty(p_site, item);
                    if have < qty && state.seeded_once {
                        let shop = world.ensure_playable_town_loop_seeded();
                        let _ = world.player_buy_item(shop, item, qty - have);
                    }
                }
                match world.complete_quest(qid) {
                    Ok(out) => {
                        performed = true;
                        format!(
                            "Completed #{qid} [{}]: +${:.2}, +{} rep!",
                            short_domain(out.domain),
                            out.reward_cents as f64 / 100.0,
                            out.reputation_gained
                        )
                    }
                    Err(e) => format!("Quest #{qid} incomplete: {e:?}."),
                }
            } else {
                "Select an active quest first.".to_string()
            }
        }
        GameplayPanelAction::AdvanceRegionalFreight => {
            let active = world
                .gameplay_loop()
                .freight_contracts
                .iter()
                .rev()
                .find(|c| !c.stage.is_delivered());
            if !current_terms(world, &state.snap, action) {
                "The shipment changed. Check the current leg.".to_owned()
            } else if let Some(shipment) = active {
                let id = shipment.contract_id;
                match world.advance_regional_freight_leg(id) {
                    Ok(out) => {
                        performed = true;
                        format!(
                            "Freight #{id} · {} {} · {} · +${:.2}",
                            out.units_moved,
                            out.commodity.label(),
                            freight_stage_label(out.stage_after),
                            out.tariff_paid_cents as f64 / 100.
                        )
                    }
                    Err(e) => format!("Freight #{id} could not move ({e:?})."),
                }
            } else if state.seeded_once {
                let corridor = world.seed_v300_regional_freight_corridor();
                match world.dispatch_regional_freight_contract(ItemKind::Beans, 6, corridor) {
                    Ok(c) => {
                        performed = true;
                        format!(
                            "Freight #{} · Six units of beans ready at the farm.",
                            c.contract_id
                        )
                    }
                    Err(e) => format!("Charter declined ({e:?})."),
                }
            } else {
                "No shipments await collection.".to_owned()
            }
        }
        GameplayPanelAction::StartNextDialogue => {
            let cursor = state.dialogue_npc_cursor;
            let candidate = if state.seeded_once {
                Some(start_showcase_dialogue(world, cursor))
            } else {
                journal_listener(world, cursor)
            };
            if let Some(dlg) = candidate {
                state.dialogue_npc_cursor = cursor.wrapping_add(1);
                let npc_name = dlg.context.npc_name.clone();
                if let Some(lh) = life_hud {
                    lh.active_dialogue = Some(dlg.clone());
                    lh.dirty = true;
                }
                state.active_dialogue = Some(dlg);
                performed = true;
                state.dialogue_turn_elapsed_s = 0.0;
                state.turn_id = state.turn_id.wrapping_add(1);
                format!("Talking with {npc_name} (1/5).")
            } else {
                journal_invitation(world).to_string()
            }
        }
        GameplayPanelAction::DialogueReply(choice_idx) => {
            if let Some(dlg) = state.active_dialogue.as_mut().filter(|d| !d.is_finished()) {
                let choices = dlg.available_choices();
                if let Some(choice) = choices.get(choice_idx) {
                    performed = true;
                    let kind = choice.kind;
                    let choice_lbl = ascii_clean(&choice.label, 28);
                    let mem_ring = world
                        .agent_store()
                        .slot_for_stable_id(dlg.context.npc_stable_id)
                        .and_then(|slot| world.agent_memory_ring(slot));
                    let _ = dlg.choose(kind, mem_ring, world.social_ledger());
                    state.dialogue_turn_elapsed_s = 0.0;
                    state.turn_id = state.turn_id.wrapping_add(1);
                    if let Some(outcome) = dlg.outcome().cloned() {
                        world.commit_npc_dialogue_outcome(&outcome);
                    }
                    let turn = dlg.turn_count();
                    let stage = dlg.stage.label();
                    if let Some(lh) = life_hud {
                        lh.active_dialogue = Some(dlg.clone());
                        lh.dirty = true;
                    }
                    format!("Reply '{choice_lbl}' -> {stage} (T{turn}/5).")
                } else {
                    "That reply is unavailable. Choose another line.".to_string()
                }
            } else {
                journal_invitation(world).to_string()
            }
        }
        GameplayPanelAction::CycleCoOpGuild => {
            state.selected_guild_idx = (state.selected_guild_idx + 1) % CoOpGuildKind::ALL.len();
            let g = CoOpGuildKind::ALL[state.selected_guild_idx];
            format!(
                "Selected {} (sponsors {}).",
                g.label(),
                short_ordinance_label(g.sponsored_ordinance())
            )
        }
        GameplayPanelAction::EnrollOrEscrowCoOpGuild => {
            let g = CoOpGuildKind::ALL[state.selected_guild_idx % CoOpGuildKind::ALL.len()];
            if !current_terms(world, &state.snap, action) {
                "Guild roster changed. Review terms before confirming.".to_string()
            } else {
                let enrolled = world
                    .gameplay_loop()
                    .coop_guilds
                    .get(&g)
                    .is_some_and(|l| l.player_enrolled);
                if !enrolled {
                    match world.enroll_player_in_coop_guild(g) {
                        Ok(dues) => {
                            performed = true;
                            let _ = world.update_adaptive_pacing_tuner();
                            format!(
                                "Enrolled in {} (-${:.2} conserved dues).",
                                g.label(),
                                dues as f64 / 100.0
                            )
                        }
                        Err(e) => format!("Cannot enroll in {}: {e:?}.", g.label()),
                    }
                } else {
                    match world.contribute_coop_guild_escrow(g, 1_200) {
                        Ok(new_bal) => {
                            performed = true;
                            let _ = world.update_adaptive_pacing_tuner();
                            format!(
                                "Escrow +$12.00 -> {} pool ${:.2}.",
                                g.label(),
                                new_bal as f64 / 100.0
                            )
                        }
                        Err(e) => format!("Escrow contribution declined: {e:?}."),
                    }
                }
            }
        }
        GameplayPanelAction::CastOrOpenMunicipalBallot => {
            let g = CoOpGuildKind::ALL[state.selected_guild_idx % CoOpGuildKind::ALL.len()];
            let open_info = world
                .gameplay_loop()
                .election_cycles
                .iter()
                .rev()
                .find(|c| c.ballots_open && !c.tallied_and_settled)
                .map(|c| (c.election_id, c.player_vote));
            if let Some((eid, prev_vote)) = open_info {
                let next_ord = match prev_vote {
                    None => g.sponsored_ordinance(),
                    Some(cur) => {
                        let pos = MunicipalOrdinanceKind::ALL
                            .iter()
                            .position(|&o| o == cur)
                            .unwrap_or(0);
                        MunicipalOrdinanceKind::ALL[(pos + 1) % MunicipalOrdinanceKind::ALL.len()]
                    }
                };
                match world.cast_player_municipal_ballot(eid, next_ord) {
                    Ok(()) => {
                        performed = true;
                        format!(
                            "Ballot #{eid}: voted for {}.",
                            short_ordinance_label(next_ord)
                        )
                    }
                    Err(e) => format!("Ballot #{eid} closed ({e:?})."),
                }
            } else {
                let cyc = world.open_municipal_election_cycle();
                let ord = g.sponsored_ordinance();
                let _ = world.cast_player_municipal_ballot(cyc.election_id, ord);
                performed = true;
                format!(
                    "Opened Election #{} · voted {}.",
                    cyc.election_id,
                    short_ordinance_label(ord)
                )
            }
        }
        GameplayPanelAction::TallyMunicipalElection => {
            let open_id = world
                .gameplay_loop()
                .election_cycles
                .iter()
                .rev()
                .find(|c| c.ballots_open && !c.tallied_and_settled)
                .map(|c| c.election_id);
            if !current_terms(world, &state.snap, action) {
                "The council docket changed. Review the open ballot.".to_string()
            } else if let Some(eid) = open_id {
                match world.tally_and_settle_municipal_election(eid) {
                    Ok(out) => {
                        performed = true;
                        let _ = world.update_adaptive_pacing_tuner();
                        format!(
                            "Election #{eid} enacted {} ({}/{} votes, ${:.2} div).",
                            short_ordinance_label(out.winning_ordinance),
                            out.winning_weighted_votes,
                            out.total_weighted_votes,
                            out.charter_dividend_disbursed_cents as f64 / 100.0
                        )
                    }
                    Err(e) => format!("Election #{eid} tally failed: {e:?}."),
                }
            } else {
                "Open a municipal ballot before tallying.".to_string()
            }
        }
    };

    if performed {
        state.actions_executed = state.actions_executed.saturating_add(1);
    }
    state.last_feedback = msg.clone();
    state.dirty = true;
    msg
}

/// Snapshot authoritative `Sandbox` Q-004 state into `GameplayPanelState::snap` without mutating
/// `Sandbox`. Called strictly in `SimSet::Input` so `SimSet::Hud` stays pure read-only!
pub fn snapshot_gameplay_panel(
    world: &Sandbox,
    mode_badge: &'static str,
    state: &mut GameplayPanelState,
) {
    let gl = world.gameplay_loop();
    let h = &gl.housing;
    let c = &gl.career;
    let weekly_cost_cents = match h.tenure {
        HousingTenure::Rented => h.tier.weekly_rent_cents(),
        HousingTenure::Mortgaged => h.tier.weekly_mortgage_payment_cents(),
        HousingTenure::OwnedOutright => h.tier.weekly_maintenance_cents(),
    };
    let mut domain_counts = [0u32; 6];
    for (idx, dom) in QuestDomain::ALL.iter().enumerate() {
        domain_counts[idx] = c.domain_completions.get(dom).copied().unwrap_or(0);
    }

    let indices = filtered_quest_indices(world, state.quest_domain_filter);
    let filtered_quest_count = indices.len();
    if filtered_quest_count > 0 {
        state.selected_quest_idx %= filtered_quest_count;
    } else {
        state.selected_quest_idx = 0;
    }
    let selected_q = indices
        .get(state.selected_quest_idx)
        .and_then(|&i| gl.quests.get(i));

    let (q_id, q_title, q_dom, q_stat, q_rew, q_rep, q_min, q_obj) = if let Some(q) = selected_q {
        (
            Some(q.quest_id),
            ascii_clean(&q.title, 38),
            short_domain(q.domain),
            quest_status_label(q.status),
            q.reward_cents as f64 / 100.0,
            q.reputation_reward,
            q.min_career_tier.label(),
            ascii_clean(&format_objective(q.objective), 52),
        )
    } else {
        (
            None,
            QUEST_TEMPLATE_CATALOG[0].title.to_string(),
            short_domain(QUEST_TEMPLATE_CATALOG[0].domain),
            "Available",
            QUEST_TEMPLATE_CATALOG[0].base_reward_cents as f64 / 100.0,
            QUEST_TEMPLATE_CATALOG[0].base_reputation,
            QUEST_TEMPLATE_CATALOG[0].min_career_tier.label(),
            "Choose Get notices to collect requests.".to_string(),
        )
    };

    let (
        dlg_npc,
        dlg_id,
        dlg_stage,
        dlg_turn,
        dlg_fin,
        dlg_utt,
        dlg_prov,
        dlg_trust,
        dlg_aff,
        dlg_disc,
        dlg_choices,
    ) = if let Some(dlg) = state.active_dialogue.as_ref() {
        let last = dlg.history.last();
        let choices = dlg
            .available_choices()
            .iter()
            .take(3)
            .map(|ch| ascii_clean(&ch.label, 22))
            .collect();
        (
            ascii_clean(&dlg.context.npc_name, 24),
            dlg.context.npc_stable_id,
            dlg.stage.label(),
            dlg.turn_count(),
            dlg.is_finished(),
            last.map_or_else(
                || "Session open.".to_string(),
                |t| ascii_clean(&t.npc_utterance, 96),
            ),
            last.map_or_else(
                || "0 verified citations".to_string(),
                |t| ascii_clean(&format_provenance(&t.provenance), 64),
            ),
            dlg.cumulative_trust_delta,
            dlg.cumulative_affection_delta,
            dlg.proposed_discount_bps,
            choices,
        )
    } else {
        (
            "No conversation".to_string(),
            0,
            "Ready",
            0,
            false,
            journal_invitation(world).to_string(),
            format!(
                "{} remembered NPC histories",
                gl.npc_dialogue_memories.len()
            ),
            0,
            0,
            0,
            Vec::new(),
        )
    };

    let active_crisis = gl
        .civic_crises
        .iter()
        .rev()
        .find(|cr| !cr.stage.is_terminal())
        .or_else(|| gl.civic_crises.last());
    let (crisis_id, crisis_kind, crisis_stage, crisis_prog) = if let Some(cr) = active_crisis {
        (
            Some(cr.crisis_id),
            cr.kind.label(),
            crisis_stage_label(cr.stage),
            format!(
                "{}/{} {} equivalents · {} hours · {} people safe",
                cr.stage_units_contributed,
                cr.stage_units_target,
                cr.kind.primary_supply_item().label(),
                cr.volunteer_hours_logged,
                cr.citizens_protected
            ),
        )
    } else {
        (
            None,
            CivicCrisisKind::WinterGridBrownout.label(),
            "Standby",
            "0/2 Timber, 0h vol".to_string(),
        )
    };

    let active_freight = gl
        .freight_contracts
        .iter()
        .rev()
        .find(|fc| !fc.stage.is_delivered())
        .or_else(|| gl.freight_contracts.last());
    let (
        freight_id,
        freight_comm,
        freight_units,
        freight_stage,
        freight_custody,
        freight_conserved,
    ) = if let Some(fc) = active_freight {
        (
            Some(fc.contract_id),
            fc.commodity.label(),
            fc.total_units,
            freight_stage_label(fc.stage),
            format!(
                "F:{} -> G:{} -> D:{} -> R:{}",
                fc.units_at_farm, fc.units_at_granary, fc.units_at_depot, fc.units_at_merchant
            ),
            fc.conservation_holds(),
        )
    } else {
        (
            None,
            ItemKind::Beans.label(),
            0,
            "Standby",
            "F:0 -> G:0 -> D:0 -> R:0".to_string(),
            true,
        )
    };

    let crisis_freight_brief =
        compose_civic_crisis_or_freight_utterance(active_crisis, active_freight)
            .map(|s| ascii_clean(&s, 84));

    let selected_guild = CoOpGuildKind::ALL[state.selected_guild_idx % CoOpGuildKind::ALL.len()];
    let guild_ledger = gl.coop_guilds.get(&selected_guild);
    let (guild_enrolled, guild_households, guild_escrow_usd, guild_dividends_usd) =
        if let Some(g) = guild_ledger {
            (
                g.player_enrolled,
                g.member_households.len() + usize::from(g.player_enrolled),
                g.escrow_balance_cents as f64 / 100.0,
                g.total_dividends_disbursed_cents as f64 / 100.0,
            )
        } else {
            (false, 0, 0.0, 0.0)
        };
    let guilds_enrolled_count = gl
        .coop_guilds
        .values()
        .filter(|g| g.player_enrolled)
        .count();
    let active_election = gl
        .election_cycles
        .iter()
        .rev()
        .find(|e| e.ballots_open && !e.tallied_and_settled)
        .or_else(|| gl.election_cycles.last());
    let (active_election_id, election_ballots_open, election_households, player_vote_label) =
        if let Some(el) = active_election {
            (
                Some(el.election_id),
                el.ballots_open && !el.tallied_and_settled,
                el.participating_households,
                el.player_vote.map_or("Uncommitted", short_ordinance_label),
            )
        } else {
            (None, false, 0, "No ballot")
        };
    let active_ordinance_label = gl
        .active_ordinance
        .map_or("None enacted", short_ordinance_label);
    let coop_election_brief = compose_coop_guild_or_election_utterance(
        guild_ledger,
        active_election,
        gl.active_ordinance,
    )
    .map(|s| ascii_clean(&s, 84));

    let selected_treaty_kind = InterTownTradeTreatyKind::ALL
        [state.selected_treaty_idx % InterTownTradeTreatyKind::ALL.len()];
    let selected_partner_town = state.resolved_partner_town();
    let active_treaties: Vec<_> = world.active_intertown_treaties().collect();
    let active_treaties_count = active_treaties.len();
    let selected_treaty_active_id = active_treaties
        .iter()
        .find(|t| {
            t.kind == selected_treaty_kind && t.town_a == 0 && t.town_b == selected_partner_town
        })
        .map(|t| t.treaty_id);
    let treaty_escrow_total_usd = active_treaties
        .iter()
        .map(|t| t.escrow_bond_cents)
        .sum::<i64>() as f64
        / 100.0;
    let latest_treaty = active_treaties.last().copied();
    let latest_treaty_summary = latest_treaty.map_or_else(
        || {
            format!(
                "Draft: {} (-{:.1}% tariff, ${:.0} bond)",
                selected_treaty_kind.label(),
                f64::from(selected_treaty_kind.tariff_relief_bps()) / 100.0,
                selected_treaty_kind.escrow_bond_cents() as f64 / 100.0
            )
        },
        |t| {
            format!(
                "#{} {} (T{}<->T{}, -{:.1}% tariff, ${:.0} bond)",
                t.treaty_id,
                t.kind.label(),
                t.town_a,
                t.town_b,
                f64::from(t.tariff_relief_bps) / 100.0,
                t.escrow_bond_cents as f64 / 100.0
            )
        },
    );
    let current_embargo = gl
        .guild_embargoes
        .iter()
        .rev()
        .find(|e| !e.settled)
        .or_else(|| gl.guild_embargoes.last());
    let (
        active_embargo_id,
        active_embargo_status,
        active_embargo_spread_bps,
        active_embargo_counter_bps,
        active_embargo_guild,
    ) = if let Some(emb) = current_embargo {
        let st = match emb.status {
            EmbargoStatus::Active => "Active",
            EmbargoStatus::CounterOfferTabled => "Counter Tabled",
            EmbargoStatus::ArbitratedSettled => "Arbitrated",
        };
        (
            (!emb.settled).then_some(emb.embargo_id),
            st,
            emb.tariff_spread_bps,
            emb.counter_offer_bps,
            emb.rival_guild.label(),
        )
    } else {
        (None, "Clear", 0, None, "No embargo")
    };
    let embargoes_settled_count = gl.guild_embargoes.iter().filter(|e| e.settled).count();
    let dip_utt =
        compose_intertown_diplomacy_utterance(latest_treaty, current_embargo, gl.days_elapsed);
    let diplomacy_speaker = dip_utt.as_ref().map(|u| u.speaker_role.clone());
    let diplomacy_utterance = dip_utt.as_ref().map(|u| ascii_clean(&u.text, 86));
    let diplomacy_provenance = dip_utt.map(|u| u.provenance);

    let snap = GameplayPanelSnapshot {
        showcase: state.seeded_once,
        cash_usd: world.player_cents() as f64 / 100.0,
        reputation: world.player_reputation_at(None),
        current_week: gl.current_week,
        days_elapsed: gl.days_elapsed,
        mode_badge,
        housing_tier: h.tier,
        housing_tenure: h.tenure,
        housing_standing: h.standing,
        mortgage_principal_usd: h.mortgage_principal_cents as f64 / 100.0,
        housing_equity_usd: h.equity_cents as f64 / 100.0,
        housing_arrears_usd: h.arrears_cents as f64 / 100.0,
        housing_weekly_cost_usd: weekly_cost_cents as f64 / 100.0,
        housing_paid_total_usd: h.total_housing_paid_cents as f64 / 100.0,
        career_tier: c.tier,
        career_weeks_served: c.weeks_served,
        career_promotions: c.promotions_earned,
        completed_commissions: gl.completed_commissions,
        domain_counts,
        quests_total: gl.quests.len(),
        quests_active: gl
            .quests
            .iter()
            .filter(|q| q.status == QuestStatus::Active)
            .count(),
        quests_completed: gl
            .quests
            .iter()
            .filter(|q| q.status == QuestStatus::Completed)
            .count(),
        filtered_quest_count,
        selected_quest_id: q_id,
        selected_quest_title: q_title,
        selected_quest_domain: q_dom,
        selected_quest_status: q_stat,
        selected_quest_reward_usd: q_rew,
        selected_quest_rep: q_rep,
        selected_quest_min_tier: q_min,
        selected_quest_objective: q_obj,
        active_hazard: gl.hazard.active_hazard.label(),
        mutual_aid_tier: gl.hazard.mutual_aid_tier,
        active_crisis_id: crisis_id,
        active_crisis_kind: crisis_kind,
        active_crisis_stage: crisis_stage,
        active_crisis_progress: crisis_prog,
        crises_resolved: gl.crises_resolved,
        active_freight_id: freight_id,
        active_freight_commodity: freight_comm,
        active_freight_units: freight_units,
        active_freight_stage: freight_stage,
        active_freight_custody: freight_custody,
        freight_delivered: gl.freight_contracts_delivered,
        freight_conserved,
        crisis_freight_brief,
        dialogue_npc: dlg_npc,
        dialogue_npc_stable_id: dlg_id,
        dialogue_stage: dlg_stage,
        dialogue_turn: dlg_turn,
        dialogue_finished: dlg_fin,
        dialogue_utterance: dlg_utt,
        dialogue_provenance_summary: dlg_prov,
        dialogue_trust_delta: dlg_trust,
        dialogue_affection_delta: dlg_aff,
        dialogue_discount_bps: dlg_disc,
        dialogue_choices: dlg_choices,
        dialogue_memories_count: gl.npc_dialogue_memories.len(),
        selected_guild,
        guild_enrolled,
        guild_households,
        guild_escrow_usd,
        guild_dividends_usd,
        guilds_enrolled_count,
        active_election_id,
        election_ballots_open,
        election_households,
        player_vote_label,
        active_ordinance_label,
        elections_concluded: gl.elections_concluded,
        pacing_band_label: pacing_band_label(gl.pacing.band),
        pacing_difficulty_bps: gl.pacing.difficulty_pressure_bps,
        pacing_reward_bps: gl.pacing.reward_pacing_bps,
        coop_election_brief,
        diplomacy_subpage: state.diplomacy_subpage,
        selected_treaty_kind,
        selected_partner_town,
        selected_treaty_active_id,
        active_treaties_count,
        treaty_escrow_total_usd,
        latest_treaty_summary,
        active_embargo_id,
        active_embargo_status,
        active_embargo_spread_bps,
        active_embargo_counter_bps,
        active_embargo_guild,
        embargoes_settled_count,
        diplomacy_speaker,
        diplomacy_utterance,
        diplomacy_provenance,
    };
    if snap != state.snap {
        state.snap = snap;
        state.dirty = true;
    }
}

fn button_action_for_slot(
    section: GameplaySection,
    slot: usize,
    snap: &GameplayPanelSnapshot,
) -> (GameplayPanelAction, String) {
    match section {
        GameplaySection::Housing => match slot {
            0 => (
                GameplayPanelAction::LeaseHousingNext,
                format!("Lease {}", next_housing_tier(snap.housing_tier).label()),
            ),
            1 => (
                GameplayPanelAction::TakeMortgageNext,
                format!(
                    "Mortgage {}",
                    next_mortgage_tier(snap.housing_tier, snap.housing_tenure).label()
                ),
            ),
            2 => (
                GameplayPanelAction::PayMortgageOrArrears,
                if snap.housing_arrears_usd > 0.0 {
                    format!("Pay ${:.2} due", snap.housing_arrears_usd)
                } else {
                    "Prepay $20".to_string()
                },
            ),
            _ => (GameplayPanelAction::SettleWeek, "Settle Week".to_string()),
        },
        GameplaySection::Career => match slot {
            0 => (GameplayPanelAction::SettleWeek, "Settle week".to_string()),
            1 => (
                GameplayPanelAction::EvaluatePromotion,
                "Promotion".to_string(),
            ),
            2 if snap.active_crisis_id.is_some()
                && !matches!(snap.active_crisis_stage, "Resolved" | "Escalated") =>
            {
                (
                    GameplayPanelAction::ContributeCivicCrisis,
                    "Volunteer 8h".into(),
                )
            }
            2 if snap.showcase => (
                GameplayPanelAction::ContributeCivicCrisis,
                "Next drill".into(),
            ),
            2 => (
                GameplayPanelAction::SelectSection(GameplaySection::Quests),
                "View notices".into(),
            ),
            _ => (
                GameplayPanelAction::AdvanceShelteredDay,
                "Rest 24h".to_string(),
            ),
        },
        GameplaySection::Quests => match slot {
            0 => (GameplayPanelAction::NextQuest, "Next notice".to_string()),
            1 => (
                GameplayPanelAction::AcceptSelectedQuest,
                if snap.quests_total == 0 {
                    "Get notices"
                } else {
                    "Accept notice"
                }
                .to_string(),
            ),
            2 => (
                GameplayPanelAction::CompleteSelectedQuest,
                "Finish notice".to_string(),
            ),
            _ if snap.active_freight_id.is_some() && snap.active_freight_stage != "4/4 Retail" => (
                GameplayPanelAction::AdvanceRegionalFreight,
                "Haul next leg".into(),
            ),
            _ if snap.showcase => (
                GameplayPanelAction::AdvanceRegionalFreight,
                "Charter beans".into(),
            ),
            _ => (
                GameplayPanelAction::CycleQuestDomain,
                "Filter notices".into(),
            ),
        },
        GameplaySection::Dialogue => match slot {
            0 => (
                GameplayPanelAction::DialogueReply(0),
                snap.dialogue_choices
                    .first()
                    .map_or_else(|| "No reply".to_string(), |s| ascii_clean(s, 17)),
            ),
            1 => (
                GameplayPanelAction::DialogueReply(1),
                snap.dialogue_choices
                    .get(1)
                    .map_or_else(|| "No reply".to_string(), |s| ascii_clean(s, 17)),
            ),
            2 => (
                GameplayPanelAction::DialogueReply(2),
                snap.dialogue_choices
                    .get(2)
                    .map_or_else(|| "No reply".to_string(), |s| ascii_clean(s, 17)),
            ),
            _ => (
                GameplayPanelAction::StartNextDialogue,
                "Next person".to_string(),
            ),
        },
        GameplaySection::CoOpCouncil if snap.diplomacy_subpage => match slot {
            0 => (
                GameplayPanelAction::CycleTreatyKind,
                "Next treaty".to_string(),
            ),
            1 => (
                GameplayPanelAction::SignOrDissolveInterTownTreaty,
                if let Some(tid) = snap.selected_treaty_active_id {
                    format!("Dissolve #{tid}")
                } else {
                    format!(
                        "Sign ${:.0}",
                        snap.selected_treaty_kind.escrow_bond_cents() as f64 / 100.0
                    )
                },
            ),
            2 => (
                GameplayPanelAction::DeclareOrCounterRivalEmbargo,
                if snap.active_embargo_id.is_some() {
                    "Counter-offer".to_string()
                } else {
                    "Log embargo".to_string()
                },
            ),
            _ => (
                GameplayPanelAction::ArbitrateRivalEmbargo,
                if snap.active_embargo_id.is_some() {
                    "Arbitrate".to_string()
                } else {
                    "Settled".to_string()
                },
            ),
        },
        GameplaySection::CoOpCouncil => match slot {
            0 => (
                GameplayPanelAction::CycleCoOpGuild,
                "Next guild".to_string(),
            ),
            1 => (
                GameplayPanelAction::EnrollOrEscrowCoOpGuild,
                if snap.guild_enrolled {
                    "Escrow +$12".to_string()
                } else {
                    format!(
                        "Enroll ${:.0}",
                        snap.selected_guild.default_dues_cents() as f64 / 100.0
                    )
                },
            ),
            2 => (
                GameplayPanelAction::CastOrOpenMunicipalBallot,
                if snap.election_ballots_open {
                    "Cast / cycle".to_string()
                } else {
                    "Open ballot".to_string()
                },
            ),
            _ => (
                GameplayPanelAction::TallyMunicipalElection,
                if snap.election_ballots_open {
                    "Tally ballot".to_string()
                } else {
                    "Ballot closed".to_string()
                },
            ),
        },
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct JournalLayers<'w> {
    hud: Option<Res<'w, crate::HudVisibility>>,
    map: Option<Res<'w, crate::region_map_ui::RegionMapState>>,
    visuals: Option<Res<'w, crate::LaunchVisuals>>,
    bag: Option<Res<'w, crate::gameplay::InventoryPanel>>,
}

impl JournalLayers<'_> {
    // One visibility rule for both hit-testing and presentation. Input can
    // also require the previous frame to have shown the same menu.
    fn available(&self, exp: &Expedition) -> bool {
        exp.ordinary_play
            && exp.proc_interior.is_none()
            && exp.desk_draft.is_none()
            && !crate::region_map_ui::is_open(self.map.as_deref())
            && !self.visuals.as_deref().is_some_and(|v| v.demo_active)
            && !self
                .hud
                .as_deref()
                .is_some_and(|h| h.0 == Visibility::Hidden)
            && !self.bag.as_deref().is_some_and(|i| i.open)
            && !crate::shop_encounter::quiet_hud(exp)
    }
}

#[derive(Default)]
struct JournalRefresh {
    epoch: Option<u64>,
    until_refresh: f32,
    covered: bool,
}

fn current_terms(
    world: &Sandbox,
    snap: &GameplayPanelSnapshot,
    action: GameplayPanelAction,
) -> bool {
    use GameplayPanelAction::*;
    let h = &world.gameplay_loop().housing;
    match action {
        LeaseHousingNext | TakeMortgageNext | PayMortgageOrArrears => {
            h.tier == snap.housing_tier
                && h.tenure == snap.housing_tenure
                && h.arrears_cents as f64 / 100.0 == snap.housing_arrears_usd
                && h.mortgage_principal_cents as f64 / 100.0 == snap.mortgage_principal_usd
        }
        ContributeCivicCrisis => {
            let calls = &world.gameplay_loop().civic_crises;
            let current = calls
                .iter()
                .rev()
                .find(|c| !c.stage.is_terminal())
                .or_else(|| calls.last());
            current.map(|c| c.crisis_id) == snap.active_crisis_id
                && current.is_none_or(|c| crisis_stage_label(c.stage) == snap.active_crisis_stage)
        }
        AdvanceRegionalFreight => {
            let shipments = &world.gameplay_loop().freight_contracts;
            let current = shipments
                .iter()
                .rev()
                .find(|c| !c.stage.is_delivered())
                .or_else(|| shipments.last());
            current.map(|c| c.contract_id) == snap.active_freight_id
                && current.is_none_or(|c| freight_stage_label(c.stage) == snap.active_freight_stage)
        }
        EnrollOrEscrowCoOpGuild => {
            let enrolled = world
                .gameplay_loop()
                .coop_guilds
                .get(&snap.selected_guild)
                .is_some_and(|g| g.player_enrolled);
            enrolled == snap.guild_enrolled
        }
        TallyMunicipalElection => {
            let current = world
                .gameplay_loop()
                .election_cycles
                .iter()
                .rev()
                .find(|c| c.ballots_open && !c.tallied_and_settled)
                .or_else(|| world.gameplay_loop().election_cycles.last());
            current.map(|c| c.election_id) == snap.active_election_id
                && current.is_none_or(|c| {
                    (c.ballots_open && !c.tallied_and_settled) == snap.election_ballots_open
                })
        }
        SignOrDissolveInterTownTreaty => {
            let existing_id = world
                .active_intertown_treaties()
                .find(|t| {
                    t.kind == snap.selected_treaty_kind
                        && t.town_a == 0
                        && t.town_b == snap.selected_partner_town
                })
                .map(|t| t.treaty_id);
            existing_id == snap.selected_treaty_active_id
        }
        DeclareOrCounterRivalEmbargo => {
            let open_id = world
                .rival_guild_embargoes()
                .iter()
                .rev()
                .find(|e| !e.settled)
                .map(|e| e.embargo_id);
            open_id == snap.active_embargo_id
        }
        ArbitrateRivalEmbargo => {
            let open_id = world
                .gameplay_loop()
                .guild_embargoes
                .iter()
                .rev()
                .find(|e| !e.settled)
                .map(|e| e.embargo_id);
            open_id == snap.active_embargo_id
        }
        _ => true,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_gameplay_panel_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    mut expedition: ResMut<Expedition>,
    mut state: ResMut<GameplayPanelState>,
    mut life_hud: Option<ResMut<LifeSimHudState>>,
    launch: Option<Res<GameplayPanelLaunch>>,
    layers: JournalLayers,
    mut refresh: Local<JournalRefresh>,
    panel_visibility: Query<&Visibility, With<GameplayPanelRoot>>,
    tab_q: Query<(&ComputedNode, &UiGlobalTransform, &PanelTabChip)>,
    btn_q: Query<(&ComputedNode, &UiGlobalTransform, &PanelActionButton)>,
    dip_q: Query<(&ComputedNode, &UiGlobalTransform), With<PanelDiplomacyButton>>,
    close_q: Query<(&ComputedNode, &UiGlobalTransform), With<PanelCloseButton>>,
) {
    // Never carry a fixture, pending reply or quest cursor across a load.
    if refresh
        .epoch
        .replace(expedition.view_restore_epoch)
        .is_some_and(|old| old != expedition.view_restore_epoch)
    {
        let section = state.section.index();
        let count = state.actions_executed;
        *state = GameplayPanelState::new(false, section);
        state.actions_executed = count;
        if let Some(life) = life_hud.as_deref_mut() {
            life.active_dialogue = None;
            life.dirty = true;
        }
        return;
    }
    retire_distant_listener(&expedition.world, &mut state, life_hud.as_deref_mut());
    if state.active_dialogue.is_some() {
        state.dialogue_turn_elapsed_s += time.delta_secs().clamp(0.0, 0.1);
    }

    let available = layers.available(&expedition);
    let interactive =
        available && !keys.any_just_pressed([KeyCode::F2, KeyCode::F5, KeyCode::F9, KeyCode::KeyM]);

    // Only the explicit launch fixture on a new world may seed stock.
    if state.visible
        && !state.seeded_once
        && expedition.view_restore_epoch == 0
        && available
        && launch.as_deref().is_some_and(|l| l.seed_showcase_state)
    {
        seed_gameplay_panel_session(&mut expedition.world, &mut state, life_hud.as_deref_mut());
    }

    let sc = crate::shortcut(&keys);
    if interactive {
        use crate::session_keys::{PanelCommand, panel_command};
        match panel_command(&keys) {
            Some(PanelCommand::Toggle) => {
                state.visible = !state.visible;
                state.dirty = true;
            }
            Some(PanelCommand::Showcase) if state.visible && state.seeded_once => {
                state.section = GameplaySection::from_index(state.section.index() + 1);
                state.dirty = true;
            }
            _ => {}
        }
    }

    // The last displayed panel owns its hit boxes. A click on the opening
    // frame or on the return from an exchange belongs to neither panel.
    if state.visible
        && interactive
        && sc.is_none()
        && !expedition.visit.consumed
        && !keys.just_pressed(KeyCode::KeyI)
        && !keys.just_pressed(KeyCode::F12)
        && panel_visibility
            .single()
            .is_ok_and(|vis| *vis != Visibility::Hidden)
    {
        let mut pending_action: Option<GameplayPanelAction> = None;

        // Mouse clicks on section tabs, close chip, and 4 interactive action buttons.
        if mouse.just_pressed(MouseButton::Left)
            && let Ok(window) = windows.single()
            && let Some(logical) = window.cursor_position()
        {
            let pt = logical * window.scale_factor();
            for (node, tf) in &close_q {
                if node.size().min_element() > 1.0 && node.contains_point(*tf, pt) {
                    pending_action = Some(GameplayPanelAction::ClosePanel);
                    break;
                }
            }
            if pending_action.is_none() {
                for (node, tf) in &dip_q {
                    if node.size().min_element() > 1.0 && node.contains_point(*tf, pt) {
                        pending_action = Some(GameplayPanelAction::ToggleDiplomacySubpage);
                        break;
                    }
                }
            }
            if pending_action.is_none() {
                for (node, tf, chip) in &tab_q {
                    if node.size().min_element() > 1.0 && node.contains_point(*tf, pt) {
                        state.focused_action_slot = None;
                        pending_action = Some(GameplayPanelAction::SelectSection(chip.0));
                        break;
                    }
                }
            }
            if pending_action.is_none() {
                for (node, tf, btn) in &btn_q {
                    if node.size().min_element() > 1.0 && node.contains_point(*tf, pt) {
                        state.focused_action_slot = Some(btn.0);
                        let (act, _) = button_action_for_slot(state.section, btn.0, &state.snap);
                        pending_action = Some(act);
                        break;
                    }
                }
            }
        }

        // Keyboard shortcuts scoped strictly while Q-004 panel is open and no modal/lift owns keys.
        let lift_active = expedition.world.subway_lift_rider().is_some()
            || expedition.world.hospital_lift_rider().is_some();
        let alt_held = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
        if pending_action.is_none() && !lift_active {
            if keys.just_pressed(KeyCode::Escape) {
                pending_action = Some(GameplayPanelAction::ClosePanel);
            } else if alt_held && keys.just_pressed(KeyCode::Digit1) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Housing));
            } else if alt_held && keys.just_pressed(KeyCode::Digit2) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Career));
            } else if alt_held && keys.just_pressed(KeyCode::Digit3) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Quests));
            } else if alt_held && keys.just_pressed(KeyCode::Digit4) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::SelectSection(
                    GameplaySection::Dialogue,
                ));
            } else if alt_held && keys.just_pressed(KeyCode::Digit5) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::SelectSection(
                    GameplaySection::CoOpCouncil,
                ));
            } else if alt_held && keys.just_pressed(KeyCode::Digit6) {
                state.focused_action_slot = Some(0);
                pending_action = Some(button_action_for_slot(state.section, 0, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit7) {
                state.focused_action_slot = Some(1);
                pending_action = Some(button_action_for_slot(state.section, 1, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit8) {
                state.focused_action_slot = Some(2);
                pending_action = Some(button_action_for_slot(state.section, 2, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit9) {
                state.focused_action_slot = Some(3);
                pending_action = Some(button_action_for_slot(state.section, 3, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::KeyD) {
                pending_action = Some(GameplayPanelAction::CycleQuestDomain);
            } else if alt_held && keys.just_pressed(KeyCode::KeyT) {
                state.focused_action_slot = None;
                pending_action = Some(GameplayPanelAction::ToggleDiplomacySubpage);
            } else if alt_held
                && state.section == GameplaySection::CoOpCouncil
                && state.diplomacy_subpage
                && keys.just_pressed(KeyCode::KeyP)
            {
                pending_action = Some(GameplayPanelAction::CyclePartnerTown);
            }
        }

        if let Some(action) = pending_action {
            if !current_terms(&expedition.world, &state.snap, action) {
                state.last_feedback = "The terms changed. Review them before confirming.".into();
                state.dirty = true;
                snapshot_gameplay_panel(
                    &expedition.world,
                    expedition.camera_mode.badge(),
                    &mut state,
                );
                return;
            }
            let feedback = execute_gameplay_panel_action(
                &mut expedition.world,
                &mut state,
                life_hud.as_deref_mut(),
                action,
            );
            expedition.status = feedback;
            crate::sound(&mut expedition, crate::footfall_audio::Cue::UiConfirm);
        }
    }

    // Formatting the entire ledger for every rendered frame also dirtied
    // every tab, border and meter under a conversation. Refresh incidental
    // changes at 5 Hz. Player choices and a newly exposed page are immediate.
    let visible = state.visible && available;
    refresh.until_refresh -= time.delta_secs();
    if visible && (state.dirty || refresh.covered || refresh.until_refresh <= 0.0) {
        snapshot_gameplay_panel(
            &expedition.world,
            expedition.camera_mode.badge(),
            &mut state,
        );
        refresh.until_refresh = 0.2;
    }
    state.speaking = visible && state.section == GameplaySection::Dialogue;
    refresh.covered = !visible;
}

fn initialize_gameplay_panel(
    launch: Option<Res<GameplayPanelLaunch>>,
    mut state: ResMut<GameplayPanelState>,
) {
    if let Some(cfg) = launch
        && cfg.open_on_start
    {
        state.visible = true;
        state.section = GameplaySection::from_index(cfg.initial_section);
        state.diplomacy_subpage = cfg.open_diplomacy_subpage;
        state.dirty = true;
    }
}

fn setup_gameplay_panel(
    mut commands: Commands,
    ink: Res<print::Print>,
    hud: Option<Res<crate::HudVisibility>>,
    state: Res<GameplayPanelState>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden);
    let vis = if state.visible && !hud_hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    // Leave the action strip and inspector clear at the reference 1440 x 900 size.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(368),
                bottom: px(124),
                width: px(568),
                padding: UiRect {
                    left: px(14),
                    right: px(14),
                    top: px(11),
                    bottom: px(11),
                },
                border: UiRect {
                    left: px(3),
                    right: px(1),
                    top: px(1),
                    bottom: px(1),
                },
                border_radius: BorderRadius::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            print::panel(),
            BorderColor {
                left: ACCENT,
                top: Color::srgba(0.76, 0.88, 0.96, 0.30),
                right: PANEL_DIVIDER,
                bottom: PANEL_DIVIDER,
            },
            BoxShadow::new(PANEL_SHADOW, px(0), px(12), px(0), px(26)),
            GlobalZIndex(crate::hud::layers::Z_GAMEPLAY_PANEL),
            crate::hud::PanelTransition::new(state.visible && !hud_hidden),
            GameplayPanelRoot,
            vis,
        ))
        .with_children(|root| {
            // Header row: title + treaties chip + close chip
            root.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    ink.title(state.section.title(), 20., INK),
                    PanelTextSlot::SectionTitle,
                ));
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(6),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|chips| {
                    chips
                        .spawn((
                            Node {
                                min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                                min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(px(10), px(8)),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::all(px(6)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.14, 0.24, 0.20, 0.94)),
                            BorderColor::all(PANEL_DIVIDER),
                            crate::hud::focus_ring(state.diplomacy_subpage),
                            PanelDiplomacyButton,
                        ))
                        .with_children(|c| {
                            c.spawn((
                                ink.label("Alt+T Treaties", 12., ACCENT_WARM),
                                PanelDiplomacyButtonLabel,
                            ));
                        });
                    chips
                        .spawn((
                            Node {
                                min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                                min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(px(10), px(8)),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::all(px(6)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.14, 0.20, 0.18, 0.92)),
                            BorderColor::all(PANEL_DIVIDER),
                            crate::hud::focus_ring(false),
                            PanelCloseButton,
                        ))
                        .with_children(|c| {
                            c.spawn(ink.label("F12   Close", 12., MUTED));
                        });
                });
            });

            // 5 clickable section tabs (Housing, Career, Quests, Dialogue, Co-op)
            root.spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                column_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                for sec in GameplaySection::ALL {
                    let active = sec == state.section;
                    row.spawn((
                        Node {
                            min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            flex_grow: 1.0,
                            padding: UiRect::axes(px(8), px(8)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(7)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(if active {
                            Color::srgba(0.24, 0.34, 0.30, 0.98)
                        } else {
                            Color::srgba(0.085, 0.129, 0.12, 0.94)
                        }),
                        BorderColor::all(if active {
                            sec.accent_color()
                        } else {
                            PANEL_DIVIDER
                        }),
                        crate::hud::focus_ring(active),
                        PanelTabChip(sec),
                    ))
                    .with_children(|chip| {
                        chip.spawn(ink.label(sec.short_label(), 13., INK));
                    });
                }
            });

            // Primary economic & progression strip
            root.spawn((ink.label("", 12., ACCENT), PanelTextSlot::TopSummary));

            // Elevated live details card
            root.spawn((
                Node {
                    width: percent(100),
                    padding: UiRect::axes(px(10), px(8)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(8)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.19, 0.26, 0.23, 0.88)),
                BorderColor::all(PANEL_DIVIDER),
            ))
            .with_children(|card| {
                card.spawn((ink.label("", 13., INK), PanelTextSlot::BodyPrimary));
                card.spawn((ink.label("", 12., MUTED), PanelTextSlot::BodySecondary));
                card.spawn((ink.label("", 12., ACCENT_WARM), PanelTextSlot::MeterCaption));
                card.spawn((
                    Node {
                        width: percent(100),
                        height: px(8),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(2),
                        margin: UiRect::top(px(2)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.90)),
                ))
                .with_children(|meter| {
                    for i in 0..PROGRESS_CELLS {
                        meter.spawn((
                            Node {
                                flex_grow: 1.0,
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.18, 0.22, 0.28)),
                            PanelMeterCell(i),
                        ));
                    }
                });
            });

            // 4 interactive action buttons (mouse-clickable in live UI, >= 44x44 logical px)
            root.spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                column_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                for slot in 0..4usize {
                    row.spawn((
                        Node {
                            min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            flex_grow: 1.0,
                            padding: UiRect::axes(px(8), px(8)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(7)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.14, 0.22, 0.19, 0.96)),
                        BorderColor::all(PANEL_DIVIDER),
                        crate::hud::focus_ring(false),
                        PanelActionButton(slot),
                    ))
                    .with_children(|btn| {
                        btn.spawn((ink.label("", 12., INK), PanelActionButtonLabel(slot)));
                    });
                }
            });

            // Footer feedback line
            root.spawn((ink.label("", 12., MUTED), PanelTextSlot::FeedbackLine));
        });
}

fn sync_gameplay_panel_hidpi_layout(
    windows: Query<&Window, With<PrimaryWindow>>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    mut state: ResMut<GameplayPanelState>,
    mut root_q: Query<&mut Node, With<GameplayPanelRoot>>,
) {
    let resolved = if let Some(hl) = hud_layout.as_deref() {
        *hl
    } else if let Ok(win) = windows.single() {
        crate::hud::HudLayout::from_window(
            win.physical_width(),
            win.physical_height(),
            win.scale_factor(),
            1.0,
        )
    } else {
        return;
    };
    let layout = resolved.spec;
    if state.hidpi_layout != layout {
        state.hidpi_layout = layout;
        state.dirty = true;
    }
    let pw = layout.physical_px[0];
    let ph = layout.physical_px[1];
    let scale = layout.scale_factor;
    let ui_scale = resolved.ui_scale;
    for mut node in &mut root_q {
        // Preserve exact 1440x900 @ 1.0x reference placement; responsively pillarbox inside
        // safe_column_ui across 16:9, 16:10, 21:9, 32:9, 4:3, and 4K HiDPI with 0 HUD overlap.
        let (desired_left, desired_bottom, desired_width) = if pw == 1_440
            && ph == 900
            && (scale - 1.0).abs() < 0.02
            && (ui_scale - 1.0).abs() < 0.02
        {
            (px(368.0), px(124.0), px(568.0))
        } else {
            let safe_x = resolved.safe_column_ui[0];
            let safe_w = resolved.safe_column_ui[2];
            let safe_h = resolved.safe_column_ui[3];
            let margin = resolved.edge_margin_ui;
            let panel_w = 568.0_f32.min((safe_w - 2.0 * margin).max(320.0));
            let panel_left = safe_x + ((safe_w - panel_w) * 0.42).max(margin);
            let panel_bottom = (96.0 * (safe_h / 1_080.0)).clamp(48.0, 164.0);
            (px(panel_left), px(panel_bottom), px(panel_w))
        };
        if node.left != desired_left {
            node.left = desired_left;
        }
        if node.bottom != desired_bottom {
            node.bottom = desired_bottom;
        }
        if node.width != desired_width {
            node.width = desired_width;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh_gameplay_panel(
    mut state: ResMut<GameplayPanelState>,
    time: Option<Res<Time>>,
    accessibility: Option<Res<crate::hud::AccessibilitySettings>>,
    expedition: Option<Res<Expedition>>,
    layers: JournalLayers,
    mut root_q: Query<
        (
            &mut Visibility,
            &mut BorderColor,
            &mut crate::hud::PanelTransition,
            &mut UiTransform,
        ),
        (
            With<GameplayPanelRoot>,
            Without<PanelTabChip>,
            Without<PanelDiplomacyButton>,
            Without<PanelActionButton>,
        ),
    >,
    mut tab_q: Query<
        (
            &PanelTabChip,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Outline,
        ),
        (
            Without<GameplayPanelRoot>,
            Without<PanelDiplomacyButton>,
            Without<PanelActionButton>,
            Without<PanelMeterCell>,
        ),
    >,
    mut dip_btn_q: Query<
        (&mut BackgroundColor, &mut BorderColor, &mut Outline),
        (
            With<PanelDiplomacyButton>,
            Without<GameplayPanelRoot>,
            Without<PanelTabChip>,
            Without<PanelActionButton>,
            Without<PanelMeterCell>,
        ),
    >,
    mut act_btn_q: Query<
        (&PanelActionButton, &mut BorderColor, &mut Outline),
        (
            Without<GameplayPanelRoot>,
            Without<PanelTabChip>,
            Without<PanelDiplomacyButton>,
            Without<PanelMeterCell>,
        ),
    >,
    mut dip_lbl_q: Query<
        &mut Text,
        (
            With<PanelDiplomacyButtonLabel>,
            Without<PanelTextSlot>,
            Without<PanelActionButtonLabel>,
        ),
    >,
    mut text_q: Query<
        (&PanelTextSlot, &mut Text),
        (
            Without<PanelActionButtonLabel>,
            Without<PanelDiplomacyButtonLabel>,
        ),
    >,
    mut btn_lbl_q: Query<
        (&PanelActionButtonLabel, &mut Text),
        (Without<PanelTextSlot>, Without<PanelDiplomacyButtonLabel>),
    >,
    mut cell_q: Query<
        (&PanelMeterCell, &mut BackgroundColor),
        (
            Without<PanelTabChip>,
            Without<PanelDiplomacyButton>,
            Without<PanelActionButton>,
        ),
    >,
) {
    let visible = state.visible
        && expedition
            .as_deref()
            .is_some_and(|exp| layers.available(exp));
    let target_vis = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let dt = time.as_deref().map_or(0.0, Time::delta_secs);
    let reduce_motion = accessibility.as_deref().is_some_and(|a| a.reduce_motion);
    let accent = state.section.accent_color();
    for (mut vis, mut border, mut transition, mut tf) in &mut root_q {
        vis.set_if_neq(target_vis);
        if border.left != accent {
            border.left = accent;
        }
        let eased = transition.advance(visible, dt, reduce_motion);
        let slide_y = if reduce_motion {
            0.0
        } else {
            (1.0 - eased) * 6.0
        };
        tf.set_if_neq(UiTransform::from_translation(Val2::new(px(0), px(slide_y))));
    }

    if !state.dirty || target_vis == Visibility::Hidden {
        return;
    }
    state.dirty = false;

    for (chip, mut bg, mut border, mut outline) in &mut tab_q {
        let active = chip.0 == state.section;
        bg.0 = if active {
            Color::srgba(0.24, 0.34, 0.30, 0.98)
        } else {
            Color::srgba(0.085, 0.129, 0.12, 0.94)
        };
        *border = BorderColor::all(if active {
            chip.0.accent_color()
        } else {
            PANEL_DIVIDER
        });
        outline.set_if_neq(crate::hud::focus_ring(active));
    }

    let s = &state.snap;
    let top_summary = format!(
        "{}${:.2}     Reputation {:+}     Week {} · Day {}     Alt + 1-5",
        if s.showcase { "Practice     " } else { "" },
        s.cash_usd,
        s.reputation,
        s.current_week,
        s.days_elapsed
    );

    let (body_a, body_b, meter_caption, fill_01) = match state.section {
        GameplaySection::Housing => {
            let eq_ratio = if s.housing_tier.purchase_price_cents() > 0 {
                let price = s.housing_tier.purchase_price_cents() as f64 / 100.0;
                (s.housing_equity_usd / price).clamp(0.0, 1.0) as f32
            } else {
                ((f32::from(s.housing_tier.rank()) + 1.0) * 0.25).clamp(0.25, 1.0)
            };
            (
                format!(
                    "{} · {} · {}     ${:.2}/week     Paid ${:.2}",
                    s.housing_tier.label(),
                    tenure_label(s.housing_tenure),
                    standing_label(s.housing_standing),
                    s.housing_weekly_cost_usd,
                    s.housing_paid_total_usd
                ),
                format!(
                    "Owed ${:.2} · Equity ${:.2} · Due ${:.2}\nWarmth +{}     Rest +{}     Hosting {}",
                    s.mortgage_principal_usd,
                    s.housing_equity_usd,
                    s.housing_arrears_usd,
                    s.housing_tier.warmth_insulation_bonus(),
                    s.housing_tier.stamina_recovery_bonus(),
                    s.housing_tier.hosting_capacity()
                ),
                format!(
                    "Equity {:.0}%     Home level {} of 4",
                    eq_ratio * 100.0,
                    s.housing_tier.rank() + 1
                ),
                eq_ratio.max(0.16),
            )
        }
        GameplaySection::Career => {
            let next_req = s.career_tier.next().map_or_else(
                || "Top rank".to_string(),
                |n| {
                    format!(
                        "{} · {}/{} jobs · {}/{} rep",
                        n.label(),
                        s.completed_commissions,
                        n.min_completed_commissions(),
                        s.reputation,
                        n.min_reputation()
                    )
                },
            );
            let fill = ((f32::from(s.career_tier.rank()) + 1.0) / 4.0).clamp(0.25, 1.0);
            let roster = if let Some(id) = s.active_crisis_id {
                format!(
                    "Call #{id} · {} · {}\n{}",
                    s.active_crisis_kind, s.active_crisis_stage, s.active_crisis_progress
                )
            } else {
                "No calls for volunteers today.".to_owned()
            };
            (
                format!(
                    "{} · Level {} of 4     ${:.0}/week     Bonus +{}%",
                    s.career_tier.label(),
                    s.career_tier.rank() + 1,
                    s.career_tier.weekly_stipend_cents() as f64 / 100.0,
                    s.career_tier.commission_bonus_bps() / 100
                ),
                roster,
                format!(
                    "{} weeks served · {} promotions     {}",
                    s.career_weeks_served, s.career_promotions, next_req
                ),
                fill,
            )
        }
        GameplaySection::Quests => {
            let filter = state
                .quest_domain_filter
                .map_or("All notices", short_domain);
            let (title, detail) = if let Some(id) = s.selected_quest_id {
                (
                    format!(
                        "{} · {filter}     #{id}  {}     +${:.2}\n{} · {} · {}",
                        s.filtered_quest_count,
                        s.selected_quest_title,
                        s.selected_quest_reward_usd,
                        s.selected_quest_domain,
                        s.selected_quest_status,
                        s.selected_quest_min_tier
                    ),
                    s.selected_quest_objective.clone(),
                )
            } else if s.quests_total > 0 {
                (
                    format!("{filter} · No notices"),
                    "Alt + D changes the filter.".to_owned(),
                )
            } else {
                (
                    "Town notices".to_owned(),
                    "Choose Get notices to collect the latest requests.".to_owned(),
                )
            };
            let summary = if let Some(id) = s.active_freight_id {
                format!(
                    "Freight #{id} · {} {} · {}    {} delivered{}",
                    s.active_freight_units,
                    s.active_freight_commodity,
                    s.active_freight_stage,
                    s.freight_delivered,
                    if s.freight_conserved {
                        ""
                    } else {
                        "    Missing cargo"
                    }
                )
            } else {
                format!(
                    "{} completed     {} active     {} · Aid level {}",
                    s.quests_completed, s.quests_active, s.active_hazard, s.mutual_aid_tier
                )
            };
            // This row measures notices completed. An unrelated freight leg
            // cannot fill it. A blank board starts empty.
            (
                title,
                detail,
                summary,
                s.quests_completed as f32 / s.quests_total.max(1) as f32,
            )
        }
        GameplaySection::Dialogue if s.dialogue_npc_stable_id == 0 => (
            "Meet someone nearby".to_owned(),
            s.dialogue_utterance.clone(),
            format!("People remembered    {}", s.dialogue_memories_count),
            0.0,
        ),
        GameplaySection::Dialogue => (
            format!(
                "{} · {} · {}/5",
                s.dialogue_npc, s.dialogue_stage, s.dialogue_turn
            ),
            format!("“{}”", s.dialogue_utterance),
            format!(
                "{}     Memories {}",
                s.dialogue_provenance_summary, s.dialogue_memories_count
            ),
            f32::from(s.dialogue_turn) / 5.0,
        ),
        GameplaySection::CoOpCouncil if s.diplomacy_subpage => {
            let emb_line = if let Some(eid) = s.active_embargo_id {
                let counter_note = s.active_embargo_counter_bps.map_or_else(
                    || "No counter".to_string(),
                    |c| format!("Counter {:.1}%", f64::from(c) / 100.0),
                );
                format!(
                    "Embargo #{eid} ({}) · {} · +{:.1}% ({counter_note})",
                    s.active_embargo_status,
                    s.active_embargo_guild,
                    f64::from(s.active_embargo_spread_bps) / 100.0
                )
            } else {
                format!(
                    "Embargo Docket: {} ({} settled) · 24-Town Tariffs Conserved",
                    s.active_embargo_status, s.embargoes_settled_count
                )
            };
            let sel_status = if let Some(tid) = s.selected_treaty_active_id {
                format!("ACTIVE #{tid}")
            } else {
                format!(
                    "-{:.1}%, ${:.0} bond",
                    f64::from(s.selected_treaty_kind.tariff_relief_bps()) / 100.0,
                    s.selected_treaty_kind.escrow_bond_cents() as f64 / 100.0
                )
            };
            let dip_quote = s
                .diplomacy_utterance
                .as_deref()
                .unwrap_or("Bilateral escrow treaties cut cross-town freight tariffs.");
            let speaker_prefix = s
                .diplomacy_speaker
                .as_deref()
                .map_or_else(String::new, |role| format!("{role}: "));
            let prov_suffix = s
                .diplomacy_provenance
                .as_deref()
                .map_or_else(String::new, |p| format!(" [{p}]"));
            let fill = ((s.active_treaties_count as f32 * 0.28)
                + (s.embargoes_settled_count as f32 * 0.30)
                + if s.active_embargo_id.is_some() {
                    0.18
                } else {
                    0.12
                })
            .clamp(0.18, 1.0);
            (
                format!(
                    "Treaties: {} Active (${:.2} Escrow) · Sel: {} (T0<->T{}, {sel_status})",
                    s.active_treaties_count,
                    s.treaty_escrow_total_usd,
                    s.selected_treaty_kind.label(),
                    s.selected_partner_town,
                ),
                format!("{emb_line}\n{speaker_prefix}\"{dip_quote}\"{prov_suffix}"),
                format!(
                    "24-Town Diplomacy · {} Treaties · {} Embargoes Arbitrated · Alt+P Town · Alt+T Guilds",
                    s.active_treaties_count, s.embargoes_settled_count
                ),
                fill,
            )
        }
        GameplaySection::CoOpCouncil => {
            let status_tag = if s.guild_enrolled {
                "Enrolled"
            } else {
                "Open Charter"
            };
            let ballot_line = if let Some(eid) = s.active_election_id {
                format!(
                    "Ballot #{eid} ({}) · Vote: {} · Enacted: {}",
                    if s.election_ballots_open {
                        "Open"
                    } else {
                        "Settled"
                    },
                    s.player_vote_label,
                    s.active_ordinance_label
                )
            } else {
                format!(
                    "Council Docket Standby · Enacted: {}",
                    s.active_ordinance_label
                )
            };
            let fill = ((s.guilds_enrolled_count as f32 * 0.25)
                + (s.elections_concluded as f32 * 0.18)
                + if s.election_ballots_open { 0.20 } else { 0.0 })
            .clamp(0.0, 1.0);
            (
                format!(
                    "{} · {status_tag} · {} HH · Escrow ${:.2} (Div ${:.2})",
                    s.selected_guild.label(),
                    s.guild_households,
                    s.guild_escrow_usd,
                    s.guild_dividends_usd
                ),
                format!(
                    "{ballot_line}\nPacing: {} (Diff {:.2}x · Reward {:.2}x)",
                    s.pacing_band_label,
                    f32::from(s.pacing_difficulty_bps) / 10_000.0,
                    f32::from(s.pacing_reward_bps) / 10_000.0
                ),
                format!(
                    "{}/3 Co-Ops Enrolled · {} Elections Settled · {} HH Cohort",
                    s.guilds_enrolled_count,
                    s.elections_concluded,
                    s.election_households.max(s.guild_households as u32)
                ),
                fill,
            )
        }
    };

    let diplomacy_active = state.section == GameplaySection::CoOpCouncil && s.diplomacy_subpage;
    for (mut bg, mut border, mut outline) in &mut dip_btn_q {
        bg.0 = if diplomacy_active {
            Color::srgba(0.28, 0.36, 0.24, 0.98)
        } else {
            Color::srgba(0.14, 0.24, 0.20, 0.94)
        };
        *border = BorderColor::all(if diplomacy_active {
            ACCENT_WARM
        } else {
            PANEL_DIVIDER
        });
        outline.set_if_neq(crate::hud::focus_ring(diplomacy_active));
    }
    for (btn, mut border, mut outline) in &mut act_btn_q {
        let focused = state.focused_action_slot == Some(btn.0);
        *border = BorderColor::all(if focused { accent } else { PANEL_DIVIDER });
        outline.set_if_neq(crate::hud::focus_ring(focused));
    }
    let section_title = if diplomacy_active {
        "Inter-town treaties & embargoes".to_string()
    } else {
        state.section.title().to_string()
    };
    let dip_chip_caption = if diplomacy_active {
        "Alt+T Guilds"
    } else {
        "Alt+T Treaties"
    };
    for mut txt in &mut dip_lbl_q {
        if txt.0 != dip_chip_caption {
            txt.0 = dip_chip_caption.to_string();
        }
    }
    for (slot, mut txt) in &mut text_q {
        let next = match slot {
            PanelTextSlot::SectionTitle => &section_title,
            PanelTextSlot::TopSummary => &top_summary,
            PanelTextSlot::BodyPrimary => &body_a,
            PanelTextSlot::BodySecondary => &body_b,
            PanelTextSlot::MeterCaption => &meter_caption,
            PanelTextSlot::FeedbackLine => &state.last_feedback,
        };
        if txt.0 != *next {
            txt.0.clone_from(next);
        }
    }

    for (lbl, mut txt) in &mut btn_lbl_q {
        let (_, caption) = button_action_for_slot(state.section, lbl.0, &state.snap);
        if txt.0 != caption {
            txt.0 = caption;
        }
    }

    let lit =
        ((fill_01.clamp(0.0, 1.0) * PROGRESS_CELLS as f32).round() as usize).min(PROGRESS_CELLS);
    for (cell, mut bg) in &mut cell_q {
        bg.0 = if cell.0 < lit {
            accent
        } else {
            Color::srgb(0.16, 0.20, 0.26)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_journal_and_shop_never_share_an_old_speaker() {
        let world = Sandbox::new(42);
        let mut state = GameplayPanelState::new(true, 3);
        let line = start_showcase_dialogue(&world, 0);
        let mut inspector = LifeSimHudState::new(true, 4);
        inspector.active_dialogue = Some(line.clone());
        state.active_dialogue = Some(line);
        let hear = |panel: &GameplayPanelState, shop| {
            spoken_line(shop, Some(panel), Some(&inspector)).map(|u| u.0)
        };
        assert!(hear(&state, false).is_none());
        state.speaking = true;
        assert!(hear(&state, false).is_some());
        assert!(hear(&state, true).is_none());
        state.visible = false;
        assert!(hear(&state, false).is_none());
        state.visible = true;
        state.section = GameplaySection::Housing;
        assert!(hear(&state, false).is_none());
    }

    #[test]
    fn a_missing_partner_and_an_absent_choice_cannot_substitute_a_reply() {
        let mut world = Sandbox::new(42);
        let mut panel = GameplayPanelState::new(true, 3);
        panel.active_dialogue = Some(start_showcase_dialogue(&world, 0));
        if let Some(dlg) = panel.active_dialogue.as_mut() {
            dlg.context.npc_stable_id = u64::MAX;
        }
        let original = world.to_binary_serial().expect("save");
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::DialogueReply(0),
        );
        assert!(panel.active_dialogue.is_none());
        assert_eq!(panel.actions_executed, 0);
        panel.seeded_once = true;
        panel.active_dialogue = Some(start_showcase_dialogue(&world, 0));
        let before = panel.active_dialogue.as_ref().map(|d| d.turn_count());
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::DialogueReply(usize::MAX),
        );
        assert_eq!(
            panel.active_dialogue.as_ref().map(|d| d.turn_count()),
            before
        );
        assert_eq!(panel.actions_executed, 0);
        assert_eq!(world.to_binary_serial().expect("save"), original);
    }

    #[test]
    fn unchanged_journal_does_not_require_layout_and_stale_terms_are_inert() {
        let world = Sandbox::new(42);
        let mut state = GameplayPanelState::new(true, 0);
        snapshot_gameplay_panel(&world, "ISO", &mut state);
        state.dirty = false;
        snapshot_gameplay_panel(&world, "ISO", &mut state);
        assert!(!state.dirty);
        let pay = GameplayPanelAction::PayMortgageOrArrears;
        assert!(current_terms(&world, &state.snap, pay));
        state.snap.housing_arrears_usd += 0.01;
        assert!(!current_terms(&world, &state.snap, pay));
        assert!(!current_terms(
            &world,
            &state.snap,
            GameplayPanelAction::TakeMortgageNext
        ));
        assert!(current_terms(
            &world,
            &state.snap,
            GameplayPanelAction::ClosePanel
        ));
        snapshot_gameplay_panel(&world, "ISO", &mut state);
        assert!(state.dirty);
    }

    #[test]
    fn browsing_the_town_panel_preserves_the_world_and_stays_out_of_acting() {
        let mut world = Sandbox::new(42);
        let mut panel = GameplayPanelState::new(true, 0);
        let original = world.to_binary_serial().expect("panel state");
        for action in [
            GameplayPanelAction::SelectSection(GameplaySection::Quests),
            GameplayPanelAction::CycleQuestDomain,
            GameplayPanelAction::NextQuest,
            GameplayPanelAction::CompleteSelectedQuest,
            GameplayPanelAction::SelectSection(GameplaySection::Dialogue),
            GameplayPanelAction::ContributeCivicCrisis,
            GameplayPanelAction::AdvanceRegionalFreight,
            GameplayPanelAction::DialogueReply(3),
            GameplayPanelAction::SelectSection(GameplaySection::CoOpCouncil),
            GameplayPanelAction::CycleCoOpGuild,
            GameplayPanelAction::TallyMunicipalElection,
            GameplayPanelAction::ClosePanel,
        ] {
            execute_gameplay_panel_action(&mut world, &mut panel, None, action);
            snapshot_gameplay_panel(&world, "ISO", &mut panel);
            assert_eq!(
                world.to_binary_serial().expect("panel state"),
                original,
                "{action:?}"
            );
            assert_eq!(panel.actions_executed, 0);
            assert!(!panel.seeded_once);
        }
        assert!(!panel.visible);
    }

    #[test]
    fn relief_and_cargo_require_the_displayed_job_and_never_buy_supplies() {
        let mut world = Sandbox::new(42);
        let mut panel = GameplayPanelState::new(true, 1);
        seed_gameplay_panel_session(&mut world, &mut panel, None);
        panel.seeded_once = false;
        panel.active_dialogue = None;
        snapshot_gameplay_panel(&world, "ISO", &mut panel);
        let goods = world
            .economy()
            .spoilage
            .site_qty(world.player(), ItemKind::Timber);
        let cash = world.player_cents();
        let volunteer = GameplayPanelAction::ContributeCivicCrisis;
        let freight = GameplayPanelAction::AdvanceRegionalFreight;
        execute_gameplay_panel_action(&mut world, &mut panel, None, volunteer);
        assert!(world.player_cents() >= cash);
        assert_eq!(
            world
                .economy()
                .spoilage
                .site_qty(world.player(), ItemKind::Timber),
            goods
        );
        assert_eq!(
            world.gameplay_loop().civic_crises[0].volunteer_hours_logged,
            8
        );
        execute_gameplay_panel_action(&mut world, &mut panel, None, freight);
        let before = world.to_binary_serial().expect("save");
        for action in [volunteer, freight] {
            assert!(!current_terms(&world, &panel.snap, action));
            execute_gameplay_panel_action(&mut world, &mut panel, None, action);
        }
        assert_eq!(panel.actions_executed, 2);
        assert_eq!(world.to_binary_serial().expect("save"), before);
    }

    #[test]
    fn v50_gameplay_panel_executes_mortgage_career_quests_and_dialogue_with_exact_conservation() {
        let mut world = Sandbox::new(42);
        world.populate_regional_living_world(32);
        let mut panel = GameplayPanelState::new(true, 0);
        let mut life = LifeSimHudState::new(true, 4);

        seed_gameplay_panel_session(&mut world, &mut panel, Some(&mut life));
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert!(
            panel.snap.quests_total >= 50,
            "expected 50+ quests populated across 6 domains, got {}",
            panel.snap.quests_total
        );
        assert!(panel.active_dialogue.is_some());

        // 1. Mortgage upgrade (StudioFlat down payment) & extra principal payment
        let m_msg = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::TakeMortgageNext,
        );
        assert!(m_msg.contains("Studio Flat"), "{m_msg}");
        let pay_msg = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::PayMortgageOrArrears,
        );
        assert!(pay_msg.contains("Prepaid"), "{pay_msg}");

        // 2. Weekly settlement & career promotion evaluation
        let wk_msg = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::SettleWeek,
        );
        assert!(wk_msg.contains("Week 1"), "{wk_msg}");
        let _ = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::EvaluatePromotion,
        );

        // 3. Accept & complete a quest across 6-domain board + advance Civic-Crisis & 4-stage Regional Freight
        let _ = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::AcceptSelectedQuest,
        );
        let q_msg = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            Some(&mut life),
            GameplayPanelAction::CompleteSelectedQuest,
        );
        assert!(q_msg.contains("Completed #"), "{q_msg}");

        for _ in 0..3 {
            snapshot_gameplay_panel(&world, "ISO", &mut panel);
            let cr_msg = execute_gameplay_panel_action(
                &mut world,
                &mut panel,
                Some(&mut life),
                GameplayPanelAction::ContributeCivicCrisis,
            );
            assert!(cr_msg.contains("Crisis #"), "{cr_msg}");
        }
        for _ in 0..3 {
            snapshot_gameplay_panel(&world, "ISO", &mut panel);
            let fr_msg = execute_gameplay_panel_action(
                &mut world,
                &mut panel,
                Some(&mut life),
                GameplayPanelAction::AdvanceRegionalFreight,
            );
            assert!(fr_msg.contains("Freight #"), "{fr_msg}");
        }

        // 4. Multi-turn provenanced dialogue replies (full 5-turn negotiation arc) -> commits SocialLedger memory
        for choice_idx in [0usize, 0, 1, 0] {
            let _ = execute_gameplay_panel_action(
                &mut world,
                &mut panel,
                Some(&mut life),
                GameplayPanelAction::DialogueReply(choice_idx),
            );
        }
        snapshot_gameplay_panel(&world, "ARCHVIZ (DEV)", &mut panel);

        assert_eq!(panel.snap.housing_tier, HousingTier::StudioFlat);
        assert_eq!(panel.snap.housing_tenure, HousingTenure::Mortgaged);
        assert!(panel.snap.quests_total >= 64);
        assert!(panel.snap.quests_completed >= 1);
        assert_eq!(panel.snap.crises_resolved, 1);
        assert_eq!(panel.snap.freight_delivered, 1);
        assert!(panel.snap.freight_conserved);
        assert!(panel.snap.dialogue_turn >= 3);
        assert!(
            panel.active_lipsync_utterance().is_some(),
            "active dialogue must expose utterance for FACS lip-sync"
        );
        assert_eq!(
            world.economy().accounts.sum_all_balances(),
            world.economy().accounts.total_cents_issued,
            "Q-004 panel actions must preserve exact integer-cent conservation"
        );
        assert!(
            world.economy().spoilage.check_item_conservation().is_ok(),
            "Q-004 panel actions must preserve exact item conservation"
        );
        for sec in GameplaySection::ALL {
            assert!(sec.title().is_ascii());
            assert!(sec.short_label().is_ascii());
        }
    }

    #[test]
    fn v53_diplomacy_subpage_cycles_partner_town_updates_dissolve_label_and_guards_stale_terms() {
        let mut world = Sandbox::new(42);
        world.populate_regional_living_world(24);
        let mut panel = GameplayPanelState::new(true, GameplaySection::CoOpCouncil.index());
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::ToggleDiplomacySubpage,
        );
        assert!(panel.diplomacy_subpage);
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.selected_partner_town, 1);
        assert_eq!(panel.snap.selected_treaty_active_id, None);
        assert!(
            button_action_for_slot(GameplaySection::CoOpCouncil, 1, &panel.snap)
                .1
                .starts_with("Sign $")
        );

        // Cycle partner town via Alt+P action -> Town #2.
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::CyclePartnerTown,
        );
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.selected_partner_town, 2);

        // Sign MutualGrainCorridor with Town #2 -> slot 1 button must switch to Dissolve #1.
        let sign_msg = execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::SignOrDissolveInterTownTreaty,
        );
        assert!(sign_msg.contains("Towns 0<->2"), "{sign_msg}");
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.selected_treaty_active_id, Some(1));
        assert_eq!(
            button_action_for_slot(GameplaySection::CoOpCouncil, 1, &panel.snap).1,
            "Dissolve #1"
        );
        assert!(panel.snap.diplomacy_speaker.is_some());
        assert!(current_terms(
            &world,
            &panel.snap,
            GameplayPanelAction::SignOrDissolveInterTownTreaty
        ));

        // Stale snapshot guard: dissolve out-of-band and verify current_terms rejects stale click.
        let _ = world.dissolve_intertown_trade_treaty(1);
        assert!(!current_terms(
            &world,
            &panel.snap,
            GameplayPanelAction::SignOrDissolveInterTownTreaty
        ));
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.selected_treaty_active_id, None);

        // Embargo declare -> counter-offer -> arbitrate preserves exact cent conservation.
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::DeclareOrCounterRivalEmbargo,
        );
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.active_embargo_id, Some(1));
        assert!(current_terms(
            &world,
            &panel.snap,
            GameplayPanelAction::DeclareOrCounterRivalEmbargo
        ));
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::DeclareOrCounterRivalEmbargo,
        );
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.active_embargo_status, "Counter Tabled");
        execute_gameplay_panel_action(
            &mut world,
            &mut panel,
            None,
            GameplayPanelAction::ArbitrateRivalEmbargo,
        );
        snapshot_gameplay_panel(&world, "ISO (PZ)", &mut panel);
        assert_eq!(panel.snap.embargoes_settled_count, 1);
        assert_eq!(
            world.economy().accounts.sum_all_balances(),
            world.economy().accounts.total_cents_issued
        );
    }

    #[test]
    fn gameplay_panel_interactive_buttons_meet_44px_hit_targets_and_focus_rings() {
        let mut app = App::new();
        app.init_resource::<print::Print>()
            .insert_resource(GameplayPanelState::new(true, 0))
            .add_systems(Startup, setup_gameplay_panel);
        app.update();

        let val_px = |v: Val| match v {
            Val::Px(p) => p,
            _ => 0.0,
        };
        let world = app.world_mut();
        let mut tabs = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<PanelTabChip>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            tabs += 1;
        }
        assert_eq!(tabs, SECTION_COUNT);

        let mut actions = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<PanelActionButton>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            actions += 1;
        }
        assert_eq!(actions, 4);

        let (dip_node, _dip_outline) = world
            .query_filtered::<(&Node, &Outline), With<PanelDiplomacyButton>>()
            .single(world)
            .expect("PanelDiplomacyButton");
        assert!(val_px(dip_node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
        assert!(val_px(dip_node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);

        let (close_node, _close_outline) = world
            .query_filtered::<(&Node, &Outline), With<PanelCloseButton>>()
            .single(world)
            .expect("PanelCloseButton");
        assert!(val_px(close_node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
        assert!(val_px(close_node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
    }
}
