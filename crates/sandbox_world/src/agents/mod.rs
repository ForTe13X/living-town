//! Structure-of-Arrays `AgentStore` supporting up to 65,536 simulated characters
//! with 32 B hot kinematics, 24 B warm needs/identity, and sparse cold maps.

#![warn(clippy::unwrap_used)]

pub mod relations;
pub mod spatial;

use crate::needs::{ConditionFlags, NeedsPacked};
use crate::resident_dna::ResidentDNA;
use crate::stock::{ItemKind, ItemStack};
use relations::RelationMap;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use spatial::SpatialHash2m;
use std::collections::BTreeMap;
use worldgen::storeys::StoreyPosition;

pub const MAX_SIM_AGENTS: usize = 65_536;

pub const FLAG_ALIVE: u16 = 1 << 0;
pub const FLAG_SEATED: u16 = 1 << 1;
pub const FLAG_HOUSEHOLD: u16 = 1 << 2;
pub const FLAG_IN_TRANSIT: u16 = 1 << 3;
pub const FLAG_HAS_WORK_BUFFER: u16 = 1 << 4;
pub const FLAG_SLEEPING: u16 = 1 << 5;

pub const WARM_FLAG_INPUT_CONTROLLER: u16 = 1 << 0;
pub const WARM_FLAG_VEHICLE_BICYCLE: u16 = 1 << 1;
pub const WARM_FLAG_VEHICLE_CAR: u16 = 1 << 2;
pub const WARM_FLAG_VEHICLE_RV: u16 = 1 << 3;
pub const WARM_FLAG_VEHICLE_FERRY: u16 = 1 << 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentController {
    InputController,
    Autonomous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AgentId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentSpawnError {
    CapacityExceeded,
    InvalidPosition,
}

impl std::fmt::Display for AgentSpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CapacityExceeded => write!(f, "agent capacity ({MAX_SIM_AGENTS}) exceeded"),
            Self::InvalidPosition => write!(f, "agent spawn position out of bounds"),
        }
    }
}

impl std::error::Error for AgentSpawnError {}

/// Hot 32-byte kinematic state iterated tightly in Tier 0 / Tier 1 loops.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentKinematic {
    pub pos_x: i32,
    pub pos_y: i32,
    pub sub_x: i16,
    pub sub_y: i16,
    pub vel_x: i16,
    pub vel_y: i16,
    pub goal_x: i32,
    pub goal_y: i32,
    pub level: i8,
    pub facing: u8,
    pub tier: u8,
    pub activity: u8,
    pub blocked_ticks: u8,
    pub hold: u8,
    pub flags: u16,
}

const _: () = assert!(std::mem::size_of::<AgentKinematic>() == 32);

impl Default for AgentKinematic {
    fn default() -> Self {
        Self {
            pos_x: 0,
            pos_y: 0,
            sub_x: 0,
            sub_y: 0,
            vel_x: 0,
            vel_y: 0,
            goal_x: 0,
            goal_y: 0,
            level: 0,
            facing: 0,
            tier: 0,
            activity: 0,
            blocked_ticks: 0,
            hold: 0,
            flags: FLAG_ALIVE,
        }
    }
}

/// Warm 24-byte physiological needs & stable identity slice.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWarm {
    pub stable_id: u64,
    pub hunger: u8,
    pub fatigue: u8,
    pub temperament: u8,
    pub age_years: u8,
    pub carrying: u16,
    pub flags: u16,
    pub meals: u32,
    pub jobs: u32,
}

const _: () = assert!(std::mem::size_of::<AgentWarm>() == 24);

impl Default for AgentWarm {
    fn default() -> Self {
        Self {
            stable_id: 0,
            hunger: 0,
            fatigue: 0,
            temperament: 0,
            age_years: 25,
            carrying: u16::MAX,
            flags: 0,
            meals: 0,
            jobs: 0,
        }
    }
}

impl AgentWarm {
    pub const CARRY_NONE: u16 = u16::MAX;

    pub fn carrying_item(self) -> Option<ItemKind> {
        item_from_u16(self.carrying)
    }

    pub fn set_carrying(&mut self, item: Option<ItemKind>) {
        self.carrying = item.map_or(Self::CARRY_NONE, item_to_u16);
    }
}

/// Cold work order / buffered task state for conservation across Tier 2 demotion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkOrder {
    pub target: StoreyPosition,
    pub started_tick: u64,
    pub due_tick: u64,
    pub work_buffer: SmallVec<[ItemStack; 2]>,
}

