//! Scripted full-lifecycle 24-hour daily routine & resident interaction showcase (`--routine-act`).
//! Drives genuine `Sandbox` routine atomics, concurrent media, clothing swaps, circadian clock
//! progression, walking paths, and real `execute_dialogue_action` resident conversations/trades.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use sandbox_world::{
    agents::AgentId,
    ai::utility::LeisureActivity,
    commonsense::GateMode,
    dialogue::DialogueAction,
    economy::accounts::AccountId,
    needs::NeedsPacked,
    radio::RadioStation,
    routines::{
        atomic::{AtomicKind, BreakfastVariant, ClothingState, MediaChannel},
        chains::LifeCycleStage,
    },
    stock::ItemKind,
    television::TelevisionChannel,
};
use worldgen::{Feature, Point};

use crate::{
    Expedition, ExplorerMotionOverride, hud::interact::InteractPanelState, manhattan,
    route_crossings, site_observation::telemetry::ShowcaseTelemetry,
};

#[path = "daily_showcase/full_day.rs"]
mod full_day;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutineAct {
    Morning,
    Breakfast,
    Commute,
    Work,
    Lunch,
    Leisure,
    Bedtime,
    FullDay,
    NatureRoam,
}

impl std::str::FromStr for RoutineAct {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "morning" => Ok(Self::Morning),
            "breakfast" => Ok(Self::Breakfast),
            "commute" => Ok(Self::Commute),
            "work" => Ok(Self::Work),
            "lunch" => Ok(Self::Lunch),
            "leisure" => Ok(Self::Leisure),
            "bedtime" => Ok(Self::Bedtime),
            "full-day" | "fullday" => Ok(Self::FullDay),
            "nature-roam" | "roam" => Ok(Self::NatureRoam),
            other => Err(format!(
                "unknown --routine-act '{other}' (expected morning|breakfast|commute|work|lunch|leisure|bedtime|full-day|nature-roam)"
            )),
        }
    }
}

#[derive(Resource)]
pub(crate) struct RoutineShowcase {
    act: RoutineAct,
    elapsed: f32,
    phase: usize,
    base_minute: u16,
    minute_span: u16,
    duration_hint: f32,
    conversed_once: bool,
    rumored_once: bool,
    traded_once: bool,
    leisure_chair: Option<(Point, Point, Option<Point>)>,
    leisure_dining_active: bool,
    full_day: full_day::FullDayState,
}

impl RoutineShowcase {
    pub(crate) fn new(act: RoutineAct, duration_secs: u32) -> Self {
        let (base_minute, minute_span) = match act {
            RoutineAct::Morning => (6 * 60 + 12, 30),
            RoutineAct::Breakfast => (6 * 60 + 45, 50),
            RoutineAct::Commute => (7 * 60 + 50, 48),
            RoutineAct::Work => (9 * 60 + 20, 120),
            RoutineAct::Lunch => (12 * 60 + 25, 50),
            RoutineAct::Leisure => (19 * 60 + 5, 130),
            RoutineAct::Bedtime => (22 * 60 + 18, 90),
            RoutineAct::FullDay => (6 * 60 + 4, 1070),
            RoutineAct::NatureRoam => (9 * 60 + 40, 100),
        };
        Self {
            act,
            elapsed: 0.0,
            phase: usize::MAX,
            base_minute,
            minute_span,
            duration_hint: (duration_secs as f32).max(12.0),
            conversed_once: false,
            rumored_once: false,
            traded_once: false,
            leisure_chair: None,
            leisure_dining_active: false,
            full_day: full_day::FullDayState::default(),
        }
    }

    pub(crate) fn finished(&self) -> bool {
        if self.act == RoutineAct::FullDay {
            self.full_day.done
        } else {
            self.elapsed >= self.duration_hint
        }
    }
}

fn mark_completed_up_to(world: &mut sandbox_world::Sandbox, count: usize) {
    for &stage in LifeCycleStage::ALL.iter().take(count) {
        world.mark_routine_stage_completed(AgentId(0), stage);
    }
}

#[allow(dead_code)]
fn step_into_open_floor(exp: &mut Expedition) {
    let player = exp.world.player();
    let mut best: Option<(u32, Point)> = None;
    for dy in -5..=5 {
        for dx in -5..=5 {
            let p = Point::new(player.x + dx, player.y + dy);
            let d = manhattan(player, p);
            if d == 0 || d > 5 || !exp.world.is_walkable(p) {
                continue;
            }
            let open_neighbors = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(nx, ny)| {
                    exp.world
                        .can_step_between(p, Point::new(p.x + nx, p.y + ny))
                })
                .count();
            if open_neighbors == 4 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, p));
            }
        }
    }
    if let Some((_, goal)) = best
        && let Some(route) = route_crossings(player, goal, false, |a, b| {
            exp.world.can_step_between(a, b)
                || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
        })
        && !route.is_empty()
    {
        exp.path = route;
    }
}

fn path_near_resident(exp: &mut Expedition) -> Option<Point> {
    let player = exp.world.player();
    let level = exp.world.player_level();
    let mut best: Option<(u32, Point)> = None;
    for r in exp.world.inhabitants() {
        if r.at.level != level {
            continue;
        }
        let d = manhattan(player, r.at.point);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, r.at.point));
        }
    }
    let (_, npc_pt) = best?;
    if manhattan(player, npc_pt) <= 2 {
        return Some(npc_pt);
    }
    for (dx, dy) in [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ] {
        let goal = Point::new(npc_pt.x + dx, npc_pt.y + dy);
        if let Some(route) = route_crossings(player, goal, false, |a, b| {
            exp.world.can_step_between(a, b)
                || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
        }) && !route.is_empty()
            && route.len() <= 24
        {
            exp.path = route;
            return Some(goal);
        }
    }
    None
}

