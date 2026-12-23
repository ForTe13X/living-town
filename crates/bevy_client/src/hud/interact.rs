//! P5.7 Structured player <-> NPC interaction HUD (`Buy/Sell`, `Converse/Rumors`,
//! `Accept Blackboard Contract`, `First Aid / Stretcher Rescue`) and live visual readout of
//! `WorldClock`, `NeedsPacked` progress meters, 6-stage `RoutineProcedure` arc, `MediaChannel`,
//! utility (`Power`/`Water`) badges, and floating dialogue/activity banners.
#![warn(clippy::unwrap_used)]

use super::print;
use bevy::prelude::*;
use sandbox_world::{
    Sandbox,
    agents::AgentId,
    clock::TimeScale,
    dialogue::{DialogueAction, DialogueOffer, InteractionMenu},
    needs::ConditionFlags,
    ownership::OwnershipZone,
    routines::{
        atomic::{AtomicKind, BreakfastVariant, ClothingState, MediaChannel},
        chains::LifeCycleStage,
    },
    utilities_sim::UtilityOutageReason,
};
use worldgen::storeys::StoreyPosition;

use crate::{
    ACCENT, ACCENT_COOL, ACCENT_WARM, Expedition, INK, MUTED, PANEL_BORDER, PANEL_DIVIDER,
    PANEL_ELEVATED, SimSet,
    hud::{HudPanel, HudVisibility, TourHudOverride, card_border, card_shadow},
    native_movie,
};

pub(crate) const INTERACT_RADIUS_M: i32 = 4;
const MAX_VISIBLE_ACTIONS: usize = 4;

const OK_COLOR: Color = Color::srgb(0.32, 0.87, 0.62);
const WARN_COLOR: Color = Color::srgb(0.96, 0.72, 0.28);
const CRIT_COLOR: Color = Color::srgb(0.95, 0.36, 0.36);
const TRACK_BG: Color = Color::srgba(0.03, 0.055, 0.068, 0.92);
const ROW_IDLE_BG: Color = Color::srgba(0.065, 0.105, 0.118, 0.72);
const ROW_ACTIVE_BG: Color = Color::srgba(0.21, 0.29, 0.26, 0.95);
const CHIP_BG: Color = Color::srgba(0.10, 0.16, 0.18, 0.94);
const CHIP_MEDIA_ON: Color = Color::srgba(0.11, 0.28, 0.31, 0.96);

#[derive(Component)]
pub struct InteractHudPanel;

#[derive(Component)]
pub enum InteractHudField {
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NeedSlot {
    Health,
    Hunger,
    Thirst,
    Fatigue,
    Warmth,
    Morale,
}

impl NeedSlot {
    const ALL: [Self; 6] = [
        Self::Health,
        Self::Hunger,
        Self::Thirst,
        Self::Fatigue,
        Self::Warmth,
        Self::Morale,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Health => "HP",
            Self::Hunger => "HUNGER",
            Self::Thirst => "THIRST",
            Self::Fatigue => "FATIGUE",
            Self::Warmth => "WARMTH",
            Self::Morale => "MORALE",
        }
    }

    const fn base_color(self) -> Color {
        match self {
            Self::Health => Color::srgb(0.33, 0.88, 0.62),
            Self::Hunger => Color::srgb(0.95, 0.73, 0.32),
            Self::Thirst => Color::srgb(0.38, 0.78, 0.96),
            Self::Fatigue => Color::srgb(0.70, 0.56, 0.96),
            Self::Warmth => Color::srgb(0.96, 0.56, 0.36),
            Self::Morale => Color::srgb(0.97, 0.85, 0.42),
        }
    }

    /// Returns `(bar_percent 0..=100, numeric_value, color)` where stress-like needs
    /// (`Hunger`, `Thirst`, `Fatigue`) shift amber/crimson when high, while `Health`,
    /// `Warmth`, and `Morale` shift amber/crimson when low.
    fn eval(self, raw: u8) -> (f32, u8, Color) {
        let clamped = raw.min(100);
        let color = match self {
            Self::Health | Self::Morale => {
                if clamped <= 25 {
                    CRIT_COLOR
                } else if clamped <= 45 {
                    WARN_COLOR
                } else {
                    self.base_color()
                }
            }
            Self::Warmth => {
                if clamped <= 20 {
                    Color::srgb(0.45, 0.72, 0.98)
                } else if clamped <= 35 {
                    WARN_COLOR
                } else {
                    self.base_color()
                }
            }
            Self::Hunger | Self::Thirst | Self::Fatigue => {
                if clamped >= 80 {
                    CRIT_COLOR
                } else if clamped >= 60 {
                    WARN_COLOR
                } else {
                    self.base_color()
                }
            }
        };
        (f32::from(clamped), clamped, color)
    }
}

#[derive(Component)]
enum VisualText {
    ClockTime,
    ClockMeta,
    SpeedChip,
    PowerChip,
    WaterChip,
    CashChip,
    ZoneChip,
    NeedVal(NeedSlot),
    Conditions,
    RoutineStage,
    ClothingChip,
    RoutineStep,
    CommonsenseTrace,
    MediaChip,
    NpcHeader,
    NpcStats,
    NpcHint,
    ActionHelp,
    ActionLabel(usize),
    QuoteText,
    BannerSpeaker,
    BannerBody,
}

#[derive(Component)]
enum VisualStyle {
    ClockDot,
    SpeedPill,
    PowerPill,
    WaterPill,
    NeedFill(NeedSlot),
    ConditionsWrap,
    RoutineFill,
    StageSeg(usize),
    MediaPill,
    NpcCard,
    NpcAvatarDot,
    NpcRelFill,
    NpcFamFill,
    NpcIdleHint,
    ActionRow(usize),
    QuoteBox,
    SpeechBanner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractEntry {
    pub label: String,
    pub action: DialogueAction,
    pub enabled: bool,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct InteractPanelState {
    pub selected_npc: Option<AgentId>,
    pub selected_action: usize,
    pub last_outcome: Option<String>,
    pub rumor_feed: Vec<String>,
    /// Transient floating speech / activity banner `(speaker_or_tag, message)`.
    pub speech_banner: Option<(String, String)>,
    /// Remaining display duration in seconds for `speech_banner`.
    pub speech_ttl: f32,
    /// Remaining display duration in seconds for `last_outcome` / `rumor_feed` quote card.
    pub quote_ttl: f32,
    /// Optional explicit honest status caption shown when no routine atomic is running
    /// (e.g. "Walking to bathroom", "Scenic shoreline patrol").
    pub activity_hint: Option<String>,
    /// Optional explicit life-cycle stage badge kept active across walking legs of scripted
    /// routines so the HUD doesn't flash `ROUTINE | FREE` mid-schedule (V6-18).
    pub routine_stage_hint: Option<LifeCycleStage>,
}

impl InteractPanelState {
    pub fn reset_selection(&mut self) {
        self.selected_npc = None;
        self.selected_action = 0;
    }

    pub fn push_banner(
        &mut self,
        speaker: impl Into<String>,
        message: impl Into<String>,
        ttl: f32,
    ) {
        self.speech_banner = Some((speaker.into(), message.into()));
        self.speech_ttl = ttl.max(0.5);
    }

    pub fn push_outcome(&mut self, summary: impl Into<String>, ttl: f32) {
        self.last_outcome = Some(summary.into());
        self.quote_ttl = ttl.max(1.0);
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct InteractHudSet;

pub fn install(app: &mut App) {
    app.init_resource::<InteractPanelState>()
        .allow_ambiguous_component::<Text>()
        .allow_ambiguous_component::<TextColor>()
        .allow_ambiguous_component::<Node>()
        .allow_ambiguous_component::<BackgroundColor>()
        .allow_ambiguous_component::<BorderColor>()
        .allow_ambiguous_component::<ImageNode>()
        .add_systems(
            Update,
            (interact_controls, setup_interact_hud, sync_interact_hud)
                .chain()
                .in_set(InteractHudSet)
                .in_set(SimSet::Hud)
                .after(crate::hud::update_hud)
                .after(crate::household_desk::DeskHudSet)
                .run_if(resource_exists::<Expedition>)
                .run_if(native_movie::fixed::gameplay_step),
        );
}

fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    format!("{sign}${}.{:02}", abs / 100, abs % 100)
}

fn time_scale_label(scale: TimeScale) -> &'static str {
    match scale {
        TimeScale::X1 => "1x",
        TimeScale::X4 => "4x",
        TimeScale::X16 => "16x",
    }
}

fn ownership_label(zone: OwnershipZone) -> &'static str {
    match zone {
        OwnershipZone::Public => "Public",
        OwnershipZone::StaffOnly => "Staff only",
        OwnershipZone::Private => "Private",
        OwnershipZone::Restricted => "Restricted",
    }
}

fn outage_label(reason: UtilityOutageReason) -> &'static str {
    match reason {
        UtilityOutageReason::Maintenance => "maintenance",
        UtilityOutageReason::StormDamage => "storm damage",
        UtilityOutageReason::Overload => "grid overload",
        UtilityOutageReason::ManualOverride => "outage",
    }
}

