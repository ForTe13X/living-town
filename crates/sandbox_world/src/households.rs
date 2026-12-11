//! Multi-person `Household`s (`1-5` members scaled by bedroom count: `Solo | Couple | Family | Roommates`,
//! `Youth | Adult | Retiree` age brackets), shared family dining, and coworker social coordination.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE, FLAG_HOUSEHOLD};
use crate::names::name_with_family_override;
use crate::relations::{RoleBond, SocialLedger};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{BuildingKind, BuildingPlan, Point, PropRole, RoomKind, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseholdKind {
    Solo,
    Couple,
    Family,
    Roommates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgeBracket {
    Youth,
    Adult,
    Retiree,
}

impl AgeBracket {
    pub const fn from_age(age_years: u8) -> Self {
        if age_years < 18 {
            Self::Youth
        } else if age_years < 65 {
            Self::Adult
        } else {
            Self::Retiree
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HouseholdMember {
    pub agent: AgentId,
    pub stable_id: u64,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub is_head: bool,
    pub workplace: Option<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Household {
    pub id: u64,
    pub building: Point,
    pub home: StoreyPosition,
    pub district: Point,
    pub kind: HouseholdKind,
    pub bedroom_count: u8,
    pub members: Vec<HouseholdMember>,
    pub dinner_minute: u16,
    pub last_shared_dinner_day: Option<u32>,
}

impl Household {
    pub fn size(&self) -> usize {
        self.members.len()
    }

    pub fn display_names(&self) -> Vec<String> {
        self.members
            .iter()
            .map(|m| {
                let family_override = match self.kind {
                    HouseholdKind::Family | HouseholdKind::Couple => Some(self.id),
                    HouseholdKind::Solo | HouseholdKind::Roommates => None,
                };
                let (g, f) = name_with_family_override(m.stable_id, family_override);
                format!("{g} {f}")
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct HouseholdLedger {
    pub households: Vec<Household>,
    pub agent_to_household: FxHashMap<AgentId, usize>,
    pub home_to_household: FxHashMap<StoreyPosition, usize>,
    pub workplace_rosters: FxHashMap<Point, Vec<AgentId>>,
}

#[inline]
const fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub fn household_id_for(seed: u64, home: StoreyPosition) -> u64 {
    let packed = (u64::from(home.point.x as u32) << 32) | u64::from(home.point.y as u32);
    mix(seed ^ packed ^ (u64::from(home.level as u8) << 11) ^ 0x484f_5553_4548_4f4c)
}

pub fn estimate_bedrooms_in_plan(plan: &BuildingPlan) -> u8 {
    let cots = plan
        .props
        .iter()
        .filter(|p| p.role == PropRole::Cot)
        .count();
    let rest_cells = plan
        .room_tiles
        .iter()
        .filter(|(_, r)| *r == RoomKind::Rest)
        .count();
    let est = cots.max(rest_cells / 8).clamp(1, 4);
    est as u8
}

/// Choose `(HouseholdKind, member_count)` scaled by `bedroom_count` (`1..=5` members)
/// yielding a realistic town mean of `~2.3-2.7`.
pub fn sample_household_composition(draw: u64, bedroom_count: u8) -> (HouseholdKind, usize) {
    let beds = bedroom_count.clamp(1, 4);
    let roll = (draw % 100) as u8;
    match beds {
        1 => {
            if roll < 52 {
                (HouseholdKind::Solo, 1)
            } else {
                (HouseholdKind::Couple, 2)
            }
        }
        2 => {
            if roll < 22 {
                (HouseholdKind::Couple, 2)
            } else if roll < 76 {
                (HouseholdKind::Family, 3)
            } else {
                (HouseholdKind::Roommates, 2)
            }
        }
        3 => {
            if roll < 38 {
                (HouseholdKind::Family, 3)
            } else if roll < 68 {
                (HouseholdKind::Family, 4)
            } else {
                (HouseholdKind::Roommates, 3)
            }
        }
        _ => {
            if roll < 45 {
                (HouseholdKind::Family, 4)
            } else if roll < 75 {
                (HouseholdKind::Family, 5)
            } else {
                (HouseholdKind::Roommates, 4)
            }
        }
    }
}

impl HouseholdLedger {
    #[allow(clippy::too_many_arguments)]
    pub fn generate_household(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        district: Point,
        bedroom_count: u8,
        workplaces: &[Point],
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        if let Some(&existing) = self.home_to_household.get(&home) {
            return Some(existing);
        }
        let hid = household_id_for(seed, home);
        let draw = mix(hid ^ 0x517c_c1b7_2722_0a95);
        let (kind, count) = sample_household_composition(draw, bedroom_count);
        let dinner_minute = 18 * 60 + ((draw >> 16) % 90) as u16; // 18:00..19:29

        let mut members = Vec::with_capacity(count);
        for slot in 0..count {
            let m_seed = mix(hid ^ ((slot as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
            let age_years = match kind {
                HouseholdKind::Solo => {
                    if (m_seed % 10) < 3 {
                        65 + ((m_seed >> 8) % 20) as u8
                    } else {
                        22 + ((m_seed >> 8) % 40) as u8
                    }
                }
                HouseholdKind::Couple => {
                    if draw.is_multiple_of(5) {
                        65 + ((m_seed >> 8) % 18) as u8
                    } else {
                        24 + ((m_seed >> 8) % 36) as u8
                    }
                }
                HouseholdKind::Roommates => 20 + ((m_seed >> 8) % 18) as u8,
                HouseholdKind::Family => {
                    if slot < 2 {
                        28 + ((m_seed >> 8) % 24) as u8
                    } else if slot == 4 && m_seed.is_multiple_of(3) {
                        66 + ((m_seed >> 8) % 16) as u8
                    } else {
                        5 + ((m_seed >> 8) % 12) as u8 // Youth
                    }
                }
            };
            let bracket = AgeBracket::from_age(age_years);
            let workplace = if bracket == AgeBracket::Adult && !workplaces.is_empty() {
                Some(workplaces[((m_seed >> 24) as usize) % workplaces.len()])
            } else {
                None
            };
            let agent = agents
                .spawn(
                    AgentKinematic {
                        pos_x: home.point.x,
                        pos_y: home.point.y,
                        goal_x: home.point.x,
                        goal_y: home.point.y,
                        level: home.level,
                        tier: 2,
                        flags: FLAG_ALIVE | FLAG_HOUSEHOLD,
                        ..Default::default()
                    },
                    AgentWarm {
                        stable_id: m_seed,
                        age_years,
                        temperament: (m_seed % 3) as u8,
                        ..Default::default()
                    },
                )
                .ok()?;
            members.push(HouseholdMember {
                agent,
                stable_id: m_seed,
                age_years,
                bracket,
                is_head: slot == 0,
                workplace,
            });
            if let Some(wp) = workplace {
                self.workplace_rosters.entry(wp).or_default().push(agent);
            }
        }

        // Seed household social bonds.
        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                agents.record_relation(members[i].agent, members[j].stable_id, 1, true);
                agents.record_relation(members[j].agent, members[i].stable_id, 1, true);
                social.record_pair(
                    members[i].stable_id,
                    members[j].stable_id,
                    1,
                    RoleBond::Household,
                    25,
                    20,
                    25,
                );
            }
        }

        let idx = self.households.len();
        for m in &members {
            self.agent_to_household.insert(m.agent, idx);
        }
        self.home_to_household.insert(home, idx);
        self.households.push(Household {
            id: hid,
            building,
            home,
            district,
            kind,
            bedroom_count: bedroom_count.clamp(1, 4),
            members,
            dinner_minute,
            last_shared_dinner_day: None,
        });
        Some(idx)
    }

    pub fn mean_size(&self) -> f64 {
        if self.households.is_empty() {
            return 0.0;
        }
        let total: usize = self.households.iter().map(Household::size).sum();
        total as f64 / self.households.len() as f64
    }

    pub fn demographic_counts(&self) -> (usize, usize, usize) {
        let mut youth = 0;
        let mut adult = 0;
        let mut retiree = 0;
        for h in &self.households {
            for m in &h.members {
                match m.bracket {
                    AgeBracket::Youth => youth += 1,
                    AgeBracket::Adult => adult += 1,
                    AgeBracket::Retiree => retiree += 1,
                }
            }
        }
        (youth, adult, retiree)
    }

    /// Coordinate families/households whose `dinner_minute` window is active to eat together,
    /// feeding hunger and strengthening `RoleBond::Household`.
    pub fn step_family_dinners(
        &mut self,
        day: u32,
        minute_of_day: u16,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> usize {
        let mut dined_households = 0usize;
        for h in &mut self.households {
            if h.last_shared_dinner_day == Some(day) || h.members.len() < 2 {
                continue;
            }
            let diff = minute_of_day.abs_diff(h.dinner_minute);
            if diff > 15 {
                continue;
            }
            h.last_shared_dinner_day = Some(day);
            dined_households += 1;
            for m in &h.members {
                if let Some(km) = agents.get_kinematic_mut(m.agent) {
                    km.pos_x = h.home.point.x;
                    km.pos_y = h.home.point.y;
                    km.level = h.home.level;
                }
                let mut n = agents.needs_of(m.agent);
                n.hunger = n.hunger.saturating_sub(35);
                n.morale = n.morale.saturating_add(5).min(100);
                agents.set_needs(m.agent, n);
            }
            for i in 0..h.members.len() {
                for j in (i + 1)..h.members.len() {
                    social.record_pair(
                        h.members[i].stable_id,
                        h.members[j].stable_id,
                        tick,
                        RoleBond::Household,
                        4,
                        2,
                        3,
                    );
                }
            }
        }
        dined_households
    }

    /// Cross-address coworkers meet at workplaces or off-site venues, strengthening `RoleBond::Coworker`.
    pub fn step_coworker_meetings(
        &self,
        tick: u64,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> usize {
        let mut meetings = 0usize;
        for roster in self.workplace_rosters.values() {
            if roster.len() < 2 {
                continue;
            }
            // Pair adjacent roster members deterministically so work is O(total workers).
            for pair in roster.windows(2) {
                let a = pair[0];
                let b = pair[1];
                let Some(wa) = agents.get_warm(a).map(|w| w.stable_id) else {
                    continue;
                };
                let Some(wb) = agents.get_warm(b).map(|w| w.stable_id) else {
                    continue;
                };
                agents.record_relation(a, wb, tick, false);
                agents.record_relation(b, wa, tick, false);
                social.record_pair(wa, wb, tick, RoleBond::Coworker, 5, 3, 2);
                meetings += 1;
            }
        }
        meetings
    }
}

pub fn is_residential_kind(kind: BuildingKind) -> bool {
    matches!(kind, BuildingKind::House | BuildingKind::Apartment)
}