fn trigger_dialogue(
    exp: &mut Expedition,
    hud: &mut InteractPanelState,
    action: DialogueAction,
    tag_prefix: &str,
) -> bool {
    let nearby = exp.world.nearby_interactable_npcs(4);
    let Some((npc, npc_name, _)) = nearby.first().cloned() else {
        return false;
    };
    hud.selected_npc = Some(npc);
    if let Some(menu) = exp.world.interaction_menu_for(npc) {
        let entries = crate::hud::interact::collect_interact_entries(&menu);
        if let Some(idx) = entries.iter().position(|e| e.action == action) {
            hud.selected_action = idx;
        }
        let outcome = exp.world.execute_dialogue_action(npc, action);
        if !outcome.rumors.is_empty() {
            hud.rumor_feed.extend(outcome.rumors);
            if hud.rumor_feed.len() > 4 {
                let drop_n = hud.rumor_feed.len() - 4;
                hud.rumor_feed.drain(0..drop_n);
            }
        }
        exp.status = format!("Speaking with {npc_name} ({})", menu.role);
        hud.push_banner(
            format!("{tag_prefix} | {npc_name} ({})", menu.role),
            outcome.summary.clone(),
            4.5,
        );
        hud.push_outcome(outcome.summary, 9.0);
        crate::sound(exp, crate::footfall_audio::Cue::DialogueMurmur);
        return true;
    }
    false
}

fn trigger_any_buy(exp: &mut Expedition, hud: &mut InteractPanelState) -> Option<(ItemKind, i64)> {
    let nearby = exp.world.nearby_interactable_npcs(4);
    let (npc, npc_name, _) = nearby.first().cloned()?;
    let menu = exp.world.interaction_menu_for(npc)?;
    let entries = crate::hud::interact::collect_interact_entries(&menu);
    if let Some((idx, entry)) = entries
        .iter()
        .enumerate()
        .find(|(_, e)| e.enabled && matches!(e.action, DialogueAction::BuyItem { .. }))
    {
        let DialogueAction::BuyItem { item, .. } = entry.action else {
            return None;
        };
        hud.selected_npc = Some(npc);
        hud.selected_action = idx;
        let outcome = exp.world.execute_dialogue_action(npc, entry.action);
        if !outcome.accepted {
            return None;
        }
        exp.status = format!("Purchased {} from {npc_name}", item.label());
        hud.push_banner(
            format!("PAID PURCHASE | {npc_name} ({})", menu.role),
            outcome.summary.clone(),
            4.5,
        );
        hud.push_outcome(outcome.summary, 9.0);
        crate::sound(exp, crate::footfall_audio::Cue::TradeChime);
        return Some((item, outcome.cents_delta));
    }
    None
}