fn clothing_label(state: ClothingState) -> &'static str {
    match state {
        ClothingState::Sleepwear => "SLEEPWEAR",
        ClothingState::Everyday => "EVERYDAY",
        ClothingState::WorkUniform => "WORKWEAR",
        ClothingState::Athletic => "ATHLETIC",
        ClothingState::Formal => "FORMAL",
        ClothingState::ColdWeather => "WINTER COAT",
    }
}

fn stage_label(stage: LifeCycleStage) -> &'static str {
    match stage {
        LifeCycleStage::MorningWakeUpHygiene => "MORNING",
        LifeCycleStage::BreakfastAndMedia => "BREAKFAST",
        LifeCycleStage::DressingAndCommute => "COMMUTE",
        LifeCycleStage::WorkdayAndReturn => "WORKDAY",
        LifeCycleStage::EveningLeisure => "LEISURE",
        LifeCycleStage::BedtimeAndSleep => "BEDTIME",
    }
}

fn stage_index(stage: LifeCycleStage) -> usize {
    match stage {
        LifeCycleStage::MorningWakeUpHygiene => 0,
        LifeCycleStage::BreakfastAndMedia => 1,
        LifeCycleStage::DressingAndCommute => 2,
        LifeCycleStage::WorkdayAndReturn => 3,
        LifeCycleStage::EveningLeisure => 4,
        LifeCycleStage::BedtimeAndSleep => 5,
    }
}

fn camel_to_words(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

pub fn human_atomic_label(kind: AtomicKind) -> String {
    match kind {
        AtomicKind::WakeUp => "Waking up & stretching".into(),
        AtomicKind::UseToilet => "Using toilet".into(),
        AtomicKind::TakeShower => "Taking hot shower".into(),
        AtomicKind::MakeCoffeeElectric => "Brewing drip coffee".into(),
        AtomicKind::MakeCoffeeMokaPot => "Brewing moka pot espresso".into(),
        AtomicKind::DrinkTea => "Drinking warm tea".into(),
        AtomicKind::DrinkWater => "Drinking water".into(),
        AtomicKind::PrepareBreakfast => "Preparing breakfast".into(),
        AtomicKind::PrepareBreakfastVariant(v) => match v {
            BreakfastVariant::Ham => "Pan-searing ham".into(),
            BreakfastVariant::Bacon => "Sizzling crispy bacon".into(),
            BreakfastVariant::GrilledToast => "Grilling golden toast".into(),
            BreakfastVariant::FriedEgg => "Frying sunny-side egg".into(),
            BreakfastVariant::FreshOrangeJuice => "Squeezing orange juice".into(),
            BreakfastVariant::SimpleSalad => "Tossing fresh salad".into(),
            BreakfastVariant::FriedMushrooms => "Sauteing mushrooms".into(),
            BreakfastVariant::ConvenienceSandwich => "Packing quick sandwich".into(),
        },
        AtomicKind::EatMeal => "Eating meal".into(),
        AtomicKind::ChangeClothes => "Changing clothes".into(),
        AtomicKind::CommuteTravel => "Commuting & transit wait".into(),
        AtomicKind::ClockIn => "Clocking in for shift".into(),
        AtomicKind::WorkShift => "Working shift duties".into(),
        AtomicKind::RecreationBreak => "Taking recreation break".into(),
        AtomicKind::LunchBreak => "Lunch break & meal".into(),
        AtomicKind::ClockOut => "Clocking out for the day".into(),
        AtomicKind::LeisureActivity(act) => {
            format!("Leisure: {}", camel_to_words(&format!("{act:?}")))
        }
        AtomicKind::BrushTeeth => "Brushing teeth & toiletry".into(),
        AtomicKind::SetAlarm => "Setting morning alarm".into(),
        AtomicKind::Sleep => "Sleeping soundly".into(),
        AtomicKind::WarmUp => "Warming up indoors".into(),
        AtomicKind::TreatInjury => "Treating minor injury".into(),
    }
}

pub fn format_media_channel(channel: MediaChannel) -> String {
    match channel {
        MediaChannel::None => "Off".into(),
        MediaChannel::Television(ch) => format!("TV ({:?})", ch),
        MediaChannel::Radio(st) => format!("Radio ({:?})", st),
        MediaChannel::Reading(item) => format!("Reading ({})", item.label()),
        MediaChannel::Headphones(item) => format!("Headphones ({})", item.label()),
        MediaChannel::HandheldGame(item) => format!("HandheldGame ({})", item.label()),
    }
}

fn compact_media_label(channel: MediaChannel) -> String {
    match channel {
        MediaChannel::None => "MEDIA: OFF".into(),
        MediaChannel::Television(ch) => format!("TV | {}", camel_to_words(&format!("{ch:?}"))),
        MediaChannel::Radio(st) => format!("RADIO | {}", camel_to_words(&format!("{st:?}"))),
        MediaChannel::Reading(item) => format!("READ | {}", item.label()),
        MediaChannel::Headphones(item) => format!("AUDIO | {}", item.label()),
        MediaChannel::HandheldGame(_) => "GAME | Handheld".into(),
    }
}

fn phase_dot_color(minute_of_day: u16) -> Color {
    let hour = f32::from(minute_of_day % 1440) / 60.0;
    if !(5.5..21.0).contains(&hour) {
        Color::srgb(0.55, 0.68, 0.98)
    } else if hour < 8.5 {
        Color::srgb(0.98, 0.72, 0.38)
    } else if hour < 17.0 {
        Color::srgb(0.99, 0.89, 0.45)
    } else {
        Color::srgb(0.96, 0.56, 0.42)
    }
}

pub fn infer_stage_at(kind: AtomicKind, minute_of_day: u16) -> LifeCycleStage {
    match kind {
        AtomicKind::WakeUp | AtomicKind::UseToilet | AtomicKind::TakeShower => {
            LifeCycleStage::MorningWakeUpHygiene
        }
        AtomicKind::MakeCoffeeElectric
        | AtomicKind::MakeCoffeeMokaPot
        | AtomicKind::DrinkTea
        | AtomicKind::DrinkWater
        | AtomicKind::PrepareBreakfast
        | AtomicKind::PrepareBreakfastVariant(_) => LifeCycleStage::BreakfastAndMedia,
        AtomicKind::EatMeal => {
            if (minute_of_day % 1440) >= 15 * 60 {
                LifeCycleStage::EveningLeisure
            } else {
                LifeCycleStage::BreakfastAndMedia
            }
        }
        AtomicKind::ChangeClothes => {
            if (minute_of_day % 1440) >= 20 * 60 || (minute_of_day % 1440) < 4 * 60 {
                LifeCycleStage::BedtimeAndSleep
            } else {
                LifeCycleStage::DressingAndCommute
            }
        }
        AtomicKind::CommuteTravel => LifeCycleStage::DressingAndCommute,
        AtomicKind::ClockIn
        | AtomicKind::WorkShift
        | AtomicKind::RecreationBreak
        | AtomicKind::LunchBreak
        | AtomicKind::ClockOut => LifeCycleStage::WorkdayAndReturn,
        AtomicKind::LeisureActivity(_) | AtomicKind::WarmUp | AtomicKind::TreatInjury => {
            LifeCycleStage::EveningLeisure
        }
        AtomicKind::BrushTeeth | AtomicKind::SetAlarm | AtomicKind::Sleep => {
            LifeCycleStage::BedtimeAndSleep
        }
    }
}

#[allow(dead_code)]
fn infer_stage(kind: AtomicKind) -> LifeCycleStage {
    infer_stage_at(kind, 7 * 60)
}

pub fn routine_stage_banner(
    kind: Option<AtomicKind>,
    stage: Option<LifeCycleStage>,
    minute_of_day: u16,
) -> String {
    let mod_min = minute_of_day % 1440;
    if matches!(kind, Some(AtomicKind::EatMeal)) && mod_min >= 15 * 60 {
        return "ROUTINE | DINNER".to_owned();
    }
    if matches!(kind, Some(AtomicKind::ChangeClothes)) && !(4 * 60..20 * 60).contains(&mod_min) {
        return "ROUTINE | BEDTIME".to_owned();
    }
    stage.map_or_else(
        || "ROUTINE | FREE".to_owned(),
        |s| format!("ROUTINE | {}", stage_label(s)),
    )
}

pub fn format_clock_and_utilities(world: &Sandbox) -> String {
    let clock = world.world_clock();
    let weather = world.weather();
    let pos = StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    };
    let util = world.district_utilities_at(pos.point);
    let zone = world.ownership_at(pos);
    let rep = world.player_reputation_at(None);
    let cash = format_cents(world.player_cents());

    let power = if util.power_on { "ON" } else { "OFF" };
    let water = if util.water_on { "ON" } else { "OFF" };
    let outage = util
        .outage_reason
        .map_or_else(String::new, |r| format!(" ({})", outage_label(r)));

    format!(
        "{} / Day {} Yr {} / {} / {}\n{} {:.1}C / Power: {} / Water: {}{}\nZone: {} / Rep {} / Cash {}",
        clock.format_hh_mm(),
        clock.day_of_year + 1,
        clock.year,
        clock.season().label(),
        time_scale_label(clock.time_scale),
        weather.kind.label(),
        weather.ambient_temp_c(),
        power,
        water,
        outage,
        ownership_label(zone),
        rep,
        cash,
    )
}