/// Cold episodic memory entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMemory {
    pub tick: u64,
    pub place_x: i32,
    pub place_y: i32,
    pub subject_id: u64,
    pub kind: u8,
    pub salience: u8,
}

/// Cold cached path reference stored per agent only when navigating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentColdPath {
    pub waypoints: SmallVec<[StoreyPosition; 8]>,
    pub cursor: u16,
    pub blocked_ticks: u8,
    pub nav_epoch: u64,
    pub goal: StoreyPosition,
}

impl Default for AgentColdPath {
    fn default() -> Self {
        Self {
            waypoints: SmallVec::new(),
            cursor: 0,
            blocked_ticks: 0,
            nav_epoch: 0,
            goal: StoreyPosition {
                point: worldgen::Point::new(0, 0),
                level: 0,
            },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AgentStore {
    pub(crate) kinematics: Vec<AgentKinematic>,
    pub(crate) warm: Vec<AgentWarm>,
    pub(crate) needs: Vec<NeedsPacked>,
    pub(crate) conditions: Vec<ConditionFlags>,
    free_slots: Vec<u32>,
    active_count: usize,
    stable_to_slot: FxHashMap<u64, AgentId>,
    pub(crate) spatial: SpatialHash2m,
    pub(crate) paths: FxHashMap<AgentId, AgentColdPath>,
    pub(crate) bags: FxHashMap<AgentId, SmallVec<[ItemStack; 4]>>,
    pub(crate) work_orders: FxHashMap<AgentId, WorkOrder>,
    pub(crate) memories: FxHashMap<AgentId, SmallVec<[AgentMemory; 4]>>,
    pub(crate) relations: FxHashMap<AgentId, RelationMap>,
    pub(crate) dnas: FxHashMap<AgentId, ResidentDNA>,
    pub(crate) restored_stable_dnas: BTreeMap<u64, ResidentDNA>,
}

impl AgentStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        let clamped = cap.min(MAX_SIM_AGENTS);
        Self {
            kinematics: Vec::with_capacity(clamped),
            warm: Vec::with_capacity(clamped),
            needs: Vec::with_capacity(clamped),
            conditions: Vec::with_capacity(clamped),
            free_slots: Vec::new(),
            active_count: 0,
            stable_to_slot: FxHashMap::with_capacity_and_hasher(clamped, Default::default()),
            spatial: SpatialHash2m::with_capacity(clamped * 2),
            paths: FxHashMap::default(),
            bags: FxHashMap::default(),
            work_orders: FxHashMap::default(),
            memories: FxHashMap::default(),
            relations: FxHashMap::default(),
            dnas: FxHashMap::default(),
            restored_stable_dnas: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.active_count
    }

    pub fn is_empty(&self) -> bool {
        self.active_count == 0
    }

    pub fn slot_len(&self) -> usize {
        self.kinematics.len()
    }

    pub fn spawn(
        &mut self,
        mut kinematic: AgentKinematic,
        warm: AgentWarm,
    ) -> Result<AgentId, AgentSpawnError> {
        if self.active_count >= MAX_SIM_AGENTS {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        if !worldgen::Point::new(kinematic.pos_x, kinematic.pos_y).in_bounds() {
            return Err(AgentSpawnError::InvalidPosition);
        }
        kinematic.flags |= FLAG_ALIVE;
        let id = if let Some(slot) = self.free_slots.pop() {
            let idx = slot as usize;
            self.kinematics[idx] = kinematic;
            self.warm[idx] = warm;
            let n = NeedsPacked {
                hunger: warm.hunger,
                fatigue: warm.fatigue,
                ..NeedsPacked::default()
            };
            if idx < self.needs.len() {
                self.needs[idx] = n;
                self.conditions[idx] = ConditionFlags::NONE;
            } else {
                self.needs
                    .resize(self.kinematics.len(), NeedsPacked::default());
                self.conditions
                    .resize(self.kinematics.len(), ConditionFlags::NONE);
                self.needs[idx] = n;
            }
            AgentId(slot)
        } else {
            let idx = self.kinematics.len();
            if idx >= MAX_SIM_AGENTS {
                return Err(AgentSpawnError::CapacityExceeded);
            }
            let n = NeedsPacked {
                hunger: warm.hunger,
                fatigue: warm.fatigue,
                ..NeedsPacked::default()
            };
            self.kinematics.push(kinematic);
            self.warm.push(warm);
            self.needs.push(n);
            self.conditions.push(ConditionFlags::NONE);
            AgentId(idx as u32)
        };
        self.active_count += 1;
        if warm.stable_id != 0 {
            self.stable_to_slot.insert(warm.stable_id, id);
            if let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied() {
                self.dnas.insert(id, dna);
            }
        }
        Ok(id)
    }

    pub(crate) fn reserve_dead_slots(&mut self, total_slots: usize) {
        let clamped = total_slots.min(MAX_SIM_AGENTS);
        if self.kinematics.len() < clamped {
            let dead = AgentKinematic {
                flags: 0,
                ..Default::default()
            };
            self.kinematics.resize(clamped, dead);
            self.warm.resize(clamped, AgentWarm::default());
            self.needs.resize(clamped, NeedsPacked::default());
            self.conditions.resize(clamped, ConditionFlags::NONE);
        }
    }

    pub(crate) fn spawn_at_slot(
        &mut self,
        slot: u32,
        mut kinematic: AgentKinematic,
        warm: AgentWarm,
        needs: NeedsPacked,
        conditions: ConditionFlags,
    ) -> Result<AgentId, AgentSpawnError> {
        let idx = slot as usize;
        if idx >= MAX_SIM_AGENTS {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        if !worldgen::Point::new(kinematic.pos_x, kinematic.pos_y).in_bounds() {
            return Err(AgentSpawnError::InvalidPosition);
        }
        if idx >= self.kinematics.len() {
            self.reserve_dead_slots(idx + 1);
        }
        if (self.kinematics[idx].flags & FLAG_ALIVE) != 0 {
            return Err(AgentSpawnError::CapacityExceeded);
        }
        kinematic.flags |= FLAG_ALIVE;
        self.kinematics[idx] = kinematic;
        self.warm[idx] = warm;
        self.needs[idx] = needs;
        self.conditions[idx] = conditions;
        self.active_count += 1;
        let id = AgentId(slot);
        if warm.stable_id != 0 {
            self.stable_to_slot.insert(warm.stable_id, id);
            if let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied() {
                self.dnas.insert(id, dna);
            }
        }
        Ok(id)
    }

    /// Guarantee `AgentId(0)` is initialized as the unified player (`InputController`).
    pub fn ensure_player_slot_zero(&mut self, pos_x: i32, pos_y: i32, level: i8) -> AgentId {
        if self.kinematics.is_empty() {
            let _ = self.spawn(
                AgentKinematic {
                    pos_x,
                    pos_y,
                    goal_x: pos_x,
                    goal_y: pos_y,
                    level,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 0,
                    flags: WARM_FLAG_INPUT_CONTROLLER,
                    ..Default::default()
                },
            );
            return AgentId(0);
        }
        if (self.warm[0].flags & WARM_FLAG_INPUT_CONTROLLER) != 0 {
            if (self.kinematics[0].flags & FLAG_ALIVE) == 0 {
                self.free_slots.retain(|&s| s != 0);
                self.active_count += 1;
                self.kinematics[0].flags |= FLAG_ALIVE;
            }
            self.kinematics[0].pos_x = pos_x;
            self.kinematics[0].pos_y = pos_y;
            self.kinematics[0].level = level;
            return AgentId(0);
        }
        // Relocate slot 0 NPC cleanly to a free or appended slot if needed.
        if (self.kinematics[0].flags & FLAG_ALIVE) != 0 {
            let old_k = self.kinematics[0];
            let old_w = self.warm[0];
            let old_n = self.needs.first().copied().unwrap_or_default();
            let old_c = self.conditions.first().copied().unwrap_or_default();
            if let Ok(new_id) = self.spawn(old_k, old_w) {
                let n_idx = new_id.0 as usize;
                self.needs[n_idx] = old_n;
                self.conditions[n_idx] = old_c;
                if let Some(p) = self.paths.remove(&AgentId(0)) {
                    self.paths.insert(new_id, p);
                }
                if let Some(b) = self.bags.remove(&AgentId(0)) {
                    self.bags.insert(new_id, b);
                }
                if let Some(wo) = self.work_orders.remove(&AgentId(0)) {
                    self.work_orders.insert(new_id, wo);
                }
                if let Some(m) = self.memories.remove(&AgentId(0)) {
                    self.memories.insert(new_id, m);
                }
                if let Some(r) = self.relations.remove(&AgentId(0)) {
                    self.relations.insert(new_id, r);
                }
                if let Some(dna) = self.dnas.remove(&AgentId(0)) {
                    self.dnas.insert(new_id, dna);
                }
            }
        } else {
            self.free_slots.retain(|&s| s != 0);
            self.active_count += 1;
        }
        self.kinematics[0] = AgentKinematic {
            pos_x,
            pos_y,
            goal_x: pos_x,
            goal_y: pos_y,
            level,
            flags: FLAG_ALIVE,
            ..Default::default()
        };
        self.warm[0] = AgentWarm {
            stable_id: 0,
            flags: WARM_FLAG_INPUT_CONTROLLER,
            ..Default::default()
        };
        if self.needs.len() < self.kinematics.len() {
            self.needs
                .resize(self.kinematics.len(), NeedsPacked::default());
            self.conditions
                .resize(self.kinematics.len(), ConditionFlags::NONE);
        }
        self.needs[0] = NeedsPacked::default();
        self.conditions[0] = ConditionFlags::NONE;
        AgentId(0)
    }

    pub fn controller(&self, id: AgentId) -> Option<AgentController> {
        let w = self.get_warm(id)?;
        Some(if (w.flags & WARM_FLAG_INPUT_CONTROLLER) != 0 {
            AgentController::InputController
        } else {
            AgentController::Autonomous
        })
    }

    pub fn needs_of(&self, id: AgentId) -> NeedsPacked {
        let idx = id.0 as usize;
        if let Some(mut n) = self.needs.get(idx).copied() {
            if let Some(w) = self.warm.get(idx) {
                n.hunger = w.hunger.max(n.hunger).min(100);
                n.fatigue = w.fatigue.max(n.fatigue).min(100);
            }
            n
        } else {
            NeedsPacked::default()
        }
    }

    pub fn set_needs(&mut self, id: AgentId, needs: NeedsPacked) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        if self.needs.len() < self.kinematics.len() {
            self.needs
                .resize(self.kinematics.len(), NeedsPacked::default());
        }
        self.needs[idx] = needs;
        if let Some(w) = self.warm.get_mut(idx) {
            w.hunger = needs.hunger;
            w.fatigue = needs.fatigue;
        }
    }

    pub fn conditions_of(&self, id: AgentId) -> ConditionFlags {
        self.conditions
            .get(id.0 as usize)
            .copied()
            .unwrap_or(ConditionFlags::NONE)
    }

    pub fn set_conditions(&mut self, id: AgentId, flags: ConditionFlags) {
        let idx = id.0 as usize;
        if idx >= self.kinematics.len() {
            return;
        }
        if self.conditions.len() < self.kinematics.len() {
            self.conditions
                .resize(self.kinematics.len(), ConditionFlags::NONE);
        }
        self.conditions[idx] = flags;
    }

    pub fn despawn(&mut self, id: AgentId) -> bool {
        let idx = id.0 as usize;
        let Some(k) = self.kinematics.get_mut(idx) else {
            return false;
        };
        if k.flags & FLAG_ALIVE == 0 {
            return false;
        }
        k.flags &= !FLAG_ALIVE;
        let stable_id = self.warm[idx].stable_id;
        if stable_id != 0 {
            self.stable_to_slot.remove(&stable_id);
        }
        self.paths.remove(&id);
        self.bags.remove(&id);
        self.work_orders.remove(&id);
        self.memories.remove(&id);
        self.relations.remove(&id);
        self.dnas.remove(&id);
        self.free_slots.push(id.0);
        self.active_count = self.active_count.saturating_sub(1);
        true
    }

    pub fn slot_for_stable_id(&self, stable_id: u64) -> Option<AgentId> {
        self.stable_to_slot.get(&stable_id).copied()
    }

    pub fn kinematics(&self) -> &[AgentKinematic] {
        &self.kinematics
    }

    pub fn kinematics_mut(&mut self) -> &mut [AgentKinematic] {
        &mut self.kinematics
    }

    pub fn warm(&self) -> &[AgentWarm] {
        &self.warm
    }

    pub fn warm_mut(&mut self) -> &mut [AgentWarm] {
        &mut self.warm
    }

    pub fn is_alive(&self, id: AgentId) -> bool {
        self.kinematics
            .get(id.0 as usize)
            .is_some_and(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_kinematic(&self, id: AgentId) -> Option<&AgentKinematic> {
        self.kinematics
            .get(id.0 as usize)
            .filter(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_kinematic_mut(&mut self, id: AgentId) -> Option<&mut AgentKinematic> {
        self.kinematics
            .get_mut(id.0 as usize)
            .filter(|k| k.flags & FLAG_ALIVE != 0)
    }

    pub fn get_warm(&self, id: AgentId) -> Option<&AgentWarm> {
        if !self.is_alive(id) {
            return None;
        }
        self.warm.get(id.0 as usize)
    }

    pub fn get_warm_mut(&mut self, id: AgentId) -> Option<&mut AgentWarm> {
        if !self.is_alive(id) {
            return None;
        }
        self.warm.get_mut(id.0 as usize)
    }

    pub fn rebuild_spatial(&mut self) {
        self.spatial.rebuild(&self.kinematics);
    }

    pub fn rebuild_spatial_active(&mut self) {
        self.spatial.rebuild_active_tiers(&self.kinematics);
    }

    pub fn rebuild_spatial_for_slots(&mut self, active_slots: &[usize]) {
        self.spatial
            .rebuild_active_slots(&self.kinematics, active_slots);
    }

    pub fn query_neighbors(
        &self,
        x: i32,
        y: i32,
        level: i8,
        radius_m: i32,
        out: &mut Vec<AgentId>,
    ) {
        self.spatial
            .query_radius(&self.kinematics, x, y, level, radius_m, out);
    }

    pub fn for_each_neighbor(
        &self,
        x: i32,
        y: i32,
        level: i8,
        radius_m: i32,
        f: impl FnMut(AgentId, &AgentKinematic),
    ) {
        self.spatial
            .for_each_neighbor(&self.kinematics, x, y, level, radius_m, f);
    }

    pub fn record_relation(
        &mut self,
        a: AgentId,
        other_stable_id: u64,
        tick: u64,
        same_household: bool,
    ) {
        if !self.is_alive(a) {
            return;
        }
        self.relations.entry(a).or_default().record_interaction(
            other_stable_id,
            tick,
            same_household,
        );
    }

    pub fn relations_of(&self, id: AgentId) -> Option<&RelationMap> {
        self.relations.get(&id)
    }

    pub fn dna_of(&self, id: AgentId) -> Option<ResidentDNA> {
        if !self.is_alive(id) {
            return None;
        }
        self.dnas.get(&id).copied()
    }

    pub fn set_dna(&mut self, id: AgentId, dna: ResidentDNA) {
        if !self.is_alive(id) {
            return;
        }
        if let Some(warm) = self.get_warm(id)
            && warm.stable_id != 0
        {
            self.restored_stable_dnas.insert(warm.stable_id, dna);
        }
        self.dnas.insert(id, dna);
    }

    pub fn dna_for_stable_id(&self, stable_id: u64) -> Option<ResidentDNA> {
        if let Some(id) = self.slot_for_stable_id(stable_id)
            && let Some(dna) = self.dnas.get(&id).copied()
        {
            return Some(dna);
        }
        self.restored_stable_dnas.get(&stable_id).copied()
    }

    pub fn dna_or_derive(&self, id: AgentId) -> Option<ResidentDNA> {
        let warm = self.get_warm(id)?;
        if let Some(dna) = self.dnas.get(&id).copied() {
            return Some(dna);
        }
        if warm.stable_id != 0
            && let Some(dna) = self.restored_stable_dnas.get(&warm.stable_id).copied()
        {
            return Some(dna);
        }
        let temp = match warm.temperament {
            1 => crate::inhabitants::Temperament::Industrious,
            2 => crate::inhabitants::Temperament::Easygoing,
            _ => crate::inhabitants::Temperament::Steady,
        };
        Some(ResidentDNA::from_stable_id(
            warm.stable_id.max(u64::from(id.0) + 1),
            warm.age_years,
            temp,
        ))
    }

    pub fn saved_dnas(&self) -> Vec<(u64, ResidentDNA)> {
        let mut merged: BTreeMap<u64, ResidentDNA> = self.restored_stable_dnas.clone();
        for (&id, &dna) in &self.dnas {
            if let Some(w) = self.get_warm(id)
                && w.stable_id != 0
            {
                merged.insert(w.stable_id, dna);
            }
        }
        merged.into_iter().collect()
    }

    pub(crate) fn restore_stable_dnas(&mut self, entries: Vec<(u64, ResidentDNA)>) {
        self.restored_stable_dnas.clear();
        for (stable_id, dna) in entries {
            if stable_id != 0 {
                self.restored_stable_dnas.insert(stable_id, dna);
                if let Some(id) = self.slot_for_stable_id(stable_id) {
                    self.dnas.insert(id, dna);
                }
            }
        }
    }

    pub fn bag_of(&self, id: AgentId) -> &[ItemStack] {
        self.bags.get(&id).map_or(&[], SmallVec::as_slice)
    }

    pub fn add_bag_item(&mut self, id: AgentId, item: ItemKind, qty: u16) {
        if qty == 0 || !self.is_alive(id) {
            return;
        }
        let bag = self.bags.entry(id).or_default();
        if let Some(stack) = bag.iter_mut().find(|s| s.item == item) {
            stack.quantity = stack.quantity.saturating_add(qty);
        } else {
            bag.push(ItemStack {
                item,
                quantity: qty,
            });
        }
    }

    pub fn remove_bag_item(&mut self, id: AgentId, item: ItemKind, qty: u16) -> u16 {
        let Some(bag) = self.bags.get_mut(&id) else {
            return 0;
        };
        let Some(pos) = bag.iter().position(|s| s.item == item) else {
            return 0;
        };
        let taken = bag[pos].quantity.min(qty);
        bag[pos].quantity -= taken;
        if bag[pos].quantity == 0 {
            bag.swap_remove(pos);
        }
        if bag.is_empty() {
            self.bags.remove(&id);
        }
        taken
    }

    pub fn set_work_order(&mut self, id: AgentId, order: Option<WorkOrder>) {
        if let Some(order) = order {
            if let Some(k) = self.get_kinematic_mut(id) {
                k.flags |= FLAG_HAS_WORK_BUFFER;
            }
            self.work_orders.insert(id, order);
        } else {
            if let Some(k) = self.get_kinematic_mut(id) {
                k.flags &= !FLAG_HAS_WORK_BUFFER;
            }
            self.work_orders.remove(&id);
        }
    }

    pub fn work_order(&self, id: AgentId) -> Option<&WorkOrder> {
        self.work_orders.get(&id)
    }

    /// Zero-allocation UI name lookup returning static `(given, family)` slices (`>= 100,000` combinations).
    pub fn name_parts(stable_id: u64) -> (&'static str, &'static str) {
        crate::names::name_parts(stable_id)
    }

    /// Lazy UI name formatting by `AgentId` (only allocates when a UI element actually displays it).
    pub fn ui_name(&self, id: AgentId) -> Option<String> {
        let warm = self.get_warm(id)?;
        Some(Self::name_for_stable_id(warm.stable_id))
    }

    pub fn name_for_stable_id(stable_id: u64) -> String {
        let (g, f) = Self::name_parts(stable_id);
        let mut s = String::with_capacity(g.len() + 1 + f.len());
        s.push_str(g);
        s.push(' ');
        s.push_str(f);
        s
    }

    /// Exact conserved item tally across all alive agents (`carrying` + `bags` + `work_buffer`).
    pub fn conserved_item_totals(&self) -> BTreeMap<ItemKind, u64> {
        let mut totals = BTreeMap::new();
        for (idx, k) in self.kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if let Some(item) = self.warm[idx].carrying_item() {
                *totals.entry(item).or_default() += 1;
            }
            if let Some(bag) = self.bags.get(&id) {
                for stack in bag {
                    *totals.entry(stack.item).or_default() += u64::from(stack.quantity);
                }
            }
            if let Some(order) = self.work_orders.get(&id) {
                for stack in &order.work_buffer {
                    *totals.entry(stack.item).or_default() += u64::from(stack.quantity);
                }
            }
        }
        totals
    }

    pub(crate) fn path_of(&self, id: AgentId) -> Option<&AgentColdPath> {
        self.paths.get(&id)
    }

    pub(crate) fn restore_path(&mut self, id: AgentId, path: AgentColdPath) {
        self.paths.insert(id, path);
    }

    pub(crate) fn memories_of_raw(&self, id: AgentId) -> Option<&[AgentMemory]> {
        self.memories.get(&id).map(|v| v.as_slice())
    }

    pub(crate) fn restore_memory_raw(&mut self, id: AgentId, mem: AgentMemory) {
        self.memories.entry(id).or_default().push(mem);
    }

    /// Total memory footprint in bytes (hot + warm + spatial + cold).
    pub fn memory_bytes(&self) -> usize {
        let hot = self.kinematics.capacity() * std::mem::size_of::<AgentKinematic>();
        let warm = self.warm.capacity() * std::mem::size_of::<AgentWarm>();
        let free = self.free_slots.capacity() * std::mem::size_of::<u32>();
        let stable_map = self.stable_to_slot.capacity()
            * (std::mem::size_of::<u64>() + std::mem::size_of::<AgentId>() + 1);
        let spatial = self.spatial.memory_bytes();
        let cold_paths = self.paths.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<AgentColdPath>() + 1);
        let cold_bags = self.bags.capacity()
            * (std::mem::size_of::<AgentId>()
                + std::mem::size_of::<SmallVec<[ItemStack; 4]>>()
                + 1);
        let cold_orders = self.work_orders.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<WorkOrder>() + 1);
        let cold_memories = self.memories.capacity()
            * (std::mem::size_of::<AgentId>()
                + std::mem::size_of::<SmallVec<[AgentMemory; 4]>>()
                + 1);
        let cold_relations = self.relations.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<RelationMap>() + 1)
            + self
                .relations
                .values()
                .map(RelationMap::memory_bytes)
                .sum::<usize>();
        let cold_dnas = self.dnas.capacity()
            * (std::mem::size_of::<AgentId>() + std::mem::size_of::<ResidentDNA>() + 1)
            + self.restored_stable_dnas.len()
                * (std::mem::size_of::<u64>() + std::mem::size_of::<ResidentDNA>());
        hot + warm
            + free
            + stable_map
            + spatial
            + cold_paths
            + cold_bags
            + cold_orders
            + cold_memories
            + cold_relations
            + cold_dnas
    }
}

pub fn item_to_u16(item: ItemKind) -> u16 {
    match item {
        ItemKind::Bread => 0,
        ItemKind::Apple => 1,
        ItemKind::Beans => 2,
        ItemKind::Tea => 3,
        ItemKind::Soap => 4,
        ItemKind::Cloth => 5,
        ItemKind::Notebook => 6,
        ItemKind::Pencil => 7,
        ItemKind::Spool => 8,
        ItemKind::Nails => 9,
        ItemKind::Wrench => 10,
        ItemKind::Timber => 11,
        ItemKind::Bandage => 12,
        ItemKind::Antiseptic => 13,
        ItemKind::Fiber => 14,
        ItemKind::RoughBoard => 15,
        ItemKind::Board => 16,
        ItemKind::FruitMash => 17,
        ItemKind::Preserves => 18,
        ItemKind::DepositSlip => 19,
        ItemKind::CoinRoll => 20,
        ItemKind::AdmissionTicket => 21,
        ItemKind::Popcorn => 22,
        ItemKind::FilmCan => 23,
        ItemKind::ReferenceBook => 24,
        ItemKind::StonewareMug => 25,
        ItemKind::Clay => 26,
        ItemKind::WaterMeasure => 27,
        ItemKind::UnfiredMug => 28,
        ItemKind::Igniter => 29,
        ItemKind::GlazedBowl => 30,
        ItemKind::EarthenwareJug => 31,
        ItemKind::CeramicPlate => 32,
        ItemKind::LocalNewspaper => 33,
        ItemKind::DailyNewspaper => 34,
        ItemKind::VideoCassette => 35,
        ItemKind::SnowGlobe => 36,
        ItemKind::PictureBook => 37,
        ItemKind::Magazine => 38,
        ItemKind::Paperback => 39,
        ItemKind::PortableCdPlayer => 40,
        ItemKind::PhotoBook => 41,
        ItemKind::MusicDisc => 42,
        ItemKind::CornGrain => 43,
        ItemKind::SoybeanMeal => 44,
        ItemKind::PelletedFeed => 45,
        ItemKind::SteelStock => 46,
        ItemKind::SteelBlank => 47,
        ItemKind::TurnedSleeve => 48,
        ItemKind::BearingSleeve => 49,
        ItemKind::Basketball => 50,
        ItemKind::BlankPaper => 51,
        ItemKind::ReadingGuide => 52,
        ItemKind::CrudeSoyOil => 53,
        ItemKind::Ham => 54,
        ItemKind::Bacon => 55,
        ItemKind::Egg => 56,
        ItemKind::Orange => 57,
        ItemKind::SaladGreens => 58,
        ItemKind::Mushrooms => 59,
        ItemKind::CoffeeGrounds => 60,
        ItemKind::BrewedCoffee => 61,
        ItemKind::OrangeJuice => 62,
        ItemKind::PreparedBreakfast => 63,
        ItemKind::ConvenienceSandwich => 64,
        ItemKind::GamingHandheld => 65,
        ItemKind::Toothbrush => 66,
        ItemKind::MokaPot => 67,
        ItemKind::Milk => 68,
        ItemKind::Meat => 69,
        ItemKind::Manure => 70,
    }
}

pub fn item_from_u16(code: u16) -> Option<ItemKind> {
    Some(match code {
        0 => ItemKind::Bread,
        1 => ItemKind::Apple,
        2 => ItemKind::Beans,
        3 => ItemKind::Tea,
        4 => ItemKind::Soap,
        5 => ItemKind::Cloth,
        6 => ItemKind::Notebook,
        7 => ItemKind::Pencil,
        8 => ItemKind::Spool,
        9 => ItemKind::Nails,
        10 => ItemKind::Wrench,
        11 => ItemKind::Timber,
        12 => ItemKind::Bandage,
        13 => ItemKind::Antiseptic,
        14 => ItemKind::Fiber,
        15 => ItemKind::RoughBoard,
        16 => ItemKind::Board,
        17 => ItemKind::FruitMash,
        18 => ItemKind::Preserves,
        19 => ItemKind::DepositSlip,
        20 => ItemKind::CoinRoll,
        21 => ItemKind::AdmissionTicket,
        22 => ItemKind::Popcorn,
        23 => ItemKind::FilmCan,
        24 => ItemKind::ReferenceBook,
        25 => ItemKind::StonewareMug,
        26 => ItemKind::Clay,
        27 => ItemKind::WaterMeasure,
        28 => ItemKind::UnfiredMug,
        29 => ItemKind::Igniter,
        30 => ItemKind::GlazedBowl,
        31 => ItemKind::EarthenwareJug,
        32 => ItemKind::CeramicPlate,
        33 => ItemKind::LocalNewspaper,
        34 => ItemKind::DailyNewspaper,
        35 => ItemKind::VideoCassette,
        36 => ItemKind::SnowGlobe,
        37 => ItemKind::PictureBook,
        38 => ItemKind::Magazine,
        39 => ItemKind::Paperback,
        40 => ItemKind::PortableCdPlayer,
        41 => ItemKind::PhotoBook,
        42 => ItemKind::MusicDisc,
        43 => ItemKind::CornGrain,
        44 => ItemKind::SoybeanMeal,
        45 => ItemKind::PelletedFeed,
        46 => ItemKind::SteelStock,
        47 => ItemKind::SteelBlank,
        48 => ItemKind::TurnedSleeve,
        49 => ItemKind::BearingSleeve,
        50 => ItemKind::Basketball,
        51 => ItemKind::BlankPaper,
        52 => ItemKind::ReadingGuide,
        53 => ItemKind::CrudeSoyOil,
        54 => ItemKind::Ham,
        55 => ItemKind::Bacon,
        56 => ItemKind::Egg,
        57 => ItemKind::Orange,
        58 => ItemKind::SaladGreens,
        59 => ItemKind::Mushrooms,
        60 => ItemKind::CoffeeGrounds,
        61 => ItemKind::BrewedCoffee,
        62 => ItemKind::OrangeJuice,
        63 => ItemKind::PreparedBreakfast,
        64 => ItemKind::ConvenienceSandwich,
        65 => ItemKind::GamingHandheld,
        66 => ItemKind::Toothbrush,
        67 => ItemKind::MokaPot,
        68 => ItemKind::Milk,
        69 => ItemKind::Meat,
        70 => ItemKind::Manure,
        _ => return None,
    })
}

impl AgentStore {
    /// Apply a uniform `NeedDeltas` across every resident via runtime-dispatched SoA SIMD
    /// (`AVX-512BW` / `AVX2` / scalar), keeping `warm[*].hunger` synchronized with `needs[*].hunger`.
    pub fn apply_needs_delta_soa(
        &mut self,
        delta: crate::needs::NeedDeltas,
        scratch: &mut crate::needs_simd::NeedsSoaBatch,
    ) {
        let count = self.needs.len().min(self.warm.len());
        for i in 0..count {
            self.needs[i].hunger = self.warm[i].hunger;
        }
        scratch.load_from_packed(&self.needs);
        scratch.apply_uniform_delta(delta);
        scratch.store_to_packed(&mut self.needs);
        for i in 0..count {
            self.warm[i].hunger = self.needs[i].hunger;
        }
    }

    /// Gather-apply-scatter a uniform `NeedDeltas` across selected agent slots using a reusable
    /// SoA SIMD scratch buffer (`Tier 1` staggered stepping hot path).
    pub fn apply_needs_delta_indexed_soa(
        &mut self,
        indices: &[usize],
        delta: crate::needs::NeedDeltas,
        scratch: &mut crate::needs_simd::NeedsSoaBatch,
    ) {
        for &slot in indices {
            if let (Some(n), Some(w)) = (self.needs.get_mut(slot), self.warm.get(slot)) {
                n.hunger = w.hunger;
            }
        }
        scratch.load_indexed(&self.needs, indices);
        scratch.apply_uniform_delta(delta);
        scratch.store_indexed(&mut self.needs, indices);
        for &slot in indices {
            if let (Some(n), Some(w)) = (self.needs.get(slot), self.warm.get_mut(slot)) {
                w.hunger = n.hunger;
            }
        }
    }
}
