//! `v50` Dedicated Interactive `Q-004` Mortgage, 4-Tier Career, 50+ Quest & Multi-Turn Dialogue Panel.
//!
//! Toggleable via `[F12]` (routed strictly through `session_keys::Shortcut::GameplayPanel` so
//! `F5`/`F9`/`M`/`U`/`F11` preserve single-owner non-forging guarantees) or launched open via
//! `--gameplay-panel [0..3]` for crisp ArchViz & ISO showcase captures.
//!
//! Layout contract (`1440x900` canonical viewport, zero overlap):
//! - Left Vitals (`hud/interact.rs`): `x = [24, 349]`, `y = [97, ~490]`
//! - Center Compass (`region_map_ui.rs`): `y = [86, 118]`
//! - Right `LifeSimHud` Tab `5/5` (`life_sim_hud.rs`): `x = [956, 1424]`, `y = [118, ~385]`
//! - Bottom Controls (`hud.rs`): `y = [788, 900]`
//! - **This panel:** `left: px(368)`, `width: px(568)` (`x = [368, 936]`, `19 px` clear of left
//!   Vitals & `20 px` clear of right Tab `5/5`), `bottom: px(124)` (`y <= 776`, `12 px` clear above
//!   bottom controls and `300+ px` clear below center Compass).
//!
//! Schedule contract (`0` ambiguities in `headless_plugins`):
//! - World mutations & read-only snapshots execute strictly in `SimSet::Input`
//!   (`GameplayPanelInputSet`, `.after(crate::input)` and `.before(LifeSimInputSet)`).
//! - UI synchronization executes strictly in `SimSet::Hud`
//!   (`GameplayPanelHudSet`, `.after(RegionMapHudSet)`, `.after(hud::toggle_hud)`,
//!   `.after(LifeSimHudSet)`) without mutating `Expedition`.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use sandbox_world::{
    Sandbox,
    agents::AgentId,
    ai::social_acting::{
        DialogueProvenance, DialogueWorldContext, MultiTurnDialogueSession, WorldFactKind,
    },
    compose_civic_crisis_or_freight_utterance,
    gameplay_loop::{
        CareerTier, CivicCrisisKind, CivicCrisisStage, FreightCustodyStage, HousingStanding,
        HousingTenure, HousingTier, QUEST_TEMPLATE_CATALOG, QuestDomain, QuestObjectiveKind,
        QuestStatus,
    },
    stock::ItemKind,
};

use crate::{
    ACCENT, ACCENT_COOL, ACCENT_WARM, Expedition, INK, MUTED, PANEL, PANEL_BORDER, PANEL_DIVIDER,
    PANEL_ELEVATED, PANEL_SHADOW, SimSet, life_sim_hud::LifeSimHudState,
};

pub const SECTION_COUNT: usize = 4;
const PROGRESS_CELLS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GameplaySection {
    #[default]
    Housing,
    Career,
    Quests,
    Dialogue,
}

impl GameplaySection {
    pub const ALL: [Self; SECTION_COUNT] =
        [Self::Housing, Self::Career, Self::Quests, Self::Dialogue];

    pub const fn from_index(idx: usize) -> Self {
        match idx % SECTION_COUNT {
            0 => Self::Housing,
            1 => Self::Career,
            2 => Self::Quests,
            _ => Self::Dialogue,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Housing => 0,
            Self::Career => 1,
            Self::Quests => 2,
            Self::Dialogue => 3,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Housing => "1 Housing",
            Self::Career => "2 Career",
            Self::Quests => "3 Quests",
            Self::Dialogue => "4 Dialogue",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Housing => "Q-004 HOUSING & MORTGAGE LEDGER",
            Self::Career => "Q-004 CAREER & CIVIC-CRISIS RESPONSE",
            Self::Quests => "Q-004 64-QUEST & REGIONAL FREIGHT",
            Self::Dialogue => "Q-004 FACS VOICE & 3-5 TURN DIALOGUE",
        }
    }

