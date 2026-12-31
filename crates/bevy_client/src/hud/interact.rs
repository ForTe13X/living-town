//! P5.7 Structured player <-> NPC interaction HUD (`Buy/Sell`, `Converse/Rumors`,
//! `Accept Blackboard Contract`, `First Aid / Stretcher Rescue`) and live visual readout of
//! `WorldClock`, `NeedsPacked` progress meters, 6-stage `RoutineProcedure` arc, `MediaChannel`,
//! utility (`Power`/`Water`) badges, and floating dialogue/activity banners.
#![warn(clippy::unwrap_used)]

use super::print;
use bevy::prelude::*;
use sandbox_world::{
    PlayerUsableFixture, Sandbox,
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
    ACCENT, ACCENT_COOL, ACCENT_WARM, Expedition, INK, MUTED, PANEL_BORDER, PANEL_DIVIDER, SimSet,
    hud::{
        EDITORIAL_GLASS_BG, EDITORIAL_GLASS_ELEVATED, EDITORIAL_HAIRLINE,
        EDITORIAL_HAIRLINE_SUBTLE, HudHeaderRoot, HudPanel, HudRightAnchorRoot, HudVisibility,
        TourHudOverride, card_border, editorial_card_shadow, editorial_glass_panel,
    },
    native_movie,
};

pub(crate) const INTERACT_RADIUS_M: i32 = sandbox_world::dialogue::TRADE_RADIUS_M;
const MAX_VISIBLE_ACTIONS: usize = 6;
pub const HIGH_STRESS_BADGE_THRESHOLD: u8 = 68;

const OK_COLOR: Color = Color::srgb(0.32, 0.87, 0.62);
const WARN_COLOR: Color = Color::srgb(0.96, 0.72, 0.28);
const CRIT_COLOR: Color = Color::srgb(0.95, 0.36, 0.36);
const COOL_BADGE_COLOR: Color = Color::srgb(0.42, 0.78, 0.96);
const TRACK_BG: Color = Color::srgba(0.03, 0.045, 0.056, 0.72);
const ROW_IDLE_BG: Color = Color::srgba(0.058, 0.076, 0.092, 0.54);
const ROW_ACTIVE_BG: Color = Color::srgba(0.18, 0.24, 0.22, 0.82);
const CHIP_BG: Color = Color::srgba(0.075, 0.096, 0.114, 0.68);
const CHIP_MEDIA_ON: Color = Color::srgba(0.10, 0.24, 0.27, 0.78);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConditionBadgeSlot {
    Wet,
    Cold,
    Fever,
    Cut,
    Sprain,
    Stress,
}

impl ConditionBadgeSlot {
    const ALL: [Self; 6] = [
        Self::Wet,
        Self::Cold,
        Self::Fever,
        Self::Cut,
        Self::Sprain,
        Self::Stress,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Wet => "WET",
            Self::Cold => "COLD",
            Self::Fever => "FEVER",
            Self::Cut => "CUT",
            Self::Sprain => "SPRAIN",
            Self::Stress => "STRESS",
        }
    }

    const fn is_active(self, cond: ConditionFlags, stress: u8) -> bool {
        match self {
            Self::Wet => cond.has(ConditionFlags::WET),
            Self::Cold => cond.has(ConditionFlags::COLD),
            Self::Fever => cond.has(ConditionFlags::FEVER),
            Self::Cut => cond.has(ConditionFlags::CUT),
            Self::Sprain => cond.has(ConditionFlags::SPRAIN),
            Self::Stress => stress >= HIGH_STRESS_BADGE_THRESHOLD,
        }
    }

    const fn palette(self, stress: u8) -> (Color, Color, Color) {
        match self {
            Self::Wet => (
                Color::srgba(0.09, 0.21, 0.31, 0.94),
                COOL_BADGE_COLOR,
                COOL_BADGE_COLOR,
            ),
            Self::Cold => (
                Color::srgba(0.10, 0.24, 0.34, 0.94),
                Color::srgb(0.62, 0.88, 0.99),
                Color::srgb(0.76, 0.94, 1.0),
            ),
            Self::Fever | Self::Cut => (
                Color::srgba(0.36, 0.10, 0.12, 0.94),
                CRIT_COLOR,
                Color::srgb(1.0, 0.84, 0.84),
            ),
            Self::Sprain => (
                Color::srgba(0.34, 0.22, 0.08, 0.94),
                WARN_COLOR,
                Color::srgb(1.0, 0.90, 0.72),
            ),
            Self::Stress if stress >= 85 => (
                Color::srgba(0.36, 0.10, 0.12, 0.94),
                CRIT_COLOR,
                Color::srgb(1.0, 0.84, 0.84),
            ),
            Self::Stress => (
                Color::srgba(0.34, 0.21, 0.08, 0.94),
                WARN_COLOR,
                Color::srgb(1.0, 0.90, 0.72),
            ),
        }
    }
}

/// Active compact condition & high-stress pill labels (`WET`, `COLD`, `FEVER`, `CUT`, `SPRAIN`,
/// and `STRESS` when `stress >= HIGH_STRESS_BADGE_THRESHOLD`).
pub fn active_condition_badge_labels(cond: ConditionFlags, stress: u8) -> Vec<&'static str> {
    ConditionBadgeSlot::ALL
        .into_iter()
        .filter(|slot| slot.is_active(cond, stress))
        .map(ConditionBadgeSlot::label)
        .collect()
}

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
    Bladder,
    Hygiene,
    Fatigue,
    Fun,
    Social,
}