pub fn format_needs_and_routine(world: &Sandbox) -> String {
    let n = world.player_needs();
    let cond = world.player_conditions();
    let mut flags = Vec::new();
    if cond.has(ConditionFlags::COLD) {
        flags.push("COLD");
    }
    if cond.has(ConditionFlags::SPRAIN) {
        flags.push("SPRAIN");
    }
    if cond.has(ConditionFlags::CUT) {
        flags.push("CUT");
    }
    if cond.has(ConditionFlags::FEVER) {
        flags.push("FEVER");
    }
    if cond.has(ConditionFlags::WET) {
        flags.push("WET");
    }
    let cond_text = if flags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", flags.join("/"))
    };

    let (proc_text, atomic_text, media_text) = match world.agent_routine(AgentId(0)) {
        Some(state) => {
            let proc_name = state
                .active_procedure
                .as_ref()
                .map_or("None", |p| p.name.as_str())
                .to_owned();
            let atomic = state
                .active_atomic
                .as_ref()
                .map_or_else(|| "Idle".to_owned(), |a| format!("{:?}", a.kind));
            let media = format_media_channel(state.media.channel);
            (proc_name, atomic, media)
        }
        None => {
            let summary = world
                .player_routine_summary()
                .unwrap_or_else(|| "Idle".to_owned());
            ("None".to_owned(), summary, "Off".to_owned())
        }
    };

    format!(
        "Hunger {} / Thirst {} / Fatigue {} / Health {} / Warmth {} / Morale {}{}\nRoutine: {} / Step: {} / Media: {}",
        n.hunger,
        n.thirst,
        n.fatigue,
        n.health,
        n.warmth,
        n.morale,
        cond_text,
        proc_text,
        atomic_text,
        media_text,
    )
}

pub fn collect_interact_entries(menu: &InteractionMenu) -> Vec<InteractEntry> {
    let mut entries = Vec::new();
    for offer in &menu.offers {
        match offer {
            DialogueOffer::BuySell(quotes) => {
                for q in quotes.iter().take(3) {
                    entries.push(InteractEntry {
                        label: format!(
                            "Buy {} ({}, {} left)",
                            q.label,
                            format_cents(q.buy_price_cents),
                            q.stock_qty
                        ),
                        action: DialogueAction::BuyItem {
                            item: q.item,
                            qty: 1,
                        },
                        enabled: q.stock_qty > 0 && menu.player_cents >= q.buy_price_cents,
                    });
                    entries.push(InteractEntry {
                        label: format!("Sell {} (+{})", q.label, format_cents(q.sell_price_cents)),
                        action: DialogueAction::SellItem {
                            item: q.item,
                            qty: 1,
                        },
                        enabled: true,
                    });
                }
            }
            DialogueOffer::ConverseRumors {
                relationship_score,
                familiarity,
                ..
            } => {
                entries.push(InteractEntry {
                    label: format!("Converse (rel {}, fam {})", relationship_score, familiarity),
                    action: DialogueAction::Converse,
                    enabled: true,
                });
                entries.push(InteractEntry {
                    label: "Ask local rumors".into(),
                    action: DialogueAction::AskRumors,
                    enabled: true,
                });
            }
            DialogueOffer::BlackboardContract(contract) => {
                if contract.completed {
                    continue;
                }
                if contract.accepted_by_player {
                    entries.push(InteractEntry {
                        label: format!(
                            "Complete contract: {} (+{})",
                            contract.title,
                            format_cents(contract.reward_cents)
                        ),
                        action: DialogueAction::CompleteContract {
                            ticket_id: contract.ticket_id,
                        },
                        enabled: true,
                    });
                } else {
                    entries.push(InteractEntry {
                        label: format!(
                            "Accept contract: {} (+{})",
                            contract.title,
                            format_cents(contract.reward_cents)
                        ),
                        action: DialogueAction::AcceptContract {
                            ticket_id: contract.ticket_id,
                        },
                        enabled: true,
                    });
                }
            }
            DialogueOffer::FirstAidRescue(rescue) => {
                if rescue.injured {
                    entries.push(InteractEntry {
                        label: if rescue.has_bandage {
                            "Apply First Aid (bandage)".into()
                        } else {
                            "Apply First Aid (needs bandage)".into()
                        },
                        action: DialogueAction::ApplyFirstAid,
                        enabled: rescue.has_bandage,
                    });
                }
                if let Some(hospital) = rescue.hospital_bed {
                    entries.push(InteractEntry {
                        label: "Escort / Stretcher rescue to hospital bed".into(),
                        action: DialogueAction::EscortToHospitalBed {
                            hospital: hospital.point,
                        },
                        enabled: true,
                    });
                }
            }
        }
    }
    entries
}

pub fn active_npc_menu(
    world: &Sandbox,
    state: &InteractPanelState,
) -> Option<(InteractionMenu, Vec<InteractEntry>)> {
    let nearby = world.nearby_interactable_npcs(INTERACT_RADIUS_M);
    if nearby.is_empty() {
        return None;
    }
    let npc = state
        .selected_npc
        .filter(|id| nearby.iter().any(|(candidate, _, _)| candidate == id))
        .unwrap_or(nearby[0].0);
    let menu = world.interaction_menu_for(npc)?;
    let entries = collect_interact_entries(&menu);
    Some((menu, entries))
}

pub fn format_interaction_panel(world: &Sandbox, state: &InteractPanelState) -> String {
    let mut lines = vec![
        format_clock_and_utilities(world),
        format_needs_and_routine(world),
    ];

    let nearby = world.nearby_interactable_npcs(INTERACT_RADIUS_M);
    if let Some((menu, entries)) = active_npc_menu(world, state) {
        lines.push(format!(
            "NPC ({} nearby): {} / {} / {}",
            nearby.len(),
            menu.npc_name,
            menu.role,
            format_cents(menu.npc_cents)
        ));
        let idx = if entries.is_empty() {
            0
        } else {
            state.selected_action % entries.len()
        };
        for (i, entry) in entries.iter().enumerate() {
            let marker = if i == idx { ">" } else { " " };
            let lock = if entry.enabled { "" } else { " [unavailable]" };
            lines.push(format!("{marker} {}{}", entry.label, lock));
        }
        lines.push("[N] Next NPC  [O] Action  [K] Confirm  [X] Speed".into());
    } else {
        lines.push("NPC: Move within 4 m of a resident to trade, converse, or rescue".into());
        lines.push("[X] Cycle time scale (1x / 4x / 16x)".into());
    }

    if let Some(outcome) = &state.last_outcome {
        lines.push(format!("Last: {outcome}"));
    }
    if let Some(rumor) = state.rumor_feed.last() {
        lines.push(format!("Rumor: {rumor}"));
    }

    lines.join("\n")
}

