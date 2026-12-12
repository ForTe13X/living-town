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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CohortRepresentative {
    pub agent: AgentId,
    pub stable_id: u64,
    pub name: String,
    pub household_id: u64,
    pub household_kind: HouseholdKind,
    pub age_years: u8,
    pub bracket: AgeBracket,
    pub home: StoreyPosition,
    pub workplace: Option<Point>,
    pub dinner_minute: u16,
}

#[derive(Clone, Debug, Default)]
pub struct HouseholdLedger {
    pub households: Vec<Household>,
    pub agent_to_household: FxHashMap<AgentId, usize>,
    pub home_to_household: FxHashMap<StoreyPosition, usize>,
    pub workplace_rosters: FxHashMap<Point, Vec<AgentId>>,
    pub demographics: FxHashMap<u64, crate::urban_demographics::DemographicProfile>,
    pub last_aged_year: u32,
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

    /// Generate a household calibrated from Report 16 `v8c` IPF synthesis with gravity-weighted
    /// adult commutes, `Youth -> School` enrollment, and a stored `DemographicProfile` sidecar.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_ipf_household(
        &mut self,
        seed: u64,
        building: Point,
        home: StoreyPosition,
        district: Point,
        bedroom_count: u8,
        sub_kind: crate::urban_demographics::HouseholdSubKind,
        income_quintile: u8,
        monthly_income: u32,
        ages: &[u8],
        owns_home: bool,
        has_car: bool,
        culture_tag: u8,
        school: Option<Point>,
        workplaces: &[Point],
        third_places: Vec<Point>,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> Option<usize> {
        if let Some(&existing) = self.home_to_household.get(&home) {
            return Some(existing);
        }
        let hid = household_id_for(seed, home);
        let draw = mix(hid ^ 0x517c_c1b7_2722_0a95);
        let kind = sub_kind.household_kind();
        let dinner_minute = 18 * 60 + ((draw >> 16) % 90) as u16;
        let mut members = Vec::with_capacity(ages.len().max(1));
        let mut commute_sum = 0u64;
        let mut commute_count = 0u64;
        let fallback_age = [32u8];
        let member_ages = if ages.is_empty() {
            &fallback_age[..]
        } else {
            ages
        };

        for (slot, &age_years) in member_ages.iter().enumerate() {
            let m_seed = mix(hid ^ ((slot as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
            let bracket = AgeBracket::from_age(age_years);
            let workplace = if bracket == AgeBracket::Adult {
                crate::urban_demographics::assign_weighted_workplace(
                    seed, m_seed, building, workplaces, has_car,
                )
                .map(|(wp, dist_m)| {
                    commute_sum += u64::from(dist_m);
                    commute_count += 1;
                    wp
                })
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

        let has_youth = members.iter().any(|m| m.bracket == AgeBracket::Youth);
        let mean_commute_m = commute_sum.checked_div(commute_count).unwrap_or(0) as u32;
        let idx = self.households.len();
        for m in &members {
            self.agent_to_household.insert(m.agent, idx);
        }
        self.home_to_household.insert(home, idx);
        self.demographics.insert(
            hid,
            crate::urban_demographics::DemographicProfile {
                sub_kind,
                income_quintile: income_quintile.clamp(1, 5),
                monthly_income,
                owns_home,
                has_car,
                culture_tag,
                school: has_youth.then_some(school).flatten(),
                mean_commute_m,
                third_places,
            },
        );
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

    /// Age every household resident by `years`, updating their `AgeBracket` (`Youth -> Adult -> Retiree`).
    /// Returns the number of life-stage bracket transitions that occurred.
    pub fn advance_year_aging(&mut self, years: u8) -> usize {
        if years == 0 {
            return 0;
        }
        let mut transitions = 0usize;
        for h in &mut self.households {
            for m in &mut h.members {
                let prev = m.bracket;
                m.age_years = m.age_years.saturating_add(years).min(105);
                m.bracket = AgeBracket::from_age(m.age_years);
                if m.bracket != prev {
                    transitions += 1;
                }
            }
        }
        transitions
    }

    /// Trigger annual life-course aging automatically whenever `WorldClock.year` advances.
    pub fn maybe_rollover_year(&mut self, current_year: u32) -> usize {
        if self.last_aged_year == 0 {
            self.last_aged_year = current_year;
            return 0;
        }
        if current_year <= self.last_aged_year {
            return 0;
        }
        let delta = current_year.saturating_sub(self.last_aged_year).min(100) as u8;
        self.last_aged_year = current_year;
        self.advance_year_aging(delta)
    }

    /// Deterministically sample up to `count` stratified cohort representatives spanning
    /// `HouseholdKind × AgeBracket` buckets while maximizing distinct households.
    pub fn cohort_sample(&self, count: usize) -> Vec<CohortRepresentative> {
        if count == 0 || self.households.is_empty() {
            return Vec::new();
        }
        let mut buckets: std::collections::BTreeMap<
            (HouseholdKind, u8),
            Vec<CohortRepresentative>,
        > = std::collections::BTreeMap::new();
        for h in &self.households {
            let names = h.display_names();
            for (idx, m) in h.members.iter().enumerate() {
                let bracket_ord = match m.bracket {
                    AgeBracket::Youth => 0u8,
                    AgeBracket::Adult => 1u8,
                    AgeBracket::Retiree => 2u8,
                };
                let name = names
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| format!("Resident {}", m.agent.0));
                buckets
                    .entry((h.kind, bracket_ord))
                    .or_default()
                    .push(CohortRepresentative {
                        agent: m.agent,
                        stable_id: m.stable_id,
                        name,
                        household_id: h.id,
                        household_kind: h.kind,
                        age_years: m.age_years,
                        bracket: m.bracket,
                        home: h.home,
                        workplace: m.workplace,
                        dinner_minute: h.dinner_minute,
                    });
            }
        }
        let mut picked = Vec::with_capacity(count);
        let mut used_households = std::collections::BTreeSet::new();
        let mut used_agents = std::collections::BTreeSet::new();
        let keys: Vec<_> = buckets.keys().copied().collect();
        // Pass 1: round-robin across distinct (HouseholdKind, AgeBracket) buckets & distinct households.
        let mut progress = true;
        while picked.len() < count && progress {
            progress = false;
            for &key in &keys {
                if picked.len() >= count {
                    break;
                }
                if let Some(list) = buckets.get_mut(&key)
                    && let Some(pos) = list.iter().position(|rep| {
                        !used_agents.contains(&rep.agent)
                            && !used_households.contains(&rep.household_id)
                    })
                {
                    let rep = list.remove(pos);
                    used_households.insert(rep.household_id);
                    used_agents.insert(rep.agent);
                    picked.push(rep);
                    progress = true;
                }
            }
        }
        // Pass 2: if fewer distinct households than requested, fill remaining slots across buckets.
        progress = true;
        while picked.len() < count && progress {
            progress = false;
            for &key in &keys {
                if picked.len() >= count {
                    break;
                }
                if let Some(list) = buckets.get_mut(&key)
                    && let Some(pos) = list
                        .iter()
                        .position(|rep| !used_agents.contains(&rep.agent))
                {
                    let rep = list.remove(pos);
                    used_agents.insert(rep.agent);
                    picked.push(rep);
                    progress = true;
                }
            }
        }
        picked
    }
}

pub fn is_residential_kind(kind: BuildingKind) -> bool {
    matches!(kind, BuildingKind::House | BuildingKind::Apartment)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_member(id: u32, age_years: u8) -> HouseholdMember {
        HouseholdMember {
            agent: AgentId(id),
            stable_id: u64::from(id) + 100,
            age_years,
            bracket: AgeBracket::from_age(age_years),
            is_head: id.is_multiple_of(3),
            workplace: None,
        }
    }

    #[test]
    fn annual_aging_rollover_promotes_youth_and_retiree_brackets() {
        let mut ledger = HouseholdLedger::default();
        ledger.households.push(Household {
            id: 1,
            building: Point::new(10, 10),
            home: StoreyPosition {
                point: Point::new(10, 10),
                level: 0,
            },
            district: Point::new(0, 0),
            kind: HouseholdKind::Family,
            bedroom_count: 3,
            members: vec![mk_member(1, 17), mk_member(2, 42), mk_member(3, 64)],
            dinner_minute: 19 * 60,
            last_shared_dinner_day: None,
        });
        assert_eq!(ledger.maybe_rollover_year(1), 0);
        assert_eq!(ledger.demographic_counts(), (1, 2, 0));

        let transitions = ledger.maybe_rollover_year(2);
        assert_eq!(transitions, 2);
        assert_eq!(ledger.demographic_counts(), (0, 2, 1));
        assert_eq!(ledger.households[0].members[0].age_years, 18);
        assert_eq!(ledger.households[0].members[0].bracket, AgeBracket::Adult);
        assert_eq!(ledger.households[0].members[2].age_years, 65);
        assert_eq!(ledger.households[0].members[2].bracket, AgeBracket::Retiree);
    }

    #[test]
    fn cohort_sample_stratifies_households_and_age_brackets() {
        let mut ledger = HouseholdLedger::default();
        let specs = [
            (1u64, HouseholdKind::Solo, vec![mk_member(1, 30)]),
            (
                2,
                HouseholdKind::Couple,
                vec![mk_member(2, 28), mk_member(3, 66)],
            ),
            (
                3,
                HouseholdKind::Family,
                vec![mk_member(4, 12), mk_member(5, 39), mk_member(6, 70)],
            ),
            (
                4,
                HouseholdKind::Roommates,
                vec![mk_member(7, 23), mk_member(8, 25)],
            ),
        ];
        for (id, kind, members) in specs {
            ledger.households.push(Household {
                id,
                building: Point::new(id as i32 * 10, 0),
                home: StoreyPosition {
                    point: Point::new(id as i32 * 10, 0),
                    level: 0,
                },
                district: Point::new(0, 0),
                kind,
                bedroom_count: 2,
                members,
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
            });
        }
        let sample = ledger.cohort_sample(6);
        assert_eq!(sample.len(), 6);
        let kinds: std::collections::BTreeSet<_> =
            sample.iter().map(|r| r.household_kind).collect();
        let brackets: std::collections::BTreeSet<_> =
            sample.iter().map(|r| format!("{:?}", r.bracket)).collect();
        assert_eq!(kinds.len(), 4, "must span all 4 household archetypes");
        assert_eq!(brackets.len(), 3, "must span Youth, Adult, and Retiree");
    }
}
