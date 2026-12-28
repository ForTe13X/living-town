//! Circadian travel has one authority for a signed journey. A routine
//! chooses a destination. This module resolves the next landing and walks
//! the intervening floor. Nearby residents hand one edge to crowd steering.
//! Distant residents consume the same edges on a larger time budget.
mod surface;
#[cfg(test)]
mod tests;
use crate::{
    ActionResult, Sandbox,
    actions::VehicleMode,
    agents::{AgentId, FLAG_IN_TRANSIT},
    nav::{self, local_astar_toward_weighted},
    storey::FloorLeg,
};
use smallvec::SmallVec;
pub(crate) use surface::WalkingCosts;
use worldgen::{Point, geom::facing_between, storeys::StoreyPosition};

#[derive(Clone, Debug)]
pub(crate) struct Journey {
    pub(super) destination: StoreyPosition,
    leg: FloorLeg,
    origin: StoreyPosition,
    steps: SmallVec<[Point; 16]>,
    cursor: usize,
    waiting: u16,
    retry_after: u64,
    waiting_line: SmallVec<[Point; 4]>,
}

impl Journey {
    fn resume(&mut self, current: StoreyPosition) {
        // A reserved step can be delayed by a queue or changed by a swap.
        // Advance only on observed motion. Never consume a rejected edge.
        if self.origin == current {
            self.waiting = self.waiting.saturating_add(1);
        } else {
            if self.steps.get(self.cursor) == Some(&current.point) {
                self.cursor += 1;
            } else {
                self.steps.clear();
                self.cursor = 0;
            }
            self.origin = current;
            self.waiting = 0;
        }
    }

    pub(super) fn departed(&self, here: StoreyPosition) -> bool {
        self.origin != here
    }

