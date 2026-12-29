//! Extra walking minutes in an accelerated update. The routine chooses
//! one route prefix. Every edge still competes for its destination in
//! the discrete movement pass and may be stopped by a gate or traffic.

use super::*;
use smallvec::SmallVec;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RouteMinute {
    pub to: StoreyPosition,
    /// The destination on this floor, for access and frontage costs.
    pub toward: Point,
}

#[derive(Clone, Debug)]
pub(super) struct Continuation {
    at: StoreyPosition,
    pub(super) following: SmallVec<[RouteMinute; 5]>,
    cursor: usize,
    minutes: u8,
}

impl TierSim {
    pub(crate) fn follow_route(
        &mut self,
        id: AgentId,
        mut following: SmallVec<[RouteMinute; 5]>,
        minutes: u8,
    ) {
        if minutes > 1
            && let Some(edge) = self.route_edges.get(&id)
        {
            following.insert(
                0,
                RouteMinute {
                    to: edge.to,
                    toward: edge.to.point,
                },
            );
            self.continuations.insert(
                id,
                Continuation {
                    at: edge.from,
                    following,
                    cursor: 0,
                    minutes,
                },
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn walk_remaining_minutes(
        &mut self,
        agents: &mut AgentStore,
        slots: &[usize],
        vehicle_tiles: &[Point],
        vehicle_vos: &[DynamicVehicleVo],
        region: Option<&RegionalWorld>,
        mut cost: impl FnMut(AgentId, StoreyPosition, StoreyPosition, StoreyPosition) -> Option<u32>,
        mut doorway: impl FnMut(StoreyPosition, StoreyPosition) -> Option<DoorState>,
        mut open: impl FnMut(AgentId, StoreyPosition, StoreyPosition) -> bool,
        mut close: impl FnMut(StoreyPosition),
    ) {
        if self.continuations.is_empty() {
            return;
        }
        // Keep stationary neighbours in occupancy. Waiting for an
        // occupied tile costs a minute. Retry that same edge only while
        // time remains. A refused or invalid edge ends the walk.
        let local = &mut self.local_k_scratch;
        local.clear();
        let mut moving = std::mem::take(&mut self.walking_scratch);
        moving.clear();
        for (index, &slot) in slots.iter().enumerate() {
            let mut k = agents.kinematics[slot];
            k.goal_x = k.pos_x;
            k.goal_y = k.pos_y;
            local.push(k);
            let id = AgentId(slot as u32);
            if Some(id) != self.controlled_actor && self.continuations.contains_key(&id) {
                moving.push((index, id));
            }
        }
        let mut minute = 1u8;
        while !moving.is_empty() {
            // The initial pass is complete. Reuse its exact-edge map
            // for this minute's validated stair proposals only.
            self.route_edges.clear();
            moving.retain(|&(index, id)| {
                let run = self.continuations.get_mut(&id).expect("active walk");
                if minute >= run.minutes {
                    return false;
                }
                let k = &mut local[index];
                let from = StoreyPosition {
                    point: Point::new(k.pos_x, k.pos_y),
                    level: k.level,
                };
                if from == run.following[run.cursor].to {
                    run.at = from;
                    run.cursor += 1;
                } else {
                    if from != run.at {
                        return false;
                    }
                    // A queued actor has no collision candidate until the
                    // prior entrant leaves. Keep their unused minutes,
                    // without giving them the latch or a free move.
                    if !self.crowd_scratch.waiting_for_space(index)
                        && !doorway(from, run.following[run.cursor].to)
                            .is_some_and(|d| self.doors.queue_position(d.anchor, id).is_some())
                    {
                        return false;
                    }
                }
                let Some(&step) = run.following.get(run.cursor) else {
                    return false;
                };
                let to = step.to;
                if from.level != to.level {
                    if from.level.abs_diff(to.level) != 1 || cost(id, from, to, to).is_none() {
                        return false;
                    }
                    self.route_edges.insert(
                        id,
                        RouteEdge {
                            from,
                            to,
                            may_pass_idle: false,
                        },
                    );
                } else if !crate::cardinal_neighbors(from.point, to.point) {
                    return false;
                }
                let next = to.point;
                k.goal_x = next.x;
                k.goal_y = next.y;
                if from.level == to.level
                    && k.level == 0
                    && k.tier == 0
                    && !vehicle_vos.is_empty()
                    && crate::nav::orca::wait_at_curb(
                        k,
                        self.clearance
                            .is_in_crosswalk(region, next.x as f32, next.y as f32),
                        vehicle_vos,
                    )
                {
                    k.goal_x = k.pos_x;
                    k.goal_y = k.pos_y;
                    return false;
                }
                true
            });
            if moving.is_empty() {
                break;
            }
            let stats = step_resident_movements(
                local,
                Some(slots),
                &mut self.doors,
                vehicle_tiles,
                &mut self.crowd_scratch,
                self.controlled_actor,
                |id| self.route_edges.get(&id).copied(),
                |id, from, to| {
                    self.continuations
                        .get(&id)
                        .and_then(|run| run.following.get(run.cursor))
                        .is_some_and(|step| {
                            step.to == to
                                && from.level == to.level
                                && cost(
                                    id,
                                    from,
                                    to,
                                    StoreyPosition {
                                        point: step.toward,
                                        ..to
                                    },
                                )
                                .is_some()
                        })
                },
                &mut doorway,
                &mut open,
                &mut close,
            );
            for &(index, id) in &moving {
                let k = &mut local[index];
                // Consume a step only if the occupancy pass awarded it.
                // On failure leave this actor stationary until the next plan.
                k.goal_x = k.pos_x;
                k.goal_y = k.pos_y;
                agents.kinematics[id.0 as usize] = *k;
            }
            // No other decision can release a space in this prefix.
            if stats.moves == 0 && stats.swaps == 0 {
                break;
            }
            minute += 1;
        }
        self.walking_scratch = moving;
        self.continuations.clear();
    }
}
