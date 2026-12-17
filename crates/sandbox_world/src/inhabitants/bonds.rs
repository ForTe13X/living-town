//! Personal ties to a resident belong to the simulated world. A public
//! greeting never grants a personal action. The current turn, the caller's
//! position and the other person's reply are always checked again.
use super::{
    Activity, CONVERSATION_TICKS, LifeState, Neighbor, Reception, Sandbox, Temperament, identity,
    plan,
};
use crate::{
    agents::AgentId,
    commonsense::{ActionClass, EvalInput, default_diagram},
    needs::NeedsPacked,
    relations::{RichRelationEdge, RoleBond},
    stock::ItemKind,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Friendship {
    #[default]
    New,
    Familiar,
    Friends,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Romance {
    #[default]
    None,
    Interested,
    Mutual,
    Partners,
    // A personal boundary. More compliments or a reload cannot remove it.
    FriendsOnly,
}

// The rich relation graph is bounded and can evict an edge. Keep explicit
// milestones and boundaries in a sparse, ordered record by resident identity.
// A new instance exists only for a person who actually answered a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bond {
    friendship: Friendship,
    romance: Romance,
    last_request: u64,
    declined: bool,
    #[serde(default)]
    earned: Credit,
}

// Highest accepted romantic milestone. Saved separately so returning to
// a former partner cannot award the same social credit twice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Credit {
    #[default]
    None,
    Interest,
    Mutual,
    Partners,
}

impl Romance {
    fn credit(self) -> Credit {
        match self {
            Self::Interested => Credit::Interest,
            Self::Mutual => Credit::Mutual,
            Self::Partners => Credit::Partners,
            Self::None | Self::FriendsOnly => Credit::None,
        }
    }
}

impl Bond {
    fn remaining(self, now: u64) -> u64 {
        let period = if self.declined {
            2 * CONVERSATION_TICKS
        } else {
            CONVERSATION_TICKS
        };
        period.saturating_sub(now.saturating_sub(self.last_request))
    }

    fn respond(&mut self, reply: PersonalReply, now: u64) -> Option<(u8, i8, i8)> {
        use SocialAction::*;
        // Ending a relationship is always available. Do not shorten an
        // outstanding refusal by stepping back immediately afterwards.
        if reply.action != StepBack || self.remaining(now) <= CONVERSATION_TICKS {
            self.last_request = now;
            self.declined = reply.answer != Answer::Welcome;
        }
        // Include the active milestone when loading an earlier record.
        self.earned = self.earned.max(self.romance.credit());
        if reply.answer == Answer::FriendsOnly {
            self.romance = Romance::FriendsOnly;
        }
        if reply.answer != Answer::Welcome {
            return None;
        }
        let gain = match reply.action {
            AskDay => {
                self.friendship = Friendship::Familiar;
                return Some((6, 4, 2));
            }
            Encourage => {
                self.friendship = Friendship::Friends;
                return Some((6, 6, 4));
            }
            Confide => {
                self.friendship = Friendship::Close;
                return Some((4, 7, 3));
            }
            Flirt => {
                self.romance = Romance::Interested;
                (5, 3, 6)
            }
            Feelings => {
                self.romance = Romance::Mutual;
                (5, 4, 6)
            }
            Partners => {
                self.romance = Romance::Partners;
                (3, 5, 6)
            }
            StepBack => {
                self.romance = Romance::None;
                return None;
            }
            _ => return None,
        };
        let next = self.romance.credit();
        let first_time = next > self.earned;
        self.earned = self.earned.max(next);
        first_time.then_some(gain)
    }
}