    pub const fn accent_color(self) -> Color {
        match self {
            Self::Housing => ACCENT,
            Self::Career => ACCENT_WARM,
            Self::Quests => ACCENT_COOL,
            Self::Dialogue => Color::srgb(0.84, 0.58, 0.98),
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
}

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct GameplayPanelLaunch {
    pub open_on_start: bool,
    pub initial_section: usize,
    pub seed_showcase_state: bool,
}

#[derive(Clone, Debug)]
pub struct GameplayPanelSnapshot {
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
}

impl Default for GameplayPanelSnapshot {
    fn default() -> Self {
        Self {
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
            dialogue_npc_stable_id: 10_042,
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
        }
    }
}

#[derive(Resource, Debug)]
pub struct GameplayPanelState {
    pub visible: bool,
    pub section: GameplaySection,
    pub quest_domain_filter: Option<QuestDomain>,
    pub selected_quest_idx: usize,
    pub active_dialogue: Option<MultiTurnDialogueSession>,
    pub dialogue_turn_elapsed_s: f32,
    pub dialogue_npc_cursor: usize,
    pub last_feedback: String,
    pub actions_executed: u32,
    pub seeded_once: bool,
    pub dirty: bool,
    pub snap: GameplayPanelSnapshot,
}

impl GameplayPanelState {
    pub fn new(open_on_start: bool, initial_section: usize) -> Self {
        Self {
            visible: open_on_start,
            section: GameplaySection::from_index(initial_section),
            quest_domain_filter: None,
            selected_quest_idx: 0,
            active_dialogue: None,
            dialogue_turn_elapsed_s: 0.0,
            dialogue_npc_cursor: 0,
            last_feedback: "Ready: click any button or press [F12] to toggle Q-004 console."
                .to_string(),
            actions_executed: 0,
            seeded_once: false,
            dirty: true,
            snap: GameplayPanelSnapshot::default(),
        }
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

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GameplayPanelInputSet;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GameplayPanelHudSet;

#[derive(Component)]
pub struct GameplayPanelRoot;

#[derive(Component, Clone, Copy)]
struct PanelTabChip(GameplaySection);

#[derive(Component, Clone, Copy)]
struct PanelActionButton(usize);

#[derive(Component)]
struct PanelActionButtonLabel(usize);

#[derive(Component)]
struct PanelCloseButton;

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
            .add_systems(Startup, setup_gameplay_panel)
            .add_systems(
                Update,
                handle_gameplay_panel_input
                    .in_set(GameplayPanelInputSet)
                    .in_set(SimSet::Input)
                    .after(crate::input),
            )
            .add_systems(
                Update,
                refresh_gameplay_panel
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

/// Canonical logical-pixel hit-test fallback for headless `MinimalPlugins` tests where `UiPlugin`
/// layout has not populated `ComputedNode` sizes (`left=368, width=568, bottom=124`).
pub fn canonical_panel_hit_test(
    cursor_logical: Vec2,
    win_size: Vec2,
    section: GameplaySection,
    snap: &GameplayPanelSnapshot,
) -> Option<GameplayPanelAction> {
    let left = 368.0_f32;
    let right = 936.0_f32;
    if cursor_logical.x < left || cursor_logical.x > right {
        return None;
    }
    let panel_bottom = (win_size.y - 124.0).max(220.0);
    let panel_top = (panel_bottom - 224.0).max(0.0);
    if cursor_logical.y < panel_top || cursor_logical.y > panel_bottom {
        return None;
    }
    // Header row (Close chip on right)
    if cursor_logical.y <= panel_top + 28.0 && cursor_logical.x >= right - 96.0 {
        return Some(GameplayPanelAction::ClosePanel);
    }
    // 4 clickable section tabs row
    if cursor_logical.y > panel_top + 28.0 && cursor_logical.y <= panel_top + 62.0 {
        let rel_x = ((cursor_logical.x - (left + 14.0)) / 540.0).clamp(0.0, 0.999);
        let tab_idx = (rel_x * 4.0) as usize;
        return Some(GameplayPanelAction::SelectSection(
            GameplaySection::from_index(tab_idx),
        ));
    }
    // 4 interactive action buttons row near bottom of card
    if cursor_logical.y >= panel_bottom - 56.0 && cursor_logical.y <= panel_bottom - 22.0 {
        let rel_x = ((cursor_logical.x - (left + 14.0)) / 540.0).clamp(0.0, 0.999);
        let slot = (rel_x * 4.0) as usize;
        return Some(button_action_for_slot(section, slot, snap).0);
    }
    None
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

fn start_grounded_dialogue(world: &Sandbox, npc_cursor: usize) -> MultiTurnDialogueSession {
    let mut live_ids: Vec<AgentId> = world
        .nearby_interactable_npcs(48)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    if live_ids.is_empty() {
        for idx in 1..world.agent_store().len().min(32) {
            let id = AgentId(idx as u32);
            if world.agent_store().is_alive(id) {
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
        player_stable_id: 0,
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

/// Seed authoritative 54-quest 6-domain board + market stock + opening grounded multi-turn dialogue
/// once when the interactive `Q-004` console opens (exact integer-cent & item conservation!).
pub fn seed_gameplay_panel_session(
    world: &mut Sandbox,
    state: &mut GameplayPanelState,
    life_hud: Option<&mut LifeSimHudState>,
) {
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    if world.gameplay_loop().quests.len() < 64 {
        let need = 68_usize.saturating_sub(world.gameplay_loop().quests.len());
        let _ = world.populate_quest_board(need.max(64));
    }
    if world.gameplay_loop().civic_crises.is_empty() {
        let _ = world.start_civic_crisis_arc(CivicCrisisKind::WinterGridBrownout, shop);
    }
    if world.gameplay_loop().freight_contracts.is_empty() {
        let corridor = world.seed_v300_regional_freight_corridor();
        let _ = world.dispatch_regional_freight_contract(ItemKind::Beans, 8, corridor);
    }
    if state.active_dialogue.is_none() {
        let dlg = start_grounded_dialogue(world, state.dialogue_npc_cursor);
        if let Some(lh) = life_hud {
            lh.active_dialogue = Some(dlg.clone());
            lh.dirty = true;
        }
        state.active_dialogue = Some(dlg);
        state.dialogue_turn_elapsed_s = 0.0;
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

/// Execute one authoritative interactive `Q-004` action against `Sandbox` with exact cent & item
/// conservation (`0` double-apply, `0` forging). Pure and directly unit-testable!
pub fn execute_gameplay_panel_action(
    world: &mut Sandbox,
    state: &mut GameplayPanelState,
    life_hud: Option<&mut LifeSimHudState>,
    action: GameplayPanelAction,
) -> String {
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    if world.gameplay_loop().quests.len() < 64 {
        let _ = world.populate_quest_board(68);
    }

    let msg = match action {
        GameplayPanelAction::SelectSection(sec) => {
            state.section = sec;
            format!("Switched Q-004 console to {}.", sec.short_label())
        }
        GameplayPanelAction::CycleNextSection => {
            state.section = GameplaySection::from_index(state.section.index() + 1);
            format!("Cycled Q-004 console to {}.", state.section.short_label())
        }
        GameplayPanelAction::ClosePanel => {
            state.visible = false;
            "Closed Q-004 console ([F12] to reopen).".to_string()
        }
        GameplayPanelAction::LeaseHousingNext => {
            let next = next_housing_tier(world.gameplay_loop().housing.tier);
            match world.player_lease_housing(next) {
                Ok(deposit) => format!(
                    "Leased {} (-${:.2} conserved rent deposit).",
                    next.label(),
                    deposit as f64 / 100.0
                ),
                Err(e) => format!("Lease {} unavailable: {e:?}.", next.label()),
            }
        }
        GameplayPanelAction::TakeMortgageNext => {
            let h = &world.gameplay_loop().housing;
            let target = next_mortgage_tier(h.tier, h.tenure);
            match world.player_take_mortgage(target) {
                Ok(down) => format!(
                    "Opened {} mortgage (-${:.2} down, ${:.2} principal).",
                    target.label(),
                    down as f64 / 100.0,
                    world.gameplay_loop().housing.mortgage_principal_cents as f64 / 100.0
                ),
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
                    Ok(paid) => format!("Cleared ${:.2} housing arrears.", paid as f64 / 100.0),
                    Err(e) => format!("Arrears payment declined: {e:?}."),
                }
            } else {
                match world.player_pay_extra_mortgage_principal(2_000) {
                    Ok(paid) => format!(
                        "Prepaid ${:.2} mortgage principal (rem ${:.2}).",
                        paid as f64 / 100.0,
                        world.gameplay_loop().housing.mortgage_principal_cents as f64 / 100.0
                    ),
                    Err(_) => "No active mortgage principal or arrears to pay.".to_string(),
                }
            }
        }
        GameplayPanelAction::SettleWeek => {
            world.step_active_civic_crises_daily();
            let out = world.process_weekly_housing_and_career();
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
            let active_crisis = world
                .gameplay_loop()
                .civic_crises
                .iter()
                .rev()
                .find(|c| !c.stage.is_terminal())
                .map(|c| (c.crisis_id, c.kind));
            let (cid, kind) = if let Some(pair) = active_crisis {
                pair
            } else {
                let next_idx =
                    world.gameplay_loop().civic_crises.len() % CivicCrisisKind::ALL.len();
                let next_kind = CivicCrisisKind::ALL[next_idx];
                let arc = world.start_civic_crisis_arc(next_kind, shop);
                (arc.crisis_id, arc.kind)
            };
            let item = kind.primary_supply_item();
            let req = kind.stage_units_required();
            let p_site = world.player();
            let have = world.economy().spoilage.site_qty(p_site, item);
            if have < req {
                let need = req - have;
                let _ = world.player_buy_item(shop, item, need);
            }
            let have_now = world.economy().spoilage.site_qty(p_site, item);
            let res = if have_now >= req {
                world.contribute_to_civic_crisis_arc(cid, Some((item, req)), 4)
            } else {
                world.contribute_to_civic_crisis_arc(cid, None, 8)
            };
            match res {
                Ok(out) => format!(
                    "Crisis #{} {}: {} -> {} (+${:.2}, +{} rep, +{} protected).",
                    out.crisis_id,
                    out.kind.label(),
                    crisis_stage_label(out.stage_before),
                    crisis_stage_label(out.stage_after),
                    out.grant_paid_cents as f64 / 100.0,
                    out.reputation_delta,
                    out.citizens_protected_delta
                ),
                Err(e) => format!("Crisis #{cid} mobilization unavailable: {e:?}."),
            }
        }
        GameplayPanelAction::AdvanceShelteredDay => {
            let sum = world.advance_gameplay_day(24);
            world.step_active_civic_crises_daily();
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
                .map_or("All 6 Domains", short_domain);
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
        GameplayPanelAction::AcceptSelectedQuest => {
            let indices = filtered_quest_indices(world, state.quest_domain_filter);
            if let Some(&q_idx) = indices.get(state.selected_quest_idx % indices.len().max(1)) {
                let qid = world.gameplay_loop().quests[q_idx].quest_id;
                let title = world.gameplay_loop().quests[q_idx].title.clone();
                match world.accept_quest(qid) {
                    Ok(()) => format!("Accepted quest #{qid}: {}.", ascii_clean(&title, 32)),
                    Err(e) => format!("Cannot accept #{qid}: {e:?}."),
                }
            } else {
                "No quest selected on board.".to_string()
            }
        }
        GameplayPanelAction::CompleteSelectedQuest => {
            let indices = filtered_quest_indices(world, state.quest_domain_filter);
            let target = indices
                .get(state.selected_quest_idx % indices.len().max(1))
                .copied()
                .filter(|&i| world.gameplay_loop().quests[i].status == QuestStatus::Active)
                .or_else(|| {
                    world
                        .gameplay_loop()
                        .quests
                        .iter()
                        .position(|q| q.status == QuestStatus::Active)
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
                    if have < qty {
                        let _ = world.player_buy_item(shop, item, qty - have);
                    }
                }
                match world.complete_quest(qid) {
                    Ok(out) => format!(
                        "Completed #{qid} [{}]: +${:.2}, +{} rep!",
                        short_domain(out.domain),
                        out.reward_cents as f64 / 100.0,
                        out.reputation_gained
                    ),
                    Err(e) => format!("Quest #{qid} incomplete: {e:?}."),
                }
            } else {
                "Accept a quest first before completing.".to_string()
            }
        }
        GameplayPanelAction::AdvanceRegionalFreight => {
            let active_id = world
                .gameplay_loop()
                .freight_contracts
                .iter()
                .rev()
                .find(|c| !c.stage.is_delivered())
                .map(|c| c.contract_id);
            let cid = if let Some(id) = active_id {
                id
            } else {
                let corridor = world.seed_v300_regional_freight_corridor();
                let commodities = [
                    ItemKind::Beans,
                    ItemKind::Bread,
                    ItemKind::Apple,
                    ItemKind::Preserves,
                ];
                let pick =
                    commodities[world.gameplay_loop().freight_contracts.len() % commodities.len()];
                match world.dispatch_regional_freight_contract(pick, 6, corridor) {
                    Ok(c) => c.contract_id,
                    Err(e) => {
                        return format!("Freight charter declined: {e:?}.");
                    }
                }
            };
            match world.advance_regional_freight_leg(cid) {
                Ok(out) => format!(
                    "Freight #{} {}x {}: {} -> {} (+${:.2}, +{} rep).",
                    out.contract_id,
                    out.units_moved,
                    out.commodity.label(),
                    freight_stage_label(out.stage_before),
                    freight_stage_label(out.stage_after),
                    out.tariff_paid_cents as f64 / 100.0,
                    out.reputation_gained
                ),
                Err(e) => format!("Freight #{cid} leg advance failed: {e:?}."),
            }
        }
        GameplayPanelAction::StartNextDialogue => {
            state.dialogue_npc_cursor = state.dialogue_npc_cursor.wrapping_add(1);
            let dlg = start_grounded_dialogue(world, state.dialogue_npc_cursor);
            let npc_name = dlg.context.npc_name.clone();
            if let Some(lh) = life_hud {
                lh.active_dialogue = Some(dlg.clone());
                lh.dirty = true;
            }
            state.active_dialogue = Some(dlg);
            state.dialogue_turn_elapsed_s = 0.0;
            format!("Opened provenanced dialogue with {npc_name} (Turn 1/5).")
        }
        GameplayPanelAction::DialogueReply(choice_idx) => {
            if state
                .active_dialogue
                .as_ref()
                .is_none_or(MultiTurnDialogueSession::is_finished)
            {
                let dlg = start_grounded_dialogue(world, state.dialogue_npc_cursor);
                let npc_name = dlg.context.npc_name.clone();
                if let Some(lh) = life_hud {
                    lh.active_dialogue = Some(dlg.clone());
                    lh.dirty = true;
                }
                state.active_dialogue = Some(dlg);
                state.dialogue_turn_elapsed_s = 0.0;
                format!("Started fresh conversation with {npc_name}.")
            } else if let Some(dlg) = state.active_dialogue.as_mut() {
                let choices = dlg.available_choices();
                if let Some(choice) = choices.get(choice_idx).or_else(|| choices.first()) {
                    let kind = choice.kind;
                    let choice_lbl = ascii_clean(&choice.label, 28);
                    let mem_ring = world
                        .agent_store()
                        .slot_for_stable_id(dlg.context.npc_stable_id)
                        .and_then(|slot| world.agent_memory_ring(slot));
                    let _ = dlg.choose(kind, mem_ring, world.social_ledger());
                    state.dialogue_turn_elapsed_s = 0.0;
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
                    "Dialogue concluded; click [New NPC Talk].".to_string()
                }
            } else {
                "Dialogue session unavailable.".to_string()
            }
        }
    };

    state.actions_executed = state.actions_executed.saturating_add(1);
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
            "Click [Accept] to populate 54-quest board".to_string(),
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
            "Neighborhood NPC".to_string(),
            10_042,
            "Ready",
            0,
            false,
            "Click [New NPC Talk] to start a grounded 3-5 turn conversation.".to_string(),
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
                "{}/{} {}, {}h vol, {} safe",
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

    state.snap = GameplayPanelSnapshot {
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
    };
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
                if snap.housing_arrears_usd > 0.01 {
                    format!("Clear Arrears ${:.0}", snap.housing_arrears_usd)
                } else {
                    "Prepay -$20 Debt".to_string()
                },
            ),
            _ => (GameplayPanelAction::SettleWeek, "Settle Week".to_string()),
        },
        GameplaySection::Career => match slot {
            0 => (
                GameplayPanelAction::SettleWeek,
                "Work Shift / Wk".to_string(),
            ),
            1 => (
                GameplayPanelAction::EvaluatePromotion,
                "Check Promotion".to_string(),
            ),
            2 => (
                GameplayPanelAction::ContributeCivicCrisis,
                if snap.active_crisis_stage == "Resolved" || snap.active_crisis_id.is_none() {
                    "Next Crisis Arc".to_string()
                } else {
                    "Mobilize Crisis".to_string()
                },
            ),
            _ => (
                GameplayPanelAction::AdvanceShelteredDay,
                "Advance Day 24h".to_string(),
            ),
        },
        GameplaySection::Quests => match slot {
            0 => (GameplayPanelAction::NextQuest, "Next Quest".to_string()),
            1 => (
                GameplayPanelAction::AcceptSelectedQuest,
                "Accept Quest".to_string(),
            ),
            2 => (
                GameplayPanelAction::CompleteSelectedQuest,
                "Complete Quest".to_string(),
            ),
            _ => (
                GameplayPanelAction::AdvanceRegionalFreight,
                if snap.active_freight_stage == "4/4 Retail" || snap.active_freight_id.is_none() {
                    "Charter Freight".to_string()
                } else {
                    "Haul Freight Leg".to_string()
                },
            ),
        },
        GameplaySection::Dialogue => match slot {
            0 => (
                GameplayPanelAction::DialogueReply(0),
                snap.dialogue_choices.first().map_or_else(
                    || "Start Talk".to_string(),
                    |s| format!("1: {}", ascii_clean(s, 17)),
                ),
            ),
            1 => (
                GameplayPanelAction::DialogueReply(1),
                snap.dialogue_choices.get(1).map_or_else(
                    || "Ask Gossip".to_string(),
                    |s| format!("2: {}", ascii_clean(s, 17)),
                ),
            ),
            2 => (
                GameplayPanelAction::DialogueReply(2),
                snap.dialogue_choices.get(2).map_or_else(
                    || "Business".to_string(),
                    |s| format!("3: {}", ascii_clean(s, 17)),
                ),
            ),
            _ => (
                GameplayPanelAction::StartNextDialogue,
                "New NPC Talk".to_string(),
            ),
        },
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
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    visuals: Option<Res<crate::LaunchVisuals>>,
    tab_q: Query<(&ComputedNode, &UiGlobalTransform, &PanelTabChip)>,
    btn_q: Query<(&ComputedNode, &UiGlobalTransform, &PanelActionButton)>,
    close_q: Query<(&ComputedNode, &UiGlobalTransform), With<PanelCloseButton>>,
) {
    if state.active_dialogue.is_some() {
        state.dialogue_turn_elapsed_s += time.delta_secs().clamp(0.0, 0.1);
    }

    let interactive = expedition.ordinary_play
        && expedition.proc_interior.is_none()
        && expedition.desk_draft.is_none()
        && !crate::region_map_ui::is_open(map.as_deref())
        && !visuals.is_some_and(|v| v.demo_active);

    // Seed once cleanly when launched open via `--gameplay-panel` so showcase captures reflect
    // live authoritative 54-quest board + provenanced multi-turn dialogue state.
    if state.visible
        && !state.seeded_once
        && launch.as_deref().is_some_and(|l| l.seed_showcase_state)
    {
        seed_gameplay_panel_session(&mut expedition.world, &mut state, life_hud.as_deref_mut());
    }

    // Strict `session_keys` non-forging check: `F5`/`F9`/`KeyM`/`KeyU` retain single ownership!
    let sc = crate::shortcut(&keys);
    let ctrl_held = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift_held = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut toggled_this_frame = false;
    if interactive && !ctrl_held && sc == Some(crate::Shortcut::GameplayPanel) {
        if shift_held {
            if !state.visible {
                state.visible = true;
                if !state.seeded_once {
                    seed_gameplay_panel_session(
                        &mut expedition.world,
                        &mut state,
                        life_hud.as_deref_mut(),
                    );
                }
            } else {
                state.section = GameplaySection::from_index(state.section.index() + 1);
            }
            state.last_feedback = format!(
                "Cycled Q-004 console via [Shift+F12] to {}.",
                state.section.short_label()
            );
            state.dirty = true;
            toggled_this_frame = true;
        } else {
            state.visible = !state.visible;
            if state.visible && !state.seeded_once {
                seed_gameplay_panel_session(
                    &mut expedition.world,
                    &mut state,
                    life_hud.as_deref_mut(),
                );
            }
            state.dirty = true;
            toggled_this_frame = true;
        }
    }

    if state.visible && interactive && !toggled_this_frame {
        let mut pending_action: Option<GameplayPanelAction> = None;

        // Mouse clicks on section tabs, close chip, and 4 interactive action buttons.
        let click_info = mouse
            .just_pressed(MouseButton::Left)
            .then(|| {
                windows.single().ok().and_then(|w| {
                    w.cursor_position().map(|logical| {
                        (
                            logical * w.scale_factor(),
                            logical,
                            Vec2::new(w.width().max(1.0), w.height().max(1.0)),
                        )
                    })
                })
            })
            .flatten();
        if let Some((pt, pt_logical, win_size)) = click_info {
            let mut has_computed_ui = false;
            for (node, tf) in &close_q {
                if node.size().length_squared() > 1.0 {
                    has_computed_ui = true;
                }
                if node.contains_point(*tf, pt) {
                    pending_action = Some(GameplayPanelAction::ClosePanel);
                    break;
                }
            }
            if pending_action.is_none() {
                for (node, tf, chip) in &tab_q {
                    if node.size().length_squared() > 1.0 {
                        has_computed_ui = true;
                    }
                    if node.contains_point(*tf, pt) {
                        pending_action = Some(GameplayPanelAction::SelectSection(chip.0));
                        break;
                    }
                }
            }
            if pending_action.is_none() {
                for (node, tf, btn) in &btn_q {
                    if node.size().length_squared() > 1.0 {
                        has_computed_ui = true;
                    }
                    if node.contains_point(*tf, pt) {
                        let (act, _) = button_action_for_slot(state.section, btn.0, &state.snap);
                        pending_action = Some(act);
                        break;
                    }
                }
            }
            if pending_action.is_none() && !has_computed_ui {
                pending_action =
                    canonical_panel_hit_test(pt_logical, win_size, state.section, &state.snap);
            }
        }

        // Keyboard shortcuts scoped strictly while Q-004 panel is open and no modal/lift owns keys.
        let lift_active = expedition.world.subway_lift_rider().is_some()
            || expedition.world.hospital_lift_rider().is_some();
        let alt_held = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
        if pending_action.is_none() && sc.is_none() && !lift_active {
            if keys.just_pressed(KeyCode::Escape) {
                pending_action = Some(GameplayPanelAction::ClosePanel);
            } else if alt_held && keys.just_pressed(KeyCode::Digit1) {
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Housing));
            } else if alt_held && keys.just_pressed(KeyCode::Digit2) {
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Career));
            } else if alt_held && keys.just_pressed(KeyCode::Digit3) {
                pending_action = Some(GameplayPanelAction::SelectSection(GameplaySection::Quests));
            } else if alt_held && keys.just_pressed(KeyCode::Digit4) {
                pending_action = Some(GameplayPanelAction::SelectSection(
                    GameplaySection::Dialogue,
                ));
            } else if alt_held && keys.just_pressed(KeyCode::Digit5) {
                pending_action = Some(button_action_for_slot(state.section, 0, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit6) {
                pending_action = Some(button_action_for_slot(state.section, 1, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit7) {
                pending_action = Some(button_action_for_slot(state.section, 2, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::Digit8) {
                pending_action = Some(button_action_for_slot(state.section, 3, &state.snap).0);
            } else if alt_held && keys.just_pressed(KeyCode::KeyD) {
                pending_action = Some(GameplayPanelAction::CycleQuestDomain);
            }
        }

        if let Some(action) = pending_action {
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

    if state.visible || state.dirty {
        let mode_badge = expedition.camera_mode.badge();
        snapshot_gameplay_panel(&expedition.world, mode_badge, &mut state);
        state.dirty = true;
    }
}

fn text_bundle(s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn setup_gameplay_panel(
    mut commands: Commands,
    launch: Option<Res<GameplayPanelLaunch>>,
    mut state: ResMut<GameplayPanelState>,
) {
    if let Some(cfg) = launch
        && cfg.open_on_start
    {
        state.visible = true;
        state.section = GameplaySection::from_index(cfg.initial_section);
        state.dirty = true;
    }
    let vis = if state.visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    // Zero-overlap center-lower console: x=[368..936] (19px clear of left Vitals, 20px clear of
    // right Tab 5/5), bottom=124px (12px clear above bottom bar, 300+px below center Compass).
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
            BackgroundColor(PANEL),
            BorderColor {
                left: ACCENT,
                top: Color::srgba(0.76, 0.88, 0.96, 0.30),
                right: PANEL_BORDER,
                bottom: PANEL_BORDER,
            },
            BoxShadow::new(PANEL_SHADOW, px(0), px(12), px(0), px(26)),
            GlobalZIndex(14),
            GameplayPanelRoot,
            vis,
        ))
        .with_children(|root| {
            // Header row: title + close chip
            root.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    text_bundle(state.section.title(), 12.2, ACCENT),
                    PanelTextSlot::SectionTitle,
                ));
                hdr.spawn((
                    Node {
                        padding: UiRect::axes(px(8), px(3)),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(6)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.14, 0.18, 0.24, 0.92)),
                    BorderColor::all(PANEL_BORDER),
                    PanelCloseButton,
                ))
                .with_children(|c| {
                    c.spawn(text_bundle("Close [F12]", 9.8, MUTED));
                });
            });

            // 4 clickable section tabs (Housing, Career, Quests, Dialogue)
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
                            flex_grow: 1.0,
                            padding: UiRect::axes(px(8), px(5)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(7)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(if active {
                            Color::srgba(0.16, 0.30, 0.28, 0.96)
                        } else {
                            Color::srgba(0.08, 0.11, 0.15, 0.88)
                        }),
                        BorderColor::all(if active {
                            sec.accent_color()
                        } else {
                            PANEL_DIVIDER
                        }),
                        PanelTabChip(sec),
                    ))
                    .with_children(|chip| {
                        chip.spawn(text_bundle(sec.short_label(), 10.6, INK));
                    });
                }
            });

            // Primary economic & progression strip
            root.spawn((
                text_bundle("Cash / Rep / Week / Standing", 10.6, INK),
                PanelTextSlot::TopSummary,
            ));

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
                BackgroundColor(PANEL_ELEVATED),
                BorderColor::all(PANEL_DIVIDER),
            ))
            .with_children(|card| {
                card.spawn((
                    text_bundle("Live detail line 1", 10.6, INK),
                    PanelTextSlot::BodyPrimary,
                ));
                card.spawn((
                    text_bundle("Live detail line 2", 10.1, MUTED),
                    PanelTextSlot::BodySecondary,
                ));
                card.spawn((
                    text_bundle("Progress", 9.8, ACCENT_WARM),
                    PanelTextSlot::MeterCaption,
                ));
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

            // 4 interactive action buttons (mouse-clickable in live UI)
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
                            flex_grow: 1.0,
                            padding: UiRect::axes(px(7), px(6)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(7)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.11, 0.18, 0.22, 0.94)),
                        BorderColor::all(Color::srgba(0.46, 0.78, 0.72, 0.45)),
                        PanelActionButton(slot),
                    ))
                    .with_children(|btn| {
                        btn.spawn((
                            text_bundle("Action", 10.0, INK),
                            PanelActionButtonLabel(slot),
                        ));
                    });
                }
            });

