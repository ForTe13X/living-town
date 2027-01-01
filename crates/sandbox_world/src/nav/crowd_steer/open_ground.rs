//! An open area has no doors, traffic or signed routes. A connected
//! group still needs the normal queue, swap and rotation decisions.

use super::*;

/// For unrestricted movement only. Separate walkers with independent,
/// vacant destinations from connected lines, merges and exchanges. Keep
/// all three bitmaps local to this call and reuse the normal queue rules.
pub(crate) fn step_open_ground(
    agents: &mut [AgentKinematic],
    doors: &mut DoorwayQueueManager,
    scratch: &mut CrowdSteerScratch,
) -> CrowdStepStats {
    let n = agents.len();
    if doors.queues.is_empty()
        && scratch.desired_keys.len() >= n
        && agents
            .iter()
            .all(|k| (k.pos_x, k.pos_y) == (k.goal_x, k.goal_y))
    {
        scratch.desired_keys[..n].fill(0);
        for k in agents {
            if k.flags & FLAG_ALIVE != 0 {
                k.blocked_ticks = 0;
            }
        }
        return CrowdStepStats::default();
    }
    if n >= 256
        && doors.queues.is_empty()
        && scratch.desired_keys.len() >= n
        && agents[0].level == agents[1].level
        && (agents[0].flags & (FLAG_ALIVE | FLAG_SEATED | FLAG_SLEEPING)) == FLAG_ALIVE
        && (agents[0].pos_x, agents[0].pos_y) != (agents[0].goal_x, agents[0].goal_y)
        && let Some(moves) = scratch.separate_walkers(agents)
    {
        let stats = CrowdStepStats {
            moves,
            ..Default::default()
        };
        if moves == n {
            return stats;
        }
        return resolve_claims(
            agents,
            doors,
            &[],
            scratch,
            None,
            |i| AgentId(i as u32),
            |_| None,
            |_, _, _| true,
            |_, _| None,
            |_| {},
            stats,
        );
    }
    step_crowd_movements_with_scratch(
        agents,
        doors,
        &[],
        scratch,
        |_, _| true,
        |_| None,
        |_| false,
        |_| {},
    )
}