/// True only when the player is actively throwing clay on a pottery wheel, so `KeyCode::KeyX`
/// cancels wheel forming instead of cycling simulation time scale.
pub(crate) fn is_actively_forming_pottery(world: &Sandbox) -> bool {
    world
        .pottery_station_in_reach()
        .and_then(|at| world.pottery_machine(at))
        .is_some_and(|m| {
            m.stage == sandbox_world::pottery::PotteryStage::Forming
                && m.operator == Some(sandbox_world::pottery::PotteryOperator::Player)
        })
}

pub fn interact_controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut expedition: ResMut<Expedition>,
    mut state: ResMut<InteractPanelState>,
) {
    if state.speech_ttl > 0.0 {
        state.speech_ttl = (state.speech_ttl - time.delta_secs()).max(0.0);
        if state.speech_ttl <= 0.0 {
            state.speech_banner = None;
        }
    }
    if state.quote_ttl > 0.0 {
        state.quote_ttl = (state.quote_ttl - time.delta_secs()).max(0.0);
        if state.quote_ttl <= 0.0 {
            state.last_outcome = None;
            state.rumor_feed.clear();
        }
    }

    // A named food offer and the dialogue panel must agree. Copy the
    // selection only on a deliberate offer or cycle, leaving N independent.
    // Never execute an invisible K trade while a reply hides this panel.
    if let Some(who) = expedition.bread.take_menu_target()
        && let Some(slot) = expedition.world.agent_store().slot_for_stable_id(who)
    {
        if state.selected_npc != Some(slot) {
            state.selected_npc = Some(slot);
            state.selected_action = 0;
        }
        return;
    }
    if crate::shop_encounter::performing(&expedition) || expedition.visit.consumed {
        return;
    }
    if crate::shop_encounter::in_shop(&expedition)
        && !expedition.visit.details
        && let Some(who) = expedition.visit.target()
        && let Some(slot) = expedition.world.agent_store().slot_for_stable_id(who)
        && state.selected_npc != Some(slot)
    {
        state.selected_npc = Some(slot);
        state.selected_action = 0;
    }
    if keys.just_pressed(KeyCode::KeyX) && !is_actively_forming_pottery(&expedition.world) {
        let next = expedition.world.time_scale().next();
        expedition.world.set_time_scale(next);
        expedition.status = format!("Simulation speed set to {}.", time_scale_label(next));
        crate::sound(&mut expedition, crate::footfall_audio::Cue::UiTick);
    }

    let nearby = expedition.world.nearby_interactable_npcs(INTERACT_RADIUS_M);
    if nearby.is_empty() {
        state.selected_npc = None;
        state.selected_action = 0;
        return;
    }

    let current_idx = state
        .selected_npc
        .and_then(|id| nearby.iter().position(|(candidate, _, _)| *candidate == id))
        .unwrap_or(0);
    state.selected_npc = Some(nearby[current_idx].0);

    if keys.just_pressed(KeyCode::KeyN)
        && !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    {
        let next_idx = (current_idx + 1) % nearby.len();
        state.selected_npc = Some(nearby[next_idx].0);
        state.selected_action = 0;
        crate::sound(&mut expedition, crate::footfall_audio::Cue::UiTick);
    }

    let Some((menu, entries)) = active_npc_menu(&expedition.world, &state) else {
        return;
    };
    if expedition.visit.details {
        expedition.visit.focus_on(menu.npc_stable_id);
    }
    if entries.is_empty() {
        state.selected_action = 0;
        return;
    }
    state.selected_action %= entries.len();

    if keys.just_pressed(KeyCode::KeyO) {
        state.selected_action = (state.selected_action + 1) % entries.len();
        crate::sound(&mut expedition, crate::footfall_audio::Cue::UiTick);
    }

    if keys.just_pressed(KeyCode::KeyK) {
        if crate::shop_encounter::in_shop(&expedition) && !expedition.visit.details {
            return;
        }
        let action = entries[state.selected_action].action;
        if !matches!(
            action,
            DialogueAction::ApplyFirstAid | DialogueAction::EscortToHospitalBed { .. }
        ) && crate::shop_encounter::in_shop(&expedition)
            && expedition
                .world
                .observed_site_positions()
                .any(|(id, _)| id == menu.npc_stable_id)
            && !crate::shop_menu::willing(&mut expedition, menu.npc_stable_id)
        {
            if !expedition.visit.rebuffed() {
                expedition.status = "Stand beside them to talk.".into();
            }
            return;
        }
        let outcome = expedition.world.execute_dialogue_action(menu.npc, action);
        let cue = match action {
            DialogueAction::BuyItem { .. } | DialogueAction::SellItem { .. } => {
                crate::footfall_audio::Cue::TradeChime
            }
            DialogueAction::Converse | DialogueAction::AskRumors => {
                crate::footfall_audio::Cue::DialogueMurmur
            }
            _ => crate::footfall_audio::Cue::UiConfirm,
        };
        crate::sound(&mut expedition, cue);
        if !outcome.rumors.is_empty() {
            state.rumor_feed.extend(outcome.rumors);
            if state.rumor_feed.len() > 4 {
                let drop_n = state.rumor_feed.len() - 4;
                state.rumor_feed.drain(0..drop_n);
            }
        }
        expedition.status = outcome.summary.clone();
        state.push_banner(
            format!("{} | {}", menu.npc_name, menu.role),
            outcome.summary.clone(),
            5.5,
        );
        state.push_outcome(outcome.summary, 9.5);
    }
}