            // Footer feedback line
            root.spawn((
                text_bundle(&state.last_feedback, 9.6, MUTED),
                PanelTextSlot::FeedbackLine,
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh_gameplay_panel(
    mut state: ResMut<GameplayPanelState>,
    expedition: Option<Res<Expedition>>,
    hud: Option<Res<crate::HudVisibility>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    mut root_q: Query<(&mut Visibility, &mut BorderColor), With<GameplayPanelRoot>>,
    mut tab_q: Query<
        (&PanelTabChip, &mut BackgroundColor, &mut BorderColor),
        Without<GameplayPanelRoot>,
    >,
    mut text_q: Query<(&PanelTextSlot, &mut Text), Without<PanelActionButtonLabel>>,
    mut btn_lbl_q: Query<(&PanelActionButtonLabel, &mut Text), Without<PanelTextSlot>>,
    mut cell_q: Query<(&PanelMeterCell, &mut BackgroundColor), Without<PanelTabChip>>,
) {
    let clean = hud.is_some_and(|h| h.0 == Visibility::Hidden)
        || crate::region_map_ui::is_open(map.as_deref())
        || expedition
            .as_deref()
            .is_some_and(crate::shop_encounter::quiet_hud);
    let target_vis = if state.visible && !clean {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let accent = state.section.accent_color();
    for (mut vis, mut border) in &mut root_q {
        vis.set_if_neq(target_vis);
        border.left = accent;
    }

    if !state.dirty {
        return;
    }
    state.dirty = false;

    for (chip, mut bg, mut border) in &mut tab_q {
        let active = chip.0 == state.section;
        bg.0 = if active {
            Color::srgba(0.16, 0.30, 0.28, 0.96)
        } else {
            Color::srgba(0.08, 0.11, 0.15, 0.88)
        };
        *border = BorderColor::all(if active {
            chip.0.accent_color()
        } else {
            PANEL_DIVIDER
        });
    }

    let s = &state.snap;
    let top_summary = format!(
        "Cash: ${:.2}  |  Rep: {:+}  |  Week {} (Day {})  |  {}  |  Alt+1..4 Tabs",
        s.cash_usd, s.reputation, s.current_week, s.days_elapsed, s.mode_badge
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
                    "Residence: {} ({}, {})  |  Weekly Cost: ${:.2}  |  Paid Total: ${:.2}",
                    s.housing_tier.label(),
                    tenure_label(s.housing_tenure),
                    standing_label(s.housing_standing),
                    s.housing_weekly_cost_usd,
                    s.housing_paid_total_usd
                ),
                format!(
                    "Mortgage Debt: ${:.2}  |  Equity: ${:.2}  |  Arrears: ${:.2}  |  Perks: +{} Warmth, +{} Rest, {} Host",
                    s.mortgage_principal_usd,
                    s.housing_equity_usd,
                    s.housing_arrears_usd,
                    s.housing_tier.warmth_insulation_bonus(),
                    s.housing_tier.stamina_recovery_bonus(),
                    s.housing_tier.hosting_capacity()
                ),
                format!(
                    "Ownership Equity / Tier Progression: {:.0}%  (Tier {}/4)",
                    eq_ratio * 100.0,
                    s.housing_tier.rank() + 1
                ),
                eq_ratio.max(0.16),
            )
        }
        GameplaySection::Career => {
            let next_req = s.career_tier.next().map_or_else(
                || "MAX TIER REACHED".to_string(),
                |n| {
                    format!(
                        "Next {}: {}/{} comm, {}/{} rep",
                        n.label(),
                        s.completed_commissions,
                        n.min_completed_commissions(),
                        s.reputation,
                        n.min_reputation()
                    )
                },
            );
            let fill = ((f32::from(s.career_tier.rank()) + 1.0) / 4.0).clamp(0.25, 1.0);
            let cr_id = s
                .active_crisis_id
                .map_or_else(|| "#--".to_string(), |id| format!("#{id}"));
            (
                format!(
                    "Career: {} (Tier {}/4, ${:.0}/wk, +{}% Comm)  |  {}",
                    s.career_tier.label(),
                    s.career_tier.rank() + 1,
                    s.career_tier.weekly_stipend_cents() as f64 / 100.0,
                    s.career_tier.commission_bonus_bps() / 100,
                    next_req
                ),
                format!(
                    "Civic Crisis {cr_id}: {} [{}]  |  {}  |  Resolved: {}",
                    s.active_crisis_kind,
                    s.active_crisis_stage,
                    s.active_crisis_progress,
                    s.crises_resolved
                ),
                format!(
                    "Ladder: {} Wks, {} Promos  |  6 Dom: Cul {} Log {} Med {} Cft {} Sal {} Rur {}",
                    s.career_weeks_served,
                    s.career_promotions,
                    s.domain_counts[0],
                    s.domain_counts[1],
                    s.domain_counts[2],
                    s.domain_counts[3],
                    s.domain_counts[4],
                    s.domain_counts[5],
                ),
                fill,
            )
        }
        GameplaySection::Quests => {
            let filter_lbl = state
                .quest_domain_filter
                .map_or("All 6 Domains", short_domain);
            let q_id_str = s
                .selected_quest_id
                .map_or_else(|| "#--".to_string(), |id| format!("#{id}"));
            let fc_id = s
                .active_freight_id
                .map_or_else(|| "#--".to_string(), |id| format!("#{id}"));
            let fill = if s.quests_total > 0 {
                ((s.quests_completed as f32
                    + s.quests_active as f32 * 0.5
                    + s.freight_delivered as f32)
                    / (s.quests_total as f32).max(1.0)
                    * 4.0
                    + 0.16)
                    .clamp(0.16, 1.0)
            } else {
                0.16
            };
            (
                format!(
                    "Quests: {} ({} Act, {} Done, {})  |  {q_id_str} {} [{} | {}] +${:.0}",
                    s.quests_total,
                    s.quests_active,
                    s.quests_completed,
                    filter_lbl,
                    ascii_clean(&s.selected_quest_title, 22),
                    s.selected_quest_domain,
                    s.selected_quest_status,
                    s.selected_quest_reward_usd,
                ),
                format!(
                    "Freight {fc_id}: {}x {} [{}]  |  {}  |  Deliv: {}",
                    s.active_freight_units,
                    s.active_freight_commodity,
                    s.active_freight_stage,
                    s.active_freight_custody,
                    s.freight_delivered,
                ),
                format!(
                    "Objective: {}  |  Conserved: {}  |  Hazard: {} (Aid T{})",
                    ascii_clean(&s.selected_quest_objective, 38),
                    if s.freight_conserved { "EXACT" } else { "ERR" },
                    s.active_hazard,
                    s.mutual_aid_tier
                ),
                fill,
            )
        }
        GameplaySection::Dialogue => {
            let fill = (f32::from(s.dialogue_turn) / 5.0).clamp(0.16, 1.0);
            let brief_suffix = s
                .crisis_freight_brief
                .as_deref()
                .map_or(String::new(), |b| {
                    format!("  |  Live Arc: {}", ascii_clean(b, 38))
                });
            (
                format!(
                    "NPC: {} [{} | Turn {}/5]  |  Trust {:+} / Aff {:+} / Disc {} bps",
                    s.dialogue_npc,
                    s.dialogue_stage,
                    s.dialogue_turn,
                    s.dialogue_trust_delta,
                    s.dialogue_affection_delta,
                    s.dialogue_discount_bps
                ),
                format!("\"{}\"", s.dialogue_utterance),
                format!(
                    "Provenance: {}  |  Memories: {}{brief_suffix}",
                    ascii_clean(&s.dialogue_provenance_summary, 40),
                    s.dialogue_memories_count
                ),
                fill,
            )
        }
    };

    let section_title = state.section.title().to_string();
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
            let cr_msg = execute_gameplay_panel_action(
                &mut world,
                &mut panel,
                Some(&mut life),
                GameplayPanelAction::ContributeCivicCrisis,
            );
            assert!(cr_msg.contains("Crisis #"), "{cr_msg}");
        }
        for _ in 0..3 {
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
}