    fn waypoint(&self) -> Point {
        match self.leg {
            FloorLeg::Walk(p) | FloorLeg::Stairs { landing: p, .. } => p,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Trip {
    pub goal: StoreyPosition,
    pub home: StoreyPosition,
    pub venue: Option<Point>,
    pub household: Option<u64>,
    pub vehicle: VehicleMode,
    pub ticks: u64,
    pub now: u64,
}

impl Sandbox {
    /// Service range is measured along open passages. A resident in the
    /// street cannot use a fixture just inside the facade.
    pub(super) fn resident_in_reach(
        &self,
        id: AgentId,
        here: StoreyPosition,
        goal: StoreyPosition,
    ) -> bool {
        if self.driving_vehicle_for(id).is_some() {
            return false;
        }
        if here == goal {
            return true;
        }
        if here.level != goal.level || !crate::cardinal_neighbors(here.point, goal.point) {
            return false;
        }
        if here.level == 0
            && self.is_indoor_or_building_tile(here.point)
                != self.is_indoor_or_building_tile(goal.point)
        {
            return false;
        }
        if self
            .ai_state
            .affordances
            .at_position(goal)
            .any(|ad| self.touches_service(here, goal, ad.building))
        {
            return true;
        }
        self.actor_step_cost(id, here.point, goal.point, goal.point)
            .is_some()
            && self
                .door_on_step(here, goal)
                .is_none_or(|door| self.door_open_at(door))
    }

    /// A meeting place covers the open space within two legal steps.
    /// A tile next to it still needs room to wait. Otherwise the first
    /// arrival can stop in the doorway that the next visitor must cross.
    pub(super) fn near_idle_stop(
        &self,
        id: AgentId,
        here: StoreyPosition,
        goal: StoreyPosition,
    ) -> bool {
        let a = here.point;
        let b = goal.point;
        if self.driving_vehicle_for(id).is_some() || here.level != 0 || goal.level != 0 {
            return false;
        }
        if here == goal {
            return true;
        }
        let metres = a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        if metres > 2 || !self.place_to_wait(a) || !self.outdoor_stop(b) {
            return false;
        }
        if metres == 1 {
            return self.ground_step_between(a, b);
        }
        crate::nav::DIRS.iter().any(|&(dx, dy, _)| {
            let mid = Point::new(a.x + dx, a.y + dy);
            crate::cardinal_neighbors(mid, b)
                && self.outdoor_stop(mid)
                && self.ground_step_between(a, mid)
                && self.ground_step_between(mid, b)
        })
    }

    pub(super) fn rest_at_current_position(&mut self, agent: AgentId) {
        self.tiers.cancel_reservation(agent);
        self.routines.journeys.remove(&agent);
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            k.goal_x = k.pos_x;
            k.goal_y = k.pos_y;
            k.flags &= !FLAG_IN_TRANSIT;
            k.blocked_ticks = 0;
        }
    }

    fn route_on_floor(
        &mut self,
        agent: AgentId,
        here: StoreyPosition,
        goal: Point,
        avoid: &[Point],
    ) -> SmallVec<[Point; 16]> {
        // A town interior already contains an exact, clipped access graph.
        // Leaving one ends this segment at its threshold.
        if let Some((_, fx)) = self.resolve_non_grid_at(here.point)
            && fx.walkable(here.level, here.point)
            && (here.point != fx.door || fx.walkable(here.level, goal))
        {
            let to = if fx.walkable(here.level, goal) {
                goal
            } else {
                fx.door
            };
            return nav::local_astar_weighted(
                here.point,
                to,
                false,
                None,
                fx.interior_tiles.len() + 2,
                1,
                None,
                |from, next| {
                    (fx.allows_step(here.level, from, next)
                        && self.guest_may_cross(Some(agent), from, next, here.level))
                    .then_some(if avoid.contains(&next) { 12 } else { 1 })
                },
            )
            .unwrap_or_default();
        }
        if here.level != 0 {
            return local_astar_toward_weighted(
                here.point,
                goal,
                false,
                None,
                512,
                nav::SIDEWALK_BASE_STEP_COST,
                None,
                |a, b| {
                    let step = self.actor_step_cost(agent, a, b, goal)?;
                    Some(step + if avoid.contains(&b) { 24 } else { 0 })
                },
            )
            .unwrap_or_default();
        }
        // Aim at the actual threshold first. An outdoor search should not
        // spend its expansion budget exploring the outside of the back wall.
        let target = if let Some((_, fx)) = self.resolve_non_grid_at(goal) {
            if here.point == fx.door { goal } else { fx.door }
        } else if let Some(door) = self.effective_building_id_at(goal)
            && self.effective_building_id_at(here.point) != Some(door)
        {
            // The grid building key is the street entrance. A goal in a
            // flat on the opposite facade would attract a partial search
            // towards the shortest distance through its back wall.
            door
        } else {
            goal
        };
        let service = (target == goal)
            .then(|| {
                self.ai_state
                    .affordances
                    .at_position(StoreyPosition {
                        point: goal,
                        ..here
                    })
                    .next()
            })
            .flatten();
        let mut costs = self.routines.walking_costs.take().unwrap_or_default();
        costs.sync(self);
        let path = local_astar_toward_weighted(
            here.point,
            target,
            false,
            None,
            1536,
            2 * nav::SIDEWALK_BASE_STEP_COST,
            None,
            |a, b| {
                // A solid appliance is a terminal, never a walking tile.
                // Let the search reach it via a legal contact so it can
                // stop at the best aisle without exhausting the street map.
                let cost = costs.cost(self, agent, a, b, target).or_else(|| {
                    let service = service.filter(|_| b == target)?;
                    self.touches_service(
                        StoreyPosition { point: a, ..here },
                        service.at,
                        service.building,
                    )
                    .then_some(nav::SIDEWALK_BASE_STEP_COST)
                })?;
                Some(cost + if avoid.contains(&b) { 24 } else { 0 })
            },
        );
        self.routines.walking_costs = Some(costs);
        let mut edges = path.unwrap_or_default();
        if service.is_some() && edges.last() == Some(&target) {
            let side = edges.iter().rev().nth(1).copied().unwrap_or(here.point);
            if self.actor_step_cost(agent, side, target, target).is_none() {
                edges.pop();
            }
        }
        edges
    }

    fn walk_resident_edge(&mut self, id: AgentId, from: StoreyPosition, next: Point) -> bool {
        let Some(facing) = facing_between(from.point, next) else {
            return false;
        };
        let at = StoreyPosition {
            point: next,
            ..from
        };
        if let Some(door) = self.door_on_step(from, at)
            && !self.door_open_at(door)
            && self.operate_door_for(id, next, true) != ActionResult::DoorOpened
        {
            return false;
        }
        let Some(k) = self.agents.get_kinematic_mut(id) else {
            return false;
        };
        k.pos_x = next.x;
        k.pos_y = next.y;
        k.goal_x = next.x;
        k.goal_y = next.y;
        k.sub_x = 0;
        k.sub_y = 0;
        k.facing = facing;
        k.blocked_ticks = 0;
        true
    }

    fn blocked_journey(&mut self, agent: AgentId, trip: Trip, mut path: Journey) {
        self.rest_at_current_position(agent);
        // A queueing resident still owns a place in the line. Letting
        // someone pass by swapping during this pause reverses both routes.
        self.tiers.hold_position(agent, self.agent_position(agent));
        path.steps.clear();
        path.cursor = 0;
        path.waiting = path.waiting.saturating_add(1);
        path.retry_after = trip.now.saturating_add(3);
        if let Some(state) = self.routines.agents.get_mut(&agent) {
            state.transit_stall_ticks = path.waiting;
            if path.waiting >= 6 {
                if let Some(site) = trip.venue
                    && site != trip.home.point
                {
                    state.record_blocked_venue(site, trip.now.saturating_add(120), trip.now);
                    state.committed_restroom = None;
                    state.goal_hold_until = trip.now;
                }
                path.retry_after = trip.now.saturating_add(8);
                path.waiting = 0;
            }
        }
        self.routines.journeys.insert(agent, path);
    }

    pub(super) fn advance_journey(&mut self, agent: AgentId, trip: Trip) {
        let mut here = self.agent_position(agent);
        let remote = self
            .agents
            .get_kinematic(agent)
            .is_some_and(|k| k.tier == 2);
        let previous = self.routines.journeys.remove(&agent);
        let mut path = if let Some(mut p) =
            previous.filter(|p| p.destination == trip.goal && p.origin.level == here.level)
        {
            // A backoff is not a rejected reservation. Counting it as one
            // would put a stationary actor straight back on cooldown.
            if p.retry_after > trip.now && p.origin == here {
                self.tiers.hold_position(agent, here);
                self.routines.journeys.insert(agent, p);
                return;
            }
            if p.retry_after == 0 || p.origin != here {
                p.resume(here);
            }
            p.retry_after = 0;
            p
        } else {
            let Some(leg) = self.floor_leg(here, trip.goal) else {
                self.rest_at_current_position(agent);
                return;
            };
            Journey {
                destination: trip.goal,
                leg,
                origin: here,
                steps: SmallVec::new(),
                cursor: 0,
                waiting: 0,
                retry_after: 0,
                waiting_line: SmallVec::new(),
            }
        };
        let goal = path.waypoint();
        if here.level == 0
            && (!remote || self.driving_vehicle_for(agent).is_some())
            && self.step_npc_commute_transport(
                agent,
                here,
                StoreyPosition {
                    point: goal,
                    level: 0,
                },
                trip.household,
                trip.vehicle,
                trip.now,
            )
        {
            return;
        }
        if here != self.agent_position(agent) {
            return;
        }
        // Long catch-up slices can consume several off-screen edges.
        // Single-tick trips always share the same occupancy pass.
        let batch = remote && trip.ticks > 1;
        let budget = if batch { trip.ticks.min(15) } else { 1 };
        for _ in 0..budget {
            if here.point == goal {
                self.rest_at_current_position(agent);
                if let FloorLeg::Stairs { ascending, .. } = path.leg
                    && let Some(to) = self.stair_destination_for(agent, ascending)
                {
                    self.tiers
                        .reserve_route_edge(&mut self.agents, agent, to, false, trip.now);
                    self.routines.journeys.insert(agent, path);
                }
                return;
            }
            if path.waiting >= 12 {
                self.blocked_journey(agent, trip, path);
                return;
            }
            // Try a side route first. Displacing a stationary neighbour
            // on the first blocked edge makes a busy pavement churn.
            let avoid = path.steps.get(path.cursor).copied();
            if avoid.is_none() || matches!(path.waiting, 2 | 6) {
                // Remember the *line*, not just its last occupied square.
                // Otherwise two adjacent people at a counter send each new
                // arrival back and forth between their two queues forever.
                path.waiting_line
                    .retain(|p| p.x.abs_diff(here.point.x) + p.y.abs_diff(here.point.y) <= 4);
                if let Some(p) = avoid
                    && !path.waiting_line.contains(&p)
                {
                    if path.waiting_line.len() == 4 {
                        path.waiting_line.remove(0);
                    }
                    path.waiting_line.push(p);
                }
                path.steps = self.route_on_floor(agent, here, goal, &path.waiting_line);
                path.cursor = 0;
            }
            let Some(&next) = path.steps.get(path.cursor) else {
                self.blocked_journey(agent, trip, path);
                return;
            };
            if self
                .actor_step_cost(agent, here.point, next, goal)
                .is_none()
            {
                // A parked car, lock or change of custody invalidated this edge.
                if let Some(costs) = self.routines.walking_costs.as_mut() {
                    costs.invalidate(here.point);
                }
                self.blocked_journey(agent, trip, path);
                return;
            }
            if !batch {
                self.tiers.reserve_route_edge(
                    &mut self.agents,
                    agent,
                    StoreyPosition {
                        point: next,
                        ..here
                    },
                    path.waiting >= 2
                        && avoid == Some(next)
                        && (next != goal || matches!(path.leg, FloorLeg::Stairs { .. })),
                    trip.now,
                );
                break;
            }
            if !self.walk_resident_edge(agent, here, next) {
                self.blocked_journey(agent, trip, path);
                return;
            }
            here.point = next;
            path.resume(here);
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                if here == trip.goal {
                    k.flags &= !FLAG_IN_TRANSIT;
                } else {
                    k.flags |= FLAG_IN_TRANSIT;
                }
            }
        }
        self.routines.journeys.insert(agent, path);
    }
}