impl NeedSlot {
    const ALL: [Self; 8] = [
        Self::Health,
        Self::Hunger,
        Self::Thirst,
        Self::Bladder,
        Self::Hygiene,
        Self::Fatigue,
        Self::Fun,
        Self::Social,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Health => "HP",
            Self::Hunger => "HUNGER",
            Self::Thirst => "THIRST",
            Self::Bladder => "BLADDER",
            Self::Hygiene => "HYGIENE",
            Self::Fatigue => "FATIGUE",
            Self::Fun => "FUN",
            Self::Social => "SOCIAL",
        }
    }

    const fn base_color(self) -> Color {
        match self {
            Self::Health => Color::srgb(0.33, 0.88, 0.62),
            Self::Hunger => Color::srgb(0.95, 0.73, 0.32),
            Self::Thirst => Color::srgb(0.38, 0.78, 0.96),
            Self::Bladder => Color::srgb(0.46, 0.84, 0.82),
            Self::Hygiene => Color::srgb(0.36, 0.88, 0.78),
            Self::Fatigue => Color::srgb(0.70, 0.56, 0.96),
            Self::Fun => Color::srgb(0.97, 0.68, 0.38),
            Self::Social => Color::srgb(0.94, 0.58, 0.76),
        }
    }

    /// Returns `(bar_percent 0..=100, numeric_value, color)` where pressure-like needs
    /// (`Hunger`, `Thirst`, `Bladder`, `Fatigue`) shift amber/crimson when high, while
    /// vitality/satisfaction meters (`Health`, `Hygiene`, `Fun`, `Social`) shift amber/crimson
    /// when low.
    fn eval(self, raw: u8) -> (f32, u8, Color) {
        let clamped = raw.min(100);
        let color = match self {
            Self::Health | Self::Hygiene | Self::Fun | Self::Social => {
                if clamped <= 25 {
                    CRIT_COLOR
                } else if clamped <= 45 {
                    WARN_COLOR
                } else {
                    self.base_color()
                }
            }
            Self::Bladder => {
                // Aligned with CharacterDrivesPacked::BLADDER_{CRITICAL=85, HIGH=65}_THRESHOLD.
                if clamped >= 85 {
                    CRIT_COLOR
                } else if clamped >= 65 {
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
    WarmthMoraleLine,
    ConditionBadgeText(ConditionBadgeSlot),
    RoutineStage,
    ClothingChip,
    RoutineStep,
    CommonsenseTrace,
    MediaChip,
    FixturePrompt,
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
    ConditionPill(ConditionBadgeSlot),
    RoutineFill,
    StageSeg(usize),
    MediaPill,
    FixturePromptWrap,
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

fn mood_label(morale: u8) -> &'static str {
    if morale >= 75 {
        "Upbeat"
    } else if morale >= 50 {
        "Steady"
    } else if morale >= 30 {
        "Low"
    } else {
        "Stressed"
    }
}

/// Format contextual `[E]` prompt for a player-usable world fixture (e.g. `"E Use Restroom"`,
/// `"E Take Shower"`, `"E Wash Up"`, `"E Order Meal ($12.00)"`, `"E Enjoy Venue"`,
/// `"E Clock In Shift"`, `"E Buy Goods"`).
pub fn format_player_fixture_prompt(fixture: PlayerUsableFixture) -> String {
    if fixture.kind == sandbox_world::PlayerFixtureActionKind::ShopShelf {
        if fixture.cost_cents > 0 {
            return format!(
                "E Buy {} ({})   / Browse",
                fixture.label,
                format_cents(fixture.cost_cents)
            );
        }
        if fixture.label == "Sold out" {
            return fixture.label.to_owned();
        }
    }
    if fixture.cost_cents > 0 {
        format!("E {} ({})", fixture.label, format_cents(fixture.cost_cents))
    } else {
        format!("E {}", fixture.label)
    }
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
        AtomicKind::Kitchen(task) => {
            use sandbox_world::routines::MealTask;
            let verb = match task {
                MealTask::Brew => "Brewing",
                MealTask::Collect(_) => "Taking",
                MealTask::Eat(_) => "Eating",
                MealTask::Toast => "Toasting",
                MealTask::Cook(_) => "Cooking",
            };
            format!("{verb} {}", task.ingredient().label().to_lowercase())
        }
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
        AtomicKind::BrushTeeth => "Brushing teeth".into(),
        AtomicKind::WashHands => "Washing hands".into(),
        AtomicKind::WashGarment => "Hand-washing clothes".into(),
        AtomicKind::SetAlarm => "Setting morning alarm".into(),
        AtomicKind::Sleep => "Sleeping soundly".into(),
        AtomicKind::WatchShow => "Watching the show".into(),
        AtomicKind::SitQuietly => "Taking a seat".into(),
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
        AtomicKind::WakeUp
        | AtomicKind::UseToilet
        | AtomicKind::WashHands
        | AtomicKind::TakeShower => LifeCycleStage::MorningWakeUpHygiene,
        AtomicKind::MakeCoffeeElectric
        | AtomicKind::MakeCoffeeMokaPot
        | AtomicKind::DrinkTea
        | AtomicKind::DrinkWater
        | AtomicKind::PrepareBreakfast
        | AtomicKind::Kitchen(_)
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
        AtomicKind::WatchShow
        | AtomicKind::SitQuietly
        | AtomicKind::LeisureActivity(_)
        | AtomicKind::WarmUp
        | AtomicKind::WashGarment
        | AtomicKind::TreatInjury => LifeCycleStage::EveningLeisure,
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

fn format_npc_weather_gear(has_winter_coat: bool, has_rain_gear: bool) -> &'static str {
    match (has_winter_coat, has_rain_gear) {
        (true, true) => "Coat+Rain",
        (true, false) => "Coat",
        (false, true) => "Rain",
        (false, false) => "Light",
    }
}

fn format_npc_live_inspector_line(
    snap: &sandbox_world::InspectedAgentLiveSnapshot,
    rel_score: i16,
) -> String {
    let occupation = if snap.occupation_label.is_empty() {
        snap.role_label.as_str()
    } else {
        snap.occupation_label.as_str()
    };
    let job_tag = if snap.sector_label.is_empty() {
        occupation.to_owned()
    } else {
        format!("{occupation} ({})", snap.sector_label)
    };
    let wage_tag = if snap.wage_cents_per_hour > 0 {
        format!("  ·  {}/h", format_cents(snap.wage_cents_per_hour))
    } else {
        String::new()
    };
    let badges = active_condition_badge_labels(snap.conditions, snap.stress);
    let cond_tag = if badges.is_empty() {
        String::new()
    } else {
        format!("  ·  [{}]", badges.join("/"))
    };
    let wear_pct = (snap.apparel_wear_01.clamp(0.0, 1.0) * 100.0).round() as u8;
    let gear = format_npc_weather_gear(snap.has_winter_coat, snap.has_rain_gear);
    format!(
        "{job_tag}{wage_tag}  ·  {}  ·  {} ({})  ·  Mood {}  ·  Stress {}  ·  Wear {wear_pct}% ({gear}){cond_tag}  ·  Rel {:+}",
        format_cents(snap.wallet_cents),
        snap.current_desire_label,
        snap.current_atomic_label,
        mood_label(snap.needs.morale),
        snap.stress,
        rel_score,
    )
}

pub fn format_needs_and_routine(world: &Sandbox) -> String {
    let protagonist_id = world.active_protagonist_id();
    let n = world.player_needs();
    let d = world.agent_store().drives_of(protagonist_id);
    let cond = world.player_conditions();
    let flags = active_condition_badge_labels(cond, n.stress);
    let cond_text = if flags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", flags.join("/"))
    };

    let (proc_text, atomic_text, media_text) = match world.agent_routine(protagonist_id) {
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
        "HP {} / Hunger {} / Thirst {} / Bladder {} / Hygiene {} / Fatigue {} / Fun {} / Social {} / Warmth {} / Morale {}{}\nRoutine: {} / Step: {} / Media: {}",
        n.health,
        n.hunger,
        n.thirst,
        d.bladder,
        n.hygiene,
        n.fatigue,
        d.fun,
        d.social,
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
            DialogueOffer::CounterOrder(order) => entries.push(InteractEntry {
                label: format!(
                    "Order {} at the counter ({})",
                    order.item.label(),
                    format_cents(order.price_cents)
                ),
                action: DialogueAction::Order(*order),
                enabled: menu.player_cents >= order.price_cents,
            }),
            DialogueOffer::BuySell(quotes) => {
                for q in quotes {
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

fn fixture_hint(world: &Sandbox, fixture: PlayerUsableFixture) -> String {
    if let Some(session) = world.agent_fixture_use(world.active_protagonist_id())
        && matches!(session.activity, AtomicKind::Kitchen(_))
    {
        return format!(
            "{}  ·  {} min  ·  Move to stop",
            human_atomic_label(session.activity),
            session.remaining_ticks
        );
    }
    use sandbox_world::PlayerFixtureActionKind as Action;
    if matches!(
        fixture.kind,
        Action::Fridge
            | Action::DiningChair
            | Action::Stove
            | Action::CoffeeMachine
            | Action::Toaster
    ) {
        return match world.player_meal_task(fixture) {
            None => fixture.label.to_owned(),
            Some(_) if matches!(fixture.kind, Action::Fridge | Action::DiningChair) => {
                format!("E {}  ·  {}", fixture.kind.prompt_label(), fixture.label)
            }
            Some(_) => format_player_fixture_prompt(fixture),
        };
    }
    if let Some(job) = world.agent_work_session(world.active_protagonist_id()) {
        let task = job
            .role
            .production_line()
            .map_or("Shift", |line| line.product.label());
        return format!(
            "{task}  ·  {} min  ·  {}  ·  Move to stop",
            job.remaining_ticks,
            format_cents(job.wage_cents)
        );
    }
    if matches!(
        fixture.kind,
        sandbox_world::PlayerFixtureActionKind::Workstation
            | sandbox_world::PlayerFixtureActionKind::CleanRestroom
            | sandbox_world::PlayerFixtureActionKind::RepairUtility
    ) {
        return world.shift_wage_offer(fixture).map_or_else(
            || fixture.label.to_owned(),
            |pay| format!("E {}  ·  Earn {}", fixture.label, format_cents(pay)),
        );
    }
    format_player_fixture_prompt(fixture)
}

pub fn format_interaction_panel(world: &Sandbox, state: &InteractPanelState) -> String {
    let mut lines = vec![
        format_clock_and_utilities(world),
        format_needs_and_routine(world),
    ];

    if let Some(fixture) = world.player_usable_fixture_at(world.player()) {
        lines.push(format!("Fixture: {}", fixture_hint(world, fixture)));
    }

    let nearby = world.nearby_interactable_npcs(INTERACT_RADIUS_M);
    if let Some((menu, entries)) = active_npc_menu(world, state) {
        if let Some(snap) = world.inspected_agent_live_snapshot(menu.npc) {
            let occupation = if snap.occupation_label.is_empty() {
                snap.role_label.as_str()
            } else {
                snap.occupation_label.as_str()
            };
            let sector_str = if snap.sector_label.is_empty() {
                String::new()
            } else {
                format!(" [{}]", snap.sector_label)
            };
            let wage_str = if snap.wage_cents_per_hour > 0 {
                format!(" {}/h", format_cents(snap.wage_cents_per_hour))
            } else {
                String::new()
            };
            let badges = active_condition_badge_labels(snap.conditions, snap.stress);
            let cond_str = if badges.is_empty() {
                String::new()
            } else {
                format!(" [{}]", badges.join("/"))
            };
            let wear_pct = (snap.apparel_wear_01.clamp(0.0, 1.0) * 100.0).round() as u8;
            let gear = format_npc_weather_gear(snap.has_winter_coat, snap.has_rain_gear);
            lines.push(format!(
                "NPC ({} nearby): {} / {occupation}{sector_str}{wage_str} / {} / Desire: {} ({}) / Mood: {} ({}) / Stress {} / Wear {wear_pct}% ({gear}){cond_str}",
                nearby.len(),
                menu.npc_name,
                format_cents(snap.wallet_cents),
                snap.current_desire_label,
                snap.current_atomic_label,
                mood_label(snap.needs.morale),
                snap.needs.morale,
                snap.stress,
            ));
        } else {
            lines.push(format!(
                "NPC ({} nearby): {} / {} / {}",
                nearby.len(),
                menu.npc_name,
                menu.role,
                format_cents(menu.npc_cents)
            ));
        }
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
            DialogueAction::Order(_)
            | DialogueAction::BuyItem { .. }
            | DialogueAction::SellItem { .. } => crate::footfall_audio::Cue::TradeChime,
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
        let speaker = expedition
            .world
            .inspected_agent_live_snapshot(menu.npc)
            .map_or_else(
                || format!("{} | {}", menu.npc_name, menu.role),
                |snap| {
                    format!(
                        "{} | {} | {} ({})",
                        menu.npc_name,
                        snap.role_label,
                        snap.current_desire_label,
                        mood_label(snap.needs.morale),
                    )
                },
            );
        state.push_banner(speaker, outcome.summary.clone(), 5.5);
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
    if visibility.0 == Visibility::Hidden || !existing.is_empty() {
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
                right: px(18),
                top: px(10),
                max_width: percent(36),
                align_items: AlignItems::FlexEnd,
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                ..default()
            },
            HudPanel,
            HudRightAnchorRoot,
            visibility.0,
        ))
        .with_children(|p| {
            p.spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: px(7),
                ..default()
            })
            .with_children(|row| {
                row.spawn(ink.mark(Mark::Clock, 16., IVORY));
                row.spawn((
                    ink.title("07:00", 15.5, IVORY),
                    print::shadow(),
                    VisualText::ClockTime,
                ));
                let speed = spawn_pill(row, CHIP_BG, EDITORIAL_HAIRLINE, VisualStyle::SpeedPill);
                row.commands_mut()
                    .entity(speed)
                    .with_child((label("1x", 10.5, SUN), VisualText::SpeedChip));
                row.spawn((
                    Node {
                        height: px(13),
                        width: px(1),
                        margin: UiRect::horizontal(px(5)),
                        ..default()
                    },
                    BackgroundColor(EDITORIAL_HAIRLINE),
                ));
                row.spawn(ink.mark(Mark::Purse, 16., SUN));
                row.spawn((
                    ink.title("", 15.5, SUN),
                    print::shadow(),
                    VisualText::CashChip,
                ));
            });
            p.spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: px(6),
                row_gap: px(1),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Node {
                        height: px(5),
                        width: px(5),
                        border_radius: BorderRadius::all(px(4)),
                        ..default()
                    },
                    BackgroundColor(SUN),
                    VisualStyle::ClockDot,
                ));
                row.spawn((
                    label("", 10.8, IVORY),
                    print::shadow(),
                    VisualText::ClockMeta,
                ));
                row.spawn((label("", 10.5, HAZE), print::shadow(), VisualText::ZoneChip));
            });
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                let power = spawn_pill(row, CHIP_BG, EDITORIAL_HAIRLINE, VisualStyle::PowerPill);
                row.commands_mut()
                    .entity(power)
                    .with_child((label("", 9.8, SEA), VisualText::PowerChip));
                let water = spawn_pill(row, CHIP_BG, EDITORIAL_HAIRLINE, VisualStyle::WaterPill);
                row.commands_mut()
                    .entity(water)
                    .with_child((label("", 9.8, SEA), VisualText::WaterChip));
            });
        });

    // 2. Compact Translucent Editorial Dark-Glass Daily Life & Resident Interaction card
    //    (`236 px` wide, `1 px` hairline border, `< 4%` viewport area at `1440×900`).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(72),
                width: px(236),
                max_width: percent(28),
                padding: UiRect::axes(px(10), px(8)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            editorial_glass_panel(),
            BorderColor::all(EDITORIAL_HAIRLINE),
            editorial_card_shadow(),
            HudPanel,
            HudHeaderRoot,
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
                    row.spawn(ink.title("Daily life", 13., IVORY));
                    row.spawn((
                        Node {
                            padding: UiRect {
                                left: px(5),
                                right: px(5),
                                top: px(1),
                                bottom: px(1),
                            },
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        BackgroundColor(CHIP_BG),
                        BorderColor::all(EDITORIAL_HAIRLINE),
                    ))
                    .with_children(|chip| {
                        chip.spawn((label("EVERYDAY", 8.8, SEA), VisualText::ClothingChip));
                    });
                });

            // 2-column x 4-row compact visual need progress bars (8 live bars)
            for pair in NeedSlot::ALL.chunks_exact(2) {
                panel
                    .spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|row| {
                        for &slot in pair {
                            row.spawn(Node {
                                flex_grow: 1.0,
                                flex_basis: percent(50),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(1),
                                ..default()
                            })
                            .with_children(|col| {
                                col.spawn(Node {
                                    width: percent(100),
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..default()
                                })
                                .with_children(|hdr| {
                                    hdr.spawn(label(slot.title(), 8.5, MUTED));
                                    hdr.spawn((label("50", 8.5, INK), VisualText::NeedVal(slot)));
                                });
                                col.spawn((
                                    Node {
                                        width: percent(100),
                                        height: px(3.5),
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

            // Compact WARMTH / MORALE line completing the 10-need daily life readout
            panel.spawn((
                label("WARMTH 50  ·  MORALE 75", 8.6, MUTED),
                VisualText::WarmthMoraleLine,
            ));

            // Compact condition & high-stress pill badges (hidden when healthy & calm)
            panel
                .spawn((
                    Node {
                        display: Display::None,
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(4),
                        row_gap: px(3),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    VisualStyle::ConditionsWrap,
                ))
                .with_children(|row| {
                    for slot in ConditionBadgeSlot::ALL {
                        let (bg, border, text_col) = slot.palette(HIGH_STRESS_BADGE_THRESHOLD);
                        row.spawn((
                            Node {
                                display: Display::None,
                                padding: UiRect {
                                    left: px(5),
                                    right: px(5),
                                    top: px(1),
                                    bottom: px(1),
                                },
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::all(px(4)),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(bg),
                            BorderColor::all(border.with_alpha(0.70)),
                            VisualStyle::ConditionPill(slot),
                        ))
                        .with_children(|pill| {
                            pill.spawn((
                                label(slot.label(), 8.5, text_col),
                                VisualText::ConditionBadgeText(slot),
                            ));
                        });
                    }
                });

            // Elevated Daily Routine inner glass card
            panel
                .spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect {
                            left: px(7),
                            right: px(7),
                            top: px(5),
                            bottom: px(5),
                        },
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(5)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(3),
                        ..default()
                    },
                    BackgroundColor(EDITORIAL_GLASS_ELEVATED),
                    BorderColor::all(EDITORIAL_HAIRLINE_SUBTLE),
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
                            label("ROUTINE | FREE", 8.8, ACCENT),
                            VisualText::RoutineStage,
                        ));
                        let media_id = spawn_pill(
                            hdr,
                            CHIP_BG,
                            EDITORIAL_HAIRLINE_SUBTLE,
                            VisualStyle::MediaPill,
                        );
                        hdr.commands_mut().entity(media_id).with_children(|p| {
                            p.spawn((label("MEDIA: OFF", 8.5, MUTED), VisualText::MediaChip));
                        });
                    });
                    rc.spawn((label("Idle", 10.5, INK), VisualText::RoutineStep));
                    // Step progress bar
                    rc.spawn((
                        Node {
                            width: percent(100),
                            height: px(2.5),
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
                        column_gap: px(3),
                        margin: UiRect::top(px(1)),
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
                                row_gap: px(1),
                                ..default()
                            })
                            .with_children(|seg| {
                                seg.spawn((
                                    Node {
                                        width: percent(100),
                                        height: px(2.5),
                                        border_radius: BorderRadius::all(px(999)),
                                        ..default()
                                    },
                                    BackgroundColor(PANEL_DIVIDER),
                                    VisualStyle::StageSeg(i),
                                ));
                                seg.spawn(label(caption, 7.8, MUTED));
                            });
                        }
                    });
                    // Compact commonsense verification badge (clean "CS: OK", warns only on violation)
                    rc.spawn((label("CS: OK", 8.5, OK_COLOR), VisualText::CommonsenseTrace));
                });

            // Contextual [E] player-usable world fixture prompt pill (shown only when in reach)
            panel
                .spawn((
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
                    BackgroundColor(Color::srgba(0.08, 0.16, 0.15, 0.78)),
                    BorderColor {
                        left: print::SUN,
                        top: EDITORIAL_HAIRLINE_SUBTLE,
                        right: EDITORIAL_HAIRLINE_SUBTLE,
                        bottom: EDITORIAL_HAIRLINE_SUBTLE,
                    },
                    VisualStyle::FixturePromptWrap,
                ))
                .with_children(|fp| {
                    fp.spawn((label("", 10.5, print::SUN), VisualText::FixturePrompt));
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
                        label("Move within 4 m of a resident to talk or trade", 9.5, MUTED),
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
                            left: px(8),
                            right: px(8),
                            top: px(6),
                            bottom: px(6),
                        },
                        border: UiRect {
                            left: px(2),
                            right: px(1),
                            top: px(1),
                            bottom: px(1),
                        },
                        border_radius: BorderRadius::all(px(6)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4),
                        ..default()
                    },
                    BackgroundColor(EDITORIAL_GLASS_ELEVATED),
                    BorderColor {
                        left: ACCENT,
                        top: EDITORIAL_HAIRLINE_SUBTLE,
                        right: EDITORIAL_HAIRLINE_SUBTLE,
                        bottom: EDITORIAL_HAIRLINE_SUBTLE,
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
                bottom: px(60),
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
                    max_width: px(560),
                    padding: UiRect {
                        left: px(13),
                        right: px(15),
                        top: px(7),
                        bottom: px(7),
                    },
                    border: UiRect {
                        left: px(2),
                        right: px(1),
                        top: px(1),
                        bottom: px(1),
                    },
                    border_radius: BorderRadius::all(px(8)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    ..default()
                },
                BackgroundColor(EDITORIAL_GLASS_BG.with_alpha(0.78)),
                card_border(ACCENT_WARM),
                editorial_card_shadow(),
                VisualStyle::SpeechBanner,
            ))
            .with_children(|b| {
                b.spawn((label("", 9.8, ACCENT_WARM), VisualText::BannerSpeaker));
                b.spawn((label("", 12.2, INK), VisualText::BannerBody));
            });
        });
}

