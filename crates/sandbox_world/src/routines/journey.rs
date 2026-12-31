//! Circadian travel has one authority for a signed journey. A routine
//! chooses a destination. This module resolves the next landing and walks
//! the intervening floor. Steering resolves every proposed step, including
//! distant residents and accelerated updates.
mod batch;
#[cfg(test)]
mod tests;
use crate::{
    Sandbox,
    actions::VehicleMode,
    agents::{AgentId, FLAG_IN_TRANSIT},
    nav::{self, local_astar_toward_weighted},
    storey::FloorLeg,
};
use smallvec::SmallVec;
use worldgen::{Point, storeys::StoreyPosition};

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

// The local bypass and the memory of a queue should cover the same
// distance. A shorter memory can send a walker back through the queue
// while they are still going around its far end.
const REJOIN_STEPS: usize = 12;

impl Journey {
    fn resume(&mut self, current: StoreyPosition) {
        // A reserved step can be delayed by a queue or changed by a swap.
        // Advance only on observed motion. Never consume a rejected edge.
        if self.origin == current {
            self.waiting = self.waiting.saturating_add(1);
        } else {
            if let Some(advanced) = self.steps[self.cursor..]
                .iter()
                .position(|&p| p == current.point)
            {
                self.cursor += advanced + 1;
            } else {
                self.steps.clear();
                self.cursor = 0;
            }
            self.origin = current;
            self.waiting = 0;
        }
    }

    /// After a rejected step, look for a clear way back onto this leg.
    /// A long trip only needs a local repair. Require an exact rejoin so
    /// a dead end cannot keep drawing the walker out of a real queue.
    fn bypass(&self, world: &Sandbox, actor: AgentId) -> Option<SmallVec<[Point; 16]>> {
        let remaining = self.steps.get(self.cursor..)?;
        let occupied = |point| {
            self.waiting_line.contains(&point)
                || world.routines.stationary.contains(&StoreyPosition {
                    point,
                    ..self.origin
                })
        };
        let window = &remaining[..remaining.len().min(REJOIN_STEPS)];
        let join = window.iter().rposition(|&p| !occupied(p))?;
        let mut steps = nav::local_astar_weighted(
            self.origin.point,
            window[join],
            false,
            None,
            192,
            1,
            None,
            |from, to| {
                if occupied(to) {
                    return None;
                }
                world.actor_step_cost(actor, from, to, batch::waypoint(self.leg))
            },
        )?;
        steps.extend_from_slice(&remaining[join + 1..]);
        Some(steps)
    }

    pub(super) fn departed(&self, here: StoreyPosition) -> bool {
        self.origin != here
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
    /// A blocked walker can see the other people waiting beside the
    /// obstruction. Snapshot before assigning goals, so later actors
    /// have the same information as the first one.
    pub(super) fn mark_standing_room(&mut self) {
        let room = &mut self.routines.stationary;
        room.clear();
        for (slot, k) in self.agents.kinematics().iter().enumerate() {
            if k.flags & (crate::agents::FLAG_ALIVE | FLAG_IN_TRANSIT) == crate::agents::FLAG_ALIVE
                && (k.goal_x, k.goal_y) == (k.pos_x, k.pos_y)
                && !self.routines.journeys.contains_key(&AgentId(slot as u32))
            {
                room.insert(StoreyPosition {
                    point: Point::new(k.pos_x, k.pos_y),
                    level: k.level,
                });
            }
        }
    }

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
        // Reach indoors comes from the signed room plan. An advertisement
        // is optional until first use and cannot open a partition, a facade
        // or the private side of a guest's door.
        use worldgen::regional::access::TownPassage;
        match self.town_passage(here.point, goal.point, here.level) {
            TownPassage::Inside => {
                return self.guest_may_cross(Some(id), here.point, goal.point, here.level);
            }
            TownPassage::Unclaimed => {}
            _ => return false,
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
            return self.outdoor_edge(a, b);
        }
        crate::nav::DIRS.iter().any(|&(dx, dy, _)| {
            let mid = Point::new(a.x + dx, a.y + dy);
            crate::cardinal_neighbors(mid, b)
                && self.outdoor_stop(mid)
                && self.outdoor_edge(a, mid)
                && self.outdoor_edge(mid, b)
        })
    }