impl CrowdSteerScratch {
    #[inline(never)]
    fn separate_walkers(&mut self, agents: &mut [AgentKinematic]) -> Option<usize> {
        const SIDE: usize = 512;
        const WORDS: usize = SIDE * SIDE / u64::BITS as usize;
        #[inline(always)]
        fn index(p: Point) -> (usize, u64) {
            let i = (p.x as usize & (SIDE - 1)) + (p.y as usize & (SIDE - 1)) * SIDE;
            (i >> 6, 1u64 << (i & 63))
        }
        let level = agents[0].level;
        let mut min = Point::new(i32::MAX, i32::MAX);
        let mut max = Point::new(i32::MIN, i32::MIN);
        let mut occupied = [0u64; WORDS];
        for k in agents.iter() {
            let p = Point::new(k.pos_x, k.pos_y);
            if (k.flags & (FLAG_ALIVE | FLAG_SEATED | FLAG_SLEEPING)) != FLAG_ALIVE
                || k.level != level
                || k.blocked_ticks >= 2
                || (p.x, p.y) == (k.goal_x, k.goal_y)
            {
                return None;
            }
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            let (word, bit) = index(p);
            if occupied[word] & bit != 0 {
                return None;
            }
            occupied[word] |= bit;
        }
        // The masked coordinates are unique over the entire rectangle,
        // including a one-tile step beyond each side, even across zero.
        if max.x.abs_diff(min.x) >= SIDE as u32 - 2
            || max.y.abs_diff(min.y) >= SIDE as u32 - 2
            || !Point::new(min.x.checked_sub(1)?, min.y.checked_sub(1)?).in_bounds()
            || !Point::new(max.x.checked_add(1)?, max.y.checked_add(1)?).in_bounds()
        {
            return None;
        }
        let mut claimed = [0u64; WORDS];
        let mut shared = [0u64; WORDS];
        let mut conflicts = 0;
        self.begin_proposals(agents.len());
        for (k, key) in agents.iter().zip(&mut self.desired_keys) {
            let p = Point::new(k.pos_x, k.pos_y);
            let dx = k.goal_x - p.x;
            let dy = k.goal_y - p.y;
            let dest = if dx == 0 || dy == 0 {
                Point::new(p.x + dx.signum(), p.y + dy.signum())
            } else {
                let (first, second) = diagonal_steps(p, dx, dy, k.blocked_ticks);
                let (w, b) = index(first);
                if occupied[w] & b != 0 {
                    let (j, m) = index(second);
                    if occupied[j] & m != 0 { first } else { second }
                } else {
                    first
                }
            };
            let (w, b) = index(dest);
            if (occupied[w] | claimed[w]) & b != 0 {
                shared[w] |= b;
                conflicts += 1;
            }
            claimed[w] |= b;
            *key = pack_storey_occ_key(StoreyPosition { point: dest, level });
        }
        if conflicts == 0 {
            for (k, &key) in agents.iter_mut().zip(&self.desired_keys) {
                apply_move(k, unpack_storey_occ_key(key));
            }
            self.moved_epoch[..agents.len()].fill(self.epoch);
            return Some(agents.len());
        }
        // One conflict involves at most two new walkers (the claimant
        // and the existing occupant or first claimant). No other origin
        // can be requested or used for a swap in this frame.
        self.tile_occ.prepare((conflicts * 2).min(agents.len()));
        self.may_hold_slot.clear();
        self.may_hold_slot.resize(agents.len(), false);
        for (i, k) in agents.iter_mut().enumerate() {
            let p = Point::new(k.pos_x, k.pos_y);
            let dest = unpack_storey_occ_key(self.desired_keys[i]);
            let (a, b) = index(p);
            let (c, d) = index(dest.point);
            if claimed[a] & b == 0 && shared[c] & d == 0 {
                apply_move(k, dest);
                self.moved_epoch[i] = self.epoch;
            } else {
                self.home_occ_slot[i] = self
                    .tile_occ
                    .add_occupant(StoreyPosition { point: p, level }, i);
                self.active_movers.push(i as u32);
            }
        }
        debug_assert!(self.active_movers.len() <= conflicts * 2);
        for j in 0..self.active_movers.len() {
            let i = self.active_movers[j] as usize;
            let key = self.desired_keys[i];
            self.claim(i, agents[i].blocked_ticks, key, self.tile_occ.lookup(key));
        }
        Some(agents.len() - self.active_movers.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_and_contested_steps_match_complete_queues_across_seams_and_levels() {
        let mut scratch = CrowdSteerScratch::with_capacity(1024);
        let capacity = scratch.heap_capacity_bytes();
        let mut full = CrowdSteerScratch::with_capacity(1024);
        let mut doors = DoorwayQueueManager::default();
        for (start, spacing, level) in [(-530, 1, -3), (-26, 2, 0), (500, 3, 7), (0, 17, 1)] {
            let mut walkers: Vec<_> = (0..1024)
                .map(|i| {
                    let x = start + (i % 32) * spacing;
                    let y = start + (i / 32) * spacing;
                    AgentKinematic {
                        flags: FLAG_ALIVE,
                        level,
                        pos_x: x,
                        pos_y: y,
                        goal_x: x + if i % 2 == 0 { 6 } else { -6 },
                        goal_y: y + if i % 3 == 0 { -5 } else { 5 },
                        blocked_ticks: (i % 2) as u8,
                        ..Default::default()
                    }
                })
                .collect();
            for tick in 0..16 {
                match tick {
                    10 => {
                        walkers[511].level += 1;
                        walkers[17].flags |= FLAG_SEATED;
                    }
                    11 => {
                        walkers[511].level = level;
                        walkers[17].flags = FLAG_ALIVE;
                        walkers[10].pos_x = walkers[11].pos_x;
                        walkers[10].pos_y = walkers[11].pos_y;
                    }
                    14 => {
                        for k in &mut walkers {
                            k.goal_x = k.pos_x;
                            k.goal_y = k.pos_y;
                            k.blocked_ticks = 2;
                        }
                    }
                    _ => {}
                }
                let mut expected = walkers.clone();
                let prior = step_crowd_movements_with_scratch(
                    &mut expected,
                    &mut DoorwayQueueManager::default(),
                    &[],
                    &mut full,
                    |_, _| true,
                    |_| None,
                    |_| false,
                    |_| {},
                );
                let now = step_open_ground(&mut walkers, &mut doors, &mut scratch);
                assert_eq!(walkers, expected, "start {start}, tick {tick}");
                assert_eq!(
                    (now.moves, now.swaps, now.yields),
                    (prior.moves, prior.swaps, prior.yields)
                );
                for i in 0..walkers.len() {
                    assert_eq!(scratch.waiting_for_space(i), full.waiting_for_space(i));
                }
                assert_eq!(scratch.heap_capacity_bytes(), capacity);
            }
        }
    }
}
