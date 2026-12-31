//! `P5.4` Tier 0 `110°` vision cones (scaled by `WorldClock` + light level, occluded via
//! `NavGrid` + `hall_discovery::sight::grid_sightline` DDA) and bounded `SoundEvent` acoustic queue
//! (`MAX_SOUND_EVENTS_PER_TICK = 256`) wired to `hotel_sound`, `shop_sound`, `clinical_sound`,
//! `mill_sound`, and `works_sound`.

#![warn(clippy::unwrap_used)]

use crate::Sandbox;
use crate::agents::{AgentId, FLAG_ALIVE};
use crate::clock::WorldClock;
use crate::hall_discovery::grid_sightline;
use crate::memory::{EpisodicMemory, MemoryKind, MemoryLedger};
use serde::{Deserialize, Serialize};
use worldgen::{
    Feature, Point,
    storeys::{FloorEdgeKind, StoreyPosition},
};

pub const MAX_SOUND_EVENTS_PER_TICK: usize = 256;
pub const VISION_FOV_DEGREES: f32 = 110.0;
/// `cos(55°)` for half-angle of `110°` vision cone.
pub const VISION_HALF_ANGLE_COS: f32 = 0.573_576_45;
pub const BASE_VISION_RANGE_M: f32 = 18.0;
pub const HEARING_THRESHOLD_DB: f32 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    Speech,
    Footstep,
    Alarm,
    DoorSlam,
    Machinery,
    VehicleHorn,
    AnimalCall,
    Singing,
    Television,
    Radio,
}

impl SoundKind {
    pub const fn default_db(self) -> f32 {
        match self {
            Self::Footstep => 38.0,
            Self::Speech | Self::Television | Self::Radio => 52.0,
            Self::Singing | Self::AnimalCall => 60.0,
            Self::DoorSlam | Self::Machinery => 68.0,
            Self::VehicleHorn => 76.0,
            Self::Alarm => 88.0,
        }
    }