    pub(crate) fn rest_at_current_position(&mut self, agent: AgentId) {
        self.tiers.cancel_reservation(agent);
        self.routines.journeys.remove(&agent);
        if let Some(state) = self.routines.agents.get_mut(&agent) {
            state.transit_stall_ticks = 0;
        }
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
        // A short detour is preferable to moving every bystander in
        // turn. Charge a finite cost so single-file routes remain usable.
        let stationary = &self.routines.stationary;
        let waiting = |point: Point| {
            !avoid.is_empty()
                && (avoid.contains(&point)
                    || stationary.contains(&StoreyPosition { point, ..here }))
        };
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
                        && !self.floor_in_use(next, here.level)
                        && self.guest_may_cross(Some(agent), from, next, here.level))
                    .then_some(if waiting(next) { 12 } else { 1 })
                },
            )
            .unwrap_or_default();
        }
        let mut costs = self.routines.walking_costs.take().unwrap_or_default();
        costs.sync(self);
        if here.level != 0 {
            let path = local_astar_toward_weighted(
                here.point,
                goal,
                false,
                None,
                512,
                nav::SIDEWALK_BASE_STEP_COST,
                None,
                |a, b| {
                    let step = costs.floor_cost(self, agent, a, b, here.level)?;
                    Some(step + if waiting(b) { 24 } else { 0 })
                },
            );
            self.routines.walking_costs = Some(costs);
            return path.unwrap_or_default();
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
        let path = nav::grid::street_leg(
            here.point,
            target,
            1536,
            // Keep the street heuristic for long trips. A retry must
            // compare the actual cost of taking a detour with queuing.
            if avoid.is_empty() {
                2 * nav::SIDEWALK_BASE_STEP_COST
            } else {
                nav::SIDEWALK_BASE_STEP_COST
            },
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
                Some(cost + if waiting(b) { 24 } else { 0 })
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

    pub(super) fn advance_journey(
        &mut self,
        agent: AgentId,
        trip: Trip,
        arrived: impl Fn(&Self, StoreyPosition) -> bool,
    ) {
        let here = self.agent_position(agent);
        let remote = self
            .agents
            .get_kinematic(agent)
            .is_some_and(|k| k.tier == 2);
        let previous = self.routines.journeys.remove(&agent);
        if previous.as_ref().is_some_and(|p| p.departed(here))
            && let Some(state) = self.routines.agents.get_mut(&agent)
        {
            state.transit_stall_ticks = 0;
        }
        let mut previous = previous.filter(|p| p.origin.level == here.level);
        let leg = if let Some(p) = previous.as_ref().filter(|p| p.destination == trip.goal) {
            p.leg
        } else if let Some(leg) = self.floor_leg(here, trip.goal) {
            leg
        } else {
            self.rest_at_current_position(agent);
            return;
        };
        // A different need can still take the same stairs. Keep an accepted
        // detour until this leg changes, even if the final stop moves.
        let mut path = if let Some(mut p) = previous.take_if(|p| p.leg == leg) {
            p.destination = trip.goal;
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
            Journey {
                destination: trip.goal,
                leg,
                origin: here,
                steps: SmallVec::new(),
                cursor: 0,
                waiting: 0,
                retry_after: 0,
                // The queue is on this floor, regardless of the new errand.
                // The next search discards people beyond the local approach.
                waiting_line: previous.map(|p| p.waiting_line).unwrap_or_default(),
            }
        };
        let goal = batch::waypoint(path.leg);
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
        if here.point == goal {
            self.rest_at_current_position(agent);
            if let FloorLeg::Stairs { ascending, .. } = path.leg
                && let Some(to) = self.stair_destination_for(agent, ascending)
            {
                self.tiers
                    .reserve_route_edge(&mut self.agents, agent, to, false, trip.now);
                self.continue_journey(agent, trip, &path, to, &arrived);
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
            path.waiting_line.retain(|p| {
                let distance = p.x.abs_diff(here.point.x) + p.y.abs_diff(here.point.y);
                distance <= 4
                    || (distance <= REJOIN_STEPS as u32
                        && self
                            .routines
                            .stationary
                            .contains(&StoreyPosition { point: *p, ..here }))
            });
            if let Some(p) = avoid
                && !path.waiting_line.contains(&p)
            {
                if path.waiting_line.len() == 4 {
                    path.waiting_line.remove(0);
                }
                path.waiting_line.push(p);
            }
            path.steps = avoid
                .and_then(|_| path.bypass(self, agent))
                .unwrap_or_else(|| self.route_on_floor(agent, here, goal, &path.waiting_line));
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
                costs.invalidate(here);
            }
            self.blocked_journey(agent, trip, path);
            return;
        }
        let mut to = StoreyPosition {
            point: next,
            ..here
        };
        let delayed = path.waiting >= 2 && avoid == Some(next);
        let mut passing = delayed && (next != goal || matches!(path.leg, FloorLeg::Stairs { .. }));
        // A meeting place or home unit can be reached before the marker.
        // Try another usable side first. Only a personal need justifies
        // asking a bystander to vacate the last reachable service tile.
        if delayed && arrived(self, to) {
            passing = false;
            if let Some(side) = nav::DIRS.iter().find_map(|&(dx, dy, _)| {
                let point = Point::new(here.point.x + dx, here.point.y + dy);
                let side = StoreyPosition { point, ..here };
                (point != next
                    && !path.waiting_line.contains(&point)
                    && arrived(self, side)
                    && self
                        .actor_step_cost(agent, here.point, point, goal)
                        .is_some())
                .then_some(side)
            }) {
                to = side;
            } else if let Some(intent) = self.agent_routine(agent).and_then(|s| s.active_goal) {
                use super::AiGoal::*;
                passing = matches!(
                    intent,
                    UseRestroom | WashUp | EatMeal | DrinkWater | Sleep | SeekMedical
                );
            }
        }
        self.tiers
            .reserve_route_edge(&mut self.agents, agent, to, passing, trip.now);
        if to.point == next {
            self.continue_journey(agent, trip, &path, to, &arrived);
        }
        self.routines.journeys.insert(agent, path);
    }
}
