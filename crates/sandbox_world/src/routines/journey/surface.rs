//! Shared costs for street searches. Entries guide the search only. Every
//! step is checked again against the live world as the actor takes it.
use crate::{
    Sandbox,
    agents::AgentId,
    nav::{BoundedLru, ParkingIndex},
};
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, geom::facing_between, regional::access::TownPassage,
    storeys::StoreyPosition,
};

const AREA: usize = (CHUNK_SIZE * CHUNK_SIZE) as usize;
const UNKNOWN: u8 = 0;
const INDIVIDUAL: u8 = 254;
const BLOCKED: u8 = 255;

#[derive(Clone, Debug)]
pub(crate) struct WalkingCosts {
    chunks: BoundedLru<ChunkCoord, Box<[[u8; 4]; AREA]>>,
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
            occupancy: ParkingIndex::default(),
            pinned: None,
        }
    }
}

impl WalkingCosts {
    pub(super) fn sync(&mut self, world: &Sandbox) {
        let pinned = world.pinned_legacy_building();
        if pinned != self.pinned {
            self.chunks.clear();
            self.pinned = pinned;
        }
        self.occupancy
            .sync_cache(world.parking.index(), &mut self.chunks);
    }

    pub(super) fn invalidate(&mut self, from: Point) {
        self.chunks.take(&from.chunk());
    }

    fn shared_cost(world: &Sandbox, from: Point, to: Point) -> u8 {
        // An entrance depends on the destination, and every latch has its
        // own access rules. Never memoize permission to pass either one.
        let ground = |point| StoreyPosition { point, level: 0 };
        match world.town_passage(from, to, 0) {
            TownPassage::Enter(_) => return INDIVIDUAL,
            TownPassage::Blocked => return BLOCKED,
            TownPassage::Inside | TownPassage::Exit => {}
            TownPassage::Unclaimed => {
                if (world.effective_building_id_at(from).is_some()
                    || world.effective_building_id_at(to).is_some())
                    && world.door_on_step(ground(from), ground(to)).is_some()
                {
                    return INDIVIDUAL;
                }
            }
        }
        match world.ground_step_plan(None, from, to, from, None, None) {
            Some(edge) if edge.closed_door.is_some() => INDIVIDUAL,
            Some(edge) => edge.cost.clamp(1, u32::from(INDIVIDUAL - 1)) as u8,
            None => BLOCKED,
        }
    }

    pub(super) fn cost(
        &mut self,
        world: &Sandbox,
        actor: AgentId,
        from: Point,
        to: Point,
        goal: Point,
    ) -> Option<u32> {
        // Keep the cached terrain cost independent of guest identities
        // and never remember a refusal after a key is handed back.
        if to == goal || !world.guest_may_cross(None, from, to, 0) {
            return world.actor_step_cost(actor, from, to, goal);
        }
        let dir = facing_between(from, to)? as usize;
        let chunk = from.chunk();
        let origin = chunk.origin();
        let idx = ((from.y - origin.y) * CHUNK_SIZE + from.x - origin.x) as usize;
        if !self.chunks.contains_key(&chunk) {
            self.chunks.insert(chunk, Box::new([[UNKNOWN; 4]; AREA]));
        }
        let stored = &mut self.chunks.get_mut(&chunk)?[idx][dir];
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