pub(crate) fn drive(
    mut state: ResMut<RoutineShowcase>,
    time: Res<Time>,
    mut exp: ResMut<Expedition>,
    mut hud: ResMut<InteractPanelState>,
    mut motion: ResMut<ExplorerMotionOverride>,
    mut telemetry: ResMut<ShowcaseTelemetry>,
) {
    let dt = time.delta_secs();
    state.elapsed += dt;
    if state.act == RoutineAct::FullDay {
        full_day::drive_full_day(
            &mut state.full_day,
            dt,
            &mut exp,
            &mut hud,
            &mut motion,
            &mut telemetry,
        );
        return;
    }
    if state.act == RoutineAct::NatureRoam {
        hud.routine_stage_hint = None;
        full_day::drive_nature_roam(
            &mut state.full_day,
            dt,
            &mut exp,
            &mut hud,
            &mut motion,
            &mut telemetry,
        );
        return;
    }
    if matches!(
        state.act,
        RoutineAct::Morning | RoutineAct::Breakfast | RoutineAct::Commute | RoutineAct::Bedtime
    ) {
        let frac = (state.elapsed / state.duration_hint).clamp(0.0, 1.0);
        let minute =
            (u32::from(state.base_minute) + (f32::from(state.minute_span) * frac) as u32) % 1440;
        exp.world.set_clock_minute_of_day(minute as u16);
        full_day::drive_standalone_home_act(
            state.act,
            &mut state.full_day,
            dt,
            &mut exp,
            &mut hud,
            &mut motion,
            &mut telemetry,
        );
        return;
    }
    hud.routine_stage_hint = Some(match state.act {
        RoutineAct::Work | RoutineAct::Lunch => {
            sandbox_world::routines::chains::LifeCycleStage::WorkdayAndReturn
        }
        _ => sandbox_world::routines::chains::LifeCycleStage::EveningLeisure,
    });
    let frac = (state.elapsed / state.duration_hint).clamp(0.0, 1.0);
    let minute =
        (u32::from(state.base_minute) + (f32::from(state.minute_span) * frac) as u32) % 1440;
    exp.world.set_clock_minute_of_day(minute as u16);

    if exp.world.player_cents() < 2_500 {
        exp.world
            .economy_mut()
            .accounts
            .seed_account(AccountId::Player, 12_500);
    }
    // Keep zoom crisp and readable so clothing tints, held props, and nearby residents shine.
    let target_zoom = match state.act {
        RoutineAct::Commute => 0.72,
        RoutineAct::Morning
        | RoutineAct::Breakfast
        | RoutineAct::Bedtime
        | RoutineAct::FullDay
        | RoutineAct::NatureRoam => 0.56,
        RoutineAct::Work | RoutineAct::Lunch | RoutineAct::Leisure => 0.58,
    };
    exp.zoom += (target_zoom - exp.zoom) * (time.delta_secs() * 3.0).clamp(0.0, 1.0);

    let step = match state.act {
        RoutineAct::Morning => (state.elapsed / 3.4) as usize,
        RoutineAct::Breakfast => (state.elapsed / 2.8) as usize,
        RoutineAct::Commute => (state.elapsed / 3.4) as usize,
        RoutineAct::Work => (state.elapsed / 3.2) as usize,
        RoutineAct::Lunch => (state.elapsed / 3.2) as usize,
        RoutineAct::Leisure => (state.elapsed / 2.9) as usize,
        RoutineAct::Bedtime | RoutineAct::FullDay | RoutineAct::NatureRoam => {
            (state.elapsed / 3.2) as usize
        }
    };

    if step == state.phase {
        // Retry conversation once the explorer arrives within 4 m of a resident.
        if matches!(
            state.act,
            RoutineAct::Work | RoutineAct::Lunch | RoutineAct::Leisure
        ) && !state.conversed_once
            && state.elapsed >= 2.2
            && trigger_dialogue(&mut exp, &mut hud, DialogueAction::Converse, "DIALOGUE")
        {
            if let Some(npc) = hud.selected_npc {
                let np = exp.world.agent_position(npc).point;
                let pp = exp.world.player();
                if np != pp {
                    motion.standing_facing =
                        Some(((np.x - pp.x) as f32).atan2((np.y - pp.y) as f32));
                }
            }
            state.conversed_once = true;
        }
        if state.act == RoutineAct::Leisure
            && state.leisure_dining_active
            && try_seat_leisure_diner(&mut exp, &mut motion, &mut telemetry, state.leisure_chair)
            && state.phase == 1
        {
            let already_eating = exp
                .world
                .agent_routine(AgentId(0))
                .and_then(|r| r.active_atomic.as_ref())
                .is_some_and(|a| a.kind == AtomicKind::EatMeal);
            if !already_eating {
                let eval = exp.world.build_player_eval_input(
                    AtomicKind::EatMeal,
                    MediaChannel::None,
                    ClothingState::Formal,
                    true,
                    false,
                    false,
                );
                if exp
                    .world
                    .request_assemblage(&eval, GateMode::AuditAndRepair)
                    .initial_trace
                    .is_valid()
                {
                    exp.world.start_player_routine_step(
                        AtomicKind::EatMeal,
                        MediaChannel::None,
                        ClothingState::Formal,
                    );
                }
            }
        }
        return;
    }
    state.phase = step;

    match state.act {
        RoutineAct::Morning => match step {
            0 => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 52,
                    thirst: 44,
                    fatigue: 14,
                    warmth: 58,
                    hygiene: 62,
                    health: 98,
                    stress: 12,
                    morale: 74,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::WakeUp,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                exp.status = "06:12 | Alarm rings - starting morning routine.".into();
                hud.push_banner(
                    "MORNING ROUTINE | WAKE UP",
                    "Alarm rings at 06:12 - stretching awake in sleepwear.",
                    3.3,
                );
            }
            1 => {
                exp.world.start_player_routine_step(
                    AtomicKind::UseToilet,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                exp.status = "06:20 | Morning hygiene: using toilet.".into();
                hud.push_banner(
                    "MORNING ROUTINE | HYGIENE",
                    "Heading to the bathroom - morning toilet step.",
                    3.3,
                );
            }
            2 => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 54,
                    thirst: 46,
                    fatigue: 8,
                    warmth: 66,
                    hygiene: 96,
                    health: 100,
                    stress: 6,
                    morale: 84,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::TakeShower,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                exp.status = "06:28 | Taking a warm morning shower (hygiene restored).".into();
                hud.push_banner(
                    "MORNING ROUTINE | SHOWER",
                    "Warm shower running - hygiene restored to 96, morale boosted.",
                    3.4,
                );
            }
            _ => {
                let _ = path_near_resident(&mut exp);
                if !trigger_dialogue(&mut exp, &mut hud, DialogueAction::Converse, "MORNING CHAT") {
                    hud.push_banner(
                        "MORNING ROUTINE | READY",
                        "Refreshed after showering - heading to the kitchen for coffee.",
                        3.5,
                    );
                }
            }
        },
        RoutineAct::Breakfast => match step {
            0 => {
                mark_completed_up_to(&mut exp.world, 1);
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 58,
                    thirst: 48,
                    fatigue: 12,
                    warmth: 62,
                    hygiene: 95,
                    health: 100,
                    stress: 8,
                    morale: 82,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::MakeCoffeeElectric,
                    MediaChannel::Radio(RadioStation::Jazz),
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "COFFEE | ELECTRIC MACHINE",
                    "Brewing morning drip coffee while listening to Jazz radio.",
                    2.7,
                );
            }
            1 => {
                exp.world.start_player_routine_step(
                    AtomicKind::MakeCoffeeMokaPot,
                    MediaChannel::Radio(RadioStation::LocalNews),
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "COFFEE | MOKA POT",
                    "Stovetop moka pot espresso branch (works even during power outage).",
                    2.7,
                );
            }
            2 => {
                exp.world.start_player_routine_step(
                    AtomicKind::PrepareBreakfastVariant(BreakfastVariant::FriedEgg),
                    MediaChannel::Radio(RadioStation::LocalNews),
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "BREAKFAST PREP | COOKING",
                    "Cooking fried egg, crispy bacon, grilled toast & fresh orange juice.",
                    2.7,
                );
            }
            3 => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 12,
                    thirst: 14,
                    fatigue: 6,
                    warmth: 65,
                    hygiene: 94,
                    health: 100,
                    stress: 4,
                    morale: 92,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::EatMeal,
                    MediaChannel::Television(TelevisionChannel::Local),
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "BREAKFAST | WATCHING TV",
                    "Eating freshly cooked breakfast while watching Local TV news.",
                    2.7,
                );
            }
            _ => {
                mark_completed_up_to(&mut exp.world, 2);
                exp.world.start_player_routine_step(
                    AtomicKind::ChangeClothes,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                let _ = path_near_resident(&mut exp);
                if !state.conversed_once
                    && trigger_dialogue(&mut exp, &mut hud, DialogueAction::Converse, "GOODBYE")
                {
                    state.conversed_once = true;
                } else {
                    hud.push_banner(
                        "DRESSING | OUTFIT CHANGE",
                        "Changed from sleepwear into crisp workwear - ready to commute!",
                        4.0,
                    );
                }
            }
        },
        RoutineAct::Commute => match step {
            0 => {
                mark_completed_up_to(&mut exp.world, 2);
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 16,
                    thirst: 18,
                    fatigue: 10,
                    warmth: 54,
                    hygiene: 92,
                    health: 100,
                    stress: 8,
                    morale: 88,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "COMMUTE | TRANSIT APPROACH",
                    "Walking to the transit curb - bus, coach & rail corridors active.",
                    3.3,
                );
            }
            1 => {
                exp.path.clear();
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    MediaChannel::Reading(ItemKind::Paperback),
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "TRANSIT WAIT | READING",
                    "Reading a paperback novel while waiting at the stop.",
                    3.3,
                );
            }
            2 => {
                exp.path.clear();
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    MediaChannel::Headphones(ItemKind::PortableCdPlayer),
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "TRANSIT WAIT | HEADPHONES",
                    "Listening to music through over-ear headphones (-stress, +morale).",
                    3.3,
                );
            }
            _ => {
                exp.path.clear();
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    MediaChannel::HandheldGame(ItemKind::GamingHandheld),
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "TRANSIT WAIT | GAMING HANDHELD",
                    "Playing a portable handheld game while waiting to board.",
                    4.0,
                );
            }
        },
        RoutineAct::Work => match step {
            0 => {
                mark_completed_up_to(&mut exp.world, 3);
                if exp.world.player_cents() < 5_000 {
                    exp.world
                        .economy_mut()
                        .accounts
                        .seed_account(AccountId::Player, 12_500);
                }
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 24,
                    thirst: 26,
                    fatigue: 18,
                    warmth: 58,
                    hygiene: 90,
                    health: 100,
                    stress: 14,
                    morale: 84,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::ClockIn,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                let _ = path_near_resident(&mut exp);
                hud.push_banner(
                    "WORKDAY | CLOCK IN",
                    "Arrived at the store - clocking in and approaching coworkers.",
                    3.0,
                );
            }
            1 => {
                let _ = path_near_resident(&mut exp);
                exp.world.start_player_routine_step(
                    AtomicKind::WorkShift,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                if trigger_dialogue(
                    &mut exp,
                    &mut hud,
                    DialogueAction::Converse,
                    "COWORKER CHAT",
                ) {
                    state.conversed_once = true;
                }
            }
            2 => {
                if !state.rumored_once
                    && trigger_dialogue(
                        &mut exp,
                        &mut hud,
                        DialogueAction::AskRumors,
                        "LOCAL RUMOR",
                    )
                {
                    state.rumored_once = true;
                }
            }
            3 => {
                if !state.traded_once && trigger_any_buy(&mut exp, &mut hud).is_some() {
                    state.traded_once = true;
                } else {
                    let _ =
                        trigger_dialogue(&mut exp, &mut hud, DialogueAction::Converse, "FOLLOW-UP");
                }
            }
            _ => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 38,
                    thirst: 18,
                    fatigue: 22,
                    warmth: 60,
                    hygiene: 88,
                    health: 100,
                    stress: 9,
                    morale: 89,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::RecreationBreak,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "WORKDAY | RECREATION BREAK",
                    "Taking a brief coffee & stretch break before noon rush.",
                    4.0,
                );
            }
        },
        RoutineAct::Lunch => match step {
            0 => {
                mark_completed_up_to(&mut exp.world, 3);
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 62,
                    thirst: 44,
                    fatigue: 34,
                    warmth: 58,
                    hygiene: 85,
                    health: 100,
                    stress: 18,
                    morale: 79,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::WorkShift,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                let _ = path_near_resident(&mut exp);
                hud.push_banner(
                    "MIDDAY | MILL SHIFT",
                    "Wrapping up morning tasks beside the production looms.",
                    3.0,
                );
            }
            1 => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 18,
                    thirst: 16,
                    fatigue: 28,
                    warmth: 60,
                    hygiene: 84,
                    health: 100,
                    stress: 10,
                    morale: 88,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::LunchBreak,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                hud.push_banner(
                    "MIDDAY | LUNCH BREAK",
                    "Enjoying packed convenience sandwich, simple salad & warm drink.",
                    3.1,
                );
            }
            2 => {
                let _ = path_near_resident(&mut exp);
                if trigger_dialogue(&mut exp, &mut hud, DialogueAction::Converse, "LUNCH CHAT") {
                    state.conversed_once = true;
                }
            }
            _ => {
                let _ =
                    trigger_dialogue(&mut exp, &mut hud, DialogueAction::AskRumors, "TOWN NEWS");
                exp.world.start_player_routine_step(
                    AtomicKind::ClockOut,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
            }
        },
        RoutineAct::Leisure => {
            let venue = active_r2_venue(&exp.world);
            let place = active_venue_phrase(&exp.world);
            match step {
                0 => {
                    state.leisure_dining_active = false;
                    motion.seated_pose = None;
                    telemetry.custom_seated = false;
                    mark_completed_up_to(&mut exp.world, 4);
                    exp.world.set_player_needs(NeedsPacked {
                        hunger: 48,
                        thirst: 36,
                        fatigue: 46,
                        warmth: 56,
                        hygiene: 80,
                        health: 100,
                        stress: 26,
                        morale: 76,
                    });
                    let (opening_act, opening_outfit, banner_body) = match venue {
                        Some(worldgen::config::R2VenueKind::Restaurant) => (
                            LeisureActivity::Restaurants,
                            ClothingState::Formal,
                            format!("Greeting hosts and walking to a table {place}."),
                        ),
                        Some(worldgen::config::R2VenueKind::Gym)
                        | Some(worldgen::config::R2VenueKind::SportsCourt) => (
                            LeisureActivity::Gyms,
                            ClothingState::Athletic,
                            format!("Warming up and greeting regulars {place}."),
                        ),
                        Some(worldgen::config::R2VenueKind::KaraokeLounge) => (
                            LeisureActivity::Karaoke,
                            ClothingState::Everyday,
                            format!("Checking the song queue with friends {place}."),
                        ),
                        _ => (
                            LeisureActivity::Shopping,
                            ClothingState::Everyday,
                            format!("Greeting neighbors {place} after work."),
                        ),
                    };
                    exp.world.start_player_routine_step(
                        AtomicKind::LeisureActivity(opening_act),
                        MediaChannel::None,
                        opening_outfit,
                    );
                    state.leisure_chair = find_dining_seat_in_room(&exp.world);
                    if venue == Some(worldgen::config::R2VenueKind::Restaurant)
                        && let Some((stand, _, _)) = state.leisure_chair
                    {
                        route_player_to_tile(&mut exp, stand);
                    } else {
                        let _ = path_near_resident(&mut exp);
                    }
                    if trigger_dialogue(
                        &mut exp,
                        &mut hud,
                        DialogueAction::Converse,
                        "EVENING SOCIAL",
                    ) {
                        state.conversed_once = true;
                    } else {
                        hud.push_banner("EVENING LEISURE | SOCIALIZING", banner_body, 2.8);
                    }
                }
                1 => {
                    exp.world.set_player_needs(NeedsPacked {
                        hunger: 14,
                        thirst: 18,
                        fatigue: 48,
                        warmth: 62,
                        hygiene: 79,
                        health: 100,
                        stress: 18,
                        morale: 86,
                    });
                    if state.leisure_chair.is_none() {
                        state.leisure_chair = find_dining_seat_in_room(&exp.world);
                    }
                    let seated_now = try_seat_leisure_diner(
                        &mut exp,
                        &mut motion,
                        &mut telemetry,
                        state.leisure_chair,
                    );
                    let eval = exp.world.build_player_eval_input(
                        AtomicKind::EatMeal,
                        MediaChannel::None,
                        ClothingState::Formal,
                        seated_now,
                        false,
                        false,
                    );
                    let gate = exp
                        .world
                        .request_assemblage(&eval, GateMode::AuditAndRepair);
                    if seated_now && gate.initial_trace.is_valid() {
                        state.leisure_dining_active = true;
                        exp.world.start_player_routine_step(
                            AtomicKind::EatMeal,
                            MediaChannel::None,
                            ClothingState::Formal,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | RESTAURANT",
                            format!("Seated for dinner with friends {place}."),
                            2.8,
                        );
                    } else if let Some((stand, _, _)) = state.leisure_chair
                        && venue == Some(worldgen::config::R2VenueKind::Restaurant)
                    {
                        // Finish walking to the dining chair before switching to plated `EatMeal`.
                        state.leisure_dining_active = true;
                        route_player_to_tile(&mut exp, stand);
                        exp.world.start_player_routine_step(
                            AtomicKind::LeisureActivity(LeisureActivity::Restaurants),
                            MediaChannel::None,
                            ClothingState::Formal,
                        );
                        telemetry.push_event(
                            "commonsense_repair",
                            serde_json::json!({
                                "axiom": "H02_plated_meal_requires_seat_and_table",
                                "repair": "route_to_dining_chair_before_eat",
                                "venue": place,
                            }),
                        );
                        hud.push_banner(
                            "EVENING LEISURE | RESTAURANT",
                            format!("Taking a seat at a dining table {place}."),
                            2.8,
                        );
                    } else {
                        state.leisure_dining_active = false;
                        telemetry.push_event(
                            "commonsense_repair",
                            serde_json::json!({
                                "axiom": "H02_plated_meal_requires_seat_and_table",
                                "repair": gate.hint.as_deref().unwrap_or("social_refreshment"),
                                "venue": place,
                            }),
                        );
                        exp.world.start_player_routine_step(
                            AtomicKind::DrinkTea,
                            MediaChannel::None,
                            ClothingState::Everyday,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | REFRESHMENT",
                            format!("Stopping for a casual drink with friends {place}."),
                            2.8,
                        );
                    }
                }
                2 => {
                    let eval = exp.world.build_player_eval_input(
                        AtomicKind::LeisureActivity(LeisureActivity::Gyms),
                        MediaChannel::None,
                        ClothingState::Athletic,
                        false,
                        false,
                        false,
                    );
                    let gate = exp
                        .world
                        .request_assemblage(&eval, GateMode::AuditAndRepair);
                    if gate.initial_trace.is_valid() {
                        state.leisure_dining_active = false;
                        motion.seated_pose = None;
                        telemetry.custom_seated = false;
                        exp.world.start_player_routine_step(
                            AtomicKind::LeisureActivity(LeisureActivity::Gyms),
                            MediaChannel::None,
                            ClothingState::Athletic,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | GYM & SPORTS",
                            "Quick evening dumbbell workout in athletic wear.",
                            2.8,
                        );
                    } else {
                        telemetry.push_event(
                            "commonsense_repair",
                            serde_json::json!({
                                "axiom": "H15_athletic_workout_requires_athletic_venue",
                                "repair": "adapt_beat_to_active_venue",
                                "venue": place,
                            }),
                        );
                        match venue {
                            Some(worldgen::config::R2VenueKind::Restaurant) => {
                                let seated = try_seat_leisure_diner(
                                    &mut exp,
                                    &mut motion,
                                    &mut telemetry,
                                    state.leisure_chair,
                                );
                                state.leisure_dining_active = seated;
                                exp.world.start_player_routine_step(
                                    AtomicKind::LeisureActivity(LeisureActivity::Restaurants),
                                    MediaChannel::None,
                                    ClothingState::Formal,
                                );
                                hud.push_banner(
                                    "EVENING LEISURE | DESSERT & COFFEE",
                                    format!("Unwinding over warm espresso and dessert {place}."),
                                    2.8,
                                );
                            }
                            Some(worldgen::config::R2VenueKind::KaraokeLounge) => {
                                state.leisure_dining_active = false;
                                motion.seated_pose = None;
                                telemetry.custom_seated = false;
                                exp.world.start_player_routine_step(
                                    AtomicKind::LeisureActivity(LeisureActivity::Karaoke),
                                    MediaChannel::None,
                                    ClothingState::Everyday,
                                );
                                hud.push_banner(
                                    "EVENING LEISURE | KARAOKE",
                                    format!("Taking the mic for an upbeat duet {place}."),
                                    2.8,
                                );
                            }
                            _ => {
                                state.leisure_dining_active = false;
                                motion.seated_pose = None;
                                telemetry.custom_seated = false;
                                exp.world.start_player_routine_step(
                                    AtomicKind::LeisureActivity(LeisureActivity::Partying),
                                    MediaChannel::None,
                                    ClothingState::Everyday,
                                );
                                hud.push_banner(
                                    "EVENING LEISURE | LOUNGE SOCIAL",
                                    format!("Chatting and listening to music {place}."),
                                    2.8,
                                );
                            }
                        }
                    }
                }
                3 => {
                    if venue == Some(worldgen::config::R2VenueKind::Restaurant) {
                        let seated = try_seat_leisure_diner(
                            &mut exp,
                            &mut motion,
                            &mut telemetry,
                            state.leisure_chair,
                        );
                        state.leisure_dining_active = seated;
                        exp.world.start_player_routine_step(
                            AtomicKind::LeisureActivity(LeisureActivity::Restaurants),
                            MediaChannel::None,
                            ClothingState::Formal,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | TABLE CONVERSATION",
                            format!("Sharing stories across the table {place}."),
                            2.8,
                        );
                    } else if matches!(
                        venue,
                        Some(
                            worldgen::config::R2VenueKind::Gym
                                | worldgen::config::R2VenueKind::SportsCourt
                        )
                    ) {
                        state.leisure_dining_active = false;
                        motion.seated_pose = None;
                        telemetry.custom_seated = false;
                        exp.world.start_player_routine_step(
                            AtomicKind::LeisureActivity(LeisureActivity::Gyms),
                            MediaChannel::None,
                            ClothingState::Athletic,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | COOLDOWN SETS",
                            format!("Wrapping up strength training and stretching {place}."),
                            2.8,
                        );
                    } else {
                        state.leisure_dining_active = false;
                        motion.seated_pose = None;
                        telemetry.custom_seated = false;
                        exp.world.start_player_routine_step(
                            AtomicKind::LeisureActivity(LeisureActivity::Karaoke),
                            MediaChannel::None,
                            ClothingState::Everyday,
                        );
                        hud.push_banner(
                            "EVENING LEISURE | KARAOKE",
                            "Singing karaoke favorites with locals - morale surging!",
                            2.8,
                        );
                    }
                }
                _ => {
                    state.leisure_dining_active = false;
                    motion.seated_pose = None;
                    telemetry.custom_seated = false;
                    exp.world.set_player_needs(NeedsPacked {
                        hunger: 20,
                        thirst: 24,
                        fatigue: 64,
                        warmth: 60,
                        hygiene: 72,
                        health: 100,
                        stress: 5,
                        morale: 96,
                    });
                    let closing_act = if venue == Some(worldgen::config::R2VenueKind::Restaurant) {
                        LeisureActivity::Restaurants
                    } else {
                        LeisureActivity::Partying
                    };
                    let closing_outfit = if venue == Some(worldgen::config::R2VenueKind::Restaurant)
                    {
                        ClothingState::Formal
                    } else {
                        ClothingState::Everyday
                    };
                    exp.world.start_player_routine_step(
                        AtomicKind::LeisureActivity(closing_act),
                        MediaChannel::None,
                        closing_outfit,
                    );
                    if !trigger_dialogue(&mut exp, &mut hud, DialogueAction::AskRumors, "NIGHT OUT")
                    {
                        hud.push_banner(
                            "EVENING LEISURE | WRAPPING UP",
                            format!("Saying goodnight to neighbors {place}."),
                            2.8,
                        );
                    }
                }
            }
        }
        RoutineAct::FullDay | RoutineAct::NatureRoam => {}
        RoutineAct::Bedtime => match step {
            0 => {
                mark_completed_up_to(&mut exp.world, 5);
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 26,
                    thirst: 30,
                    fatigue: 78,
                    warmth: 56,
                    hygiene: 74,
                    health: 100,
                    stress: 8,
                    morale: 91,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::ChangeClothes,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "BEDTIME PREP | HOME AT NIGHT",
                    "Back home after dusk - changing into comfortable sleepwear.",
                    3.1,
                );
            }
            1 => {
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 27,
                    thirst: 24,
                    fatigue: 82,
                    warmth: 58,
                    hygiene: 95,
                    health: 100,
                    stress: 4,
                    morale: 92,
                });
                exp.world.start_player_routine_step(
                    AtomicKind::BrushTeeth,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "BEDTIME PREP | TOILETRY",
                    "Brushing teeth & completing evening toiletry routine.",
                    3.1,
                );
            }
            2 => {
                exp.world.start_player_routine_step(
                    AtomicKind::SetAlarm,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let level = exp.world.player_level();
                if let Some(bed_fixture) = exp.world.active_interior().and_then(|storeys| {
                    storeys
                        .domestic_rooms(level)
                        .iter()
                        .flat_map(|r| r.fixtures.iter())
                        .find(|f| f.role == worldgen::furnishing::domestic::DomesticRole::Bed)
                        .map(|f| f.point)
                }) && let Some(path) = crate::route(&exp.world, bed_fixture, true)
                {
                    exp.path = path;
                }
                hud.push_banner(
                    "BEDTIME PREP | ALARM SET",
                    "Alarm set for 06:12 tomorrow - turning in for the night.",
                    2.6,
                );
            }
            _ => {
                mark_completed_up_to(&mut exp.world, 6);
                exp.world.set_player_needs(NeedsPacked {
                    hunger: 30,
                    thirst: 26,
                    fatigue: 32,
                    warmth: 64,
                    hygiene: 94,
                    health: 100,
                    stress: 0,
                    morale: 94,
                });
                exp.path.clear();
                let level = exp.world.player_level();
                let beds: Vec<worldgen::Point> = exp
                    .world
                    .active_interior()
                    .map(|storeys| {
                        storeys
                            .domestic_rooms(level)
                            .iter()
                            .flat_map(|r| r.fixtures.iter())
                            .filter(|f| f.role == worldgen::furnishing::domestic::DomesticRole::Bed)
                            .map(|f| f.point)
                            .collect()
                    })
                    .unwrap_or_default();
                'bed: for bed_fixture in beds {
                    if exp.world.rest_on_bed(bed_fixture) {
                        break;
                    }
                    for (dx, dy) in [(0, 1), (-1, 0), (1, 0), (0, -1)] {
                        let foot = worldgen::Point::new(bed_fixture.x + dx, bed_fixture.y + dy);
                        if exp.world.rest_on_bed(foot) {
                            break 'bed;
                        }
                    }
                }
                exp.world.start_player_routine_step(
                    AtomicKind::Sleep,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                hud.push_banner(
                    "SLEEP | GOOD NIGHT",
                    "Sleeping soundly as fatigue recovers & the city rests.",
                    5.0,
                );
            }
        },
    }
}