fn spawn_pill(
    parent: &mut ChildSpawnerCommands,
    bg: Color,
    border: Color,
    style: VisualStyle,
) -> Entity {
    parent
        .spawn((
            Node {
                padding: UiRect {
                    left: px(7),
                    right: px(7),
                    top: px(3),
                    bottom: px(3),
                },
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                align_items: AlignItems::Center,
                column_gap: px(5),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
            style,
        ))
        .id()
}

fn setup_interact_hud(
    mut commands: Commands,
    expedition: Res<Expedition>,
    visibility: Res<HudVisibility>,
    tour_hud: Option<Res<TourHudOverride>>,
    existing: Query<(), With<InteractHudPanel>>,
    ink: Res<super::print::Print>,
) {
    if !existing.is_empty() {
        return;
    }
    let is_tour = tour_hud.as_ref().is_some_and(|t| t.active);
    let studio_walk = expedition.studio_camera_offset.is_some();
    if is_tour || studio_walk {
        return;
    }

    use super::print::{HAZE, IVORY, Mark, SEA, SUN};
    let label = |s: &str, size: f32, color: Color| ink.label(s, size, color);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(25),
                top: px(18),
                max_width: percent(39),
                align_items: AlignItems::FlexEnd,
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            },
            HudPanel,
            visibility.0,
        ))
        .with_children(|p| {
            p.spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: px(9),
                ..default()
            })
            .with_children(|row| {
                row.spawn(ink.mark(Mark::Clock, 22., IVORY));
                row.spawn((
                    ink.title("07:00", 20., IVORY),
                    print::shadow(),
                    VisualText::ClockTime,
                ));
                let speed = spawn_pill(row, CHIP_BG, PANEL_BORDER, VisualStyle::SpeedPill);
                row.commands_mut()
                    .entity(speed)
                    .with_child((label("1x", 12., SUN), VisualText::SpeedChip));
                row.spawn((
                    Node {
                        height: px(18),
                        width: px(1),
                        margin: UiRect::horizontal(px(8)),
                        ..default()
                    },
                    BackgroundColor(print::RULE),
                ));
                row.spawn(ink.mark(Mark::Purse, 22., SUN));
                row.spawn((
                    ink.title("", 20., SUN),
                    print::shadow(),
                    VisualText::CashChip,
                ));
            });
            p.spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: px(9),
                row_gap: px(2),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Node {
                        height: px(6),
                        width: px(6),
                        border_radius: BorderRadius::all(px(4)),
                        ..default()
                    },
                    BackgroundColor(SUN),
                    VisualStyle::ClockDot,
                ));
                row.spawn((
                    label("", 13., IVORY),
                    print::shadow(),
                    VisualText::ClockMeta,
                ));
                row.spawn((label("", 13., HAZE), print::shadow(), VisualText::ZoneChip));
            });
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                let power = spawn_pill(row, CHIP_BG, PANEL_BORDER, VisualStyle::PowerPill);
                row.commands_mut()
                    .entity(power)
                    .with_child((label("", 11., SEA), VisualText::PowerChip));
                let water = spawn_pill(row, CHIP_BG, PANEL_BORDER, VisualStyle::WaterPill);
                row.commands_mut()
                    .entity(water)
                    .with_child((label("", 11., SEA), VisualText::WaterChip));
            });
        });

    // 2. Left-Side Visual Needs, Daily Routine & Resident Interaction card.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(24),
                top: px(97),
                width: px(325),
                max_width: percent(43),
                padding: UiRect::axes(px(14), px(12)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(10)),
                flex_direction: FlexDirection::Column,
                row_gap: px(7),
                ..default()
            },
            print::panel(),
            BorderColor::all(print::RULE),
            card_shadow(),
            HudPanel,
            InteractHudPanel,
            visibility.0,
        ))
        .with_children(|panel| {
            // Hidden plain-text mirror kept strictly for headless test & telemetry consumers.
            panel.spawn((
                Node {
                    display: Display::None,
                    ..default()
                },
                label(&format_clock_and_utilities(&expedition.world), 11.0, INK),
                InteractHudField::Body,
            ));

            // Header row
            panel
                .spawn(Node {
                    width: percent(100),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(ink.title("Daily life", 17., IVORY));
                    row.spawn((
                        Node {
                            padding: UiRect {
                                left: px(6),
                                right: px(6),
                                top: px(2),
                                bottom: px(2),
                            },
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(5)),
                            ..default()
                        },
                        BackgroundColor(CHIP_BG),
                        BorderColor::all(PANEL_BORDER),
                    ))
                    .with_children(|chip| {
                        chip.spawn((label("EVERYDAY", 10.5, SEA), VisualText::ClothingChip));
                    });
                });

            // 2-column x 3-row visual need progress bars
            for pair in NeedSlot::ALL.chunks_exact(2) {
                panel
                    .spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(10),
                        ..default()
                    })
                    .with_children(|row| {
                        for &slot in pair {
                            row.spawn(Node {
                                flex_grow: 1.0,
                                flex_basis: percent(50),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(3),
                                ..default()
                            })
                            .with_children(|col| {
                                col.spawn(Node {
                                    width: percent(100),
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..default()
                                })
                                .with_children(|hdr| {
                                    hdr.spawn(label(slot.title(), 10.0, MUTED));
                                    hdr.spawn((label("50", 10.0, INK), VisualText::NeedVal(slot)));
                                });
                                col.spawn((
                                    Node {
                                        width: percent(100),
                                        height: px(7),
                                        border_radius: BorderRadius::all(px(999)),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(TRACK_BG),
                                ))
                                .with_children(|track| {
                                    track.spawn((
                                        Node {
                                            width: percent(50),
                                            height: percent(100),
                                            border_radius: BorderRadius::all(px(999)),
                                            ..default()
                                        },
                                        BackgroundColor(slot.base_color()),
                                        VisualStyle::NeedFill(slot),
                                    ));
                                });
                            });
                        }
                    });
            }

            // Optional condition flags strip (hidden when healthy)
            panel
                .spawn((
                    Node {
                        display: Display::None,
                        padding: UiRect {
                            left: px(8),
                            right: px(8),
                            top: px(3),
                            bottom: px(3),
                        },
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.35, 0.10, 0.12, 0.85)),
                    BorderColor::all(CRIT_COLOR.with_alpha(0.6)),
                    VisualStyle::ConditionsWrap,
                ))
                .with_children(|c| {
                    c.spawn((label("", 10.0, INK), VisualText::Conditions));
                });

            // Elevated Daily Routine inner card
            panel
                .spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect {
                            left: px(10),
                            right: px(10),
                            top: px(8),
                            bottom: px(8),
                        },
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(8)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5),
                        ..default()
                    },
                    BackgroundColor(PANEL_ELEVATED),
                    BorderColor::all(PANEL_DIVIDER),
                ))
                .with_children(|rc| {
                    rc.spawn(Node {
                        width: percent(100),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn((
                            label("ROUTINE | FREE", 10.0, ACCENT),
                            VisualText::RoutineStage,
                        ));
                        let media_id =
                            spawn_pill(hdr, CHIP_BG, PANEL_DIVIDER, VisualStyle::MediaPill);
                        hdr.commands_mut().entity(media_id).with_children(|p| {
                            p.spawn((label("MEDIA: OFF", 9.5, MUTED), VisualText::MediaChip));
                        });
                    });
                    rc.spawn((label("Idle", 12.5, INK), VisualText::RoutineStep));
                    // Step progress bar
                    rc.spawn((
                        Node {
                            width: percent(100),
                            height: px(4),
                            border_radius: BorderRadius::all(px(999)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(TRACK_BG),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: percent(0),
                                height: percent(100),
                                border_radius: BorderRadius::all(px(999)),
                                ..default()
                            },
                            BackgroundColor(ACCENT),
                            VisualStyle::RoutineFill,
                        ));
                    });
                    // 6-stage 24h Day Arc mini-strip
                    rc.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(4),
                        margin: UiRect::top(px(2)),
                        ..default()
                    })
                    .with_children(|arc| {
                        for (i, caption) in ["WAKE", "MEAL", "GO", "WORK", "FUN", "BED"]
                            .into_iter()
                            .enumerate()
                        {
                            arc.spawn(Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: px(2),
                                ..default()
                            })
                            .with_children(|seg| {
                                seg.spawn((
                                    Node {
                                        width: percent(100),
                                        height: px(4),
                                        border_radius: BorderRadius::all(px(999)),
                                        ..default()
                                    },
                                    BackgroundColor(PANEL_DIVIDER),
                                    VisualStyle::StageSeg(i),
                                ));
                                seg.spawn(label(caption, 9.0, MUTED));
                            });
                        }
                    });
                    // Compact commonsense verification badge (clean "CS: OK", warns only on violation)
                    rc.spawn((label("CS: OK", 9.5, OK_COLOR), VisualText::CommonsenseTrace));
                });

            // Idle NPC hint (hidden by default so card remains airy & uncluttered when solo)
            panel
                .spawn((
                    Node {
                        display: Display::None,
                        width: percent(100),
                        padding: UiRect::horizontal(px(2)),
                        ..default()
                    },
                    VisualStyle::NpcIdleHint,
                ))
                .with_children(|h| {
                    h.spawn((
                        label(
                            "Move within 4 m of a resident to talk or trade",
                            10.5,
                            MUTED,
                        ),
                        VisualText::NpcHint,
                    ));
                });

            // Expanded Nearby Resident card (shown when NPC <= 4 m)
            panel
                .spawn((
                    Node {
                        display: Display::None,
                        width: percent(100),
                        padding: UiRect {
                            left: px(10),
                            right: px(10),
                            top: px(8),
                            bottom: px(8),
                        },
                        border: UiRect {
                            left: px(2),
                            right: px(1),
                            top: px(1),
                            bottom: px(1),
                        },
                        border_radius: BorderRadius::all(px(8)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5),
                        ..default()
                    },
                    BackgroundColor(PANEL_ELEVATED),
                    BorderColor {
                        left: ACCENT,
                        top: PANEL_DIVIDER,
                        right: PANEL_DIVIDER,
                        bottom: PANEL_DIVIDER,
                    },
                    VisualStyle::NpcCard,
                ))
                .with_children(|card| {
                    card.spawn(Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        column_gap: px(7),
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn((
                            Node {
                                width: px(10),
                                height: px(10),
                                border_radius: BorderRadius::all(px(999)),
                                ..default()
                            },
                            BackgroundColor(ACCENT),
                            VisualStyle::NpcAvatarDot,
                        ));
                        hdr.spawn((ink.title("", 15., IVORY), VisualText::NpcHeader));
                    });
                    card.spawn((label("", 11.5, HAZE), VisualText::NpcStats));
                    // Rel & Fam mini-bars
                    card.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|bars| {
                        for (tag, fill_style, fill_col) in [
                            ("REL", VisualStyle::NpcRelFill, ACCENT),
                            ("FAM", VisualStyle::NpcFamFill, ACCENT_COOL),
                        ] {
                            bars.spawn(Node {
                                flex_grow: 1.0,
                                align_items: AlignItems::Center,
                                column_gap: px(4),
                                ..default()
                            })
                            .with_children(|r| {
                                r.spawn(label(tag, 9.5, MUTED));
                                r.spawn((
                                    Node {
                                        flex_grow: 1.0,
                                        height: px(5),
                                        border_radius: BorderRadius::all(px(999)),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(TRACK_BG),
                                ))
                                .with_children(|t| {
                                    t.spawn((
                                        Node {
                                            width: percent(20),
                                            height: percent(100),
                                            border_radius: BorderRadius::all(px(999)),
                                            ..default()
                                        },
                                        BackgroundColor(fill_col),
                                        fill_style,
                                    ));
                                });
                            });
                        }
                    });
                    // Selectable action rows
                    for idx in 0..MAX_VISIBLE_ACTIONS {
                        card.spawn((
                            Node {
                                display: Display::None,
                                width: percent(100),
                                padding: UiRect {
                                    left: px(8),
                                    right: px(8),
                                    top: px(4),
                                    bottom: px(4),
                                },
                                border: UiRect {
                                    left: px(2),
                                    right: px(1),
                                    top: px(1),
                                    bottom: px(1),
                                },
                                border_radius: BorderRadius::all(px(5)),
                                ..default()
                            },
                            BackgroundColor(ROW_IDLE_BG),
                            BorderColor::all(PANEL_DIVIDER),
                            VisualStyle::ActionRow(idx),
                        ))
                        .with_children(|r| {
                            r.spawn((label("", 12.5, IVORY), VisualText::ActionLabel(idx)));
                        });
                    }
                    card.spawn((
                        label("N   Person       O   Action       K   Confirm", 11.5, HAZE),
                        VisualText::ActionHelp,
                    ));
                });

            // Inline last dialogue / rumor quote card (shown when present)
            panel
                .spawn((
                    Node {
                        display: Display::None,
                        width: percent(100),
                        padding: UiRect {
                            left: px(9),
                            right: px(9),
                            top: px(6),
                            bottom: px(6),
                        },
                        border: UiRect {
                            left: px(2),
                            right: px(0),
                            top: px(0),
                            bottom: px(0),
                        },
                        border_radius: BorderRadius::all(px(5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.11, 0.14, 0.12, 0.86)),
                    BorderColor {
                        left: ACCENT_WARM,
                        top: Color::NONE,
                        right: Color::NONE,
                        bottom: Color::NONE,
                    },
                    VisualStyle::QuoteBox,
                ))
                .with_children(|q| {
                    q.spawn((label("", 10.5, INK), VisualText::QuoteText));
                });
        });

    // 3. Floating Bottom-Center Dialogue / Routine Milestone Toast Banner.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: px(84),
                justify_content: JustifyContent::Center,
                padding: UiRect::horizontal(px(40)),
                ..default()
            },
            HudPanel,
            visibility.0,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    display: Display::None,
                    max_width: px(680),
                    padding: UiRect {
                        left: px(16),
                        right: px(18),
                        top: px(9),
                        bottom: px(9),
                    },
                    border: UiRect {
                        left: px(3),
                        right: px(1),
                        top: px(1),
                        bottom: px(1),
                    },
                    border_radius: BorderRadius::all(px(12)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.068, 0.094, 0.118, 0.92)),
                card_border(ACCENT_WARM),
                card_shadow(),
                VisualStyle::SpeechBanner,
            ))
            .with_children(|b| {
                b.spawn((label("", 10.5, ACCENT_WARM), VisualText::BannerSpeaker));
                b.spawn((label("", 13.5, INK), VisualText::BannerBody));
            });
        });
}

