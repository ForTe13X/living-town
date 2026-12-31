//! Find homes near a cross-section of the real employers in the survey.
//! A household can bid near a workplace and still lose the job if the
//! final walk to its assigned post is too long or the opening is filled.
use super::{District, DwellingLot, Establishment};
use crate::{
    Sandbox,
    agents::AgentId,
    households::{AgeBracket, Household},
    nav,
};
use smallvec::SmallVec;
use std::collections::BTreeMap;
use worldgen::{Point, regional::NonGridInteriorFixtures, storeys::StoreyPosition};

const WINDOW: usize = 12;
pub(super) const WALK_LIMIT: u32 = crate::economy::labor_market::MAX_HIRING_COMMUTE_TILES;

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

impl District {
    /// One opening per trade before taking another of the same type.
    /// Favour the closest door within each trade. Empty jobs and already
    /// occupied posts never expand the bidding pool.
    pub(super) fn openings(&self, world: &Sandbox) -> Vec<Establishment> {
        if self.interiors.is_empty() {
            return Vec::new();
        }
        let mut trades = BTreeMap::new();
        let mut queue = Vec::new();
        let doors: super::FxHashSet<_> = self.interiors.iter().map(|f| f.door).collect();
        for &plan in &self.employers {
            if !doors.contains(&plan.site)
                || world
                    .households
                    .workplace_rosters
                    .get(&plan.site)
                    .is_some_and(|ids| !ids.is_empty())
            {
                continue;
            }
            trades.entry(plan.role).or_insert_with(Vec::new).push(plan);
        }
        let focus = world.player();
        for sites in trades.values_mut() {
            sites.sort_unstable_by_key(|s| (distance(focus, s.site), s.site));
            queue.extend(sites.iter().copied().enumerate());
        }
        queue.sort_unstable_by_key(|(round, p)| (*round, distance(focus, p.site), p.site));
        queue.into_iter().map(|(_, p)| p).collect()
    }
}

fn rank(lot: &DwellingLot, job: Establishment) -> (u32, StoreyPosition) {
    let walk = distance(lot.building, job.site) + u32::from(lot.home.level.unsigned_abs());
    (walk, lot.home)
}

pub(super) fn closest(pool: &[DwellingLot], job: Establishment) -> usize {
    pool.iter()
        .enumerate()
        .min_by_key(|(_, lot)| rank(lot, job))
        .expect("available home")
        .0
}

/// Retain the original household size and bid-rent criteria. Only the
/// window of dwellings the household sees changes with its job search.
pub(super) fn shortlist(
    pool: &[DwellingLot],
    members: usize,
    offer: Option<Establishment>,
) -> SmallVec<[usize; WINDOW]> {
    let suitable = pool.iter().enumerate().filter(|(_, l)| l.fits(members));
    let Some(job) = offer else {
        return suitable.take(WINDOW).map(|(i, _)| i).collect();
    };
    let mut nearest: Vec<_> = suitable.map(|(i, lot)| (rank(lot, job), i)).collect();
    if nearest.len() > WINDOW {
        nearest.select_nth_unstable(WINDOW);
        nearest.truncate(WINDOW);
    }
    nearest.sort_unstable();
    nearest.into_iter().map(|(_, i)| i).collect()
}

fn to_door(fx: &NonGridInteriorFixtures, at: StoreyPosition) -> Option<u32> {
    let steps = |from: Point, to: Point, level| {
        if from == to {
            return Some(0);
        }
        let path = nav::local_astar_weighted(
            from,
            to,
            false,
            None,
            fx.interior_tiles.len() + 2,
            1,
            None,
            |a, b| (fx.allows_step(level, a, b) && fx.allows_step(level, b, a)).then_some(1),
        )?;
        Some(path.len() as u32)
    };
    let descent = u32::from(at.level.unsigned_abs());
    if descent == 0 {
        return steps(at.point, fx.door, 0);
    }
    Some(steps(at.point, fx.stair_tile, at.level)? + descent + steps(fx.stair_tile, fx.door, 0)?)
}

fn between(world: &Sandbox, home: Point, work: Point) -> Option<u32> {
    if home == work {
        return Some(0);
    }
    let path = nav::local_astar_weighted(
        home,
        work,
        false,
        None,
        1536,
        2 * nav::SIDEWALK_BASE_STEP_COST,
        None,
        |a, b| world.agent_ground_step_cost_for_goal(a, b, work),
    )?;
    let mut p = home;
    for &q in &path {
        world.agent_ground_step_cost_for_goal(q, p, home)?;
        p = q;
    }
    Some(path.len() as u32)
}

/// The opening is provisional until we know which household member
/// gets it. Check their own sleeping storey and the actual staff post.
/// The street leg must be legal in both directions. The indoor legs use
/// the same door, openings and stair landing as the resident journey.
pub(super) fn first_commuter(
    world: &Sandbox,
    household: &Household,
    job: Establishment,
) -> Option<AgentId> {
    let mut candidates = household
        .members
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            if m.bracket != AgeBracket::Adult {
                return None;
            }
            let from = household.slot_for_member(i);
            (distance(from.point, job.site) <= WALK_LIMIT).then_some((m.agent, from))
        })
        .peekable();
    candidates.peek()?;

    // The shift and both doorways belong to the offer. Only the route
    // from an adult's own bed to the shared entrance differs by member.
    let origin = household.building;
    let (_, home) = world.resolve_non_grid_at(origin)?;
    let (_, work) = world.resolve_non_grid_at(job.site)?;
    let post = world.staff_position(job.site, job.role, 0)?;
    let shared = to_door(&work, post)? + between(world, origin, job.site)?;
    let remaining = WALK_LIMIT.checked_sub(shared)?;
    candidates.find_map(|(id, from)| (to_door(&home, from)? <= remaining).then_some(id))
}
