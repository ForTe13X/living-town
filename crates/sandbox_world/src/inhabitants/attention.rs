//! A short, voluntary conversation between two adjacent people.
//! The roster owns positions. Only the listener yields a turn, and the
//! invitation is never restored from a save. A declined approach is distinct
//! from an answer to an offer of food.
use super::{Activity, Address, LifeState, Person, Sandbox, identity, plan};
use crate::{agents::AgentId, ai::traits::Traits, needs::NeedsPacked};
use worldgen::{BuildingKind, Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Neighbor {
    pub id: u64,
    pub at: StoreyPosition,
    /// The resident was facing the visitor before any turn was requested.
    pub noticed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initiative {
    Notice,
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reception {
    Greeted,
    Ignored,
    Dismissed { stepped_away: bool },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Attention {
    address: Address,
    visitor: Point,
    slot: usize,
    pub(super) person: Neighbor,
    pub(super) explicit: bool,
    until: u64,
}

impl Person {
    pub(super) fn within_reach(&self, world: &Sandbox) -> bool {
        if self.home_activity.is_some() || !crate::cardinal_neighbors(self.point, world.player()) {
            return false;
        }
        // A solid cushion is accessible from the stand-up square at its front.
        if self.lounge_seated {
            plan::offset(self.point, self.facing) == world.player()
                && world.terrain_step_between(self.point, world.player())
        } else {
            world.terrain_step_between(world.player(), self.point)
        }
    }
}

impl LifeState {
    pub(super) fn listener(&self, world: &Sandbox, key: Address) -> Option<usize> {
        let a = self.attention?;
        if a.address != key
            || a.visitor != world.player()
            || a.until <= self.clock
            || identity(world.seed(), key, a.slot) != a.person.id
        {
            return None;
        }
        let person = self.sites.get(self.index(key).ok()?)?.people.get(a.slot)?;
        // A greeting expires as soon as the person stops responding,
        // even if nobody presses the call button again. During a shift
        // life is temporarily moved out of Sandbox, so use its own clock.
        let working = person.activity == Activity::Working;
        (person.at(key) == a.person.at
            && person.within_reach(world)
            && world.disposition_at(a.person.id, working, self.clock) == Some(Reception::Greeted))
        .then_some(a.slot)
    }

    pub(super) fn check_attention(&mut self, world: &Sandbox) {
        if self.attention.is_some()
            && Address::current(world)
                .and_then(|key| self.listener(world, key))
                .is_none()
        {
            self.attention = None;
        }
    }
}

fn reception(
    relationship: i16,
    personal_reputation: i16,
    needs: NeedsPacked,
    sociability: i8,
    working: bool,
    period: u64,
) -> Reception {
    // Only personal history can cause a rebuff. A poor district reputation
    // alone must not make every stranger in a store walk out.
    let standing = relationship.min(personal_reputation);
    let curt = i16::from(sociability) < -62;
    if standing <= -20 || (standing < 0 && (curt || period.is_multiple_of(3))) {
        return Reception::Dismissed {
            stepped_away: false,
        };
    }
    // Opening the menu repeatedly cannot reroll the same moment.
    if needs.morale <= 18
        || needs.stress >= 82
        || needs.fatigue >= 92
        || (curt && working && relationship < 10 && period % 3 == 1)
    {
        return Reception::Ignored;
    }
    Reception::Greeted
}

impl Sandbox {
    fn conversation_site(&self) -> Option<(Address, usize)> {
        if !self.activity.is_free() || self.active_building_kind() != Some(BuildingKind::Shop) {
            return None;
        }
        let key = Address::current(self)?;
        let index = self.life.index(key).ok()?;
        Some((key, index))
    }

    fn addressable(&self, key: Address, slot: usize, p: &Person) -> Option<Neighbor> {
        let at = p.at(key);
        if at.level != key.level || !p.within_reach(self) {
            return None;
        }
        let id = identity(self.seed(), key, slot);
        let agent = self.agents.slot_for_stable_id(id)?;
        if agent == AgentId(0) || !self.agents.is_alive(agent) || self.agent_position(agent) != at {
            return None;
        }
        Some(Neighbor {
            id,
            at,
            noticed: plan::offset(p.point, p.facing) == self.player(),
        })
    }

    /// At most four cardinal neighbors. Never construct the whole cast,
    /// hydrate households or run a social simulation just to show a prompt.
    pub fn conversation_neighbors(&self) -> Vec<Neighbor> {
        let Some((key, i)) = self.conversation_site() else {
            return Vec::new();
        };
        let mut people: Vec<_> = self.life.sites[i]
            .people
            .iter()
            .enumerate()
            .filter_map(|(slot, p)| self.addressable(key, slot, p))
            .collect();
        people.sort_unstable_by_key(|p| (!p.noticed, p.id));
        people
    }

    pub(super) fn locate_neighbor(
        &self,
        target: Neighbor,
    ) -> Option<(Address, usize, usize, Neighbor)> {
        let (key, i) = self.conversation_site()?;
        let (slot, p) = self.life.sites[i]
            .people
            .iter()
            .enumerate()
            .find(|(s, p)| p.at(key) == target.at && identity(self.seed(), key, *s) == target.id)?;
        Some((key, i, slot, self.addressable(key, slot, p)?))
    }

    pub(super) fn disposition(&self, id: u64, working: bool) -> Option<Reception> {
        self.disposition_at(id, working, self.inhabitant_tick())
    }

    fn disposition_at(&self, id: u64, working: bool, tick: u64) -> Option<Reception> {
        let player = self.agents.get_warm(AgentId(0)).map_or(0, |w| w.stable_id);
        let bond = self
            .social
            .relations
            .get(&id)
            .and_then(|r| r.get(player))
            .map_or(0, |r| r.relationship_score());
        let reputation = self
            .social
            .player_reputation
            .per_npc
            .get(&id)
            .copied()
            .unwrap_or(0);
        let traits = Traits::from_stable_id(id);
        let needs = self.agent_needs(self.agents.slot_for_stable_id(id)?);
        Some(reception(
            bond,
            reputation,
            needs,
            traits.sociability,
            working,
            (tick / 20).wrapping_add(plan::mix(id)),
        ))
    }

    /// Public meal shortcuts must respect the same reception as a call,
    /// even without a UI. Only an explicit call can make somebody move.
    pub(super) fn permits_offer(&self, id: u64, working: bool) -> bool {
        if self.active_building_kind() != Some(BuildingKind::Shop) {
            return true;
        }
        self.disposition(id, working) == Some(Reception::Greeted)
    }

    /// A dialogue command can come from outside the interaction card.
    /// Verify access and reception again without starting a second call.
    pub(crate) fn can_chat_in_shop(&self, id: u64, action: super::bonds::SocialAction) -> bool {
        let Some((key, i)) = self.conversation_site() else {
            return false;
        };
        self.life.sites[i]
            .people
            .iter()
            .enumerate()
            .any(|(slot, p)| {
                identity(self.seed(), key, slot) == id
                    && self.permits_offer(id, p.activity == Activity::Working)
                    && self
                        .addressable(key, slot, p)
                        .is_some_and(|n| self.shop_shortcut_valid(n, action))
            })
    }

    pub fn listening_to_player(&self) -> Option<Neighbor> {
        let (key, _) = self.conversation_site()?;
        self.life.listener(self, key)?;
        Some(self.life.attention?.person)
    }

    pub fn end_conversation(&mut self) {
        self.life.attention = None;
    }

    /// A look can start a brief greeting. The player must actively address
    /// the same person to open a longer choice window or elicit a rebuff.
    pub fn approach_neighbor(
        &mut self,
        target: Neighbor,
        initiation: Initiative,
    ) -> Option<Reception> {
        let call = initiation == Initiative::Call;
        let (key, i, slot, person) = self.locate_neighbor(target)?;
        if !call && (!person.noticed || self.listening_to_player().is_some()) {
            return None;
        }
        let worker = self.life.sites[i].people[slot].activity == Activity::Working;
        let answer = self.disposition(person.id, worker)?;
        if !call && answer != Reception::Greeted {
            return None;
        }
        self.end_conversation();
        match answer {
            Reception::Greeted => {
                self.life.attention = Some(Attention {
                    address: key,
                    visitor: self.player(),
                    slot,
                    person,
                    explicit: call,
                    until: self.life.clock.saturating_add(if call {
                        super::CONVERSATION_TICKS
                    } else {
                        3
                    }),
                });
                Some(answer)
            }
            Reception::Ignored => Some(answer),
            Reception::Dismissed { .. } => Some(Reception::Dismissed {
                stepped_away: self.step_away(key, i, slot, person),
            }),
        }
    }

    /// Leave by one legal step, preferring straight back. Never displace
    /// somebody, pull a seated actor out of a fixture or cross a partition.
    fn step_away(&mut self, key: Address, i: usize, slot: usize, target: Neighbor) -> bool {
        let p = &self.life.sites[i].people[slot];
        if p.lounge_seated
            || (p.activity == Activity::Walking && p.hold > 0)
            || p.home_activity.is_some()
            || p.parcel.is_some()
            || p.portion.is_some()
            || self.life.sites[i].duties.get(slot).is_none_or(|d| {
                d.occupied_seat(p).is_some()
                    || d.pottery.is_some()
                    || d.bank.is_some()
                    || d.lodging.is_some()
            })
        {
            return false;
        }
        let Some(agent) = self.agents.slot_for_stable_id(target.id) else {
            return false;
        };
        let from = target.at.point;
        let mut cache = self.life.plan.clone();
        let Some(plan) = self.address_plan(&mut cache, key) else {
            return false;
        };
        let away = match (from.x - self.player().x, from.y - self.player().y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => return false,
        };
        let Some((facing, to)) = [away, (away + 1) % 4, (away + 3) % 4]
            .into_iter()
            .map(|f| (f, plan::offset(from, f)))
            .find(|&(_, to)| {
                plan.passable(self, from, to)
                    && !plan.is_doorway_tile(to)
                    && !self.life.occupied.contains(&key.at(to))
                    && self.terrain_step_between(from, to)
            })
        else {
            return false;
        };
        self.life.occupied.remove(&target.at);
        self.life.occupied.insert(key.at(to));
        let p = &mut self.life.sites[i].people[slot];
        p.point = to;
        p.facing = facing;
        p.activity = Activity::Walking;
        // This is the resident's own short walk and recovery. The visitor
        // has no listener, can move immediately and cannot push the same
        // resident through the room with repeated calls. Four work beats
        // allow a turn and a stride before another task can reverse it.
        p.hold = 4;
        p.sync_agent(key, agent, &mut self.agents);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_greeting_silence_and_rebuff_are_different_decisions() {
        let calm = NeedsPacked::default();
        let worn = NeedsPacked { stress: 90, ..calm };
        for moment in 0..9 {
            assert_eq!(reception(0, 0, calm, 0, true, moment), Reception::Greeted);
            assert_eq!(reception(0, 0, worn, 0, false, moment), Reception::Ignored);
            assert!(matches!(
                reception(-30, 0, calm, 75, false, moment),
                Reception::Dismissed { .. }
            ));
            assert!(matches!(
                reception(0, -30, calm, 75, false, moment),
                Reception::Dismissed { .. }
            ));
        }
        assert_eq!(reception(0, 0, calm, -84, true, 1), Reception::Ignored);
        assert_eq!(reception(0, 0, calm, -84, true, 2), Reception::Greeted);
        assert_eq!(reception(23, 0, calm, -84, true, 1), Reception::Greeted);
        assert_eq!(reception(-2, 0, calm, 0, true, 2), Reception::Greeted);
        assert!(matches!(
            reception(-2, 0, calm, 0, true, 3),
            Reception::Dismissed { .. }
        ));
    }
}