fn active_r2_venue(world: &sandbox_world::Sandbox) -> Option<worldgen::config::R2VenueKind> {
    let plan = world.active_building_plan()?;
    if let sandbox_world::WorldSource::Region(region) = world.worldgen() {
        return region.building_r2_venue(plan.id);
    }
    None
}

/// Locate the nearest dining `(stand_tile, chair_tile, table_tile)` on the active floor.
fn find_dining_seat_in_room(
    world: &sandbox_world::Sandbox,
) -> Option<(Point, Point, Option<Point>)> {
    let player = world.player();
    let level = world.player_level();
    let floor = world.active_interior()?.floor(level)?;
    let tables: Vec<Point> = floor
        .props
        .iter()
        .filter(|p| {
            matches!(
                p.role,
                worldgen::PropRole::Table | worldgen::PropRole::Counter
            )
        })
        .map(|p| p.point)
        .collect();
    let occupied: Vec<Point> = world
        .inhabitants()
        .into_iter()
        .filter(|r| r.at.level == level)
        .map(|r| r.at.point)
        .collect();

    let mut best: Option<(u32, Point, Point, Option<Point>)> = None;
    for prop in &floor.props {
        if prop.role != worldgen::PropRole::Chair {
            continue;
        }
        let chair = prop.point;
        if occupied.contains(&chair) {
            continue;
        }
        let table = tables
            .iter()
            .copied()
            .filter(|&t| manhattan(t, chair) <= 2)
            .min_by_key(|&t| manhattan(t, chair));
        let stand = [(0, 1), (0, -1), (1, 0), (-1, 0), (0, 0)]
            .into_iter()
            .map(|(dx, dy)| Point::new(chair.x + dx, chair.y + dy))
            .filter(|&pt| {
                pt == player
                    || (!occupied.contains(&pt)
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .any(|(ox, oy)| {
                                world.can_step_between(Point::new(pt.x + ox, pt.y + oy), pt)
                            }))
            })
            .min_by_key(|&pt| manhattan(player, pt));
        let Some(stand) = stand else {
            continue;
        };
        let penalty = if table.is_some() { 0 } else { 40 };
        let score = manhattan(player, stand) + penalty;
        if best.is_none_or(|(bs, _, _, _)| score < bs) {
            best = Some((score, stand, chair, table));
        }
    }
    if let Some((_, stand, chair, table)) = best {
        return Some((stand, chair, table));
    }
    // R2 hospitality venues render paired dining chairs at +/-0.72 m beside each `DiningTable` fixture.
    let plan = world.active_building_plan()?;
    let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if !matches!(
        region.building_r2_venue(plan.id),
        Some(
            worldgen::config::R2VenueKind::Restaurant
                | worldgen::config::R2VenueKind::PartyHall
                | worldgen::config::R2VenueKind::KaraokeLounge
        )
    ) {
        return None;
    }
    let mut r2_best: Option<(u32, Point, Point, Point)> = None;
    for slot in region.building_fixtures(plan) {
        if slot.kind != worldgen::config::FixtureKind::DiningTable {
            continue;
        }
        let flanks = if slot.facing.is_multiple_of(2) {
            [(-1, 0), (1, 0)]
        } else {
            [(0, -1), (0, 1)]
        };
        for (dx, dy) in flanks {
            let chair = Point::new(slot.point.x + dx, slot.point.y + dy);
            if occupied.contains(&chair) {
                continue;
            }
            let d = manhattan(player, chair);
            if r2_best.is_none_or(|(bd, _, _, _)| d < bd) {
                r2_best = Some((d, chair, chair, slot.point));
            }
        }
    }
    r2_best.map(|(_, stand, chair, table)| (stand, chair, Some(table)))
}