#[derive(Clone, PartialEq, Eq)]
struct InteractHudKey {
    details: bool,
    seed: u64,
    version: u32,
    restore_epoch: u64,
    protagonist_id: u32,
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
    needs: [u8; 8],
    drives: [u8; 5],
    cond_bits: u16,
    fixture_prompt: Option<(u8, &'static str, i64)>,
    bedding: Option<&'static str>,
    npc_live_sig: Option<(u8, u8, u8, u8, u16, i64)>,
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
    let protagonist_id = world.active_protagonist_id();
    let util = world.district_utilities_at(pos.point);
    let n = world.player_needs();
    let d = world.agent_store().drives_of(protagonist_id);
    let cond = world.player_conditions();
    let usable_fixture = world.player_usable_fixture_at(pos.point);
    let bedding = if world.agent_bedroll(protagonist_id).is_some() {
        Some("J  Fold bedroll and stand up")
    } else {
        world.player_bedroll_offer().map(|_| "J  Lay out bedroll")
    };
    let npc_live_sig = state.selected_npc.and_then(|id| {
        if !world.agent_store().is_alive(id) {
            return None;
        }
        let nn = world.agent_needs(id);
        let nd = world.agent_store().drives_of(id);
        let nc = world.agent_conditions(id);
        let na = world.agent_store().current_atomic_of(id);
        let w = world
            .agent_store()
            .get_warm(id)
            .map_or(0, |warm| world.agent_wallet_cents(warm.stable_id));
        Some((nd.desire_tag, na, nn.morale, nn.stress, nc.0, w))
    });
    let routine = world.agent_routine(protagonist_id);
    let wrapped = world
        .agent_shower_phase(protagonist_id)
        .is_some_and(|p| p.wearing_wrap());
    let routine_sig = match routine {
        Some(r) => (
            if wrapped {
                u8::MAX - 1
            } else {
                r.clothing as u8
            },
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
        protagonist_id: protagonist_id.0,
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
        needs: [
            n.health, n.hunger, n.thirst, n.hygiene, n.fatigue, n.warmth, n.morale, n.stress,
        ],
        drives: [d.bladder, d.fun, d.social, d.comfort, d.desire_tag],
        cond_bits: cond.0,
        fixture_prompt: usable_fixture.map(|f| (f.kind as u8, f.label, f.cost_cents)),
        bedding,
        npc_live_sig,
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
        NeedSlot::Bladder => d.bladder,
        NeedSlot::Hygiene => n.hygiene,
        NeedSlot::Fatigue => n.fatigue,
        NeedSlot::Fun => d.fun,
        NeedSlot::Social => d.social,
    };
    let warmth_morale_str = format!(
        "WARMTH {}  ·  MORALE {}  ·  STRESS {}",
        n.warmth, n.morale, n.stress
    );
    let warmth_morale_col = if n.warmth <= 20 || n.morale <= 25 || n.stress >= 85 {
        CRIT_COLOR
    } else if n.warmth <= 35 || n.morale <= 45 || n.stress >= HIGH_STRESS_BADGE_THRESHOLD {
        WARN_COLOR
    } else {
        MUTED
    };
    let fixture_prompt_str = match (bedding, usable_fixture) {
        (Some(hint), Some(f)) if world.agent_bedroll(protagonist_id).is_none() => {
            Some(format!("{}  ·  {hint}", fixture_hint(world, f)))
        }
        (Some(hint), _) => Some(hint.to_owned()),
        (None, existing) => existing.map(|f| fixture_hint(world, f)),
    };

    let any_condition_badge = ConditionBadgeSlot::ALL
        .into_iter()
        .any(|slot| slot.is_active(cond, n.stress));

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
                    Some(a) => (
                        human_atomic_label(a.kind),
                        a.timing(world).fraction() * 100.,
                    ),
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
                    if wrapped {
                        "BATH WRAP"
                    } else {
                        clothing_label(r.clothing)
                    },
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
    let active_npc_live = active_npc
        .as_ref()
        .and_then(|(menu, _)| world.inspected_agent_live_snapshot(menu.npc));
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
    let action_window_start = active_npc.as_ref().map_or(0, |(_, entries)| {
        if entries.len() <= MAX_VISIBLE_ACTIONS || selected_idx < MAX_VISIBLE_ACTIONS {
            0
        } else {
            (selected_idx + 1 - MAX_VISIBLE_ACTIONS).min(entries.len() - MAX_VISIBLE_ACTIONS)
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
            VisualText::WarmthMoraleLine => {
                **text = warmth_morale_str.clone();
                color.0 = warmth_morale_col;
            }
            VisualText::ConditionBadgeText(slot) => {
                let (_, _, text_col) = slot.palette(n.stress);
                **text = if slot == ConditionBadgeSlot::Stress
                    && n.stress >= HIGH_STRESS_BADGE_THRESHOLD
                {
                    format!("STRESS {}", n.stress)
                } else {
                    slot.label().into()
                };
                color.0 = text_col;
            }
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
            VisualText::FixturePrompt => {
                if let Some(prompt) = &fixture_prompt_str {
                    **text = prompt.clone();
                } else {
                    text.0.clear();
                }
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
                    if let Some(snap) = &active_npc_live {
                        **text = format_npc_live_inspector_line(snap, rel_score);
                    } else {
                        **text = format!(
                            "{}  ·  {}  ·  Rel {:+}  ·  Fam {}",
                            menu.role,
                            format_cents(menu.npc_cents),
                            rel_score,
                            fam_score
                        );
                    }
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
            VisualText::ActionLabel(slot_idx) => {
                let abs_idx = action_window_start + slot_idx;
                if let Some((_, entries)) = &active_npc
                    && let Some(entry) = entries.get(abs_idx)
                {
                    let marker = if abs_idx == selected_idx {
                        "◆   "
                    } else {
                        "     "
                    };
                    let suffix = if entry.enabled { "" } else { " (locked)" };
                    **text = format!("{marker}{}{suffix}", entry.label);
                    color.0 = if !entry.enabled {
                        MUTED
                    } else if abs_idx == selected_idx {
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
                node.display = if any_condition_badge {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            VisualStyle::ConditionPill(slot) => {
                let active = slot.is_active(cond, n.stress);
                node.display = if active { Display::Flex } else { Display::None };
                let (pill_bg, pill_border, _) = slot.palette(n.stress);
                bg.0 = pill_bg;
                if let Some(mut b) = border {
                    b.set_all(pill_border.with_alpha(0.70));
                }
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
            VisualStyle::FixturePromptWrap => {
                node.display = if fixture_prompt_str.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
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
            VisualStyle::ActionRow(slot_idx) => {
                let abs_idx = action_window_start + slot_idx;
                let count = active_npc.as_ref().map_or(0, |(_, e)| e.len());
                if abs_idx < count {
                    node.display = Display::Flex;
                    let active = abs_idx == selected_idx;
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

    #[test]
    fn eight_bar_player_needs_hud_covers_bladder_hygiene_fun_social_and_all_quotes() {
        use sandbox_world::PlayerFixtureActionKind;
        assert_eq!(NeedSlot::ALL.len(), 8);
        assert_eq!(NeedSlot::Bladder.eval(90).2, CRIT_COLOR);
        assert_eq!(NeedSlot::Bladder.eval(70).2, WARN_COLOR);
        assert_eq!(NeedSlot::Bladder.eval(20).2, NeedSlot::Bladder.base_color());
        assert_eq!(NeedSlot::Hygiene.eval(20).2, CRIT_COLOR);
        assert_eq!(NeedSlot::Fun.eval(15).2, CRIT_COLOR);
        assert_eq!(NeedSlot::Social.eval(35).2, WARN_COLOR);

        // Live 10-need text readout includes bladder, hygiene, fun, social, warmth, and morale.
        let world = Sandbox::new(88);
        let readout = format_needs_and_routine(&world);
        for token in [
            "HP", "Hunger", "Thirst", "Bladder", "Hygiene", "Fatigue", "Fun", "Social", "Warmth",
            "Morale",
        ] {
            assert!(readout.contains(token), "missing {token} in {readout}");
        }

        // Uncapped retail quote menu exposes all stocked categories (> 3 quotes).
        let quotes = vec![
            TradeQuote {
                item: ItemKind::Bread,
                label: "Bread roll",
                buy_price_cents: 250,
                sell_price_cents: 150,
                stock_qty: 5,
            },
            TradeQuote {
                item: ItemKind::Milk,
                label: "Bottle of fresh milk",
                buy_price_cents: 320,
                sell_price_cents: 200,
                stock_qty: 4,
            },
            TradeQuote {
                item: ItemKind::Soap,
                label: "Soap bar",
                buy_price_cents: 280,
                sell_price_cents: 180,
                stock_qty: 6,
            },
            TradeQuote {
                item: ItemKind::BlankPaper,
                label: "Toilet tissue",
                buy_price_cents: 220,
                sell_price_cents: 120,
                stock_qty: 8,
            },
            TradeQuote {
                item: ItemKind::Bandage,
                label: "Rolled bandage",
                buy_price_cents: 450,
                sell_price_cents: 300,
                stock_qty: 3,
            },
        ];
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
            offers: vec![DialogueOffer::BuySell(quotes)],
            player_cents: 5_000,
            npc_cents: 5_000,
        };
        let entries = collect_interact_entries(&menu);
        assert_eq!(entries.len(), 10, "all 5 buy+sell pairs must be exposed");
        assert!(entries.iter().any(|e| matches!(
            e.action,
            DialogueAction::BuyItem {
                item: ItemKind::Bandage,
                qty: 1
            }
        )));

        // Contextual fixture prompt formats all player-usable fixture kinds cleanly.
        for kind in [
            PlayerFixtureActionKind::Toilet,
            PlayerFixtureActionKind::Shower,
            PlayerFixtureActionKind::Vanity,
            PlayerFixtureActionKind::Bed,
            PlayerFixtureActionKind::Stove,
            PlayerFixtureActionKind::DinerSeat,
            PlayerFixtureActionKind::EntertainmentSeat,
            PlayerFixtureActionKind::ShopShelf,
            PlayerFixtureActionKind::Workstation,
        ] {
            let prompt = format_player_fixture_prompt(PlayerUsableFixture {
                kind,
                at: StoreyPosition {
                    point: worldgen::Point::new(0, 0),
                    level: 0,
                },
                building: worldgen::Point::new(0, 0),
                label: kind.prompt_label(),
                cost_cents: if kind == PlayerFixtureActionKind::DinerSeat {
                    1_200
                } else {
                    0
                },
            });
            assert!(prompt.starts_with("E "), "{prompt}");
            if kind == PlayerFixtureActionKind::DinerSeat {
                assert!(prompt.contains("$12.00"), "{prompt}");
            }
        }

        // UI setup spawns all 8 NeedFill bars + WarmthMoraleLine + FixturePrompt.
        let mut app = App::new();
        app.init_resource::<HudVisibility>()
            .init_resource::<InteractPanelState>()
            .init_resource::<super::print::Print>()
            .insert_resource(Expedition::test_instance(Sandbox::new(42)))
            .add_systems(Update, (setup_interact_hud, sync_interact_hud).chain());
        app.update();
        let world_ref = app.world_mut();
        let bar_count = world_ref
            .query::<&VisualStyle>()
            .iter(world_ref)
            .filter(|s| matches!(s, VisualStyle::NeedFill(_)))
            .count();
        assert_eq!(bar_count, 8, "InteractHudPanel must spawn 8 live need bars");
        let has_warmth_morale = world_ref
            .query::<(&VisualText, &Text)>()
            .iter(world_ref)
            .any(|(t, txt)| {
                matches!(t, VisualText::WarmthMoraleLine)
                    && txt.0.contains("WARMTH")
                    && txt.0.contains("MORALE")
            });
        assert!(has_warmth_morale);
    }

    #[test]
    fn wave6_fixture_prompts_and_condition_stress_pill_badges_render_cleanly() {
        use sandbox_world::PlayerFixtureActionKind as F;
        for (kind, expected) in [
            (F::ClinicTreatment, "E Visit Clinic"),
            (F::LaundryWash, "E Wash Laundry"),
            (F::BankPostal, "E Bank / Post"),
            (F::LibraryStudy, "E Study"),
            (F::WardrobeChange, "E Change Clothes"),
            (F::CleanRestroom, "E Clean Restroom"),
            (F::RepairUtility, "E Repair Utility"),
        ] {
            let prompt = format_player_fixture_prompt(PlayerUsableFixture {
                kind,
                at: StoreyPosition {
                    point: worldgen::Point::new(0, 0),
                    level: 0,
                },
                building: worldgen::Point::new(0, 0),
                label: kind.prompt_label(),
                cost_cents: 0,
            });
            assert_eq!(prompt, expected);
        }

        // Condition & stress badges: empty when healthy/calm; accurate pills when active.
        assert!(active_condition_badge_labels(ConditionFlags::NONE, 40).is_empty());
        let mut cond = ConditionFlags::NONE;
        cond.set(ConditionFlags::WET, true);
        cond.set(ConditionFlags::COLD, true);
        cond.set(ConditionFlags::FEVER, true);
        cond.set(ConditionFlags::CUT, true);
        cond.set(ConditionFlags::SPRAIN, true);
        assert_eq!(
            active_condition_badge_labels(cond, 78),
            vec!["WET", "COLD", "FEVER", "CUT", "SPRAIN", "STRESS"]
        );

        // Live UI spawns all 6 ConditionPill slots (hidden when calm) and displays STRESS pill when stress >= 68.
        let mut world = Sandbox::new(99);
        let mut calm_needs = world.player_needs();
        calm_needs.stress = 12;
        world.set_player_needs(calm_needs);

        let mut app = App::new();
        app.init_resource::<HudVisibility>()
            .init_resource::<InteractPanelState>()
            .init_resource::<super::print::Print>()
            .insert_resource(Expedition::test_instance(world))
            .add_systems(Update, (setup_interact_hud, sync_interact_hud).chain());
        app.update();

        let (total_pills, active_calm) = {
            let w = app.world_mut();
            let total = w
                .query::<&VisualStyle>()
                .iter(w)
                .filter(|s| matches!(s, VisualStyle::ConditionPill(_)))
                .count();
            let active = w
                .query::<(&VisualStyle, &Node)>()
                .iter(w)
                .filter(|(s, n)| {
                    matches!(s, VisualStyle::ConditionPill(_)) && n.display == Display::Flex
                })
                .count();
            (total, active)
        };
        assert_eq!(
            total_pills, 6,
            "all 6 condition + stress pills must be spawned"
        );
        assert_eq!(
            active_calm, 0,
            "no condition pills should show when healthy and calm"
        );

        // Raise player stress above threshold and confirm InteractHudKey dirty guard refreshes the STRESS pill.
        {
            let mut exp = app.world_mut().resource_mut::<Expedition>();
            let mut high_stress = exp.world.player_needs();
            high_stress.stress = 82;
            exp.world.set_player_needs(high_stress);
        }
        app.update();

        let active_stressed = {
            let w = app.world_mut();
            w.query::<(&VisualStyle, &Node)>()
                .iter(w)
                .filter(|(s, n)| {
                    matches!(s, VisualStyle::ConditionPill(ConditionBadgeSlot::Stress))
                        && n.display == Display::Flex
                })
                .count()
        };
        assert_eq!(
            active_stressed, 1,
            "STRESS pill must display when stress >= 68"
        );
    }
}

#[cfg(test)]
#[test]
fn wages_show_only_when_the_installed_post_can_run() {
    for (seed, slug) in [
        (42, "town-bakery"),
        (573114, "town-machine-1"),
        (99173, "town-textile"),
    ] {
        let mut world = crate::StartSite::parse(slug)
            .expect("trade")
            .start(seed)
            .expect("workshop");
        world.ensure_player_agent();
        world.set_clock_minute_of_day(9 * 60);
        let hint = |world: &Sandbox| {
            fixture_hint(
                world,
                world
                    .player_usable_fixture_at(world.player())
                    .expect("prompt"),
            )
        };
        world.set_district_power(None, false);
        assert_eq!(hint(&world), "Machine has no power");
        world.set_district_power(None, true);
        let prompt = world
            .player_usable_fixture_at(world.player())
            .expect("post");
        let rate = format_cents(world.shift_wage_offer(prompt).expect("terms"));
        assert!(hint(&world).contains(&format!("Earn {rate}")));
        assert!(world.start_player_fixture_action(prompt).accepted);
        world.advance_time(sandbox_world::WORLD_TICK * 17);
        let mid = hint(&world);
        assert!(
            mid.contains("43 min") && mid.contains(&rate) && mid.contains("Move to stop"),
            "{mid}"
        );
        world.advance_time(sandbox_world::WORLD_TICK * 43);
        assert!(hint(&world).contains(&format!("Earn {rate}")));
    }
}