    pub const fn memory_kind(self) -> Option<MemoryKind> {
        match self {
            Self::Alarm => Some(MemoryKind::HeardAlarm),
            Self::Speech => Some(MemoryKind::HeardRumor),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundEvent {
    pub tick: u64,
    pub source: StoreyPosition,
    pub emitter: Option<AgentId>,
    pub kind: SoundKind,
    pub base_db: f32,
    pub radius_m: u16,
    pub subject_id: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SoundQueue {
    events: Vec<SoundEvent>,
    pub total_emitted: u64,
    pub dropped_overflow: u64,
}

impl SoundQueue {
    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn events(&self) -> &[SoundEvent] {
        &self.events
    }

    pub(crate) fn restore(
        &mut self,
        events: Vec<SoundEvent>,
        total_emitted: u64,
        dropped_overflow: u64,
    ) {
        self.events = events;
        self.total_emitted = total_emitted;
        self.dropped_overflow = dropped_overflow;
    }

    pub fn push(&mut self, event: SoundEvent) {
        self.total_emitted = self.total_emitted.saturating_add(1);
        if self.events.len() < MAX_SOUND_EVENTS_PER_TICK {
            self.events.push(event);
            return;
        }
        // Bounded queue: replace lowest-dB event if new event is louder.
        self.dropped_overflow = self.dropped_overflow.saturating_add(1);
        if let Some((idx, lowest)) = self
            .events
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.base_db.total_cmp(&b.base_db))
            && event.base_db > lowest.base_db
        {
            self.events[idx] = event;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PerceptionState {
    pub sound_queue: SoundQueue,
    pub memories: MemoryLedger,
}

#[inline]
pub const fn facing_unit(facing: u8) -> (f32, f32) {
    match facing % 4 {
        0 => (0.0, -1.0), // North
        1 => (1.0, 0.0),  // East
        2 => (0.0, 1.0),  // South
        _ => (-1.0, 0.0), // West
    }
}

/// Vision range scaled by `WorldClock` daylight and local lighting (`0.0..=1.0`).
pub fn effective_vision_range(clock: WorldClock, local_light_level: f32) -> f32 {
    let daylight = clock.daylight_factor();
    let light = daylight.max(local_light_level).clamp(0.0, 1.0);
    BASE_VISION_RANGE_M * (0.35 + 0.65 * light)
}

/// Check if `target` lies inside the observer's `110°` forward vision cone within `max_range_m`.
pub fn in_vision_cone(observer: Point, facing: u8, target: Point, max_range_m: f32) -> bool {
    if target == observer {
        return true;
    }
    let dx = (target.x - observer.x) as f32;
    let dy = (target.y - observer.y) as f32;
    let dist_sq = dx * dx + dy * dy;
    if dist_sq > max_range_m * max_range_m {
        return false;
    }
    let dist = dist_sq.sqrt();
    if dist <= 1e-4 {
        return true;
    }
    let (fx, fy) = facing_unit(facing);
    let dot = (dx * fx + dy * fy) / dist;
    dot >= VISION_HALF_ANGLE_COS
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeVisibility {
    Clear,
    ClosedDoor,
    Wall,
}

impl Sandbox {
    fn edge_visibility(&self, from: Point, to: Point, level: i8) -> EdgeVisibility {
        if let Some(edge) = self.floor_edge(from, to, level) {
            return match edge.kind {
                FloorEdgeKind::Window => EdgeVisibility::Clear,
                FloorEdgeKind::Wall => EdgeVisibility::Wall,
                FloorEdgeKind::Door { anchor } => {
                    if self.door_open_at(StoreyPosition {
                        point: anchor,
                        level,
                    }) {
                        EdgeVisibility::Clear
                    } else {
                        EdgeVisibility::ClosedDoor
                    }
                }
            };
        }
        if level == 0 {
            let tile = self.tile(to);
            match tile.feature {
                Some(Feature::Wall) => return EdgeVisibility::Wall,
                Some(Feature::Door) if !self.door_open(to) => return EdgeVisibility::ClosedDoor,
                _ => {}
            }
        }
        if let Some(chunk) = self.nav_grid.peek_chunk(from.chunk(), level) {
            let lx = (from.x - from.chunk().origin().x) as usize;
            let ly = (from.y - from.chunk().origin().y) as usize;
            if lx < worldgen::CHUNK_SIZE as usize && ly < worldgen::CHUNK_SIZE as usize {
                let dir = match (to.x - from.x, to.y - from.y) {
                    (0, -1) => Some(0usize),
                    (1, 0) => Some(1usize),
                    (0, 1) => Some(2usize),
                    (-1, 0) => Some(3usize),
                    _ => None,
                };
                if let Some(d) = dir
                    && !chunk.can_step_dir(lx, ly, d)
                {
                    let to_tile = if level == 0 {
                        self.tile(to).feature
                    } else {
                        None
                    };
                    return match to_tile {
                        Some(Feature::Door) => EdgeVisibility::ClosedDoor,
                        _ => EdgeVisibility::Wall,
                    };
                }
            }
        }
        EdgeVisibility::Clear
    }

    /// True if an unobstructed line of sight exists between `from` and `to` on the same level,
    /// reusing `hall_discovery::sight::grid_sightline` DDA and `NavGrid`/floor edges.
    pub fn has_line_of_sight(&self, from: StoreyPosition, to: StoreyPosition) -> bool {
        if from.level != to.level {
            return false;
        }
        if from.point == to.point {
            return true;
        }
        let dx = to.point.x - from.point.x;
        let dy = to.point.y - from.point.y;
        if dx * dx + dy * dy > 32 * 32 {
            return false;
        }
        grid_sightline(from.point, to.point, |a, b| {
            self.edge_visibility(a, b, from.level) == EdgeVisibility::Clear
        })
    }

    /// Local light level (`0.0..=1.0`) at `pos` factoring in `WorldClock` daylight and building power.
    pub fn local_light_level(&self, pos: StoreyPosition) -> f32 {
        let daylight = self.world_clock().daylight_factor();
        let indoors = pos.level != 0 || self.tile(pos.point).terrain == worldgen::Terrain::Floor;
        if indoors {
            let powered = self
                .worldgen()
                .building_id_at(pos.point)
                .map_or(self.utility_power_available(), |b| {
                    self.building_has_power(b)
                });
            if powered { 0.90 } else { daylight * 0.45 }
        } else {
            daylight
        }
    }

    /// Check whether `observer` (position + facing) can currently see `target` through its `110°`
    /// light-scaled vision cone and `NavGrid`/DDA line of sight.
    pub fn can_agent_see_point(
        &self,
        observer_pos: StoreyPosition,
        observer_facing: u8,
        target: StoreyPosition,
    ) -> bool {
        if observer_pos.level != target.level {
            return false;
        }
        let light = self
            .local_light_level(target)
            .max(self.local_light_level(observer_pos));
        let range = effective_vision_range(self.world_clock(), light);
        in_vision_cone(observer_pos.point, observer_facing, target.point, range)
            && self.has_line_of_sight(observer_pos, target)
    }

    /// Acoustic enclosure (`0.0..=1.0`) wired across `hotel_sound`, `shop_sound`, `clinical_sound`,
    /// `mill_sound`, and `works_sound`.
    pub fn acoustic_enclosure_at(&self, pos: StoreyPosition) -> f32 {
        self.hotel_enclosure_at(pos)
            .or_else(|| self.shop_sound_fields_at(pos).map(|s| s.inside_fraction))
            .or_else(|| self.clinical_enclosure_at(pos))
            .or_else(|| self.mill_enclosure_at(pos))
            .or_else(|| self.works_enclosure_at(pos))
            .unwrap_or(0.0)
    }

    /// Direct loss along a local path, independent of distance and listener
    /// gain. Use the same closed-door and storey boundaries for live sounds
    /// and for what nearby people can hear.
    pub fn sound_barrier_db(&self, source: StoreyPosition, listener: StoreyPosition) -> f32 {
        let floors = source.level.abs_diff(listener.level);
        if floors != 0 {
            return f32::from(floors) * 18.0;
        }
        if source.point == listener.point {
            return 0.0;
        }
        let mut loss = 0.;
        let _ = grid_sightline(source.point, listener.point, |a, b| {
            loss += match self.edge_visibility(a, b, listener.level) {
                EdgeVisibility::Clear => 0.,
                EdgeVisibility::ClosedDoor => 16.,
                EdgeVisibility::Wall => 26.,
            };
            true
        });
        loss
    }

    /// Received sound level in dB at `listener` accounting for distance, wall/closed-door barriers,
    /// and site acoustic enclosure (`*_sound.rs`).
    pub fn received_sound_db(&self, event: &SoundEvent, listener: StoreyPosition) -> f32 {
        let dx = listener.point.x.abs_diff(event.source.point.x) as f32;
        let dy = listener.point.y.abs_diff(event.source.point.y) as f32;
        let level_diff = f32::from(listener.level.abs_diff(event.source.level));
        let dist = (dx * dx + dy * dy).sqrt() + level_diff * 4.0;
        if dist > f32::from(event.radius_m) {
            return 0.0;
        }
        let dist_loss = if dist <= 1.0 {
            0.0
        } else {
            16.0 * dist.log10() + 0.65 * dist
        };
        let barrier_loss = self.sound_barrier_db(event.source, listener);
        // Indoor acoustic reverberation boosts nearby open-room clarity slightly while enclosed.
        let enclosure = self.acoustic_enclosure_at(listener);
        let room_gain = if barrier_loss == 0.0 {
            enclosure * 3.0
        } else {
            -enclosure * 2.0
        };
        (event.base_db - dist_loss - barrier_loss + room_gain).max(0.0)
    }

    pub fn emit_sound_event(
        &mut self,
        source: StoreyPosition,
        emitter: Option<AgentId>,
        kind: SoundKind,
        base_db: Option<f32>,
        radius_m: u16,
        subject_id: u64,
    ) {
        let tick = self.inhabitant_tick();
        self.perception.sound_queue.push(SoundEvent {
            tick,
            source,
            emitter,
            kind,
            base_db: base_db.unwrap_or_else(|| kind.default_db()),
            radius_m: radius_m.max(1),
            subject_id,
        });
    }

    pub fn sound_events(&self) -> &[SoundEvent] {
        self.perception.sound_queue.events()
    }

    /// Borrow the existing memory ring for presentation without copying it each frame.
    pub fn agent_memory_ring(&self, agent: AgentId) -> Option<&crate::memory::MemoryRing> {
        self.perception.memories.ring_of(agent)
    }

    pub fn agent_memories(&self, agent: AgentId) -> &[EpisodicMemory] {
        self.perception
            .memories
            .ring_of(agent)
            .map_or(&[], |r| r.entries())
    }

    pub fn record_agent_memory(&mut self, agent: AgentId, mem: EpisodicMemory) {
        self.perception.memories.record_for(agent, mem);
    }

    pub fn gossip_between(&mut self, a: AgentId, b: AgentId) -> usize {
        let tick = self.inhabitant_tick();
        self.perception.memories.gossip_between(a, b, tick)
    }

    /// Process active `SoundEvent`s into Tier 0/1 listener `MemoryRing<16>`s and clear the tick queue.
    pub fn step_perception_tick(&mut self) -> usize {
        let tick = self.inhabitant_tick();
        let events: Vec<SoundEvent> = self.perception.sound_queue.events().to_vec();
        let mut heard_count = 0usize;

        if !events.is_empty() {
            let mut candidates: Vec<AgentId> = Vec::with_capacity(32);
            for ev in &events {
                let Some(mem_kind) = ev.kind.memory_kind() else {
                    continue;
                };
                candidates.clear();
                self.agents.query_neighbors(
                    ev.source.point.x,
                    ev.source.point.y,
                    ev.source.level,
                    i32::from(ev.radius_m).min(48),
                    &mut candidates,
                );
                // Also inspect Tier 0 active agents directly if spatial hash was not rebuilt this tick.
                if candidates.is_empty() {
                    for (idx, k) in self.agents.kinematics().iter().enumerate() {
                        if (k.flags & FLAG_ALIVE) != 0 && k.tier == 0 {
                            candidates.push(AgentId(idx as u32));
                        }
                    }
                }
                for &listener_id in &candidates {
                    if ev.emitter == Some(listener_id) || listener_id == AgentId(0) {
                        continue;
                    }
                    let Some(k) = self.agents.get_kinematic(listener_id) else {
                        continue;
                    };
                    let listener_pos = StoreyPosition {
                        point: Point::new(k.pos_x, k.pos_y),
                        level: k.level,
                    };
                    let db = self.received_sound_db(ev, listener_pos);
                    if db >= HEARING_THRESHOLD_DB {
                        let salience = (db.clamp(25.0, 100.0)) as u8;
                        self.perception.memories.record_for(
                            listener_id,
                            EpisodicMemory {
                                tick,
                                place: ev.source,
                                subject_id: ev.subject_id,
                                kind: mem_kind,
                                salience,
                                gossip_hops: 0,
                            },
                        );
                        heard_count += 1;
                    }
                }
            }
        }

        self.perception.sound_queue.clear();
        if tick.is_multiple_of(120) {
            self.perception.memories.decay_all(tick);
        }
        heard_count
    }
}
