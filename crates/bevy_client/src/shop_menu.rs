//! Controller-first interactions at speaking distance. Attention, reach
//! and permission to stay belong to the occupied site. The prompt, current
//! row and reaction timer are local and end when the visitor walks away.
#[path = "shop_controls.rs"]
mod controls;
#[path = "shop_menu_ui.rs"]
mod ui;
use super::{Expedition, shop_encounter};
use bevy::prelude::*;
pub(crate) use controls::BagCommand;
use controls::{Controls, Focus, Intent};
use sandbox_world::{
    Sandbox,
    dialogue::DialogueAction,
    inhabitants::{
        Initiative, Neighbor, Reception,
        bonds::{
            Answer, Choice, Conversation, ConversationStamp, Options, PersonalReply, SocialAction,
            Topics,
        },
    },
    stock::ItemKind,
};
use worldgen::storeys::StoreyPosition;

pub(super) fn install(app: &mut App) {
    ui::install(app);
}

const IDLE_LIMIT: f32 = 13.;
const OPTIONS: usize = 4;

#[cfg(test)]
#[path = "shop_menu_tests.rs"]
mod tests;

#[derive(Default)]
pub(crate) struct Visit {
    controls: Controls,
    pub(crate) details: bool,
    pub(super) step: Option<(i32, i32)>,
    pub(super) consumed: bool,
    pub(super) bag: Option<BagCommand>,
    place: Option<StoreyPosition>,
    candidates: Vec<Neighbor>,
    stamp: Option<u64>,
    focus: Option<Neighbor>,
    noticed: Option<u64>,
    waiting: f32,
    card: Option<Card>,
    feedback: Option<Feedback>,
    responses: Vec<Rebuff>,
}

// A resident can keep walking or attending to work after the visitor
// dismisses a prompt, walks on, or selects someone else. These short-lived
// cues never own a position or authorize an interaction.
struct Rebuff {
    id: u64,
    elapsed: f32,
    walked: bool,
}

struct Card {
    person: Neighbor,
    name: String,
    line: String,
    row: usize,
    elapsed: f32,
    idle: f32,
    reply: Option<(f32, bool)>,
    book: Conversation,
    topics: Topics,
    page: usize,
    stamp: Option<ConversationStamp>,
    armed: Option<(SocialAction, f32)>,
    browsing: bool,
    personal: Option<(PersonalReply, f32)>,
}

struct Feedback {
    person: Neighbor,
    name: String,
    answer: Reception,
    elapsed: f32,
}

impl Card {
    fn options(&self) -> &Options {
        match self.page {
            1 => &self.book.friendship_options,
            2 => self
                .book
                .romance_options
                .as_ref()
                .or(self.book.boundary_options.as_ref())
                .unwrap_or(&self.book.talk),
            _ => &self.book.talk,
        }
    }

    fn page_count(&self) -> usize {
        if self.book.romance_options.is_some() || self.book.boundary_options.is_some() {
            3
        } else {
            2
        }
    }

    fn selected(&self) -> Choice {
        self.options().actions[self.row]
    }

    fn speech(&self) -> &str {
        match self.armed.map(|(a, _)| a) {
            Some(SocialAction::StepBack) if self.book.boundary_options.is_some() => {
                "Clear your past commitment? Your friendship will stay as it is."
            }
            Some(SocialAction::StepBack) => "End the romance? Your friendship will stay as it is.",
            Some(SocialAction::Partners) => "Ready to ask about becoming partners?",
            _ => &self.line,
        }
    }

    fn star(&self) -> Option<usize> {
        if self.browsing && self.selected().reason.is_some() {
            Some(self.row)
        } else {
            self.options().suggested
        }
    }

    fn browse(&mut self) -> bool {
        if self.armed.is_some() || self.hold().is_some() {
            return false;
        }
        let Some(row) = self.options().next_idea(self.browsing.then_some(self.row)) else {
            return false;
        };
        self.browsing = true;
        self.row = row;
        self.idle = 0.;
        true
    }

