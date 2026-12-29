//! Horizontal travel on a signed storey. Cell occupancy, partition edges
//! and door permissions are separate checks. These queries never change the
//! protagonist's current floor or load a building into their active interior.
use super::{
    BuildingStoreys, FloorCellKind, FloorEdgeKind, Point, Sandbox, StoreyPosition, WorldSource,
};
use crate::{agents::AgentId, nav};
use worldgen::regional::access::TownPassage;

#[cfg(test)]
mod tests;

/// The next leg of a trip lives entirely on the actor's current floor.
/// Only the stair action can traverse a link to a different floor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FloorLeg {
    Walk(Point),
    Stairs { landing: Point, ascending: bool },
}

#[derive(Clone, Copy)]
enum Gate {
    Clear,
    Door { at: StoreyPosition },
}

impl Gate {
    fn anchor(self) -> Option<StoreyPosition> {
        match self {
            Self::Clear => None,
            Self::Door { at, .. } => Some(at),
        }
    }

    fn open(self, world: &Sandbox) -> bool {
        self.anchor().is_none_or(|door| world.door_open_at(door))
    }
}

/// A partition and the destination cell can each have a door. Keep
/// both in the survey. Only a live step can decide which one opens.
pub(crate) struct Passage {
    edge: Option<StoreyPosition>,
    cell: Gate,
}

impl Passage {
    pub(crate) fn unguarded(&self) -> bool {
        self.edge.is_none() && self.cell.anchor().is_none()
    }
}

impl Sandbox {
    pub(crate) fn town_passage(&self, from: Point, to: Point, level: i8) -> TownPassage {
        match self.worldgen() {
            WorldSource::Region(region) => {
                region.town_passage(from, to, level, self.pinned_legacy_building())
            }
            _ => TownPassage::Unclaimed,
        }
    }

