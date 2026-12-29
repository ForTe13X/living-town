//! Build the ordering once per change of visible terrain. Interleaving
//! must persist across updates, even when the pool accepts one job at a time.
use super::{
    DistantCellKey, DistantLodState, LodRing, Point, Ring4SectorKey, cell_world_bounds,
    ring4_sector_world_bounds,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Request {
    Terrain(DistantCellKey),
    Horizon(Ring4SectorKey),
}

type Ranked = ((i64, i32, i32), Request);

#[derive(Default)]
pub(super) struct Queue {
    lanes: Option<[Vec<Ranked>; 3]>,
    turn: usize,
}

impl Queue {
    /// Keep the turn across cutout repairs. Even if every update
    /// changes the resident window, outer cells still get a slot.
    pub(super) fn invalidate(&mut self) {
        self.lanes = None;
    }
}

impl DistantLodState {
    /// None means the desired set changed. An empty queue means every
    /// requested tile was submitted, although workers may still be busy.
    pub(super) fn plan_requests(&mut self, player: Point) {
        if self.requests.lanes.is_some() {
            return;
        }
        let priority = |(min, max): (Point, Point), index: Point| {
            let dx = (i64::from(min.x) + i64::from(max.x)) / 2 - i64::from(player.x);
            let dz = (i64::from(min.y) + i64::from(max.y)) / 2 - i64::from(player.y);
            (dx * dx + dz * dz, index.x, index.y)
        };
        let mut queues = [Vec::new(), Vec::new(), Vec::new()];
        for (&(ring, cell), &border_mask) in &self.desired {
            let key = DistantCellKey {
                ring,
                cell,
                border_mask,
                request_epoch: self.request_epoch,
            };
            if self
                .spawned
                .get(&(ring, cell))
                .is_some_and(|(k, _)| *k == key)
                || self.inflight.contains_key(&key)
                || self.ready.iter().any(|built| built.key == key)
            {
                continue;
            }
            let rank = priority(cell_world_bounds(ring, cell), cell);
            queues[usize::from(ring == LodRing::Ring3)].push((rank, Request::Terrain(key)));
        }
        for (&sector, &(r3_min_c3, r3_max_c3)) in &self.ring4_desired {
            let key = Ring4SectorKey {
                sector,
                r3_min_c3,
                r3_max_c3,
                request_epoch: self.horizon_epoch,
            };
            if self
                .ring4_spawned
                .get(&sector)
                .is_some_and(|(k, _)| *k == key)
                || self.ring4_inflight.contains_key(&key)
                || self.ring4_ready.iter().any(|built| built.key == key)
            {
                continue;
            }
            let rank = priority(ring4_sector_world_bounds(sector), sector);
            queues[2].push((rank, Request::Horizon(key)));
        }

        for q in &mut queues {
            q.sort_unstable_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        }
        self.requests.lanes = Some(queues);
    }

    pub(super) fn next_request(&mut self) -> Option<Request> {
        // Take the nearest two inner tiles, one outer tile and one
        // horizon sector per round. Skip empty lanes without losing a turn.
        const ROUND: [usize; 4] = [0, 0, 1, 2];
        let queues = self.requests.lanes.as_mut()?;
        for _ in 0..ROUND.len() {
            let lane = ROUND[self.requests.turn];
            self.requests.turn = (self.requests.turn + 1) % ROUND.len();
            if let Some((_, request)) = queues[lane].pop() {
                return Some(request);
            }
        }
        None
    }

    pub(in crate::assembly_view) fn queued_tiles(&self) -> Option<usize> {
        self.requests
            .lanes
            .as_ref()
            .map(|lanes| lanes.iter().map(Vec::len).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::super::ChunkCoord;
    use super::*;
    use bevy::prelude::Entity;

    #[test]
    fn one_slot_serves_every_ring_even_while_the_resident_window_moves() {
        let here = Point::new(0, 0);
        let near = |x| DistantCellKey {
            ring: LodRing::Ring2,
            cell: Point::new(x, 0),
            border_mask: 5,
            request_epoch: 7,
        };
        let far = DistantCellKey {
            ring: LodRing::Ring3,
            ..near(-1)
        };
        let sky = Ring4SectorKey {
            sector: Point::new(-3, 2),
            r3_min_c3: Point::new(-8, -8),
            r3_max_c3: Point::new(8, 8),
            request_epoch: 4,
        };
        let expected = [
            Request::Terrain(near(-1)),
            Request::Terrain(near(0)),
            Request::Terrain(far),
            Request::Horizon(sky),
            Request::Terrain(near(1)),
            Request::Terrain(near(3)),
        ];
        for churn in [false, true] {
            let mut run = DistantLodState {
                request_epoch: 7,
                horizon_epoch: 4,
                ..Default::default()
            };
            for key in [near(3), near(0), near(1), near(-1), far] {
                run.desired.insert((key.ring, key.cell), key.border_mask);
            }
            run.ring4_desired
                .insert(sky.sector, (sky.r3_min_c3, sky.r3_max_c3));
            // A stale border still needs a new build.
            let old = DistantCellKey {
                border_mask: 1,
                ..near(1)
            };
            run.spawned
                .insert((old.ring, old.cell), (old, Entity::PLACEHOLDER));
            for (i, want) in expected.into_iter().enumerate() {
                if churn {
                    run.refresh_residents([ChunkCoord::new(i as i32, 0)].into_iter());
                }
                run.plan_requests(here);
                assert_eq!(run.queued_tiles(), Some(expected.len() - i));
                assert_eq!(run.next_request(), Some(want));
                match want {
                    Request::Terrain(k) => {
                        run.spawned
                            .insert((k.ring, k.cell), (k, Entity::PLACEHOLDER));
                    }
                    Request::Horizon(k) => {
                        run.ring4_spawned.insert(k.sector, (k, Entity::PLACEHOLDER));
                    }
                }
            }
            assert_eq!(run.next_request(), None);
            assert_eq!(run.queued_tiles(), Some(0));
            run.update_desired_with_hysteresis(Point::new(20_000, -20_000));
            assert_eq!(run.queued_tiles(), None);
        }
    }
}