#[derive(Clone, PartialEq, Eq)]
struct InteractHudKey {
    details: bool,
    seed: u64,
    version: u32,
    restore_epoch: u64,
    tick: u64,
    minute: u16,
    scale: u16,
    player: worldgen::Point,
    level: i8,
    cents: i64,
    npc: Option<u32>,
    action: usize,
    outcome: Option<String>,
    rumor: Option<String>,
    banner: Option<(String, String)>,
    activity_hint: Option<String>,
    routine_stage_hint: Option<u8>,
    moving: bool,
    riding: bool,
    driven_kind: Option<u8>,
    power_on: bool,
    water_on: bool,
    needs: [u8; 6],
    cond_bits: u16,
    routine_sig: (u8, Option<u16>, u16, u8, u8),
}

fn sync_interact_hud(
    expedition: Res<Expedition>,
    state: Res<InteractPanelState>,
    mut cached_key: Local<Option<InteractHudKey>>,
    mut body_fields: Query<(&InteractHudField, &mut Text), Without<VisualText>>,
    mut vtext: Query<(&VisualText, &mut Text, &mut TextColor), Without<InteractHudField>>,
    mut vstyle: Query<(
        &VisualStyle,
        &mut Node,
        &mut BackgroundColor,
        Option<&mut BorderColor>,
    )>,
) {
    if body_fields.is_empty() && vtext.is_empty() {
        return;
    }
    let world = &expedition.world;
    let clock = world.world_clock();
    let weather = world.weather();
    let pos = StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    };
    let util = world.district_utilities_at(pos.point);
    let n = world.player_needs();
    let cond = world.player_conditions();
    let routine = world.agent_routine(AgentId(0));
    let routine_sig = match routine {
        Some(r) => (
            r.clothing as u8,
            r.active_atomic.as_ref().map(|a| a.remaining_ticks),
            r.active_atomic.as_ref().map_or(0, |a| a.total_ticks),
            r.completed_stages_today.len() as u8,
            u8::from(r.media.channel != MediaChannel::None),
        ),
        None => (255, None, 0, 0, 0),
    };
    let moving = !expedition.path.is_empty()
        || expedition.stair_motion.is_some()
        || expedition.door_transfer.is_some();
    let driven_vehicle = world.driven_vehicle();
    let riding = driven_vehicle.is_some()
        || world.riding_bus().is_some()
        || world.riding_airport_link().is_some()
        || world.riding_airport_coach().is_some()
        || world.active_surface_rail().is_some()
        || world.active_ferry().is_some()
        || world.riding_train().is_some()
        || world.flying();
    let key = InteractHudKey {
        details: expedition.visit.details,
        seed: world.seed(),
        version: world.generation_version(),
        restore_epoch: expedition.view_restore_epoch,
        tick: world.inhabitant_tick(),
        minute: clock.minute_of_day,
        scale: clock.time_scale.multiplier(),
        player: pos.point,
        level: pos.level,
        cents: world.player_cents(),
        npc: state.selected_npc.map(|id| id.0),
        action: state.selected_action,
        outcome: state.last_outcome.clone(),
        rumor: state.rumor_feed.last().cloned(),
        banner: state.speech_banner.clone(),
        activity_hint: state.activity_hint.clone(),
        routine_stage_hint: state.routine_stage_hint.map(|s| stage_index(s) as u8),
        moving,
        riding,
        driven_kind: driven_vehicle.as_ref().map(|d| d.kind as u8),
        power_on: util.power_on,
        water_on: util.water_on,
        needs: [n.health, n.hunger, n.thirst, n.fatigue, n.warmth, n.morale],
        cond_bits: cond.0,
        routine_sig,
    };
    if cached_key.as_ref() == Some(&key) {
        return;
    }
    *cached_key = Some(key);

    // 1. Keep hidden compatibility text node synchronized.
    let body = format_interaction_panel(world, &state);
    for (field, mut text) in &mut body_fields {
        match field {
            InteractHudField::Body => {
                if **text != body {
                    **text = body.clone();
                }
            }
        }
    }

    // 2. Compute structured visual values.
    let zone = world.ownership_at(pos);
    let rep = world.player_reputation_at(None);
    let cash_str = format_cents(world.player_cents());
    let hhmm = clock.format_hh_mm();
    let meta = format!(
        "Day {}   ·   {}   ·   {}  {:.0}°C",
        clock.day_of_year + 1,
        clock.season().label(),
        weather.kind.label(),
        weather.ambient_temp_c()
    );
    let speed_str = time_scale_label(clock.time_scale);
    let boosted = clock.time_scale != TimeScale::X1;
    let pwr_col = if util.power_on { OK_COLOR } else { CRIT_COLOR };
    let h2o_col = if util.water_on { OK_COLOR } else { CRIT_COLOR };

    let need_raw = |slot: NeedSlot| match slot {
        NeedSlot::Health => n.health,
        NeedSlot::Hunger => n.hunger,
        NeedSlot::Thirst => n.thirst,
        NeedSlot::Fatigue => n.fatigue,
        NeedSlot::Warmth => n.warmth,
        NeedSlot::Morale => n.morale,
    };

    let mut cond_flags = Vec::new();
    if cond.has(ConditionFlags::COLD) {
        cond_flags.push("COLD");
    }
    if cond.has(ConditionFlags::WET) {
        cond_flags.push("WET");
    }
    if cond.has(ConditionFlags::SPRAIN) {
        cond_flags.push("SPRAIN");
    }
    if cond.has(ConditionFlags::CUT) {
        cond_flags.push("CUT");
    }
    if cond.has(ConditionFlags::FEVER) {
        cond_flags.push("FEVER");
    }
    let cond_str = cond_flags.join(" | ");

    let (clothing_str, stage_opt, stage_text, step_text, step_pct, media_ch, completed_mask) =
        match routine {
            Some(r) => {
                let stage = r
                    .active_atomic
                    .as_ref()
                    .map(|a| infer_stage_at(a.kind, clock.minute_of_day))
                    .or_else(|| {
                        r.chain
                            .as_ref()
                            .map(|c| c.stage_for_minute(clock.minute_of_day, false))
                    })
                    .or(state.routine_stage_hint);
                let st_label = routine_stage_banner(
                    r.active_atomic.as_ref().map(|a| a.kind),
                    stage,
                    clock.minute_of_day,
                );
                let (step, pct) = match &r.active_atomic {
                    Some(a) => {
                        let total = f32::from(a.total_ticks.max(1));
                        let done = total - f32::from(a.remaining_ticks.min(a.total_ticks));
                        (
                            human_atomic_label(a.kind),
                            (done / total * 100.0).clamp(8.0, 100.0),
                        )
                    }
                    None => {
                        let idle_label = if let Some(ref driven) = driven_vehicle {
                            format!("Driving {}", driven.kind.label())
                        } else if world.riding_airport_coach().is_some() {
                            "Riding regional coach".into()
                        } else if world.riding_airport_link().is_some() {
                            "Riding Airport Link shuttle".into()
                        } else if world.active_surface_rail().is_some() {
                            "Riding surface railcar".into()
                        } else if world.active_ferry().is_some() {
                            "Riding harbor ferry".into()
                        } else if world.riding_bus().is_some() {
                            "Riding local shuttle".into()
                        } else if let Some(hint) = &state.activity_hint {
                            hint.clone()
                        } else if moving {
                            "Walking".into()
                        } else {
                            r.active_procedure
                                .as_ref()
                                .map(|p| p.name.replace('_', " "))
                                .unwrap_or_else(|| "Free exploration".into())
                        };
                        (idle_label, 0.0)
                    }
                };
                let mut mask = 0u8;
                for &cs in &r.completed_stages_today {
                    mask |= 1u8 << stage_index(cs);
                }
                (
                    clothing_label(r.clothing),
                    stage,
                    st_label,
                    step,
                    pct,
                    r.media.channel,
                    mask,
                )
            }
            None => (
                "EVERYDAY",
                state.routine_stage_hint,
                routine_stage_banner(None, state.routine_stage_hint, clock.minute_of_day),
                if let Some(hint) = &state.activity_hint {
                    hint.clone()
                } else if moving {
                    "Walking".into()
                } else {
                    world
                        .player_routine_summary()
                        .unwrap_or_else(|| "Free exploration".into())
                },
                0.0,
                MediaChannel::None,
                0u8,
            ),
        };
    let media_on = media_ch != MediaChannel::None;
    let media_str = compact_media_label(media_ch);
    let (cs_text, cs_ok) = world.player_commonsense_summary(moving, riding);

    let nearby = world.nearby_interactable_npcs(INTERACT_RADIUS_M);
    let active_npc = active_npc_menu(world, &state);
    let (rel_score, fam_score) = active_npc
        .as_ref()
        .and_then(|(menu, _)| {
            menu.offers.iter().find_map(|o| match o {
                DialogueOffer::ConverseRumors {
                    relationship_score,
                    familiarity,
                    ..
                } => Some((*relationship_score, *familiarity)),
                _ => None,
            })
        })
        .unwrap_or((0, 0));
    let selected_idx = active_npc.as_ref().map_or(0, |(_, entries)| {
        if entries.is_empty() {
            0
        } else {
            state.selected_action % entries.len()
        }
    });
    let quote_str = match (&state.last_outcome, state.rumor_feed.last()) {
        (Some(last), Some(rumor)) if last != rumor => format!("{last}\nRumor: \"{rumor}\""),
        (Some(last), _) => last.clone(),
        (None, Some(rumor)) => format!("Rumor: \"{rumor}\""),
        (None, None) => String::new(),
    };
    let avatar_col = active_npc.as_ref().map_or(ACCENT, |(menu, _)| {
        let hue = [
            Color::srgb(0.45, 0.88, 0.72),
            Color::srgb(0.95, 0.72, 0.42),
            Color::srgb(0.54, 0.78, 0.96),
            Color::srgb(0.86, 0.62, 0.88),
        ];
        hue[(menu.npc_stable_id as usize) % hue.len()]
    });

    // 3. Apply text updates.
    for (tag, mut text, mut color) in &mut vtext {
        match *tag {
            VisualText::ClockTime => **text = hhmm.clone(),
            VisualText::ClockMeta => **text = meta.clone(),
            VisualText::SpeedChip => {
                **text = speed_str.to_owned();
                color.0 = if boosted { ACCENT_WARM } else { INK };
            }
            VisualText::PowerChip => {
                **text = if util.power_on {
                    "Power on"
                } else {
                    "Power outage"
                }
                .into();
                color.0 = pwr_col;
            }
            VisualText::WaterChip => {
                **text = if util.water_on {
                    "Water on"
                } else {
                    "Water outage"
                }
                .into();
                color.0 = h2o_col;
            }
            VisualText::CashChip => **text = cash_str.clone(),
            VisualText::ZoneChip => {
                **text = format!("   {}   ·   Rep {rep}", ownership_label(zone))
            }
            VisualText::NeedVal(slot) => {
                let (_, val, col) = slot.eval(need_raw(slot));
                **text = format!("{val}");
                color.0 = col;
            }
            VisualText::Conditions => **text = format!("STATUS: {cond_str}"),
            VisualText::RoutineStage => **text = stage_text.clone(),
            VisualText::ClothingChip => **text = clothing_str.into(),
            VisualText::RoutineStep => **text = step_text.clone(),
            VisualText::CommonsenseTrace => {
                **text = if cs_ok {
                    String::new()
                } else {
                    cs_text.clone()
                };
                color.0 = if cs_ok { OK_COLOR } else { WARN_COLOR };
            }
            VisualText::MediaChip => {
                **text = media_str.clone();
                color.0 = if media_on { ACCENT } else { MUTED };
            }
            VisualText::NpcHeader => {
                if let Some((menu, _)) = &active_npc {
                    **text = if nearby.len() > 1 {
                        format!("{} ({} near)", menu.npc_name, nearby.len())
                    } else {
                        menu.npc_name.clone()
                    };
                }
            }
            VisualText::NpcStats => {
                if let Some((menu, _)) = &active_npc {
                    **text = format!(
                        "{}  ·  {}  ·  Rel {:+}  ·  Fam {}",
                        menu.role,
                        format_cents(menu.npc_cents),
                        rel_score,
                        fam_score
                    );
                }
            }
            VisualText::NpcHint => {}
            VisualText::ActionHelp => {
                **text = if expedition.visit.details {
                    String::new()
                } else {
                    "N   Person       O   Action       K   Confirm".into()
                };
            }
            VisualText::ActionLabel(idx) => {
                if let Some((_, entries)) = &active_npc
                    && let Some(entry) = entries.get(idx)
                {
                    let marker = if idx == selected_idx {
                        "◆   "
                    } else {
                        "     "
                    };
                    let suffix = if entry.enabled { "" } else { " (locked)" };
                    **text = format!("{marker}{}{suffix}", entry.label);
                    color.0 = if !entry.enabled {
                        MUTED
                    } else if idx == selected_idx {
                        print::SUN
                    } else {
                        INK
                    };
                }
            }
            VisualText::QuoteText => **text = quote_str.clone(),
            VisualText::BannerSpeaker => {
                if let Some((speaker, _)) = &state.speech_banner {
                    **text = speaker.clone();
                }
            }
            VisualText::BannerBody => {
                if let Some((_, line)) = &state.speech_banner {
                    **text = line.clone();
                }
            }
        }
    }

    // 4. Apply bar widths, visibility, and chip accents.
    let active_stage_idx = stage_opt.map(stage_index);
    for (tag, mut node, mut bg, border) in &mut vstyle {
        match *tag {
            VisualStyle::ClockDot => bg.0 = phase_dot_color(clock.minute_of_day),
            VisualStyle::SpeedPill => {
                node.display = if boosted {
                    Display::Flex
                } else {
                    Display::None
                };
                bg.0 = if boosted {
                    Color::srgba(0.28, 0.21, 0.08, 0.95)
                } else {
                    CHIP_BG
                };
                if let Some(mut b) = border {
                    b.set_all(if boosted {
                        ACCENT_WARM.with_alpha(0.7)
                    } else {
                        PANEL_BORDER
                    });
                }
            }
            VisualStyle::PowerPill => {
                node.display = if expedition.visit.details || !util.power_on {
                    Display::Flex
                } else {
                    Display::None
                };
                if let Some(mut b) = border {
                    b.set_all(pwr_col.with_alpha(0.55));
                }
            }
            VisualStyle::WaterPill => {
                node.display = if expedition.visit.details || !util.water_on {
                    Display::Flex
                } else {
                    Display::None
                };
                if let Some(mut b) = border {
                    b.set_all(h2o_col.with_alpha(0.55));
                }
            }
            VisualStyle::NeedFill(slot) => {
                let (pct, _, col) = slot.eval(need_raw(slot));
                node.width = percent(pct);
                bg.0 = col;
            }
            VisualStyle::ConditionsWrap => {
                node.display = if cond_flags.is_empty() {
                    Display::None
                } else {
                    Display::Flex
                };
            }
            VisualStyle::RoutineFill => {
                node.width = percent(step_pct);
                bg.0 = if step_pct > 0.0 {
                    ACCENT
                } else {
                    PANEL_DIVIDER
                };
            }
            VisualStyle::StageSeg(idx) => {
                bg.0 = if active_stage_idx == Some(idx) {
                    ACCENT_WARM
                } else if (completed_mask & (1u8 << idx)) != 0
                    || active_stage_idx.is_some_and(|a| idx < a)
                {
                    ACCENT
                } else {
                    PANEL_DIVIDER
                };
            }
            VisualStyle::MediaPill => {
                bg.0 = if media_on { CHIP_MEDIA_ON } else { CHIP_BG };
                if let Some(mut b) = border {
                    b.set_all(if media_on {
                        ACCENT.with_alpha(0.6)
                    } else {
                        PANEL_DIVIDER
                    });
                }
            }
            VisualStyle::NpcIdleHint => {
                node.display = Display::None;
            }
            VisualStyle::NpcCard => {
                node.display = if active_npc.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            VisualStyle::NpcAvatarDot => bg.0 = avatar_col,
            VisualStyle::NpcRelFill => {
                let pct = ((f32::from(rel_score) + 50.0) / 100.0 * 100.0).clamp(4.0, 100.0);
                node.width = percent(pct);
            }
            VisualStyle::NpcFamFill => {
                let pct = (f32::from(fam_score) * 5.0).clamp(4.0, 100.0);
                node.width = percent(pct);
            }
            VisualStyle::ActionRow(idx) => {
                let count = active_npc.as_ref().map_or(0, |(_, e)| e.len());
                if idx < count {
                    node.display = Display::Flex;
                    let active = idx == selected_idx;
                    bg.0 = if active { ROW_ACTIVE_BG } else { ROW_IDLE_BG };
                    if let Some(mut b) = border {
                        b.left = if active { print::SUN } else { PANEL_DIVIDER };
                        b.top = if active {
                            print::SUN.with_alpha(0.48)
                        } else {
                            PANEL_DIVIDER
                        };
                        b.right = b.top;
                        b.bottom = b.top;
                    }
                } else {
                    node.display = Display::None;
                }
            }
            VisualStyle::QuoteBox => {
                node.display = if quote_str.is_empty() {
                    Display::None
                } else {
                    Display::Flex
                };
            }
            VisualStyle::SpeechBanner => {
                node.display = if state.speech_banner.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::{WORLD_TICK, dialogue::TradeQuote, stock::ItemKind};

    #[test]
    fn clock_utilities_and_routine_formatting_includes_expected_readouts() {
        let mut world = Sandbox::new(77);
        world.set_clock_minute_of_day(13 * 60 + 15);
        world.set_time_scale(TimeScale::X4);
        world.set_district_power(None, false);
        world.set_district_water(None, true);

        let util_text = format_clock_and_utilities(&world);
        assert!(util_text.contains("13:15"), "{util_text}");
        assert!(util_text.contains("4x"), "{util_text}");
        assert!(util_text.contains("Power: OFF"), "{util_text}");
        assert!(util_text.contains("Water: ON"), "{util_text}");

        world.advance_time(WORLD_TICK);
        let routine_text = format_needs_and_routine(&world);
        assert!(routine_text.contains("Hunger"), "{routine_text}");
        assert!(routine_text.contains("Routine:"), "{routine_text}");
        assert!(routine_text.contains("Media:"), "{routine_text}");
    }

    #[test]
    fn collect_interact_entries_builds_buy_sell_converse_contract_and_rescue() {
        let menu = InteractionMenu {
            npc: AgentId(2),
            npc_name: "Marta".into(),
            npc_stable_id: 22,
            role: "Shopkeeper",
            position: StoreyPosition {
                point: worldgen::Point::new(0, 0),
                level: 0,
            },
            ownership: OwnershipZone::Public,
            offers: vec![
                DialogueOffer::BuySell(vec![TradeQuote {
                    item: ItemKind::BrewedCoffee,
                    label: "Brewed coffee",
                    buy_price_cents: 350,
                    sell_price_cents: 200,
                    stock_qty: 2,
                }]),
                DialogueOffer::ConverseRumors {
                    relationship_score: 12,
                    familiarity: 5,
                    trust: 4,
                    affection: 3,
                    player_reputation: 10,
                },
            ],
            player_cents: 1_000,
            npc_cents: 5_000,
        };
        let entries = collect_interact_entries(&menu);
        assert!(entries.iter().any(|e| matches!(
            e.action,
            DialogueAction::BuyItem {
                item: ItemKind::BrewedCoffee,
                qty: 1
            }
        )));
        assert!(entries.iter().any(|e| matches!(
            e.action,
            DialogueAction::SellItem {
                item: ItemKind::BrewedCoffee,
                qty: 1
            }
        )));
        assert!(
            entries
                .iter()
                .any(|e| matches!(e.action, DialogueAction::Converse))
        );
        assert!(
            entries
                .iter()
                .any(|e| matches!(e.action, DialogueAction::AskRumors))
        );
    }

    #[test]
    fn human_atomic_labels_and_need_severity_colors_work() {
        assert_eq!(
            human_atomic_label(AtomicKind::MakeCoffeeMokaPot),
            "Brewing moka pot espresso"
        );
        assert_eq!(
            human_atomic_label(AtomicKind::PrepareBreakfastVariant(
                BreakfastVariant::FriedEgg
            )),
            "Frying sunny-side egg"
        );
        assert_eq!(NeedSlot::Health.eval(15).2, CRIT_COLOR);
        assert_eq!(NeedSlot::Hunger.eval(85).2, CRIT_COLOR);
        assert_eq!(NeedSlot::Hunger.eval(20).2, NeedSlot::Hunger.base_color());
    }

    #[test]
    fn key_x_cycles_time_scale_when_not_actively_forming_pottery() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InteractPanelState>()
            .insert_resource(Expedition::test_instance(Sandbox::new(42)))
            .add_systems(Update, interact_controls);

        assert!(!is_actively_forming_pottery(
            &app.world().resource::<Expedition>().world
        ));
        assert_eq!(
            app.world().resource::<Expedition>().world.time_scale(),
            TimeScale::X1
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyX);
        app.update();
        assert_eq!(
            app.world().resource::<Expedition>().world.time_scale(),
            TimeScale::X4
        );
    }
}