    pub(crate) fn with_floor_plan<T>(
        &self,
        pos: StoreyPosition,
        query: impl FnOnce(&BuildingStoreys) -> Option<T>,
    ) -> Option<T> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if let Some(station) = region.subway_station_on(pos) {
            return query(station.building.resolved_storeys.as_deref()?);
        }
        let plan = region.storeys_at(pos, self.pinned_legacy_building())?;
        query(&plan)
    }

    /// Leave the current building before approaching a different building,
    /// even for two apartments on the same numbered floor. From the street,
    /// use the destination's plan to find the first real landing.
    /// Select the next landing or destination using the same building links
    /// as everyday routines. Occupancy can change along the route.
    /// Use local_actor_path to reach it and use_stairs at the landing.
    pub fn floor_leg(&self, from: StoreyPosition, goal: StoreyPosition) -> Option<FloorLeg> {
        if from.level == 0 && goal.level == 0 {
            return Some(FloorLeg::Walk(goal.point));
        }
        let site = if from.level == 0 { goal } else { from };
        if site.level > 0
            && let Some((building, fx)) = self.resolve_non_grid_at(site.point)
        {
            if site.level as u8 >= building.storeys || site.point == building.door_world {
                return None;
            }
            let towards = if from.level == 0
                || (goal.level > 0
                    && (goal.level as u8) < building.storeys
                    && goal.point != building.door_world
                    && self
                        .resolve_non_grid_at(goal.point)
                        .is_some_and(|(b, _)| b.id == building.id))
            {
                goal.level
            } else {
                0
            };
            return Some(if towards == from.level {
                FloorLeg::Walk(goal.point)
            } else {
                FloorLeg::Stairs {
                    landing: fx.stair_tile,
                    ascending: from.level < towards,
                }
            });
        }
        self.with_floor_plan(site, |plan| {
            let towards = if from.level == 0
                || (goal.level != 0
                    && plan
                        .floor(goal.level)
                        .and_then(|f| f.cell(goal.point))
                        .is_some_and(|cell| cell.walkable()))
            {
                goal.level
            } else {
                0
            };
            if towards == from.level {
                return Some(FloorLeg::Walk(goal.point));
            }
            let ascending = from.level < towards;
            let landing = plan
                .stairs
                .iter()
                .map(|flight| {
                    if ascending {
                        flight.lower
                    } else {
                        flight.upper
                    }
                })
                .filter(|at| at.level == from.level)
                .min_by_key(|at| {
                    from.point
                        .x
                        .abs_diff(at.point.x)
                        .saturating_add(from.point.y.abs_diff(at.point.y))
                })?;
            Some(FloorLeg::Stairs {
                landing: landing.point,
                ascending,
            })
        })
    }

    pub(crate) fn signed_edge_at(
        &self,
        from: Point,
        to: Point,
        level: i8,
    ) -> Option<worldgen::storeys::FloorEdge> {
        self.with_floor_plan(StoreyPosition { point: from, level }, |plan| {
            plan.floor(level)?.edge_between(from, to).copied()
        })
    }

    /// Shared furnishing and structure checks for the player and residents.
    fn room_gate(&self, plan: &BuildingStoreys, at: StoreyPosition) -> Option<Gate> {
        let floor = plan.floor(at.level)?;
        let gate = match floor.cell(at.point)? {
            FloorCellKind::Door => Gate::Door { at },
            FloorCellKind::Room(_) => Gate::Clear,
            FloorCellKind::Opening | FloorCellKind::Wall => return None,
        };
        if self.subway_blocks_walk(at)
            || plan.domestic_blocks_at(at.level, at.point)
            || floor.props.iter().any(|prop| {
                prop.point == at.point
                    && !self.passable_gallery_fixture(plan.id, at.level, prop.role)
            })
        {
            return None;
        }
        Some(gate)
    }

    pub(crate) fn storey_is_walkable(&self, plan: &BuildingStoreys, at: StoreyPosition) -> bool {
        self.room_gate(plan, at).is_some_and(|gate| gate.open(self))
    }

    fn standing_gate(&self, at: StoreyPosition) -> Option<Gate> {
        debug_assert_ne!(at.level, 0);
        if at.level > 0
            && let WorldSource::Region(region) = self.worldgen()
            && let Some(b) = region.active_town_building_at(at.point, self.pinned_legacy_building())
        {
            return ((at.level as u8) < b.storeys && at.point != b.door_world)
                .then_some(Gate::Clear);
        }
        self.with_floor_plan(at, |plan| self.room_gate(plan, at))
    }

    pub(crate) fn signed_door_at(&self, at: StoreyPosition) -> Option<StoreyPosition> {
        self.standing_gate(at)?.anchor()
    }

    fn passage_gate(&self, from: Point, to: Point, level: i8) -> Option<Gate> {
        let Passage { edge, cell } = self.floor_passage(from, to, level)?;
        let Some(at) = edge else { return Some(cell) };
        if cell.anchor().is_some_and(|other| other != at) && !cell.open(self) {
            return None;
        }
        Some(Gate::Door { at })
    }

    pub(crate) fn floor_passage(&self, from: Point, to: Point, level: i8) -> Option<Passage> {
        debug_assert_ne!(level, 0);
        if !crate::cardinal_neighbors(from, to) || !to.in_bounds() {
            return None;
        }
        match self.town_passage(from, to, level) {
            TownPassage::Inside => {
                return Some(Passage {
                    edge: None,
                    cell: Gate::Clear,
                });
            }
            TownPassage::Unclaimed => {}
            _ => return None,
        }
        self.with_floor_plan(StoreyPosition { point: from, level }, |plan| {
            let floor = plan.floor(level)?;
            if !floor.cell(from)?.walkable() || Self::stair_side_blocks_on(plan, from, to, level) {
                return None;
            }
            let cell = self.room_gate(plan, StoreyPosition { point: to, level })?;
            let edge = match floor.edge_between(from, to).map(|edge| edge.kind) {
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => return None,
                Some(FloorEdgeKind::Door { anchor }) => Some(StoreyPosition {
                    point: anchor,
                    level,
                }),
                None => None,
            };
            Some(Passage { edge, cell })
        })
    }

    /// The private side is a particular tile. Being on the same floor,
    /// sharing a building or standing near the door does not grant a key.
    pub(crate) fn can_unlatch_from(
        &self,
        agent: Option<AgentId>,
        from: StoreyPosition,
        door: StoreyPosition,
    ) -> bool {
        if from.level != door.level {
            return false;
        }
        let Some((inside, _)) = self.generated_private_lock(door) else {
            return false;
        };
        if from.point == inside {
            return true;
        }
        let Some(id) = agent else { return false };
        if self.is_active_protagonist(id) && self.hotel_key_opens(door, from.point) {
            return true;
        }
        let Some(home) = self.household_of(id) else {
            return false;
        };
        if home.home.level != door.level {
            return false;
        }
        self.buildings_in_chunk(door.point.chunk()).iter().any(|b| {
            b.id == home.building
                && b.dwellings.iter().any(|unit| {
                    unit.entrance == door
                        && (unit.entrance == home.home
                            || unit.cells.binary_search(&home.home.point).is_ok())
                })
        })
    }

    /// Bounded cardinal walk on the actor's current floor. A single-exit town
    /// floor is a closed search domain. Its fitted graph contains every detour
    /// around partitions, furniture and stairs, and is shared by all actors.
    /// Outside, this may return only the first leg of a longer journey.
    pub fn local_actor_path(
        &self,
        agent: AgentId,
        goal: Point,
    ) -> Option<smallvec::SmallVec<[Point; 16]>> {
        let at = self.agent_position(agent);
        if !goal.in_bounds() || !at.point.in_bounds() {
            return None;
        }
        if let Some((_, fx)) = self.resolve_non_grid_at(at.point)
            && fx.walkable(at.level, at.point)
            && (fx.walkable(at.level, goal) || (at.level == 0 && at.point != fx.door))
        {
            let target = if fx.walkable(at.level, goal) {
                goal
            } else {
                fx.door
            };
            let path = nav::local_astar_weighted(
                at.point,
                target,
                false,
                None,
                fx.interior_tiles.len() + 2,
                1,
                None,
                |from, to| {
                    (fx.allows_step(at.level, from, to)
                        && !self.floor_in_use(to, at.level)
                        && self.guest_may_cross(Some(agent), from, to, at.level))
                    .then_some(1)
                },
            )?;
            if let Some(&next) = path.first() {
                self.actor_step_cost(agent, at.point, next, goal)?;
            }
            return Some(path);
        }
        let cost = |from, to| self.actor_step_cost(agent, from, to, goal);
        if at.level == 0 {
            return nav::grid::street_leg(at.point, goal, 512, nav::SIDEWALK_BASE_STEP_COST, cost);
        }
        nav::local_astar_toward_weighted(
            at.point,
            goal,
            false,
            None,
            512,
            nav::SIDEWALK_BASE_STEP_COST,
            None,
            cost,
        )
    }

    /// A route may include an explicit interaction with a closed door.
    pub(crate) fn signed_step_plan(
        &self,
        agent: Option<AgentId>,
        from: Point,
        to: Point,
        level: i8,
    ) -> Option<crate::tiers::StepPlan> {
        let gate = self.passage_gate(from, to, level)?;
        if self.floor_in_use(to, level) || !self.guest_may_cross(agent, from, to, level) {
            return None;
        }
        if let Gate::Door { at } = gate
            && !self.door_open_at(at)
        {
            if self.door_locked_at(at)
                && !self.can_unlatch_from(agent, StoreyPosition { point: from, level }, at)
            {
                return None;
            }
            return Some(crate::tiers::StepPlan::open(
                at,
                nav::SIDEWALK_BASE_STEP_COST,
            ));
        }
        Some(crate::tiers::StepPlan::walk(nav::SIDEWALK_BASE_STEP_COST))
    }

    pub(crate) fn signed_step_cost(
        &self,
        agent: Option<AgentId>,
        from: Point,
        to: Point,
        level: i8,
    ) -> Option<u32> {
        self.signed_step_plan(agent, from, to, level)
            .map(|plan| plan.cost)
    }
    pub(crate) fn signed_nav_bits(&self, at: StoreyPosition) -> u8 {
        let Some(gate) = self.standing_gate(at) else {
            return 0;
        };
        let mut bits = nav::TILE_INDOOR;
        if gate.anchor().is_some() {
            bits |= nav::TILE_DOORWAY;
        }
        if gate.open(self) {
            bits |= nav::TILE_WALKABLE;
        }
        for (dx, dy, edge_bit) in nav::DIRS {
            let next = Point::new(at.point.x + dx, at.point.y + dy);
            if self
                .passage_gate(at.point, next, at.level)
                .is_some_and(|g| g.open(self))
            {
                bits |= edge_bit;
            }
        }
        bits
    }
}