    fn move_cursor(&mut self, by: i8, tab: bool) {
        self.browsing = false;
        if tab {
            self.page = roll(self.page, by, self.page_count());
            // Don't put the cursor on "end the romance" on entry.
            self.row = usize::from(self.options().actions[0].action == SocialAction::StepBack);
        } else {
            self.row = roll(self.row, by, OPTIONS);
        }
        self.armed = None;
        self.idle = 0.;
    }

    fn sync(&mut self, world: &Sandbox, force: bool) -> bool {
        let Some(stamp) = world.conversation_stamp(self.person, self.topics) else {
            return false;
        };
        if !force && Some(stamp) == self.stamp {
            return true;
        }
        let Some(book) = world.conversation_options(self.person, self.topics) else {
            return false;
        };
        self.stamp = Some(stamp);
        self.refresh_book(book)
    }

    fn refresh_book(&mut self, book: Conversation) -> bool {
        let prev = self.selected().action;
        // A cooldown alone cannot end an accepted gesture. A fresh
        // change in health, disposition, eligibility or reach can.
        if self.hold().is_some() && book.release_hands {
            return false;
        }
        let changed = self.book.boundary_options.is_some() != book.boundary_options.is_some();
        self.book = book;
        if changed {
            // Neither a changed page nor the end of an old commitment
            // can inherit an invitation or a pending confirmation.
            self.browsing = false;
            self.armed = None;
            if self.book.boundary_options.is_some() {
                self.line = "It's good to talk.".into();
                self.personal = None;
                self.reply = None;
            }
        }
        if self.page >= self.page_count() || (self.page == 2 && changed) {
            self.page = 0;
            self.row = 0;
        } else if prev == SocialAction::Flirt && self.selected().action == SocialAction::StepBack {
            self.row = 1;
        }
        if self.selected().reason.is_none() || self.selected().action != prev {
            self.browsing = false;
        }
        if self.selected().lock.is_some() || self.selected().action != prev {
            self.armed = None;
        }
        true
    }

    fn hold(&self) -> Option<f32> {
        let (request, when) = self.personal?;
        let t = self.elapsed - when;
        (request.action == SocialAction::HoldHands && request.answer == Answer::Welcome && t < 2.9)
            .then_some(t)
    }

    fn ready(&self, index: usize) -> bool {
        self.hold().is_none()
            && self
                .options()
                .actions
                .get(index)
                .is_some_and(|a| a.lock.is_none())
    }

    // An extra, deliberate press for decisions that change a commitment.
    fn confirm(&mut self, action: SocialAction) -> bool {
        if !matches!(action, SocialAction::StepBack | SocialAction::Partners) {
            return true;
        }
        if let Some((a, t)) = self.armed
            && a == action
            && self.elapsed - t < 4.5
        {
            if self.elapsed - t < 0.32 {
                return false;
            }
            self.armed = None;
            return true;
        }
        self.armed = Some((action, self.elapsed));
        self.idle = 0.;
        false
    }
}