impl LifeState {
    pub(super) fn validate_bonds(&self, seed: u64) -> Result<(), String> {
        if self.bonds.is_empty() {
            return Ok(());
        }
        if self.bonds.values().any(|b| b.last_request > self.clock) {
            return Err("future relationship event".into());
        }
        let mut found = 0;
        for s in &self.sites {
            for slot in 0..s.people.len() {
                let id = identity(seed, s.address, slot);
                found += usize::from(self.bonds.contains_key(&id));
            }
        }
        if found != self.bonds.len() {
            return Err("unknown relationship participant".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocialAction {
    Chat,
    Bread,
    News,
    Goodbye,
    AskDay,
    Encourage,
    Confide,
    Advice,
    Flirt,
    Feelings,
    HoldHands,
    Partners,
    StepBack,
}

impl SocialAction {
    pub fn romantic(self) -> bool {
        matches!(
            self,
            Self::Flirt | Self::Feelings | Self::HoldHands | Self::Partners | Self::StepBack
        )
    }
    fn personal(self) -> bool {
        !matches!(self, Self::Chat | Self::Bread | Self::News | Self::Goodbye)
    }
    fn tag(self) -> &'static str {
        use SocialAction::*;
        match self {
            Chat => "Chat",
            Bread => "OfferBread",
            News => "AskNews",
            Goodbye => "Goodbye",
            AskDay => "AskDay",
            Encourage => "Encourage",
            Confide => "Confide",
            Advice => "SeekAdvice",
            Flirt => "Flirt",
            Feelings => "ShareFeelings",
            HoldHands => "HoldHands",
            Partners => "BecomePartners",
            StepBack => "StepBack",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    FirstMeeting,
    Hungry,
    HasNews,
    Busy,
    Familiar,
    Friend,
    Trust,
    Support,
    Interest,
    Mutual,
    Partners,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    Done,
    Empty,
    NotHere,
    TalkFirst,
    MeetAgain,
    EarnTrust,
    Later,
    AdultsOnly,
    FriendsOnly,
    FreeHands,
    AtWork,
    AskDay,
    Encourage,
    Confide,
    Flirt,
    Feelings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub action: SocialAction,
    pub lock: Option<Lock>,
    pub reason: Option<Reason>,
    /// Recommendation is optional. Hard failures and unprompted actions
    /// retain no score even when the environment is otherwise favourable.
    pub score_ml: Option<i32>,
    pub environment_ml: i32,
    pub first_failed_axiom: Option<u16>,
    pub hard_violations: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub actions: [Choice; 4],
    pub suggested: Option<usize>,
}

impl Options {
    // Keep display order even on ties. Reject a stale or unavailable
    // starting point and pick the current best row again.
    fn leading(actions: &[Choice; 4], after: Option<usize>) -> Option<usize> {
        let key = |i: usize| {
            let c = actions.get(i)?;
            if c.lock.is_some() || c.hard_violations != 0 || c.reason.is_none() {
                return None;
            }
            Some((c.score_ml?, std::cmp::Reverse(i)))
        };
        let previous = after.and_then(key);
        (0..actions.len())
            .filter_map(key)
            .filter(|&rank| previous.is_none_or(|prior| rank < prior))
            .max()
            .map(|(_, std::cmp::Reverse(row))| row)
    }

    /// Inspect the next recommendation, wrapping to the best after the last.
    /// No reordering, simulation mutation or allocation on a button press.
    pub fn next_idea(&self, after: Option<usize>) -> Option<usize> {
        Self::leading(&self.actions, after)
            .or_else(|| after.and_then(|_| Self::leading(&self.actions, None)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub friendship: Friendship,
    pub romance: Romance,
    pub talk: Options,
    pub friendship_options: Options,
    pub romance_options: Option<Options>,
    /// If eligibility has changed, keep a way out of a previous commitment
    /// without presenting a single romantic invitation.
    pub boundary_options: Option<Options>,
    /// Veto only. This can stop an accepted gesture, never start one.
    pub release_hands: bool,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Topics {
    pub chatted: bool,
    pub asked_news: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Welcome,
    Later,
    FriendsOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersonalReply {
    pub action: SocialAction,
    pub answer: Answer,
    pub words: &'static str,
}

// The inputs that can change while a menu is open. Collect them once
// before doing any room queries or evaluating the compiled axioms.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Pair {
    actor: AgentId,
    player: u64,
    id: u64,
    tick: u64,
    relationship: Option<RichRelationEdge>,
    personal: Option<Bond>,
    needs: NeedsPacked,
    stance: Activity,
    available: bool,
    has_bread: bool,
    wants_bread: bool,
    free_hands: bool,
    adults: bool,
    related: bool,
    has_news: bool,
    topics: Topics,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConversationStamp {
    pair: Pair,
    at: super::StoreyPosition,
    ages: [u8; 2],
    conditions: [crate::needs::ConditionFlags; 2],
    seated: bool,
    household: bool,
    minute: u16,
    stock: u64,
}

struct Context {
    pair: Pair,
    scene: EvalInput<'static>,
    meal: EvalInput<'static>,
}

impl Pair {
    fn bond(&self) -> Bond {
        self.personal.unwrap_or_default()
    }

    fn prerequisites(&self, a: SocialAction) -> Option<Lock> {
        use SocialAction::*;
        let b = self.bond();
        let romantic = matches!(
            b.romance,
            Romance::Interested | Romance::Mutual | Romance::Partners
        );
        match a {
            Chat => return self.topics.chatted.then_some(Lock::Done),
            News => return self.topics.asked_news.then_some(Lock::Done),
            Bread => return (!self.has_bread).then_some(Lock::Empty),
            Goodbye => return None,
            // Never require good standing or a fresh interval to step back.
            StepBack => return (!romantic).then_some(Lock::Done),
            _ => {}
        }
        if !self.available {
            return Some(Lock::Later);
        }
        if a.romantic() {
            if !self.adults {
                return Some(Lock::AdultsOnly);
            }
            if self.related || b.romance == Romance::FriendsOnly {
                return Some(Lock::FriendsOnly);
            }
            if self.stance == Activity::Working {
                return Some(Lock::AtWork);
            }
        }
        let Some(edge) = self.relationship else {
            return Some(Lock::TalkFirst);
        };
        if edge.last_tick > self.tick
            || edge.trust < 0
            || edge.affection < 0
            || edge.role_bond == RoleBond::Rival
        {
            return Some(Lock::EarnTrust);
        }
        let known = edge.familiarity;
        let trust = edge.trust;
        let affection = edge.affection;
        match a {
            AskDay if b.friendship != Friendship::New => Some(Lock::Done),
            AskDay if known < 10 || trust < 6 => Some(Lock::TalkFirst),
            Encourage if b.friendship == Friendship::New => Some(Lock::AskDay),
            Encourage if b.friendship != Friendship::Familiar => Some(Lock::Done),
            Encourage if known < 15 || trust < 10 => Some(Lock::MeetAgain),
            Confide if b.friendship == Friendship::Close => Some(Lock::Done),
            Confide if b.friendship != Friendship::Friends => Some(Lock::Encourage),
            Confide if known < 22 || trust < 16 => Some(Lock::EarnTrust),
            Advice if b.friendship != Friendship::Close => Some(Lock::Confide),
            Advice if trust < 16 => Some(Lock::EarnTrust),
            Flirt if romantic => Some(Lock::Done),
            Flirt if known < 17 || trust < 10 || affection < 12 => Some(Lock::MeetAgain),
            Feelings if !romantic => Some(Lock::Flirt),
            Feelings if b.romance != Romance::Interested => Some(Lock::Done),
            Feelings if known < 22 || affection < 18 || trust < 13 => Some(Lock::EarnTrust),
            HoldHands | Partners if !matches!(b.romance, Romance::Mutual | Romance::Partners) => {
                Some(Lock::Feelings)
            }
            HoldHands if !self.free_hands => Some(Lock::FreeHands),
            HoldHands if affection < 18 || trust < 13 => Some(Lock::EarnTrust),
            Partners if b.romance == Romance::Partners => Some(Lock::Done),
            Partners if affection < 26 || trust < 19 => Some(Lock::EarnTrust),
            _ => None,
        }
    }

    fn access(&self, a: SocialAction) -> Option<Lock> {
        let miss = self.prerequisites(a);
        if miss.is_some() || !a.personal() || a == SocialAction::StepBack {
            return miss;
        }
        if self.personal.is_some_and(|b| b.remaining(self.tick) > 0) {
            return Some(Lock::Later);
        }
        None
    }

    fn preference(&self, action: SocialAction) -> Option<(Reason, i32)> {
        use SocialAction::*;
        let stressed =
            self.needs.stress >= 60 || self.needs.fatigue >= 75 || self.needs.morale < 38;
        let working = self.stance == Activity::Working;
        if action == Bread
            && self.wants_bread
            && self.needs.hunger >= 80
            && !stressed
            && self.needs.health > 25
        {
            return Some((Reason::Hungry, 1980));
        }
        // A reserved person can welcome conversation while being
        // uncomfortable with a personal question. Leave the choice available.
        if action.personal() && self.not_now() {
            return None;
        }
        // Stable, integer scores. A label never shifts a controller binding.
        // Declining to recommend an offer leaves it available to ask about.
        if !self.available || stressed || working && self.topics.chatted {
            return (action == Goodbye).then_some((Reason::Busy, 1600));
        }
        match action {
            // Being willing to take another helping is a lower bar than
            // looking hungry. A small appetite alone should not crowd out
            // a new story or immediately renew the suggestion after a meal.
            Bread if self.wants_bread && self.needs.hunger >= 30 => {
                Some((Reason::Hungry, 565 + i32::from(self.needs.hunger) * 9))
            }
            News if self.has_news => Some((Reason::HasNews, 930)),
            Chat if self.relationship.is_none() => Some((Reason::FirstMeeting, 1070)),
            Chat => Some((Reason::Familiar, 620)),
            AskDay => Some((Reason::Familiar, 560)),
            Encourage => Some((Reason::Support, 710)),
            Confide => Some((Reason::Trust, 720)),
            Advice => Some((Reason::Friend, 560)),
            // Only return a romance hint on a deliberately opened romance
            // page. Contact always requires a separate, unprompted choice.
            Flirt => Some((Reason::Interest, 400)),
            Feelings => Some((Reason::Mutual, 520)),
            Partners => Some((Reason::Partners, 580)),
            _ => None,
        }
    }
}

impl Context {
    fn choice(&self, action: SocialAction) -> Choice {
        let mut lock = self.pair.access(action);
        let input = EvalInput {
            action: action.tag(),
            action_class: if matches!(
                action,
                SocialAction::Goodbye | SocialAction::Bread | SocialAction::StepBack
            ) {
                ActionClass::Other
            } else {
                ActionClass::Leisure
            },
            ..self.scene
        };
        let meal = (action == SocialAction::Bread && self.pair.wants_bread && self.pair.has_bread)
            .then_some(&self.meal);
        let preference = self.pair.preference(action).filter(|_| lock.is_none());
        let score = default_diagram().score_intent(&input, meal, preference.map(|v| v.1));
        // The caller sees the actual action. A repair that changes the
        // fixture, garment or intent must never act in the player's place.
        if lock.is_none()
            && score.violations > 0
            && !matches!(action, SocialAction::Goodbye | SocialAction::StepBack)
        {
            lock = Some(Lock::NotHere);
        }
        Choice {
            action,
            lock,
            reason: preference.filter(|_| score.total_ml.is_some()).map(|t| t.0),
            score_ml: score.total_ml,
            environment_ml: score.soft_ml,
            first_failed_axiom: score.first_failure,
            hard_violations: score.violations,
        }
    }

    fn rank(&self, rows: [SocialAction; 4]) -> Options {
        let actions = rows.map(|a| self.choice(a));
        let suggested = Options::leading(&actions, None);
        Options { actions, suggested }
    }

    fn menu(&self) -> Conversation {
        use SocialAction::*;
        let b = self.pair.bond();
        let first = if matches!(
            b.romance,
            Romance::Interested | Romance::Mutual | Romance::Partners
        ) {
            StepBack
        } else {
            Flirt
        };
        let romance_options =
            (self.pair.adults && !self.pair.related && b.romance != Romance::FriendsOnly)
                .then(|| self.rank([first, Feelings, HoldHands, Partners]));
        // Never copy an old page from the saved relationship. If the
        // current records forbid romance, display only a neutral way out.
        let talk = self.rank([Chat, Bread, News, Goodbye]);
        let boundary_options = (first == StepBack && romance_options.is_none()).then(|| {
            let [chat, _, news, goodbye] = talk.actions;
            Options {
                actions: [chat, news, self.choice(StepBack), goodbye].map(|row| Choice {
                    // No recommendations on a page for setting a boundary.
                    reason: None,
                    score_ml: None,
                    ..row
                }),
                suggested: None,
            }
        });
        Conversation {
            friendship: b.friendship,
            romance: b.romance,
            release_hands: self.pair.prerequisites(HoldHands).is_some()
                || self.pair.not_now()
                || romance_options
                    .as_ref()
                    .is_none_or(|options| options.actions[2].hard_violations > 0),
            talk,
            friendship_options: self.rank([AskDay, Encourage, Confide, Advice]),
            romance_options,
            boundary_options,
        }
    }
}

impl Pair {
    fn not_now(&self) -> bool {
        let reserved = crate::ai::traits::Traits::from_stable_id(self.id).sociability < -48;
        self.needs.morale < 38
            || self.needs.stress >= 60
            || self.needs.fatigue >= 75
            || (reserved && self.relationship.is_none_or(|e| e.trust < 14))
    }

    fn reply(&self, action: SocialAction) -> PersonalReply {
        use SocialAction::*;
        let reply = |answer, words| PersonalReply {
            action,
            answer,
            words,
        };
        if action == StepBack {
            return reply(Answer::Welcome, "Of course. We can leave things there.");
        }
        if self.not_now() {
            return reply(
                Answer::Later,
                if self.needs.fatigue >= 75 {
                    "I'm worn out. Could we talk another day?"
                } else {
                    "I'm a bit distracted. Another time?"
                },
            );
        }
        if action == Flirt {
            // A stable preference for the pair, independent of the friendship
            // track. Repeated calls or reloading never reroll this answer.
            if plan::mix(self.id ^ self.player.rotate_left(13)).is_multiple_of(7) {
                return reply(
                    Answer::FriendsOnly,
                    "I like talking to you. Just as friends, though.",
                );
            }
        }
        let words = match action {
            AskDay => match self.stance {
                Activity::Eating => "First quiet minute I've had. How about you?",
                Activity::Working => "Busy. I'm glad you stopped by.",
                Activity::Resting => "A little tired. It feels good to sit down.",
                _ => match Temperament::for_id(self.id) {
                    Temperament::Steady => "Quiet so far. I like it that way.",
                    Temperament::Easygoing => "Better now there's someone to talk to.",
                    Temperament::Industrious => "Still a few things to do. I'm getting there.",
                },
            },
            Encourage => "I needed to hear that. Thanks, friend.",
            Confide => "I hear you. This stays between us.",
            Advice => match Temperament::for_id(self.id) {
                Temperament::Steady => "Sleep on it. I'll listen in the morning.",
                Temperament::Easygoing => "Try telling them what you just told me.",
                Temperament::Industrious => "Pick one thing you can do today. Start there.",
            },
            Flirt => "Is that your way of flirting? I like it.",
            Feelings => "I was hoping you'd say that. I feel it too.",
            HoldHands => "Yes. Give me your hand.",
            Partners => "I'd like that. Let's be together.",
            _ => unreachable!("only personal requests can reach this point"),
        };
        reply(Answer::Welcome, words)
    }

    fn record(self, world: &mut Sandbox, reply: PersonalReply) {
        use SocialAction::*;
        let mut b = self.bond();
        let gains = b.respond(reply, self.tick);
        if reply.answer == Answer::Welcome {
            if let Some((known, trust, affection)) = gains {
                world
                    .agents
                    .record_relation(self.actor, self.player, self.tick, false);
                world
                    .agents
                    .record_relation(AgentId(0), self.id, self.tick, false);
                world.social.record_pair(
                    self.player,
                    self.id,
                    self.tick,
                    RoleBond::Acquaintance,
                    known,
                    trust,
                    affection,
                );
            }
            if matches!(reply.action, Advice | Encourage) {
                let who = if reply.action == Advice {
                    AgentId(0)
                } else {
                    self.actor
                };
                let mut state = world.agent_needs(who);
                state.stress = state.stress.saturating_sub(3);
                state.morale = state.morale.saturating_add(2).min(100);
                world.agents.set_needs(who, state);
            }
        }
        world.life.bonds.insert(self.id, b);
    }
}

impl Sandbox {
    /// Compare this opaque value for the open card. Recheck both people,
    /// the caller's position, and what can be shared between ticks. A new
    /// private memory is irrelevant. A newly tellable story is a change.
    /// A matching stamp is only for display. Never use it to authorize input.
    pub fn conversation_stamp(
        &self,
        person: Neighbor,
        topics: Topics,
    ) -> Option<ConversationStamp> {
        let a = self.life.attention?;
        if !a.explicit
            || a.person.id != person.id
            || a.person.at != person.at
            || self.listening_to_player().is_none()
        {
            return None;
        }
        self.social_stamp(person, topics)
    }

    fn conversation_context(&self, person: Neighbor, topics: Topics) -> Option<Context> {
        self.conversation_stamp(person, topics)
            .map(|stamp| self.resolve_scene(stamp))
    }

    fn resolve_scene(&self, stamp: ConversationStamp) -> Context {
        let s = stamp.pair;
        let friends = s
            .personal
            .is_some_and(|b| matches!(b.friendship, Friendship::Friends | Friendship::Close));
        Context {
            pair: s,
            scene: self.conversation_scene(stamp.at, stamp.ages[0], stamp.household, friends),
            meal: self.offered_meal_scene(
                s.actor,
                stamp.at,
                s.stance == Activity::Working,
                stamp.seated,
                stamp.ages[1],
            ),
        }
    }

    /// Direct keys and the bag bypass menu presentation. They still apply
    /// the hard rules on the same live scene. No personal actions here.
    pub(super) fn shop_shortcut_valid(&self, person: Neighbor, action: SocialAction) -> bool {
        matches!(
            action,
            SocialAction::Bread | SocialAction::Chat | SocialAction::News
        ) && self
            .social_stamp(person, Topics::default())
            .is_some_and(|s| self.resolve_scene(s).choice(action).lock.is_none())
    }

    fn social_stamp(&self, person: Neighbor, topics: Topics) -> Option<ConversationStamp> {
        let (_, site, slot, _) = self.locate_neighbor(person)?;
        let p = &self.life.sites[site].people[slot];
        let actor = self.agents.slot_for_stable_id(person.id)?;
        let other = self.agents.get_warm(actor)?;
        let visitor = self.agents.get_warm(AgentId(0))?;
        let player = visitor.stable_id;
        if player == person.id || !self.agents.is_alive(AgentId(0)) {
            return None;
        }
        let adult = |id, years: u8| {
            (18..=120).contains(&years)
                && self
                    .agents
                    .dna_of(id)
                    .is_none_or(|d| (18..=120).contains(&d.age_years))
        };
        let adults = adult(actor, other.age_years) && adult(AgentId(0), visitor.age_years);
        let graph = |from, to| {
            self.social
                .relations
                .get(&from)
                .and_then(|m| m.get(to))
                .copied()
        };
        let relationship = graph(person.id, player);
        let reverse = graph(player, person.id);
        let has_role = |bond| {
            [relationship, reverse]
                .into_iter()
                .flatten()
                .any(|e| e.role_bond == bond)
        };
        let homes = &self.households.agent_to_household;
        let household = has_role(RoleBond::Household)
            || homes
                .get(&actor)
                .is_some_and(|h| Some(h) == homes.get(&AgentId(0)));
        let related = household || has_role(RoleBond::ClinicianPatient);
        let personal = self.life.bonds.get(&person.id).copied();
        let seated = p.lounge_seated
            || self.life.sites[site].duties[slot]
                .occupied_seat(p)
                .is_some();
        let needs = self.agent_needs(actor);
        let medical = needs.has_critical_emergency(self.agent_conditions(actor))
            || self
                .player_needs()
                .has_critical_emergency(self.player_conditions());
        let available = !medical
            && self.disposition(person.id, p.activity == Activity::Working)
                == Some(Reception::Greeted);
        let free_hands = !seated
            && p.home_activity.is_none()
            && p.parcel.is_none()
            && p.portion.is_none()
            && p.activity != Activity::Eating
            && self.held_stretcher().is_none()
            && self.carried_plant().is_none();
        Some(ConversationStamp {
            pair: Pair {
                actor,
                player,
                id: person.id,
                tick: self.inhabitant_tick(),
                relationship,
                personal,
                needs,
                stance: p.activity,
                available,
                has_bread: self
                    .inventory()
                    .iter()
                    .any(|s| s.item == ItemKind::Bread && s.quantity > 0),
                wants_bread: p.wants_meal(),
                free_hands,
                adults,
                related,
                has_news: !topics.asked_news && self.shop_news(actor).is_some(),
                topics,
            },
            at: person.at,
            ages: [visitor.age_years, other.age_years],
            conditions: [self.player_conditions(), self.agent_conditions(actor)],
            seated,
            household,
            minute: self.world_clock().minute_of_day,
            stock: self.stock_revision(),
        })
    }

    /// A read-only preview for the current speaker. Call on state changes,
    /// not every draw. None means the conversation is no longer valid.
    pub fn conversation_options(&self, person: Neighbor, topics: Topics) -> Option<Conversation> {
        self.conversation_context(person, topics).map(|c| c.menu())
    }

    /// Resolve a fresh personal request. A menu preview or a stored milestone
    /// is never authorization to skip checks at the time of the request.
    pub fn ask_personal(
        &mut self,
        person: Neighbor,
        action: SocialAction,
    ) -> Option<PersonalReply> {
        if !action.personal() {
            return None;
        }
        let c = self.conversation_context(person, Topics::default())?;
        if c.choice(action).lock.is_some() {
            return None;
        }
        let reply = c.pair.reply(action);
        c.pair.record(self, reply);
        Some(reply)
    }
}

#[cfg(test)]
#[path = "bonds_tests.rs"]
mod tests;
