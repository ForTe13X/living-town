//! Shared costs for street and floor searches. Entries guide the search only. Every
//! step is checked again against the live world as the actor takes it.
use super::GroundLink;
use crate::{
    Sandbox,
    agents::AgentId,
    nav::{BoundedLru, ParkingIndex},
};
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, geom::facing_between};

const AREA: usize = (CHUNK_SIZE * CHUNK_SIZE) as usize;
const UNKNOWN: u8 = 0;
const INDIVIDUAL: u8 = 254;
const BLOCKED: u8 = 255;

// Floor searches are short and scattered across many addresses. Each 8 m
// square uses one cache line, with two bits per outgoing cardinal edge.
// Zero means unexamined, so an occupied step can never poison the survey.
const SIDE: i32 = 8;
type FloorCosts = BoundedLru<(Point, i8), [u8; (SIDE * SIDE) as usize]>;

fn square(p: Point) -> Point {
    Point::new(p.x.div_euclid(SIDE), p.y.div_euclid(SIDE))
}

#[derive(Clone, Debug)]
pub(crate) struct WalkingCosts {
    chunks: BoundedLru<ChunkCoord, Box<[[u8; 4]; AREA]>>,
    floors: FloorCosts,
    occupancy: ParkingIndex,
    pinned: Option<Point>,
}

impl Default for WalkingCosts {
    fn default() -> Self {
        Self {
            // Four byte-sized directions per cell. The working set for a
            // regional census spans several districts. Bound cell storage
            // to 9 MiB, allocated only for the chunks actually visited.
            chunks: BoundedLru::new(4096),
            // Up to 512 KiB of edge data for basements and upper floors.
            // A parking change on the street cannot change a partition.
            floors: BoundedLru::new(8192),
            occupancy: ParkingIndex::default(),
            pinned: None,
        }
    }
}

impl WalkingCosts {
    pub(crate) fn sync(&mut self, world: &Sandbox) {
        let pinned = world.pinned_legacy_building();
        if pinned != self.pinned {
            self.chunks.clear();
            self.floors.clear();
            self.pinned = pinned;
        }
        self.occupancy
            .sync_cache(world.parking.index(), &mut self.chunks);
    }

    pub(crate) fn invalidate(&mut self, from: crate::StoreyPosition) {
        if from.level == 0 {
            self.chunks.take(&from.point.chunk());
        } else {
            self.floors.take(&(square(from.point), from.level));
        }
    }

    pub(crate) fn floor_cost(
        &mut self,
        world: &Sandbox,
        actor: AgentId,
        from: Point,
        to: Point,
        level: i8,
    ) -> Option<u32> {
        debug_assert_ne!(level, 0);
        const CLEAR: u8 = 1;
        const GUARDED: u8 = 2;
        const WALL: u8 = 3;
        let shift = 2 * facing_between(from, to)?;
        let key = (square(from), level);
        let slot = (from.y.rem_euclid(SIDE) * SIDE + from.x.rem_euclid(SIDE)) as usize;
        let page = self
            .floors
            .get_or_insert_with(key, || [0; (SIDE * SIDE) as usize]);
        let cell = &mut page[slot];
        let mut access = (*cell >> shift) & 3;
        if access == UNKNOWN {
            access = match world.floor_passage(from, to, level) {
                None => WALL,
                Some(step) if step.unguarded() => CLEAR,
                Some(_) => GUARDED,
            };
            *cell |= access << shift;
        }
        match access {
            CLEAR => (!world.floor_in_use(to, level)
                && world.guest_may_cross(Some(actor), from, to, level))
            .then_some(crate::nav::SIDEWALK_BASE_STEP_COST),
            GUARDED => world.signed_step_cost(Some(actor), from, to, level),
            _ => None,
        }
    }

    fn shared_cost(world: &Sandbox, from: Point, to: Point) -> u8 {
        match world.ground_link(from, to, false, None, None) {
            Some(GroundLink::Door { .. } | GroundLink::Entrance(_)) => INDIVIDUAL,
            Some(GroundLink::Room) => crate::nav::SIDEWALK_BASE_STEP_COST as u8,
            Some(GroundLink::Walk(cost)) => cost.clamp(1, u32::from(INDIVIDUAL - 1)) as u8,
            None => BLOCKED,
        }
    }

    pub(crate) fn cost(
        &mut self,
        world: &Sandbox,
        actor: AgentId,
        from: Point,
        to: Point,
        goal: Point,
    ) -> Option<u32> {
        if world.floor_in_use(to, 0) {
            return None;
        }
        // Keep the cached terrain cost independent of guest identities
        // and never remember a refusal after a key is handed back.
        if to == goal || !world.guest_may_cross(None, from, to, 0) {
            return world.actor_step_cost(actor, from, to, goal);
        }
        let dir = facing_between(from, to)? as usize;
        let chunk = from.chunk();
        let origin = chunk.origin();
        let idx = ((from.y - origin.y) * CHUNK_SIZE + from.x - origin.x) as usize;
        let page = self
            .chunks
            .get_or_insert_with(chunk, || Box::new([[UNKNOWN; 4]; AREA]));
        let stored = &mut page[idx][dir];
        if *stored == UNKNOWN {
            *stored = Self::shared_cost(world, from, to);
        }
        match *stored {
            BLOCKED => None,
            INDIVIDUAL => world.actor_step_cost(actor, from, to, goal),
            n => Some(u32::from(n)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warm_route_never_treats_the_first_opening_as_permanent() {
        for seed in [42, 573114, 99173] {
            let mut world = Sandbox::new(seed);
            let id = world.ensure_player_agent();
            let door = world.first_outpost();
            let (from, target) = crate::nav::DIRS
                .iter()
                .find_map(|&(dx, dy, _)| {
                    let outside = Point::new(door.x + dx, door.y + dy);
                    let inside = Point::new(door.x - dx, door.y - dy);
                    (world.effective_building_id_at(inside) == Some(door)
                        && world.effective_building_id_at(outside).is_none()
                        && world.is_walkable(outside))
                    .then_some((outside, inside))
                })
                .expect("both sides of the entrance");
            assert!(world.move_near_outdoor(from, 0));
            let mut costs = WalkingCosts::default();
            costs.sync(&world);
            let mut prices = Vec::new();
            for open in [false, true, false] {
                assert_eq!(world.door_open(door), open);
                let now = world.actor_step_cost(id, from, door, target).expect("door");
                assert_eq!(costs.cost(&world, id, from, door, target), Some(now));
                prices.push(now);
                if prices.len() < 3 {
                    let action = world.interact(door);
                    assert_eq!(
                        action,
                        if open {
                            crate::ActionResult::DoorClosed
                        } else {
                            crate::ActionResult::DoorOpened
                        }
                    );
                }
            }
            assert_eq!(prices[0], prices[1] + 1);
            assert_eq!(prices[2], prices[0]);
        }
    }
}
