//! Residents meet in person across a passable boundary at their shared address,
//! using a 2 m Spatial Hash Grid neighbor query (`O(N)`) and capped relation tracking
//! (`MAX_RELATIONS_PER_AGENT = 32`).

use super::*;
use crate::agents::{
    AgentId, AgentKinematic, FLAG_ALIVE, relations::MAX_RELATIONS_PER_AGENT, spatial::SpatialHash2m,
};
use rustc_hash::FxHashMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Acquaintance {
    pub person_id: u64,
    pub name: String,
    pub greetings: u32,
    pub last_greeting_tick: u64,
    pub relationship: &'static str,
}

impl Resident {
    pub fn is_greeting(&self, tick: u64) -> bool {
        self.activity == Activity::Waiting
            && self.social.as_ref().is_some_and(|s| {
                tick.checked_sub(s.last_greeting_tick)
                    .is_some_and(|age| age < 3)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Meeting {
    pair: [usize; 2],
    count: u32,
    last: u64,
    together: bool,
}

pub(super) fn validate(site: &Site) -> Result<(), String> {
    if !site.meetings.windows(2).all(|w| w[0].pair < w[1].pair)
        || site.meetings.iter().any(|m| {
            m.pair[0] >= m.pair[1]
                || m.pair[1] >= site.people.len()
                || m.count == 0
                || m.last > site.last_tick
                || m.last == 0
                || u64::from(m.count) > m.last
        })
    {
        return Err("invalid resident greeting history".into());
    }
    Ok(())
}

pub(super) fn closest(site: &Site, seed: u64, who: usize) -> Option<Acquaintance> {
    let m = site
        .meetings
        .iter()
        .filter(|m| m.pair.contains(&who))
        .max_by_key(|m| (m.last, m.count))?;
    let other = if m.pair[0] == who {
        m.pair[1]
    } else {
        m.pair[0]
    };
    let id = identity(seed, site.address, other);
    let home = site.duties[who].household && site.duties[other].household;
    let relationship = match (home, m.count >= 2) {
        (true, true) => "close housemate",
        (true, false) => "housemate",
        (false, true) => "familiar colleague",
        (false, false) => "colleague",
    };
    Some(Acquaintance {
        person_id: id,
        name: plan::name(id),
        greetings: m.count,
        last_greeting_tick: m.last,
        relationship,
    })
}

/// Spatial-hash-accelerated meeting pass (`O(N)` instead of `O(N^2)`), enforcing
/// `MAX_RELATIONS_PER_AGENT = 32` edges per resident.
pub(super) fn meet(
    world: &Sandbox,
    site: &mut Site,
    plan: &Plan,
    tick: u64,
    listener: Option<usize>,
) {
    let n = site.people.len();
    if n < 2 {
        return;
    }

    let available = |p: &Person| {
        !p.lounge_seated
            && p.home_activity.is_none()
            && p.portion.is_none()
            && p.parcel.is_none()
            && p.hold == 0
            && p.hunger < 80
            && !matches!(p.activity, Activity::Working | Activity::Eating)
    };

    // Build a 2 m spatial hash over `site.people` so neighbor detection is O(N) not O(N^2).
    let mut kinematics = Vec::with_capacity(n);
    for (idx, p) in site.people.iter().enumerate() {
        kinematics.push(AgentKinematic {
            pos_x: p.point.x,
            pos_y: p.point.y,
            level: plan.key.level,
            facing: p.facing,
            flags: FLAG_ALIVE,
            ..AgentKinematic::default()
        });
        let _ = idx;
    }
    let mut grid = SpatialHash2m::with_capacity(n * 2);
    grid.rebuild(&kinematics);

    // Track per-agent relation counts for enforcing `MAX_RELATIONS_PER_AGENT = 32`.
    let mut rel_counts: FxHashMap<usize, usize> = FxHashMap::default();
    for m in &site.meetings {
        *rel_counts.entry(m.pair[0]).or_default() += 1;
        *rel_counts.entry(m.pair[1]).or_default() += 1;
    }

    // Clear `together` flags ONLY for pairs that are no longer adjacent (O(|meetings|)).
    let is_adjacent = |a_pos: Point, b_pos: Point| {
        if plan.key.level == world.player_level() {
            world.terrain_step_between(a_pos, b_pos)
        } else {
            crate::cardinal_neighbors(a_pos, b_pos) && plan.passable(world, a_pos, b_pos)
        }
    };
    for m in &mut site.meetings {
        if m.together {
            let a_pos = site.people[m.pair[0]].point;
            let b_pos = site.people[m.pair[1]].point;
            if !is_adjacent(a_pos, b_pos) {
                m.together = false;
            }
        }
    }

    // Query 2 m spatial hash neighbors (radius = 1 m -> cardinal neighbors) per person.
    let mut neighbors: Vec<AgentId> = Vec::with_capacity(8);
    let mut candidate_pairs: Vec<[usize; 2]> = Vec::new();
    for a in 0..n {
        if listener == Some(a)
            || !available(&site.people[a])
            || site.duties.get(a).and_then(|d| d.lodging).is_some()
        {
            continue;
        }
        let a_pos = site.people[a].point;
        grid.query_radius(
            &kinematics,
            a_pos.x,
            a_pos.y,
            plan.key.level,
            1,
            &mut neighbors,
        );
        for &nb in &neighbors {
            let b = nb.0 as usize;
            if b <= a {
                continue;
            }
            if listener == Some(b)
                || !available(&site.people[b])
                || site.duties.get(b).and_then(|d| d.lodging).is_some()
            {
                continue;
            }
            if is_adjacent(a_pos, site.people[b].point) {
                candidate_pairs.push([a, b]);
            }
        }
    }
    candidate_pairs.sort_unstable();
    candidate_pairs.dedup();

    for pair in candidate_pairs {
        let [a, b] = pair;
        let a_pos = site.people[a].point;
        let b_pos = site.people[b].point;
        let found = site.meetings.binary_search_by_key(&pair, |m| m.pair);
        match found {
            Ok(i) => {
                let m = &mut site.meetings[i];
                if m.together || tick.saturating_sub(m.last) < 16 {
                    continue;
                }
                m.count = m.count.saturating_add(1);
                m.last = tick;
                m.together = true;
            }
            Err(i) => {
                // Enforce `MAX_RELATIONS_PER_AGENT = 32` cap by evicting stalest edge if full.
                for who in [a, b] {
                    if rel_counts.get(&who).copied().unwrap_or(0) >= MAX_RELATIONS_PER_AGENT
                        && let Some((evict_idx, evicted_pair)) = site
                            .meetings
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| m.pair.contains(&who))
                            .min_by_key(|(_, m)| (m.last, m.count))
                            .map(|(idx, m)| (idx, m.pair))
                    {
                        site.meetings.remove(evict_idx);
                        for member in evicted_pair {
                            if let Some(c) = rel_counts.get_mut(&member) {
                                *c = c.saturating_sub(1);
                            }
                        }
                    }
                }
                let insert_at = match site.meetings.binary_search_by_key(&pair, |m| m.pair) {
                    Ok(_) => continue,
                    Err(pos) => pos.min(site.meetings.len()),
                };
                let _ = i;
                site.meetings.insert(
                    insert_at,
                    Meeting {
                        pair,
                        count: 1,
                        last: tick,
                        together: true,
                    },
                );
                *rel_counts.entry(a).or_default() += 1;
                *rel_counts.entry(b).or_default() += 1;
            }
        }
        let direction = match (b_pos.x - a_pos.x, b_pos.y - a_pos.y) {
            (0, -1) => 0,
            (1, 0) => 1,
            (0, 1) => 2,
            (-1, 0) => 3,
            _ => continue,
        };
        for (i, facing) in [(a, direction), (b, (direction + 2) % 4)] {
            let p = &mut site.people[i];
            p.facing = facing;
            p.activity = Activity::Waiting;
            p.hold = 2;
        }
    }
}