fn route_player_to_tile(exp: &mut Expedition, goal: Point) {
    let player = exp.world.player();
    if player == goal {
        exp.path.clear();
        return;
    }
    if let Some(route) = route_crossings(player, goal, false, |a, b| {
        exp.world.can_step_between(a, b)
            || exp.world.interaction_feature_between(a, b) == Some(Feature::Door)
    }) && !route.is_empty()
        && route.len() <= 32
    {
        exp.path = route;
    }
}

fn try_seat_leisure_diner(
    exp: &mut Expedition,
    motion: &mut ExplorerMotionOverride,
    telemetry: &mut ShowcaseTelemetry,
    seat: Option<(Point, Point, Option<Point>)>,
) -> bool {
    let Some((_, chair, table)) = seat else {
        return false;
    };
    let player = exp.world.player();
    if manhattan(player, chair) > 2 {
        return false;
    }
    let look = table.unwrap_or(chair);
    let dx = (look.x - chair.x) as f32;
    let dy = (look.y - chair.y) as f32;
    let yaw = if dx.abs() + dy.abs() > 0.01 {
        dx.atan2(dy)
    } else {
        0.0
    };
    let mut offset = Vec3::new(
        (chair.x - player.x) as f32 * 0.85,
        0.06,
        (chair.y - player.y) as f32 * 0.85,
    );
    if player == chair
        && let Some(tbl) = table
    {
        let tx = (tbl.x - chair.x) as f32;
        let ty = (tbl.y - chair.y) as f32;
        if (tx.abs() + ty.abs() - 1.0).abs() < 0.05 {
            // Pull 0.28 m onto the paired R2 dining chair cushion positioned 0.72 m from table center.
            offset.x += tx * 0.28;
            offset.z += ty * 0.28;
        }
    }
    exp.path.clear();
    motion.seated_pose = Some((yaw, offset));
    telemetry.custom_seated = true;
    true
}

fn active_venue_phrase(world: &sandbox_world::Sandbox) -> &'static str {
    let Some(plan) = world.active_building_plan() else {
        return "in the neighborhood";
    };
    if let sandbox_world::WorldSource::Region(region) = world.worldgen()
        && let Some(venue) = region.building_r2_venue(plan.id)
    {
        return match venue {
            worldgen::config::R2VenueKind::Restaurant => "at the neighborhood restaurant",
            worldgen::config::R2VenueKind::Gym => "at the community gym",
            worldgen::config::R2VenueKind::KaraokeLounge => "at the karaoke lounge",
            worldgen::config::R2VenueKind::PartyHall => "at the party hall",
            worldgen::config::R2VenueKind::SportsCourt => "at the sports court",
        };
    }
    match plan.kind {
        worldgen::BuildingKind::Hotel => "at the town hotel",
        worldgen::BuildingKind::Motel => "at the roadside motel",
        worldgen::BuildingKind::Shop => "at the local shop",
        worldgen::BuildingKind::Civic => "at the civic hall",
        _ => "nearby",
    }
}