fn here(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

pub(crate) fn loaves(world: &Sandbox) -> u32 {
    world
        .inventory()
        .iter()
        .filter(|s| s.item == ItemKind::Bread)
        .map(|s| u32::from(s.quantity))
        .sum()
}

fn roll(index: usize, by: i8, n: usize) -> usize {
    (index as isize + isize::from(by)).rem_euclid(n as isize) as usize
}

impl Visit {
    pub(crate) fn open(&self) -> bool {
        self.card.is_some()
    }
    pub(crate) fn focus_on(&mut self, id: u64) {
        self.focus = self.candidates.iter().find(|n| n.id == id).copied();
    }
    fn prompted(&self) -> Option<Neighbor> {
        self.feedback.as_ref().map(|r| r.person).or(self.focus)
    }
    pub(crate) fn target(&self) -> Option<u64> {
        self.prompted().map(|person| person.id)
    }

    // Refresh can replace the person between the last visible prompt and
    // the press. Turning in place is harmless. A replacement gets a new call.
    fn call_target(&self, prior: Option<Neighbor>) -> Option<Neighbor> {
        self.focus
            .filter(|now| prior.is_none_or(|was| was.id == now.id && was.at == now.at))
    }
    pub(crate) fn has_ideas(&self) -> bool {
        self.card.as_ref().is_some_and(|c| {
            c.armed.is_none() && c.hold().is_none() && c.options().suggested.is_some()
        })
    }

    pub(crate) fn confirmable(&self) -> bool {
        self.card.as_ref().is_some_and(|c| c.ready(c.row))
    }

    pub(crate) fn hold(&self) -> Option<f32> {
        self.card.as_ref()?.hold()
    }

    pub(crate) fn hand_caption(&self) -> Option<(&str, &str)> {
        let c = self.card.as_ref()?;
        c.hold()?;
        Some((&c.name, &c.line))
    }

    pub(crate) fn personal_line(&self) -> Option<(PersonalReply, f32)> {
        let c = self.card.as_ref()?;
        let (a, t) = c.personal?;
        let elapsed = c.elapsed - t;
        (elapsed < 2.9).then_some((a, elapsed))
    }

    pub(crate) fn can_cycle(&self) -> bool {
        self.candidates.len() > 1
            || (self.rebuffed()
                && !self.candidates.is_empty()
                && self.candidates.iter().any(|n| Some(n.id) != self.target()))
    }
    pub(crate) fn has_feedback(&self) -> bool {
        self.feedback.is_some()
    }

    pub(crate) fn on_pad(&self) -> bool {
        self.controls.gamepad
    }

    pub(crate) fn rebuffed(&self) -> bool {
        self.feedback
            .as_ref()
            .is_some_and(|f| f.answer != Reception::Greeted)
    }

    /// An unacknowledged call never stages the resident for the camera.
    pub(crate) fn listener(&self) -> Option<(Neighbor, f32, bool)> {
        if let Some(c) = &self.card {
            return Some((c.person, c.elapsed, true));
        }
        let f = self.feedback.as_ref()?;
        (f.answer == Reception::Greeted).then_some((f.person, f.elapsed, false))
    }

    pub(crate) fn ignores(&self, id: u64) -> bool {
        self.responses.iter().any(|r| r.id == id) || (self.rebuffed() && self.target() == Some(id))
    }

    pub(crate) fn departure(&self, id: u64) -> Option<f32> {
        self.responses
            .iter()
            .find(|r| r.id == id && r.walked)
            .map(|r| r.elapsed)
    }

    fn reaction(&mut self, id: u64, answer: Reception) {
        if answer == Reception::Greeted {
            self.responses.retain(|r| r.id != id);
            return;
        }
        let walked = matches!(answer, Reception::Dismissed { stepped_away: true });
        if let Some(r) = self.responses.iter_mut().find(|r| r.id == id) {
            // Following and calling again cannot restart the same step.
            if walked {
                r.elapsed = 0.;
                r.walked = true;
            }
        } else {
            self.responses.push(Rebuff {
                id,
                elapsed: 0.,
                walked,
            });
        }
    }

    fn advance_reactions(&mut self, dt: f32) {
        self.responses.retain_mut(|r| {
            r.elapsed += dt;
            r.elapsed < 1.72
        });
    }

    pub(crate) fn greeting(&self, id: u64) -> Option<f32> {
        let (n, t, _) = self.listener()?;
        (id == n.id).then_some(t)
    }

    /// Elapsed time since an actual line, independent of menu movement.
    pub(crate) fn reply(&self) -> Option<(f32, bool)> {
        let c = self.card.as_ref()?;
        let (when, news) = c.reply?;
        let t = c.elapsed - when;
        (t < 1.90).then_some((t, news))
    }

    fn close(&mut self, world: &mut Sandbox) {
        self.feedback = None;
        self.card = None;
        self.details = false;
        self.controls.release();
        self.step = None;
        world.end_conversation();
    }

    fn refresh(&mut self, world: &Sandbox) {
        let at = here(world);
        if self.place != Some(at) {
            self.place = Some(at);
            self.details = false;
            self.feedback = None;
            self.stamp = None;
            self.focus = None;
            self.noticed = None;
            self.waiting = 0.;
        }
        let tick = world.inhabitant_tick();
        if self.stamp == Some(tick) {
            return;
        }
        self.stamp = Some(tick);
        self.candidates = world.conversation_neighbors();
        self.focus = self
            .focus
            .and_then(|p| {
                self.candidates
                    .iter()
                    .find(|n| n.id == p.id && n.at == p.at)
                    .copied()
            })
            .or_else(|| self.candidates.first().copied());
    }
}

pub(crate) fn cancel(exp: &mut Expedition) {
    if exp.visit.open() {
        exp.camera_snap = true;
        exp.bread.beat = None;
    }
    exp.visit.close(&mut exp.world);
}

fn announce(exp: &mut Expedition, person: Neighbor, answer: Reception) {
    let name = exp.world.resident_name(person.id);
    exp.status = match answer {
        Reception::Greeted => format!("{name} noticed you."),
        Reception::Ignored => format!("{name} doesn't respond."),
        Reception::Dismissed { stepped_away: true } => format!("{name} stepped away."),
        Reception::Dismissed {
            stepped_away: false,
        } => format!("{name} doesn't want to talk."),
    };
    if answer != Reception::Greeted {
        // Keep the identity even after stepping away. A quick U or G
        // must never address a different person who stayed behind.
        exp.bread.select(here(&exp.world), person.id);
        exp.visit.details = false;
    }
    exp.visit.reaction(person.id, answer);
    exp.visit.feedback = Some(Feedback {
        person,
        name,
        answer,
        elapsed: 0.,
    });
    exp.visit.noticed = Some(person.id);
    exp.visit.stamp = None;
}

fn greet(exp: &mut Expedition, person: Neighbor) {
    exp.visit.details = false;
    let Some(reply) = exp.world.approach_neighbor(person, Initiative::Call) else {
        exp.status = "They moved away.".to_owned();
        exp.visit.stamp = None;
        return;
    };
    if reply != Reception::Greeted {
        exp.visit.card = None;
        announce(exp, person, reply);
        return;
    }
    exp.visit.reaction(person.id, reply);
    let name = exp.world.resident_name(person.id);
    let period = exp.world.world_clock().minute_of_day;
    let greeting = match period {
        300..720 => "Good morning.",
        720..1020 => "Good afternoon.",
        _ => "Good evening.",
    };
    exp.visit.noticed = Some(person.id);
    let elapsed = exp
        .visit
        .feedback
        .take()
        .filter(|f| f.person.id == person.id && f.answer == Reception::Greeted)
        .map_or(0., |f| f.elapsed);
    let topics = Topics::default();
    let Some(book) = exp.world.conversation_options(person, topics) else {
        cancel(exp);
        exp.status = "They have moved on.".into();
        return;
    };
    use sandbox_world::inhabitants::bonds::{Friendship, Romance};
    let greeting = match (book.friendship, book.romance) {
        (_, Romance::Partners) if book.romance_options.is_some() => "Hey, you. Glad you're here.",
        (Friendship::Close, _) => "There you are. How have you been?",
        (Friendship::Friends, _) => "Hey! It's good to see you.",
        (Friendship::Familiar, _) => "Good to see you again.",
        _ => greeting,
    };
    exp.visit.card = Some(Card {
        person,
        name: name.clone(),
        line: greeting.into(),
        row: 0,
        elapsed,
        idle: 0.,
        reply: None,
        topics,
        book,
        page: 0,
        stamp: exp.world.conversation_stamp(person, topics),
        armed: None,
        browsing: false,
        personal: None,
    });
    exp.bread.select(here(&exp.world), person.id);
    exp.path.clear();
    exp.camera_snap = true;
    // The HUD keeps its last event after the card closes. Liveness
    // belongs to the card and the simulation, never to that string.
    exp.status = format!("{name} greeted you.");
}

// Follow the stable identity and the actual square until the press commits.
// This also catches a restore which recycled the old dense agent slot.
fn choose(exp: &mut Expedition) {
    let Some(c) = exp.visit.card.as_mut() else {
        return;
    };
    let person = c.person;
    let action = c.selected().action;
    // A hot key or an old preview is never authority to ask a different
    // question, spend newly acquired stock, or address another person.
    let was_ready = c.ready(c.row);
    if !c.sync(&exp.world, true) {
        cancel(exp);
        exp.status = "They have moved on.".into();
        return;
    }
    if !was_ready || action != c.selected().action || !c.ready(c.row) || !c.confirm(action) {
        return;
    }
    c.browsing = false;
    c.idle = 0.;
    c.personal = None;
    match action {
        SocialAction::Goodbye => {
            exp.status = format!("Said goodbye to {}.", c.name);
            cancel(exp);
            return;
        }
        SocialAction::Bread => {
            exp.bread.select(here(&exp.world), person.id);
            let result = shop_encounter::address(exp, false);
            if let Some(c) = exp.visit.card.as_mut() {
                c.line = match result {
                    Ok(status) => {
                        exp.status = status.clone();
                        exp.bread.beat.as_ref().map_or(status, |b| b.line().into())
                    }
                    Err(msg) => msg.into(),
                };
                c.reply = None;
            }
        }
        SocialAction::Chat | SocialAction::News => {
            let Some(agent) = exp
                .world
                .agent_store()
                .slot_for_stable_id(person.id)
                .filter(|id| exp.world.agent_position(*id) == person.at)
            else {
                cancel(exp);
                return;
            };
            let news = action == SocialAction::News;
            let outcome = exp.world.execute_dialogue_action(
                agent,
                if news {
                    DialogueAction::AskRumors
                } else {
                    DialogueAction::Converse
                },
            );
            c.line = if !outcome.accepted {
                c.reply = None;
                outcome.summary.clone()
            } else {
                c.reply = Some((c.elapsed, news));
                if news {
                    c.topics.asked_news = true;
                    outcome
                        .rumors
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Nothing new that I've heard.".into())
                } else {
                    c.topics.chatted = true;
                    "It's nice to have a moment to talk.".into()
                }
            };
            exp.status = outcome.summary;
            crate::sound(exp, crate::footfall_audio::Cue::DialogueMurmur);
        }
        _ => {
            if let Some(reply) = exp.world.ask_personal(person, action) {
                c.line = reply.words.into();
                c.reply = Some((c.elapsed, false));
                c.personal = Some((reply, c.elapsed));
                exp.status = format!("{}  “{}”", c.name, c.line);
                crate::sound(exp, crate::footfall_audio::Cue::DialogueMurmur);
            }
        }
    }
    if exp
        .visit
        .card
        .as_mut()
        .is_some_and(|c| !c.sync(&exp.world, true))
    {
        cancel(exp);
    }
}

/// A shortcut may skip the presentation of a polite greeting. It cannot
/// turn a refusal to engage into consent, including via the bag or K.
pub(crate) fn willing(exp: &mut Expedition, id: u64) -> bool {
    if !shop_encounter::in_shop(exp) {
        return true;
    }
    if exp
        .visit
        .feedback
        .as_ref()
        .is_some_and(|r| r.person.id == id && r.answer != Reception::Greeted)
    {
        return false;
    }
    if exp.world.listening_to_player().is_some_and(|p| p.id == id) {
        return true;
    }
    let Some(n) = exp
        .world
        .conversation_neighbors()
        .into_iter()
        .find(|p| p.id == id)
    else {
        return false;
    };
    match exp.world.approach_neighbor(n, Initiative::Call) {
        Some(Reception::Greeted) => {
            exp.visit.reaction(id, Reception::Greeted);
            exp.world.end_conversation();
            true
        }
        Some(reply) => {
            announce(exp, n, reply);
            false
        }
        None => false,
    }
}

pub(super) fn input(exp: &mut Expedition, ctx: &super::InputContext) -> bool {
    if !shop_encounter::in_shop(exp) {
        if exp.visit.place.is_some() {
            cancel(exp);
            exp.visit = Visit::default();
        }
        // Keep walking across the threshold in ordinary play. Menus and
        // actions stay local to their venue.
        if exp.ordinary_play
            && exp.proc_interior.is_none()
            && exp.door_transfer.is_none()
            && exp.world.held_stretcher().is_none()
            && !ctx.inventory.as_deref().is_some_and(|s| s.open)
            && let Intent::Step(dx, dy) = exp.visit.controls.read(&ctx.keys, &ctx.pads, Focus::Walk)
        {
            exp.visit.step = Some((dx, dy));
        }
        return false;
    }
    let keys = &ctx.keys;
    if exp.door_transfer.is_some() || exp.world.held_stretcher().is_some() {
        cancel(exp);
        return false;
    }
    if ctx.inventory.as_deref().is_some_and(|s| s.open) {
        // The bag owns the pad until close. Allow keyboard travel and the
        // existing inventory shortcuts without also activating the world.
        let intent = exp.visit.controls.read(keys, &ctx.pads, Focus::Bag);
        match intent {
            Intent::Cancel | Intent::Disconnected => {
                exp.visit.bag = Some(BagCommand::Toggle);
                return true;
            }
            Intent::Bag(action) => {
                exp.visit.bag = Some(action);
                return true;
            }
            _ => {
                return keys.any_just_pressed([
                    KeyCode::KeyK,
                    KeyCode::KeyN,
                    KeyCode::KeyO,
                    KeyCode::Enter,
                    KeyCode::NumpadEnter,
                ]);
            }
        }
    }
    let open = exp.visit.open();
    let intent = exp.visit.controls.read(
        keys,
        &ctx.pads,
        if open {
            Focus::Conversation
        } else {
            Focus::Walk
        },
    );
    let moving = keys.any_pressed([KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]);
    if moving || keys.any_just_pressed([KeyCode::KeyV, KeyCode::KeyI]) {
        if open || exp.visit.feedback.is_some() || exp.visit.details {
            cancel(exp);
        }
        return false;
    }
    if open {
        exp.visit.consumed = true;
        if matches!(intent, Intent::Cancel | Intent::Disconnected) {
            cancel(exp);
            return true;
        }
        if exp.bread.beat.is_some() || exp.visit.hold().is_some() {
            return true;
        }
        match intent {
            Intent::Idea => {
                // Refresh before highlighting. Only Activate can commit a
                // transaction, regardless of a simultaneous face button.
                if let Some(c) = exp.visit.card.as_mut() {
                    if !c.sync(&exp.world, true) {
                        cancel(exp);
                    } else if c.browse() {
                        crate::sound(exp, crate::footfall_audio::Cue::UiTick);
                    }
                }
            }
            Intent::Activate => choose(exp),
            Intent::Choose(by) | Intent::Next(by) => {
                if let Some(card) = exp.visit.card.as_mut() {
                    card.move_cursor(by, matches!(intent, Intent::Next(_)));
                    crate::sound(exp, crate::footfall_audio::Cue::UiTick);
                }
            }
            _ => {}
        }
        return true;
    }
    if let Intent::Step(dx, dy) = intent {
        exp.visit.step = Some((dx, dy));
        return false;
    }
    if exp.bread.beat.is_some()
        || exp
            .shelf_reach
            .as_ref()
            .is_some_and(|r| r.pickup(&exp.world).is_some())
        || exp.wall_transfer.is_some()
    {
        return false;
    }
    if keys.any_just_pressed([KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyK])
        && !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    {
        let k = keys.just_pressed(KeyCode::KeyK);
        if k && (exp.visit.rebuffed()
            || ctx
                .hud
                .as_deref()
                .is_some_and(|v| v.0 == Visibility::Hidden))
        {
            exp.visit.consumed = true;
            return true;
        }
        let reveal = k && !exp.visit.details;
        if exp.visit.feedback.is_some() {
            exp.visit.close(&mut exp.world);
        }
        exp.visit.details = true;
        if reveal {
            exp.visit.consumed = true;
            exp.status = "Opened the shop actions.".into();
            return true;
        }
        return false;
    }
    if intent == Intent::None {
        return false;
    }
    let prior = exp.visit.prompted();
    exp.visit.refresh(&exp.world);
    match intent {
        Intent::Activate => {
            // Until the reply clears, A still refers to the person on
            // screen. Never redirect a second press to their neighbor.
            if exp.visit.rebuffed() {
                exp.visit.consumed = true;
                return true;
            }
            if let Some(n) = exp.visit.call_target(prior) {
                greet(exp, n);
            } else if prior.is_some() {
                exp.visit.close(&mut exp.world);
                exp.visit.waiting = 0.;
                exp.status = "They moved away. Check who's nearby.".into();
            } else {
                exp.status = "Stand beside someone to talk.".into();
            }
        }
        Intent::Next(by) => {
            let v = &mut exp.visit;
            if v.candidates.is_empty() {
                return false;
            }
            let i = v
                .candidates
                .iter()
                .position(|n| Some(*n) == v.focus)
                .unwrap_or(0);
            let person = v.candidates[roll(i, by, v.candidates.len())];
            v.close(&mut exp.world);
            v.focus = Some(person);
            v.noticed = Some(person.id);
            exp.bread.select(here(&exp.world), person.id);
            exp.status = format!("Selected {}.", exp.world.resident_name(person.id));
        }
        Intent::Bag(BagCommand::Toggle) => {
            cancel(exp);
            exp.visit.bag = Some(BagCommand::Toggle);
            return true;
        }
        Intent::Buy => {
            crate::gameplay::counter_action(exp, crate::Shortcut::BuyBread, &ctx.shelves, false)
        }
        Intent::View => super::switch_view(exp),
        Intent::Cancel | Intent::Disconnected => cancel(exp),
        _ => return false,
    }
    exp.visit.consumed = true;
    true
}

/// Update after the clock and actual step. A nod from a passerby never
/// opens the menu, steers the camera or chooses a transaction on its own.
pub(super) fn update(
    time: Res<Time>,
    mut expedition: ResMut<Expedition>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    inventory: Option<Res<crate::gameplay::InventoryPanel>>,
) {
    let exp = &mut *expedition;
    let dt = time.delta_secs();
    exp.visit.advance_reactions(dt);
    let blocked =
        inventory.is_some_and(|i| i.open) || crate::region_map_ui::is_open(map.as_deref());
    // A real panel or a reply can interrupt the last lowering motion.
    // Never hide the controls of an open bag or an acknowledged request.
    if (blocked
        || exp.visit.open()
        || exp.visit.feedback.is_some()
        || exp.visit.details
        || exp.visit.consumed)
        && exp
            .shelf_reach
            .as_ref()
            .is_some_and(|r| r.presentation(&exp.world).is_some_and(|(_, t)| t >= 1.))
    {
        exp.shelf_reach = None;
        exp.camera_snap = true;
    }
    if !shop_encounter::in_shop(exp)
        || blocked
        || exp.desk_draft.is_some()
        || exp.door_transfer.is_some()
    {
        if exp.visit.place.is_some() {
            cancel(exp);
            exp.visit.place = None;
            exp.visit.focus = None;
        }
        return;
    }
    let v = &mut exp.visit;
    if let Some(c) = v.card.as_mut() {
        let previous_hold = c.hold();
        c.elapsed += dt;
        if c.armed.is_some_and(|(_, t)| c.elapsed - t >= 4.5) {
            c.armed = None;
        }
        if exp.bread.beat.is_none() {
            c.idle += dt;
        }
        if c.idle >= IDLE_LIMIT || !c.sync(&exp.world, false) {
            cancel(exp);
            exp.status = "Conversation ended.".into();
        } else if exp.is_archviz()
            && previous_hold.is_some_and(|t| t < 0.41)
            && exp.visit.hold().is_some_and(|t| (0.41..0.66).contains(&t))
        {
            crate::sound(exp, crate::footfall_audio::Cue::ClothRustle);
        }
        return;
    }
    if exp.bread.beat.is_some()
        || exp
            .shelf_reach
            .as_ref()
            .is_some_and(|r| r.presentation(&exp.world).is_some())
        || !exp.path.is_empty()
        || exp.wall_transfer.is_some()
    {
        if v.feedback.is_some() {
            v.close(&mut exp.world);
        }
        v.waiting = 0.;
        return;
    }
    v.refresh(&exp.world);
    if let Some(f) = v.feedback.as_mut() {
        f.elapsed += dt;
        if f.elapsed >= 1.72
            || (f.answer == Reception::Greeted
                && exp
                    .world
                    .listening_to_player()
                    .is_none_or(|p| p.id != f.person.id))
        {
            v.close(&mut exp.world);
        }
        return;
    }
    if v.details || exp.step_cooldown > 0. {
        v.waiting = 0.;
        return;
    }
    v.waiting += dt;
    if let Some(n) = v.focus
        && n.noticed
        && v.noticed != Some(n.id)
        && v.waiting >= 0.18
    {
        v.noticed = Some(n.id);
        if exp.world.approach_neighbor(n, Initiative::Notice) == Some(Reception::Greeted) {
            announce(exp, n, Reception::Greeted);
        }
    }
}
