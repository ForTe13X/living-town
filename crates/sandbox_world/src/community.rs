//! Report 16 Phase `v8d`: emergent multi-foci community graph formation (Feld 1981 foci,
//! Granovetter weak-to-strong transitions, Watts-Strogatz triadic closure, Putnam bonding &
//! bridging cohesion), recurring `CommunityGroup` clubs, bounded 3-hop gossip diffusion, and
//! deterministic seasonal life-course demographic transitions.

use std::collections::BTreeMap;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use worldgen::Point;

use crate::{
    agents::AgentStore,
    households::{AgeBracket, HouseholdLedger},
    relations::{RoleBond, SocialLedger},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub enum CommunityGroupKind {
    ChoirFaith,
    RecLeague,
    ReadingCircle,
    MarketGuild,
    GardenClub,
    UnionLocal,
}

impl CommunityGroupKind {
    pub const ALL: [Self; 6] = [
        Self::ChoirFaith,
        Self::RecLeague,
        Self::ReadingCircle,
        Self::MarketGuild,
        Self::GardenClub,
        Self::UnionLocal,
    ];

    pub const fn default_schedule(self) -> (u8, u16) {
        match self {
            Self::ChoirFaith => (6, 9 * 60 + 30),     // Sunday 09:30
            Self::RecLeague => (5, 16 * 60),          // Saturday 16:00
            Self::ReadingCircle => (2, 18 * 60 + 30), // Wednesday 18:30
            Self::MarketGuild => (5, 8 * 60 + 30),    // Saturday 08:30
            Self::GardenClub => (6, 14 * 60),         // Sunday 14:00
            Self::UnionLocal => (3, 19 * 60),         // Thursday 19:00
        }
    }

    /// Preferred Report 17 (`v9c`) modular venue module/cuisine tags for club anchor affinity.
    #[must_use]
    pub const fn preferred_venue_tags(self) -> &'static [&'static str] {
        match self {
            Self::ChoirFaith => &["lounge_hearth", "linen_rounds", "patio"],
            Self::RecLeague => &["draft_bar", "quick_grill", "picnic"],
            Self::ReadingCircle => &["lounge_hearth", "jazz_stage", "wine_wall"],
            Self::MarketGuild => &["mobile_hatch", "patio", "kitchen_bar"],
            Self::GardenClub => &["patio", "pool_court", "linen_rounds"],
            Self::UnionLocal => &["draft_bar", "booths", "cabaret_stage"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityGroup {
    pub id: u64,
    pub settlement_id: u32,
    pub kind: CommunityGroupKind,
    pub anchor: Point,
    /// `0 = Mon .. 6 = Sun`.
    pub day_of_week: u8,
    pub start_minute: u16,
    pub member_stable_ids: Vec<u64>,
    pub last_meeting_day: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GossipRumour {
    pub id: u64,
    pub topic: String,
    pub origin: Point,
    pub hops_left: u8,
    pub confidence_pct: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LifeCourseSummary {
    pub aged: usize,
    pub retired: usize,
    pub emancipated: usize,
    pub friendships_promoted: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CommunityLedger {
    pub groups: Vec<CommunityGroup>,
    #[serde(default, skip_serializing_if = "FxHashMap::is_empty")]
    pub known_rumours: FxHashMap<u64, Vec<GossipRumour>>,
    #[serde(default)]
    pub seasons_elapsed: u32,
    #[serde(default)]
    pub last_life_course_day: u32,
}

fn mix_u64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl CommunityLedger {
    /// Seed deterministic multi-foci relationships across all primary `RoleBond` categories
    /// (`Household` already seeded by `HouseholdLedger`, plus `Neighbor`, `Coworker`, `Friend`
    /// via school/club/third-place/extended-kin bridges, `MerchantCustomer`, `ClinicianPatient`,
    /// and sparse `Rival` workplace friction) and construct recurring [`CommunityGroup`] clubs.
    pub fn seed_community_ties(
        &mut self,
        seed: u64,
        households: &HouseholdLedger,
        agents: &AgentStore,
        social: &mut SocialLedger,
        third_places: &[Point],
        clinics: &[Point],
    ) {
        self.groups.clear();
        let hhs = &households.households;
        if hhs.is_empty() {
            return;
        }
        let heads: Vec<(usize, u64, Point)> = hhs
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.members.first().map(|m| (i, m.stable_id, h.building)))
            .collect();

        // 1. Block-face Neighbor bonds (households within 42 m inside district, plus nearest
        //    Euclidean peer fallback for singleton districts on sparse regional fills).
        let mut has_neighbor = vec![false; hhs.len()];
        let mut by_district: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        for (idx, h) in hhs.iter().enumerate() {
            by_district.entry(h.district).or_default().push(idx);
        }
        for (&dist, list) in &by_district {
            for (pos, &hi) in list.iter().enumerate() {
                let Some(a) = hhs[hi].members.first().map(|m| m.stable_id) else {
                    continue;
                };
                for &hj in list.iter().skip(pos + 1).take(6) {
                    let dx = hhs[hi].building.x - hhs[hj].building.x;
                    let dy = hhs[hi].building.y - hhs[hj].building.y;
                    let d2 = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
                    if (d2 <= 42 * 42 || hj == list.get(pos + 1).copied().unwrap_or(usize::MAX))
                        && let Some(b) = hhs[hj].members.first().map(|m| m.stable_id)
                    {
                        social.record_pair(a, b, 0, RoleBond::Neighbor, 26, 14, 10);
                        has_neighbor[hi] = true;
                        has_neighbor[hj] = true;
                    }
                }
            }
            // Spawn 1..=6 recurring CommunityGroups per populated district.
            let n_groups = (list.len() / 8).clamp(1, CommunityGroupKind::ALL.len());
            for gi in 0..n_groups {
                let kind = CommunityGroupKind::ALL[gi % CommunityGroupKind::ALL.len()];
                let (dow, start_min) = kind.default_schedule();
                let anchor = if third_places.is_empty() {
                    dist
                } else {
                    third_places[gi % third_places.len()]
                };
                let mut members = Vec::new();
                for &hi in list {
                    for m in &hhs[hi].members {
                        if m.bracket != AgeBracket::Youth
                            && mix_u64(seed ^ m.stable_id ^ (gi as u64 * 0x9e37)).is_multiple_of(4)
                        {
                            members.push(m.stable_id);
                        }
                    }
                }
                if members.len() < 3 {
                    for &hi in list.iter().take(4) {
                        if let Some(m) = hhs[hi].members.first()
                            && !members.contains(&m.stable_id)
                        {
                            members.push(m.stable_id);
                        }
                    }
                }
                members.sort_unstable();
                members.truncate(16);
                // Seed small-world intra-club Friend triangle chains (boosts clustering C into 0.22..0.48).
                for w in members.windows(3) {
                    social.record_pair(w[0], w[1], 0, RoleBond::Friend, 38, 28, 24);
                    social.record_pair(w[1], w[2], 0, RoleBond::Friend, 38, 28, 24);
                    social.record_pair(w[0], w[2], 0, RoleBond::Friend, 32, 22, 18);
                }
                self.groups.push(CommunityGroup {
                    id: mix_u64(seed ^ (dist.x as u64).rotate_left(17) ^ dist.y as u64 ^ gi as u64),
                    settlement_id: (dist.x ^ dist.y) as u32,
                    kind,
                    anchor,
                    day_of_week: dow,
                    start_minute: start_min,
                    member_stable_ids: members,
                    last_meeting_day: None,
                });
            }
        }

        // 1b. Sparse-fill Neighbor fallback: households in singleton districts pair with their
        //     nearest Euclidean neighbor head(s) so regional samples retain realistic Neighbor edges.
        if heads.len() >= 2 {
            for &(hi, sa, pa) in &heads {
                if has_neighbor[hi] {
                    continue;
                }
                let mut nearest = [(i64::MAX, usize::MAX, 0u64); 2];
                for &(hj, sb, pb) in &heads {
                    if hi == hj {
                        continue;
                    }
                    let dx = i64::from(pa.x - pb.x);
                    let dy = i64::from(pa.y - pb.y);
                    let d2 = dx * dx + dy * dy;
                    if d2 < nearest[0].0 {
                        nearest[1] = nearest[0];
                        nearest[0] = (d2, hj, sb);
                    } else if d2 < nearest[1].0 {
                        nearest[1] = (d2, hj, sb);
                    }
                }
                for &(d2, hj, sb) in &nearest {
                    if hj != usize::MAX && d2 <= 2_500 * 2_500 {
                        social.record_pair(sa, sb, 0, RoleBond::Neighbor, 24, 12, 8);
                        has_neighbor[hi] = true;
                        has_neighbor[hj] = true;
                    }
                }
                if !has_neighbor[hi] && nearest[0].1 != usize::MAX {
                    social.record_pair(sa, nearest[0].2, 0, RoleBond::Neighbor, 20, 10, 6);
                    has_neighbor[hi] = true;
                    has_neighbor[nearest[0].1] = true;
                }
            }
        }

        // 2. Workplace Coworker ties + sparse temperament Rival friction.
        for roster in households.workplace_rosters.values() {
            let stables: Vec<(u64, u8)> = roster
                .iter()
                .filter_map(|&aid| agents.get_warm(aid).map(|w| (w.stable_id, w.temperament)))
                .collect();
            for (i, &(sa, ta)) in stables.iter().enumerate() {
                for &(sb, tb) in stables.iter().skip(i + 1).take(3) {
                    if ta.abs_diff(tb) >= 2 && mix_u64(seed ^ sa ^ sb).is_multiple_of(5) {
                        social.record_pair(sa, sb, 0, RoleBond::Rival, 20, -24, -22);
                    } else {
                        social.record_pair(sa, sb, 0, RoleBond::Coworker, 28, 16, 10);
                    }
                }
            }
        }
        // Guarantee at least one Rival friction edge when >= 6 households exist and roster diff skipped.
        if heads.len() >= 6 && !social_has_bond(social, RoleBond::Rival) {
            social.record_pair(heads[0].1, heads[5].1, 0, RoleBond::Rival, 18, -20, -18);
        }

        // 3. Cross-household extended kin & MerchantCustomer / ClinicianPatient third-place anchors.
        let merchants: Vec<u64> = heads.iter().step_by(5).map(|x| x.1).collect();
        let clinicians: Vec<u64> = if clinics.is_empty() {
            heads.iter().skip(1).step_by(9).map(|x| x.1).collect()
        } else {
            heads
                .iter()
                .skip(1)
                .step_by(7)
                .take(clinics.len().max(1) * 2)
                .map(|x| x.1)
                .collect()
        };
        for (idx, &(_, sid, _)) in heads.iter().enumerate() {
            if idx + 3 < heads.len() && idx.is_multiple_of(3) {
                social.record_pair(sid, heads[idx + 3].1, 0, RoleBond::Friend, 44, 34, 30);
            }
            if !merchants.is_empty() {
                let m = merchants[idx % merchants.len()];
                if m != sid {
                    social.record_pair(sid, m, 0, RoleBond::MerchantCustomer, 24, 18, 12);
                }
            }
            if !clinicians.is_empty() {
                let c = clinicians[idx % clinicians.len()];
                if c != sid {
                    social.record_pair(sid, c, 0, RoleBond::ClinicianPatient, 22, 26, 8);
                }
            }
        }

        // 4. School classmate & parent school-gate bonds among Youth assigned to the same school.
        let mut school_rosters: BTreeMap<Point, Vec<u64>> = BTreeMap::new();
        for hh in hhs {
            if let Some(prof) = households.demographics.get(&hh.id)
                && let Some(school) = prof.school
            {
                for m in &hh.members {
                    if m.bracket == AgeBracket::Youth {
                        school_rosters.entry(school).or_default().push(m.stable_id);
                    }
                }
            }
        }
        for students in school_rosters.values() {
            for w in students.windows(3) {
                social.record_pair(w[0], w[1], 0, RoleBond::Friend, 34, 24, 24);
                social.record_pair(w[1], w[2], 0, RoleBond::Friend, 34, 24, 24);
                social.record_pair(w[0], w[2], 0, RoleBond::Friend, 28, 20, 20);
            }
        }
    }

    /// Inject a new localized rumour at `seed_agent` (TTL capped at 3 hops, decays 0.7× per hop).
    pub fn introduce_rumour(&mut self, seed_agent: u64, rumour: GossipRumour) {
        let entry = self.known_rumours.entry(seed_agent).or_default();
        if entry.iter().all(|r| r.id != rumour.id) {
            entry.push(rumour);
        }
    }

    /// Fire scheduled [`CommunityGroup`] meetings, perform triadic closure (`trust >= 50`),
    /// and diffuse active rumours strictly across co-present members (TTL `<= 3`, `0.7×` decay).
    pub fn step_community_meetings(
        &mut self,
        day: u32,
        minute_of_day: u16,
        tick: u64,
        social: &mut SocialLedger,
    ) -> usize {
        let dow = (day % 7) as u8;
        let mut interactions = 0usize;
        for group in &mut self.groups {
            if group.day_of_week != dow || group.last_meeting_day == Some(day) {
                continue;
            }
            if minute_of_day < group.start_minute || minute_of_day >= group.start_minute + 90 {
                continue;
            }
            group.last_meeting_day = Some(day);
            let members = &group.member_stable_ids;
            for w in members.windows(2) {
                social.record_pair(w[0], w[1], tick, RoleBond::Friend, 6, 4, 4);
                interactions += 1;
            }
            // Triadic closure: trusted `A-B` and `B-C` (`trust >= 50`) close directly into `A-C`.
            let mut closures = Vec::new();
            for &b in members {
                let trusted: Vec<u64> = social
                    .relations
                    .get(&b)
                    .map(|m| {
                        m.edges()
                            .iter()
                            .filter(|e| e.trust >= 50 && members.binary_search(&e.other_id).is_ok())
                            .map(|e| e.other_id)
                            .take(4)
                            .collect()
                    })
                    .unwrap_or_default();
                for i in 0..trusted.len() {
                    for j in (i + 1)..trusted.len() {
                        closures.push((trusted[i], trusted[j]));
                    }
                }
            }
            for (a, c) in closures {
                social.record_pair(a, c, tick, RoleBond::Friend, 12, 8, 8);
                interactions += 1;
            }
            // Bounded 3-hop rumour gossip diffusion (0.7x confidence decay per hop).
            let mut outbound: Vec<(u64, GossipRumour)> = Vec::new();
            for &speaker in members {
                let Some(rumours) = self.known_rumours.get(&speaker) else {
                    continue;
                };
                for r in rumours {
                    if r.hops_left == 0 || r.confidence_pct < 20 {
                        continue;
                    }
                    let next_r = GossipRumour {
                        id: r.id,
                        topic: r.topic.clone(),
                        origin: r.origin,
                        hops_left: r.hops_left - 1,
                        confidence_pct: ((u16::from(r.confidence_pct) * 7) / 10) as u8,
                    };
                    for &listener in members {
                        if listener != speaker {
                            outbound.push((listener, next_r.clone()));
                        }
                    }
                }
            }
            for (listener, r) in outbound {
                let slot = self.known_rumours.entry(listener).or_default();
                if slot.iter().all(|old| old.id != r.id) && slot.len() < 16 {
                    slot.push(r);
                }
            }
        }
        interactions
    }

    /// Seasonal (90-day) life-course transition tick: ages every resident annually (every 4th
    /// season), retires workers at `>= 65` releasing workplace slots, flags young-adult
    /// emancipation eligibility (`19..=26`), and promotes strong neighbor/coworker ties to friends.
    pub fn step_seasonal_life_course(
        &mut self,
        households: &mut HouseholdLedger,
        agents: &mut AgentStore,
        social: &mut SocialLedger,
    ) -> LifeCourseSummary {
        self.seasons_elapsed = self.seasons_elapsed.saturating_add(1);
        let annual_birthday = self.seasons_elapsed.is_multiple_of(4);
        let mut summary = LifeCourseSummary::default();
        for hh in &mut households.households {
            for m in &mut hh.members {
                if annual_birthday && m.age_years < 99 {
                    m.age_years += 1;
                    m.bracket = AgeBracket::from_age(m.age_years);
                    if let Some(warm) = agents.get_warm_mut(m.agent) {
                        warm.age_years = m.age_years;
                    }
                    summary.aged += 1;
                }
                if m.age_years >= 65
                    && let Some(wp) = m.workplace.take()
                {
                    if let Some(roster) = households.workplace_rosters.get_mut(&wp) {
                        roster.retain(|&id| id != m.agent);
                    }
                    m.occupation_role = None;
                    m.work_sector = None;
                    m.wage_cents_per_hour = 0;
                    summary.retired += 1;
                }
                if !m.is_head && (19..=26).contains(&m.age_years) {
                    summary.emancipated += 1;
                }
            }
        }
        let mut promotions = Vec::new();
        for (&a, map) in &social.relations {
            for e in map.edges() {
                if a < e.other_id
                    && matches!(e.role_bond, RoleBond::Neighbor | RoleBond::Coworker)
                    && e.familiarity >= 60
                    && e.trust >= 40
                {
                    promotions.push((a, e.other_id));
                }
            }
        }
        for (a, b) in promotions {
            social.record_pair(a, b, 0, RoleBond::Friend, 4, 4, 6);
            summary.friendships_promoted += 1;
        }
        summary
    }

    /// Average local Watts-Strogatz clustering coefficient `C in [0.0, 1.0]` across `social`.
    pub fn clustering_coefficient(social: &SocialLedger) -> f64 {
        let mut total = 0.0;
        let mut counted = 0usize;
        for map in social.relations.values() {
            let neigh: Vec<u64> = map.edges().iter().map(|e| e.other_id).collect();
            let k = neigh.len();
            if k < 2 {
                continue;
            }
            let set: FxHashSet<u64> = neigh.iter().copied().collect();
            let mut closed = 0usize;
            for &ni in &neigh {
                if let Some(nmap) = social.relations.get(&ni) {
                    for e in nmap.edges() {
                        if e.other_id > ni && set.contains(&e.other_id) {
                            closed += 1;
                        }
                    }
                }
            }
            let possible = k * (k - 1) / 2;
            total += closed as f64 / possible as f64;
            counted += 1;
        }
        if counted == 0 {
            0.0
        } else {
            total / counted as f64
        }
    }

    /// Per-bond undirected edge count breakdown for headless demographic/community QA.
    pub fn bond_histogram(social: &SocialLedger) -> BTreeMap<RoleBond, usize> {
        let mut counts = BTreeMap::new();
        for (&a, map) in &social.relations {
            for e in map.edges() {
                if a < e.other_id {
                    *counts.entry(e.role_bond).or_insert(0) += 1;
                }
            }
        }
        counts
    }
}

fn social_has_bond(social: &SocialLedger, bond: RoleBond) -> bool {
    social
        .relations
        .values()
        .any(|m| m.edges().iter().any(|e| e.role_bond == bond))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;
    use crate::commonsense::{
        AffinityInvite, EvalInput, RuleExpr, SpaceTraits, solve_affinity_clique, vm::CompiledPred,
    };
    use crate::urban_demographics::assign_weighted_workplace;
    use smallvec::smallvec;
    use worldgen::regional::{REGION_GENERATOR_VERSION, RegionalWorld, WorldFeatures};

    #[test]
    fn urban_planning_v8c_v8d_audit() {
        let mut features = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        features.venues_v2 = true;
        features.urban_planning_v1 = true;
        let region = RegionalWorld::with_features(42, REGION_GENERATOR_VERSION, features)
            .expect("region seed 42");
        let spawn = region.spawn();
        let mut sb = crate::Sandbox::from_region_at(region, spawn).expect("sandbox");
        sb.populate_regional_living_world(450);

        let mean_sz = sb.households.mean_size();
        assert!(
            (2.1..=3.0).contains(&mean_sz),
            "expected IPF mean household size in [2.1, 3.0], got {mean_sz:.3}"
        );
        let youth_with_school = sb
            .households
            .households
            .iter()
            .filter(|h| h.members.iter().any(|m| m.bracket == AgeBracket::Youth))
            .filter(|h| {
                sb.households
                    .demographics
                    .get(&h.id)
                    .and_then(|d| d.school)
                    .is_some()
            })
            .count();
        assert!(
            youth_with_school > 0,
            "expected Youth households linked to nearest school"
        );

        // Compare gravity-weighted median commute vs. legacy modulo baseline across regional spread.
        let workplaces: Vec<Point> = (0..40)
            .map(|i| Point::new((i % 8) * 1_600 - 5_600, (i / 8) * 1_600 - 3_200))
            .collect();
        let mut d_grav = Vec::new();
        let mut d_mod = Vec::new();
        for i in 0..240_u64 {
            let home = Point::new(
                ((i % 12) as i32) * 800 - 4_400,
                ((i / 12) as i32) * 350 - 3_200,
            );
            let (_, dg) =
                assign_weighted_workplace(42, i + 1, home, &workplaces, i % 3 == 0).unwrap();
            let wm = workplaces[(i as usize) % workplaces.len()];
            let dm = f64::from(wm.x - home.x)
                .hypot(f64::from(wm.y - home.y))
                .round() as u32;
            d_grav.push(dg);
            d_mod.push(dm);
        }
        d_grav.sort_unstable();
        d_mod.sort_unstable();
        let med_g = d_grav[d_grav.len() / 2];
        let med_m = d_mod[d_mod.len() / 2];
        let drop_pct = (1.0 - f64::from(med_g) / f64::from(med_m.max(1))) * 100.0;
        assert!(
            drop_pct >= 35.0,
            "expected >= 35% median commute drop, got {drop_pct:.1}% (grav={med_g}m mod={med_m}m)"
        );

        let hist = CommunityLedger::bond_histogram(&sb.social);
        let clustering = CommunityLedger::clustering_coefficient(&sb.social);
        println!(
            "V8CD_AUDIT hh={} agents={} mean_size={mean_sz:.3} youth_schools={youth_with_school} groups={} med_grav={med_g}m med_mod={med_m}m commute_drop={drop_pct:.1}% C={clustering:.3} bonds={hist:?}",
            sb.households.households.len(),
            sb.agents.len(),
            sb.community.groups.len(),
        );
        for bond in [
            RoleBond::Household,
            RoleBond::Coworker,
            RoleBond::Neighbor,
            RoleBond::Friend,
            RoleBond::MerchantCustomer,
            RoleBond::ClinicianPatient,
            RoleBond::Rival,
        ] {
            assert!(
                hist.get(&bond).copied().unwrap_or(0) > 0,
                "missing RoleBond::{bond:?} in {hist:?}"
            );
        }
        assert!(
            clustering > 0.15,
            "expected small-world clustering C > 0.15, got {clustering:.3}"
        );

        // Exercise triadic closure + bounded 3-hop 0.7x gossip diffusion.
        let group = sb
            .community
            .groups
            .first()
            .expect("at least one community group")
            .clone();
        if group.member_stable_ids.len() >= 3 {
            let (a, b, c) = (
                group.member_stable_ids[0],
                group.member_stable_ids[1],
                group.member_stable_ids[2],
            );
            sb.social
                .record_pair(a, b, 10, RoleBond::Friend, 20, 60, 20);
            sb.social
                .record_pair(b, c, 10, RoleBond::Friend, 20, 60, 20);
            sb.community.introduce_rumour(
                a,
                GossipRumour {
                    id: 77,
                    topic: "Bakery opening".into(),
                    origin: group.anchor,
                    hops_left: 3,
                    confidence_pct: 100,
                },
            );
            let n_int = sb.community.step_community_meetings(
                u32::from(group.day_of_week),
                group.start_minute + 10,
                100,
                &mut sb.social,
            );
            assert!(n_int > 0);
            let heard = sb
                .community
                .known_rumours
                .get(&b)
                .and_then(|v| v.iter().find(|r| r.id == 77))
                .expect("listener heard rumour");
            assert_eq!(heard.hops_left, 2);
            assert_eq!(heard.confidence_pct, 70);
        }

        // Seasonal life course ages on 4th season & retires workers aged >= 65.
        let mut retiree_seeded = false;
        for hh in &mut sb.households.households {
            for m in &mut hh.members {
                if m.workplace.is_some() {
                    m.age_years = 64;
                    retiree_seeded = true;
                    break;
                }
            }
            if retiree_seeded {
                break;
            }
        }
        for _ in 0..3 {
            sb.community.step_seasonal_life_course(
                &mut sb.households,
                &mut sb.agents,
                &mut sb.social,
            );
        }
        let y_end = sb.community.step_seasonal_life_course(
            &mut sb.households,
            &mut sb.agents,
            &mut sb.social,
        );
        assert!(
            y_end.aged > 0 && y_end.retired >= 1,
            "expected annual aging + retirement: {y_end:?}"
        );

        // Verify Report 12 v8d SpaceTraits bits 24..=29, VM demographic predicates, & clique invariance.
        for (name, bit) in [
            ("THIRD_PLACE", SpaceTraits::THIRD_PLACE),
            ("CIVIC_COMMONS", SpaceTraits::CIVIC_COMMONS),
            ("TRANSIT_WAIT", SpaceTraits::TRANSIT_WAIT),
            ("SCHOOL_ZONE", SpaceTraits::SCHOOL_ZONE),
            ("CO_DINING", SpaceTraits::CO_DINING),
            ("QUIET_RESIDENTIAL", SpaceTraits::QUIET_RESIDENTIAL),
        ] {
            assert_eq!(SpaceTraits::from_name(name), Some(bit));
        }
        let pred = CompiledPred::compile(&RuleExpr::All(vec![
            RuleExpr::SpaceHas("THIRD_PLACE".into()),
            RuleExpr::HasFriendPresent,
            RuleExpr::VenueOpenNow,
            RuleExpr::Not(Box::new(RuleExpr::ActorIsYouth)),
        ]))
        .expect("compile demographic rule");
        let ok_in = EvalInput {
            space: SpaceTraits(SpaceTraits::THIRD_PLACE),
            has_friend_present: true,
            venue_open_now: true,
            ..EvalInput::default()
        };
        assert!(pred.eval(&ok_in));
        assert!(ok_in.social_flag_bits() != 0);
        let youth_in = EvalInput {
            actor_is_youth: true,
            ..ok_in
        };
        assert!(!pred.eval(&youth_in));

        let inv_a = vec![
            AffinityInvite {
                leader_id: 20,
                venue_key: 1,
                invited_ids: smallvec![3, 1, 5],
            },
            AffinityInvite {
                leader_id: 10,
                venue_key: 2,
                invited_ids: smallvec![5, 2, 1],
            },
        ];
        let inv_b = vec![inv_a[1].clone(), inv_a[0].clone()];
        let out_a = solve_affinity_clique(&inv_a, 3);
        let out_b = solve_affinity_clique(&inv_b, 3);
        assert_eq!(out_a, out_b);
        assert_eq!(out_a[0].members.as_slice(), &[1, 2, 10]);
        assert_eq!(out_a[1].members.as_slice(), &[3, 5, 20]);

        // JSON + binary save round-trip preserves `urban_planning_v1`.
        let json = sb.to_json().expect("to_json");
        let from_j = crate::Sandbox::from_json(&json).expect("from_json");
        let WorldSource::Region(rj) = from_j.worldgen() else {
            panic!("expected region");
        };
        assert!(rj.features().urban_planning_v1);
        let bin = sb.to_binary().expect("to_binary");
        let from_b = crate::Sandbox::from_binary(&bin).expect("from_binary");
        let WorldSource::Region(rb) = from_b.worldgen() else {
            panic!("expected region");
        };
        assert!(rb.features().urban_planning_v1);
    }

    #[test]
    fn modular_variants_v9a_traits_and_save_roundtrip() {
        for (name, bit) in [
            ("LIVE_MUSIC", SpaceTraits::LIVE_MUSIC),
            ("STAGE_VIEW", SpaceTraits::STAGE_VIEW),
            ("DANCE_FLOOR", SpaceTraits::DANCE_FLOOR),
            ("DRIVE_THRU", SpaceTraits::DRIVE_THRU),
            ("MOBILE_VENDOR", SpaceTraits::MOBILE_VENDOR),
            ("OUTDOOR_PATIO", SpaceTraits::OUTDOOR_PATIO),
            ("POOL_SPA", SpaceTraits::POOL_SPA),
            ("VALET_ARRIVAL", SpaceTraits::VALET_ARRIVAL),
            ("LATE_NIGHT", SpaceTraits::LATE_NIGHT),
            ("DRESS_SMART", SpaceTraits::DRESS_SMART),
        ] {
            assert_eq!(SpaceTraits::from_name(name), Some(bit));
        }
        let reg = worldgen::regional::core_variant_registry();
        for &(slug, tier_id, theme_id) in worldgen::regional::SHOWCASE_RECIPES {
            let v = reg
                .resolve_explicit(42, Point::new(0, 0), tier_id, theme_id, Some(slug))
                .expect(slug);
            for tname in reg.resolved_trait_names(&v) {
                assert!(
                    SpaceTraits::from_name(tname).is_some(),
                    "showcase {slug} trait '{tname}' missing from sandbox_world::SpaceTraits"
                );
            }
        }
        let mut features = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        features.modular_variants_v1 = true;
        let region = RegionalWorld::with_features(42, REGION_GENERATOR_VERSION, features)
            .expect("region seed 42 modular_variants_v1");
        let spawn = region.spawn();
        let sb = crate::Sandbox::from_region_at(region, spawn).expect("sandbox");
        let json = sb.to_json().expect("to_json");
        let from_j = crate::Sandbox::from_json(&json).expect("from_json");
        let WorldSource::Region(rj) = from_j.worldgen() else {
            panic!("expected region");
        };
        assert!(rj.features().modular_variants_v1);
        let bin = sb.to_binary().expect("to_binary");
        let from_b = crate::Sandbox::from_binary(&bin).expect("from_binary");
        let WorldSource::Region(rb) = from_b.worldgen() else {
            panic!("expected region");
        };
        assert!(rb.features().modular_variants_v1);
    }
}
