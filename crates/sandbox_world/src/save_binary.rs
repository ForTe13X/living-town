//! Streaming chunked compressed binary save (`SLSAVE01`) with `flate2` deflate
//! over dirty-only `16x16` chunk blocks, BLAKE3 integrity checksums, atomic
//! write-temp-rename, and lazy per-chunk validation on Tier 2 -> Tier 1 promotion.

#![warn(clippy::unwrap_used)]

use crate::actions::{AgentInventoryProfile, NpcSubsystemCustody};
use crate::agents::{
    AgentColdPath, AgentId, AgentKinematic, AgentMemory, AgentStore, AgentWarm, FLAG_ALIVE,
    TrajectoryRing24h, WorkOrder, item_from_u16, item_to_u16,
};
use crate::ai::AiBrainState;
use crate::ai::affordances::AdvertisedAffordance;
use crate::ai::blackboard::JobTicket;
use crate::economy::accounts::AccountId;
use crate::economy::production::{ClinicAdmission, OffsiteFactoryState};
use crate::economy::spoilage::PerishableBatch;
use crate::economy::waste::LitterBinState;
use crate::fauna::AnimalAgent;
use crate::households::Household;
use crate::memory::{DEFAULT_MEMORY_CAP, MemoryRing};
use crate::nav::ParkingLedger;
use crate::needs::{CharacterDrivesPacked, ConditionFlags, NeedsPacked};
use crate::ownership::{CrimeReport, OwnershipZone, UnseenTheft};
use crate::perception::SoundEvent;
use crate::relations::RichRelationMap;
use crate::routines::{AgentRoutineState, UtilityDistrictState};
use crate::save::{SAVE_SCHEMA_VERSION, SaveError, Snapshot, TownLayout};
use crate::stock::{ItemKind, ItemStack, PastureYieldTotals, StockSnapshot};
use crate::tiers::{TIER1_DEMOTE_M, TierSim};
use crate::utilities_sim::{DistrictUtilityOverride, UtilityOutageReason};
use flate2::{
    Compress, Compression, FlushCompress, Status, read::DeflateDecoder, write::DeflateEncoder,
};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use worldgen::{Point, storeys::StoreyPosition};

pub const BINARY_SAVE_MAGIC: [u8; 8] = *b"SLSAVE01";
pub const BINARY_FORMAT_VERSION: u32 = 1;
pub const SAVE_BLOCK_SIZE: i32 = 16;
pub const MAX_BINARY_SAVE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_BINARY_CHUNKS: usize = 250_000;
pub const MAX_BLOCK_UNCOMPRESSED_BYTES: usize = 16 * 1024 * 1024;

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct LazyChunkBlock {
    pub block: (i32, i32),
    // Deferred payloads are copied unchanged when resaving. Track which
    // resident positions still use the layout predating fitted town rooms.
    refit_town: Option<TownLayout>,
    pub agent_count: u32,
    pub uncompressed_len: u32,
    pub chunk_blake3: [u8; 32],
    pub compressed_bytes: Vec<u8>,
}

#[derive(Default)]
struct DirtyTileBlock {
    opened_doors: Vec<Point>,
    opened_storey_doors: Vec<StoreyPosition>,
    changed_door_locks: Vec<StoreyPosition>,
    closed_curtains: Vec<StoreyPosition>,
    emptied_caches: Vec<Point>,
}

/// The global header can be newer than an unpromoted actor block.
/// Earlier files recorded just [x,y] for a block from a rectangular lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct DeferredLayout(
    i32,
    i32,
    #[serde(default, skip_serializing_if = "TownLayout::is_unfitted")] TownLayout,
);

#[derive(Serialize)]
struct GlobalBinarySnapshot<'a> {
    snapshot: GlobalSnapshotBody<'a>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    unfitted_blocks: BTreeSet<DeferredLayout>,
    parking: &'a ParkingLedger,
    tiers: &'a TierSim,
    #[serde(default)]
    total_agent_slots: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    living_world: Option<LivingWorldBinarySnapshot>,
}

#[derive(Serialize, Deserialize)]
struct GlobalBinarySnapshotOwned {
    snapshot: Snapshot,
    #[serde(default)]
    unfitted_blocks: BTreeSet<DeferredLayout>,
    parking: ParkingLedger,
    tiers: TierSim,
    #[serde(default)]
    total_agent_slots: u32,
    #[serde(default)]
    living_world: Option<LivingWorldBinarySnapshot>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct NpcCustodySnapshot {
    hospital_lifts: Vec<(AgentId, Point)>,
    subway_lifts: Vec<(AgentId, Point)>,
    escalators: Vec<(AgentId, crate::hotel_escalator::EscalatorRide)>,
    trains: Vec<(AgentId, crate::rail::TrainRide)>,
    #[serde(default)]
    surface_rails: Vec<(AgentId, crate::surface_rail::SurfaceRailRide)>,
    #[serde(default)]
    ferries: Vec<(AgentId, crate::ferry::FerryRide)>,
    buses: Vec<(AgentId, crate::transit::BusRide)>,
    airport_links: Vec<(AgentId, crate::AirportLinkRide)>,
    airport_coaches: Vec<(AgentId, crate::AirportCoachRide)>,
    airport_trips: Vec<(AgentId, crate::airport::AirportTrip)>,
    stretchers: Vec<(AgentId, Point)>,
    laundry_carried: Vec<(AgentId, crate::laundry::LaundryLoad)>,
    postal_carried: Vec<(AgentId, crate::postal::PostalParcel)>,
    boarded_vehicles: Vec<(AgentId, u32)>,
    inventories: Vec<(AgentId, AgentInventoryProfile)>,
    player_vehicle: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CommunitySnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<crate::community::CommunityGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_rumours: Vec<(u64, Vec<crate::community::GossipRumour>)>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub seasons_elapsed: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub last_life_course_day: u32,
}

impl CommunitySnapshot {
    pub(crate) fn is_empty(&self) -> bool {
        self.groups.is_empty()
            && self.known_rumours.is_empty()
            && self.seasons_elapsed == 0
            && self.last_life_course_day == 0
    }
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn is_default_drives(d: &CharacterDrivesPacked) -> bool {
    *d == CharacterDrivesPacked::default()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SavedWorkOrder {
    pub target: StoreyPosition,
    pub started_tick: u64,
    pub due_tick: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub work_buffer: Vec<ItemStack>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SavedColdPath {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<StoreyPosition>,
    pub cursor: u16,
    pub blocked_ticks: u8,
    pub nav_epoch: u64,
    pub goal: StoreyPosition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SavedAgentRecord {
    pub slot_id: u32,
    pub kinematic: AgentKinematic,
    pub warm: AgentWarm,
    pub needs: NeedsPacked,
    pub conditions: ConditionFlags,
    #[serde(default, skip_serializing_if = "is_default_drives")]
    pub drives: CharacterDrivesPacked,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub current_atomic: u8,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub current_desire: u8,
    #[serde(default, skip_serializing_if = "TrajectoryRing24h::is_empty")]
    pub trajectory: TrajectoryRing24h,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bag: Vec<ItemStack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<SavedWorkOrder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rels: Vec<(u64, u32, u64, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memories: Vec<AgentMemory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cold_path: Option<SavedColdPath>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct AgentStoreJsonSnapshot {
    #[serde(default)]
    pub total_slots: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<SavedAgentRecord>,
}

impl AgentStoreJsonSnapshot {
    pub(crate) fn from_agents(agents: &AgentStore) -> Result<Option<Self>, SaveError> {
        let total_slots = agents.slot_len();
        if total_slots == 0 && agents.is_empty() {
            return Ok(None);
        }
        let mut records = Vec::with_capacity(agents.len());
        let mut seen_ids = rustc_hash::FxHashSet::default();
        for (idx, k) in agents.kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let w = agents.warm[idx];
            if w.stable_id != 0 && !seen_ids.insert(w.stable_id) {
                return Err(SaveError::Binary("duplicate resident identity".into()));
            }
            let id = AgentId(idx as u32);
            let needs = agents.needs_of(id);
            let conditions = agents.conditions_of(id);
            let drives = agents.drives_of(id);
            let current_atomic = agents.current_atomic_of(id);
            let current_desire = agents.current_desire_of(id).as_u8();
            let trajectory = agents.trajectory_of(id).cloned().unwrap_or_default();
            let bag = agents.bag_of(id).to_vec();
            let order = agents.work_order(id).map(|o| SavedWorkOrder {
                target: o.target,
                started_tick: o.started_tick,
                due_tick: o.due_tick,
                work_buffer: o.work_buffer.iter().copied().collect(),
            });
            let rels = agents.relations_of(id).map_or_else(Vec::new, |rel| {
                rel.edges()
                    .iter()
                    .map(|e| (e.other_id, e.greetings, e.last_tick, e.same_household))
                    .collect()
            });
            let memories = agents.memories_of_raw(id).unwrap_or(&[]).to_vec();
            let cold_path = agents.path_of(id).map(|p| SavedColdPath {
                waypoints: p.waypoints.iter().copied().collect(),
                cursor: p.cursor,
                blocked_ticks: p.blocked_ticks,
                nav_epoch: p.nav_epoch,
                goal: p.goal,
            });
            records.push(SavedAgentRecord {
                slot_id: idx as u32,
                kinematic: *k,
                warm: w,
                needs,
                conditions,
                drives,
                current_atomic,
                current_desire,
                trajectory,
                bag,
                order,
                rels,
                memories,
                cold_path,
            });
        }
        Ok(Some(Self {
            total_slots: total_slots as u32,
            records,
        }))
    }

    pub(crate) fn apply_to_sandbox(self, s: &mut crate::Sandbox) -> Result<(), SaveError> {
        let total_slots = self.total_slots as usize;
        if total_slots > crate::agents::MAX_SIM_AGENTS {
            return Err(SaveError::Binary("agent slots exceed cap".into()));
        }
        let mut slots = BTreeSet::new();
        let mut identities = BTreeSet::new();
        for rec in &self.records {
            let pos = Point::new(rec.kinematic.pos_x, rec.kinematic.pos_y);
            if !pos.in_bounds() {
                return Err(SaveError::OutOfBounds(pos));
            }
            if rec.warm.carrying != AgentWarm::CARRY_NONE
                && item_from_u16(rec.warm.carrying).is_none()
            {
                return Err(SaveError::Binary("invalid carried item code".into()));
            }
            if rec.rels.len() > crate::agents::relations::MAX_RELATIONS_PER_AGENT {
                return Err(SaveError::Binary("relation count exceeds cap".into()));
            }
            if rec.slot_id as usize >= total_slots || !slots.insert(rec.slot_id) {
                return Err(SaveError::Binary("invalid or duplicate agent slot".into()));
            }
            if rec.warm.stable_id != 0 && !identities.insert(rec.warm.stable_id) {
                return Err(SaveError::Binary("duplicate resident identity".into()));
            }
        }
        s.agents.reserve_dead_slots(total_slots);
        for rec in self.records {
            let id = s
                .agents
                .spawn_at_slot(
                    rec.slot_id,
                    rec.kinematic,
                    rec.warm,
                    rec.needs,
                    rec.conditions,
                )
                .map_err(|e| SaveError::Binary(e.to_string()))?;
            s.agents.restore_slot_drives(id, rec.drives);
            s.agents.restore_slot_atomic(id, rec.current_atomic);
            s.agents.restore_slot_desire(id, rec.current_desire);
            if !rec.trajectory.is_empty() {
                s.agents.restore_slot_trajectory(id, rec.trajectory);
            }
            for stack in rec.bag {
                s.agents.add_bag_item(id, stack.item, stack.quantity);
            }
            if let Some(order) = rec.order {
                s.agents.set_work_order(
                    id,
                    Some(WorkOrder {
                        target: order.target,
                        started_tick: order.started_tick,
                        due_tick: order.due_tick,
                        work_buffer: order.work_buffer.into_iter().collect(),
                    }),
                );
            }
            for (other, greetings, last_tick, same_home) in rec.rels {
                s.agents
                    .relations
                    .entry(id)
                    .or_default()
                    .restore_edge(other, greetings, last_tick, same_home);
            }
            for mem in rec.memories {
                s.agents.restore_memory_raw(id, mem);
            }
            if let Some(path) = rec.cold_path {
                s.agents.restore_path(
                    id,
                    AgentColdPath {
                        waypoints: path.waypoints.into_iter().collect(),
                        cursor: path.cursor,
                        blocked_ticks: path.blocked_ticks,
                        nav_epoch: path.nav_epoch,
                        goal: path.goal,
                    },
                );
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct TierSimSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heap: Vec<crate::tiers::SimEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tier2_since: Vec<(AgentId, u64)>,
    #[serde(default)]
    pub next_seq: u64,
}

impl TierSimSnapshot {
    pub(crate) fn from_tiers(tiers: &TierSim) -> Option<Self> {
        if tiers.heap.is_empty() && tiers.tier2_since.is_empty() && tiers.next_seq == 0 {
            return None;
        }
        let mut heap: Vec<crate::tiers::SimEvent> = tiers.heap.iter().map(|r| r.0).collect();
        heap.sort_unstable();
        let mut tier2_since: Vec<(AgentId, u64)> =
            tiers.tier2_since.iter().map(|(&k, &v)| (k, v)).collect();
        tier2_since.sort_unstable_by_key(|(k, _)| *k);
        Some(Self {
            heap,
            tier2_since,
            next_seq: tiers.next_seq,
        })
    }

    pub(crate) fn into_tiers(self) -> TierSim {
        let mut tiers = TierSim::new();
        tiers.heap = self.heap.into_iter().map(std::cmp::Reverse).collect();
        tiers.tier2_since = self.tier2_since.into_iter().collect();
        tiers.next_seq = self.next_seq;
        tiers
    }
}

// Older snapshots recorded a boolean when departments were first added.
// Their missing revision triggers a refresh of the existing fittings.
// Revision 3 refreshed the original town departments.
// Revision 4 stopped treating every powered pantry as refrigerated.
// Revision 5 also fits existing kitchen reservations to a working side.
// Revision 6 binds dining places to real chairs, tables and their approaches.
// Revision 7 separates plumbed furniture from the standing square.
// Revision 8 binds each domestic bed to the space where it opens.
// Revision 9 retires retail aliases in homes and fits alternate daybed bays.
// Revision 10 preserves the storage face above a sideways bed.
// Revision 11 fits a private bedside beside a through route when possible.
// Revision 12 allocates alternate contacts together on both types of floor.
// A layout can retain its structure while the working squares change.
// Revision 13 mounts public plumbing on the fitted grid floor.
const GRID_SERVICE_REVISION: u8 = 13;
const TOWN_SERVICE_REVISION: u8 = 12;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LivingWorldBinarySnapshot {
    npc_custody: NpcCustodySnapshot,
    // Independent of TownLayout. Service changes do not move residents
    // or force decoding distant blocks whose geometry is unchanged.
    department_revision: u8,
    aff_next_id: u64,
    affordances: Vec<AdvertisedAffordance>,
    bb_next_id: u64,
    blackboard_tickets: Vec<JobTicket>,
    brains: Vec<(AgentId, AiBrainState)>,
    utilities: UtilityDistrictState,
    routine_agents: Vec<(AgentId, AgentRoutineState)>,
    sound_events: Vec<SoundEvent>,
    sound_total_emitted: u64,
    sound_dropped_overflow: u64,
    memories: Vec<(AgentId, MemoryRing<DEFAULT_MEMORY_CAP>)>,
    households: Vec<Household>,
    agent_to_household: Vec<(AgentId, usize)>,
    home_to_household: Vec<(StoreyPosition, usize)>,
    workplace_rosters: Vec<(Point, Vec<AgentId>)>,
    social_relations: Vec<(u64, RichRelationMap)>,
    reputation_global: i16,
    reputation_district: Vec<(Point, i16)>,
    reputation_npc: Vec<(u64, i16)>,
    accounts_balances: Vec<(AccountId, i64)>,
    total_cents_issued: i64,
    total_transfers: u64,
    bank_deposits: Vec<((Point, AccountId), i64)>,
    prices: Vec<((Point, ItemKind), u16)>,
    spoilage_batches: Vec<PerishableBatch>,
    spoilage_site_stocks: Vec<(Point, Vec<(ItemKind, u16)>)>,
    spoilage_initial: Vec<(ItemKind, u64)>,
    spoilage_produced: Vec<(ItemKind, u64)>,
    spoilage_consumed: Vec<(ItemKind, u64)>,
    spoilage_spoiled: Vec<(ItemKind, u64)>,
    waste_bins: Vec<(StoreyPosition, LitterBinState)>,
    waste_collected: u64,
    factories: Vec<(Point, OffsiteFactoryState)>,
    admissions: Vec<(AgentId, ClinicAdmission)>,
    total_discharged: u64,
    grocery_sites: Vec<Point>,
    blocked_grocery_trucks: Vec<Point>,
    last_economy_tick: u64,
    utility_districts: Vec<(Point, DistrictUtilityOverride)>,
    utility_global_reason: Option<UtilityOutageReason>,
    zone_overrides: Vec<(StoreyPosition, OwnershipZone)>,
    offense_counts: Vec<(AgentId, u16)>,
    crime_reports: Vec<CrimeReport>,
    unseen_thefts: Vec<UnseenTheft>,
    blockage_ticks: Vec<((AgentId, AgentId), u16)>,
    animals: Vec<AnimalAgent>,
    fauna_next_id: u32,
    pasture_yields: Vec<(Point, PastureYieldTotals)>,
    #[serde(default)]
    assemblage_events: Vec<crate::ontology::ActorObjectAssemblage>,
    #[serde(default)]
    icatus_minutes: Vec<((AgentId, crate::ontology::IcatusDivision), u64)>,
    #[serde(default)]
    isic_value_cents: Vec<(crate::ontology::IsicSection, i64)>,
    #[serde(default)]
    gameplay_loop: crate::gameplay_loop::GameplayLoopState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    household_demographics: Vec<(u64, crate::urban_demographics::DemographicProfile)>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    household_last_aged_year: u32,
    #[serde(default, skip_serializing_if = "CommunitySnapshot::is_empty")]
    community: CommunitySnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sku_custody: Option<crate::sku_custody_v52::SkuCustodySnapshot>,
    #[serde(
        default,
        skip_serializing_if = "crate::dining_v53::DiningServiceLedger::is_empty"
    )]
    dining_ledger: crate::dining_v53::DiningServiceLedger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    county_shards: Option<crate::county_shards::CountyShardsSnapshot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent_drives: Vec<(AgentId, CharacterDrivesPacked)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent_current_atomic: Vec<(AgentId, u8)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent_current_desire: Vec<(AgentId, u8)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent_trajectories: Vec<(AgentId, TrajectoryRing24h)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent_apparel: Vec<(u64, crate::agents::ApparelWearState)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    player_apparel: Option<crate::agents::ApparelWearState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    slot_apparel: Vec<(AgentId, crate::agents::ApparelWearState)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    toiletry_stocks: Vec<(Point, crate::economy::ToiletryStock)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    routine_facility_roles: Vec<(Point, crate::economy::FacilityRole)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    businesses: Option<Box<crate::save::BusinessSnapshot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    venues: Option<Box<crate::routines::VenueDirectory>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    service_ticks: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_protagonist_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    actor_fixture_pockets: Vec<(AgentId, Vec<crate::stock::ItemStack>)>,
}

impl LivingWorldBinarySnapshot {
    pub(crate) fn from_sandbox(
        s: &crate::Sandbox,
        parallel: bool,
    ) -> Result<Option<Self>, SaveError> {
        let mut agent_drives: Vec<(AgentId, CharacterDrivesPacked)> = Vec::new();
        let mut agent_current_atomic: Vec<(AgentId, u8)> = Vec::new();
        let mut agent_current_desire: Vec<(AgentId, u8)> = Vec::new();
        let mut agent_trajectories: Vec<(AgentId, TrajectoryRing24h)> = Vec::new();
        // The compact parallel arrays are restored before binary blocks
        // are promoted. A deferred slot still owns its drives and history.
        // Despawn clears these fields, so only non-default records survive.
        let mut player_apparel = None;
        let mut slot_apparel = Vec::new();
        for idx in 0..s.agents.slot_len() {
            let id = AgentId(idx as u32);
            // Stable residents keep their own identity-keyed wardrobe.
            // An unnamed actor (including slot zero) has only a slot key.
            if s.agents.warm[idx].stable_id == 0
                && let Some(&wear) = s.agents.apparel_wear.get(&id)
                && wear != crate::agents::ApparelWearState::default()
            {
                if idx == 0 {
                    player_apparel = Some(wear);
                } else {
                    slot_apparel.push((id, wear));
                }
            }
            let d = s.agents.drives_of(id);
            if !is_default_drives(&d) {
                agent_drives.push((id, d));
            }
            let a = s.agents.current_atomic_of(id);
            if a != 0 {
                agent_current_atomic.push((id, a));
            }
            let des = s.agents.current_desire_of(id).as_u8();
            if des != 0 {
                agent_current_desire.push((id, des));
            }
            if let Some(traj) = s.agents.trajectories.get(idx)
                && !traj.is_empty()
            {
                agent_trajectories.push((id, traj.clone()));
            }
        }
        let agent_apparel = s.agents.saved_apparel();
        let active_protagonist_id = {
            let active = s.active_protagonist_id();
            (active != AgentId(0)).then_some(active)
        };
        let actor_fixture_pockets = s.saved_actor_fixture_pockets();
        let toiletry_stocks: Vec<(Point, crate::economy::ToiletryStock)> = s
            .economy
            .toiletry_stocks
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        let mut routine_facility_roles: Vec<(Point, crate::economy::FacilityRole)> = s
            .routines
            .facility_roles
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        routine_facility_roles.sort_unstable_by_key(|(p, _)| (p.x, p.y));
        // An employer may have no public services or trading account.
        // When roles exist, encode empty registries explicitly. An absent
        // registry requests inference from roles in pre-directory saves.
        let has_employers = !routine_facility_roles.is_empty();
        let businesses = crate::save::BusinessSnapshot::capture(&s.economy)
            .or_else(|| has_employers.then(Default::default));
        let venues = (has_employers || s.routines.venues != Default::default())
            .then(|| Box::new(s.routines.venues.clone()));
        let ticks = (
            s.economy.labor_market.last_pulse_tick,
            s.routines.last_utility_fault_tick,
        );
        let service_ticks = (ticks != (0, 0)).then_some(ticks);
        let is_empty = venues.is_none()
            && service_ticks.is_none()
            && businesses.is_none()
            && s.npc_custody.hospital_lifts.is_empty()
            && s.npc_custody.subway_lifts.is_empty()
            && s.npc_custody.escalators.is_empty()
            && s.npc_custody.trains.is_empty()
            && s.npc_custody.surface_rails.is_empty()
            && s.npc_custody.ferries.is_empty()
            && s.npc_custody.buses.is_empty()
            && s.npc_custody.airport_links.is_empty()
            && s.npc_custody.airport_coaches.is_empty()
            && s.npc_custody.airport_trips.is_empty()
            && s.npc_custody.stretchers.is_empty()
            && s.npc_custody.laundry_carried.is_empty()
            && s.npc_custody.postal_carried.is_empty()
            && s.npc_custody.boarded_vehicles.is_empty()
            && s.npc_custody.inventories.is_empty()
            && s.npc_custody.player_vehicle.is_none()
            && s.ai_state.affordances.is_empty()
            && s.ai_state.blackboard.open_count() == 0
            && s.ai_state.blackboard.snapshot_parts().1.is_empty()
            && s.ai_state.brains.is_empty()
            && s.routines.utilities == UtilityDistrictState::default()
            && s.routines.agents.is_empty()
            && s.perception.sound_queue.events().is_empty()
            && s.perception.sound_queue.total_emitted == 0
            && s.perception.sound_queue.dropped_overflow == 0
            && s.perception.memories.rings.is_empty()
            && s.households.households.is_empty()
            && s.households.agent_to_household.is_empty()
            && s.households.home_to_household.is_empty()
            && s.households.workplace_rosters.is_empty()
            && s.households.demographics.is_empty()
            && s.households.last_aged_year == 0
            && s.social.relations.is_empty()
            && s.social.player_reputation.global_score == 0
            && s.social.player_reputation.per_district.is_empty()
            && s.social.player_reputation.per_npc.is_empty()
            && s.community.groups.is_empty()
            && s.community.known_rumours.is_empty()
            && s.community.seasons_elapsed == 0
            && s.community.last_life_course_day == 0
            && s.economy.accounts.balances.is_empty()
            && s.economy.accounts.total_cents_issued == 0
            && s.economy.accounts.total_transfers == 0
            && s.economy.accounts.bank_deposits.is_empty()
            && s.economy.prices.multipliers_bps.is_empty()
            && s.economy.spoilage.batches.is_empty()
            && s.economy.spoilage.site_stocks.is_empty()
            && s.economy.spoilage.initial_seeded.is_empty()
            && s.economy.spoilage.produced_items.is_empty()
            && s.economy.spoilage.consumed_items.is_empty()
            && s.economy.spoilage.spoiled_items.is_empty()
            && s.economy.waste.bins.is_empty()
            && s.economy.waste.total_collected == 0
            && s.economy.production.factories.is_empty()
            && s.economy.production.admissions.is_empty()
            && s.economy.production.total_discharged == 0
            && s.economy.grocery_sites.is_empty()
            && s.economy.blocked_grocery_trucks.is_empty()
            && s.economy.last_economy_tick == 0
            && s.utilities_sim.districts.is_empty()
            && s.utilities_sim.global_reason.is_none()
            && s.ownership.zone_overrides.is_empty()
            && s.ownership.offense_counts.is_empty()
            && s.ownership.crime_reports.is_empty()
            && s.ownership.unseen_thefts.is_empty()
            && s.ownership.blockage_ticks.is_empty()
            && s.fauna.animals.is_empty()
            && s.fauna.next_id() == 0
            && s.pasture_yields.is_empty()
            && s.ontology.is_empty()
            && s.gameplay_loop.is_empty()
            && s.sku_custody
                .as_ref()
                .is_none_or(crate::sku_custody_v52::FourTierSkuCustodyLedger::is_empty)
            && s.dining_ledger.is_empty()
            && s.county_shards.is_none()
            && agent_drives.is_empty()
            && agent_current_atomic.is_empty()
            && agent_current_desire.is_empty()
            && agent_trajectories.is_empty()
            && agent_apparel.is_empty()
            && player_apparel.is_none()
            && slot_apparel.is_empty()
            && toiletry_stocks.is_empty()
            && routine_facility_roles.is_empty()
            && active_protagonist_id.is_none()
            && actor_fixture_pockets.is_empty();
        if is_empty {
            return Ok(None);
        }
        let (aff_next_id, mut affordances) = s.ai_state.affordances.snapshot_parts();
        affordances.sort_unstable_by_key(|a| a.id);
        let (bb_next_id, mut blackboard_tickets) = s.ai_state.blackboard.snapshot_parts();
        blackboard_tickets.sort_unstable_by_key(|t| t.id);

        let mut inventories: Vec<(AgentId, AgentInventoryProfile)> = s
            .npc_custody
            .inventories
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        inventories.sort_unstable_by_key(|(k, _)| *k);

        let mut brains: Vec<(AgentId, AiBrainState)> = s
            .ai_state
            .brains
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        brains.sort_unstable_by_key(|(k, _)| *k);

        let mut routine_agents: Vec<(AgentId, AgentRoutineState)> = s
            .routines
            .agents
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        routine_agents.sort_unstable_by_key(|(k, _)| *k);

        let mut memories: Vec<(AgentId, MemoryRing<DEFAULT_MEMORY_CAP>)> = s
            .perception
            .memories
            .rings
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        memories.sort_unstable_by_key(|(k, _)| *k);

        let mut agent_to_household: Vec<(AgentId, usize)> = s
            .households
            .agent_to_household
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        agent_to_household.sort_unstable_by_key(|(k, _)| *k);

        let mut home_to_household: Vec<(StoreyPosition, usize)> = s
            .households
            .home_to_household
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        home_to_household.sort_unstable_by_key(|(k, _)| *k);

        let mut workplace_rosters: Vec<(Point, Vec<AgentId>)> = s
            .households
            .workplace_rosters
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        workplace_rosters.sort_unstable_by_key(|(k, _)| *k);

        let mut household_demographics: Vec<(u64, crate::urban_demographics::DemographicProfile)> =
            s.households
                .demographics
                .iter()
                .map(|(&k, v)| (k, v.clone()))
                .collect();
        household_demographics.sort_unstable_by_key(|(k, _)| *k);

        let mut social_relations: Vec<(u64, RichRelationMap)> = s
            .social
            .relations
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        social_relations.sort_unstable_by_key(|(k, _)| *k);

        let mut reputation_district: Vec<(Point, i16)> = s
            .social
            .player_reputation
            .per_district
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        reputation_district.sort_unstable_by_key(|(k, _)| *k);

        let mut reputation_npc: Vec<(u64, i16)> = s
            .social
            .player_reputation
            .per_npc
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        reputation_npc.sort_unstable_by_key(|(k, _)| *k);

        let mut known_rumours: Vec<(u64, Vec<crate::community::GossipRumour>)> = s
            .community
            .known_rumours
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        known_rumours.sort_unstable_by_key(|(k, _)| *k);

        let mut prices: Vec<((Point, ItemKind), u16)> = s
            .economy
            .prices
            .multipliers_bps
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        prices.sort_unstable_by_key(|(k, _)| *k);

        let mut factories: Vec<(Point, OffsiteFactoryState)> = s
            .economy
            .production
            .factories
            .iter()
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        factories.sort_unstable_by_key(|(k, _)| *k);

        let mut admissions: Vec<(AgentId, ClinicAdmission)> = s
            .economy
            .production
            .admissions
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        admissions.sort_unstable_by_key(|(k, _)| *k);

        let mut utility_districts: Vec<(Point, DistrictUtilityOverride)> = s
            .utilities_sim
            .districts
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        utility_districts.sort_unstable_by_key(|(k, _)| *k);

        let mut zone_overrides: Vec<(StoreyPosition, OwnershipZone)> = s
            .ownership
            .zone_overrides
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        zone_overrides.sort_unstable_by_key(|(k, _)| *k);

        let mut offense_counts: Vec<(AgentId, u16)> = s
            .ownership
            .offense_counts
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        offense_counts.sort_unstable_by_key(|(k, _)| *k);

        let mut blockage_ticks: Vec<((AgentId, AgentId), u16)> = s
            .ownership
            .blockage_ticks
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        blockage_ticks.sort_unstable_by_key(|(k, _)| *k);

        let sku_custody = s
            .sku_custody
            .as_ref()
            .filter(|l| !l.is_empty())
            .map(crate::sku_custody_v52::FourTierSkuCustodyLedger::to_snapshot);
        let county_shards = match s.county_shards.as_ref() {
            Some(store) => Some(crate::county_shards::CountyShardsSnapshot::from_store(
                store, parallel,
            )?),
            None => None,
        };

        Ok(Some(Self {
            npc_custody: NpcCustodySnapshot {
                hospital_lifts: s
                    .npc_custody
                    .hospital_lifts
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                subway_lifts: s
                    .npc_custody
                    .subway_lifts
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                escalators: s
                    .npc_custody
                    .escalators
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                trains: s.npc_custody.trains.iter().map(|(&k, &v)| (k, v)).collect(),
                surface_rails: s
                    .npc_custody
                    .surface_rails
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                ferries: s
                    .npc_custody
                    .ferries
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                buses: s.npc_custody.buses.iter().map(|(&k, &v)| (k, v)).collect(),
                airport_links: s
                    .npc_custody
                    .airport_links
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                airport_coaches: s
                    .npc_custody
                    .airport_coaches
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                airport_trips: s
                    .npc_custody
                    .airport_trips
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                stretchers: s
                    .npc_custody
                    .stretchers
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                laundry_carried: s
                    .npc_custody
                    .laundry_carried
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                postal_carried: s
                    .npc_custody
                    .postal_carried
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                boarded_vehicles: s
                    .npc_custody
                    .boarded_vehicles
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect(),
                inventories,
                player_vehicle: s.npc_custody.player_vehicle,
            },
            department_revision: TOWN_SERVICE_REVISION.max(GRID_SERVICE_REVISION),
            aff_next_id,
            affordances,
            bb_next_id,
            blackboard_tickets,
            brains,
            utilities: s.routines.utilities,
            routine_agents,
            sound_events: s.perception.sound_queue.events().to_vec(),
            sound_total_emitted: s.perception.sound_queue.total_emitted,
            sound_dropped_overflow: s.perception.sound_queue.dropped_overflow,
            memories,
            households: s.households.households.clone(),
            agent_to_household,
            home_to_household,
            workplace_rosters,
            social_relations,
            reputation_global: s.social.player_reputation.global_score,
            reputation_district,
            reputation_npc,
            accounts_balances: s
                .economy
                .accounts
                .balances
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            total_cents_issued: s.economy.accounts.total_cents_issued,
            total_transfers: s.economy.accounts.total_transfers,
            bank_deposits: s
                .economy
                .accounts
                .bank_deposits
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            prices,
            spoilage_batches: s.economy.spoilage.batches.clone(),
            spoilage_site_stocks: s
                .economy
                .spoilage
                .site_stocks
                .iter()
                .map(|(&site, m)| (site, m.iter().map(|(&it, &q)| (it, q)).collect()))
                .collect(),
            spoilage_initial: s
                .economy
                .spoilage
                .initial_seeded
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            spoilage_produced: s
                .economy
                .spoilage
                .produced_items
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            spoilage_consumed: s
                .economy
                .spoilage
                .consumed_items
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            spoilage_spoiled: s
                .economy
                .spoilage
                .spoiled_items
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            waste_bins: s.economy.waste.bins.iter().map(|(&k, &v)| (k, v)).collect(),
            waste_collected: s.economy.waste.total_collected,
            factories,
            admissions,
            total_discharged: s.economy.production.total_discharged,
            grocery_sites: s.economy.grocery_sites.clone(),
            blocked_grocery_trucks: s.economy.blocked_grocery_trucks.clone(),
            last_economy_tick: s.economy.last_economy_tick,
            utility_districts,
            utility_global_reason: s.utilities_sim.global_reason,
            zone_overrides,
            offense_counts,
            crime_reports: s.ownership.crime_reports.clone(),
            unseen_thefts: s.ownership.unseen_thefts.clone(),
            blockage_ticks,
            animals: s.fauna.animals.clone(),
            fauna_next_id: s.fauna.next_id(),
            pasture_yields: s.pasture_yields.iter().map(|(&k, &v)| (k, v)).collect(),
            assemblage_events: s.ontology.assemblage_events.iter().cloned().collect(),
            icatus_minutes: s
                .ontology
                .icatus_minutes
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            isic_value_cents: s
                .ontology
                .isic_value_cents
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect(),
            gameplay_loop: s.gameplay_loop.clone(),
            household_demographics,
            household_last_aged_year: s.households.last_aged_year,
            community: CommunitySnapshot {
                groups: s.community.groups.clone(),
                known_rumours,
                seasons_elapsed: s.community.seasons_elapsed,
                last_life_course_day: s.community.last_life_course_day,
            },
            sku_custody,
            dining_ledger: s.dining_ledger.clone(),
            county_shards,
            agent_drives,
            agent_current_atomic,
            agent_current_desire,
            agent_trajectories,
            agent_apparel,
            player_apparel,
            slot_apparel,
            toiletry_stocks,
            routine_facility_roles,
            businesses,
            venues,
            service_ticks,
            active_protagonist_id,
            actor_fixture_pockets,
        }))
    }

    pub(crate) fn apply_to_sandbox(
        self,
        s: &mut crate::Sandbox,
        layout: TownLayout,
    ) -> Result<(), SaveError> {
        let decoded_county_shards = match self.county_shards {
            Some(cs) => {
                let store = cs.into_store()?;
                if store.seed() != s.seed() || store.generator_version() != s.generation_version() {
                    return Err(SaveError::Binary(
                        "county shards snapshot disagrees with sandbox seed or generator version"
                            .into(),
                    ));
                }
                Some(store)
            }
            None => None,
        };
        let decoded_sku_custody = match self.sku_custody {
            Some(snap) => {
                let ledger = crate::sku_custody_v52::FourTierSkuCustodyLedger::from_snapshot(snap);
                if !ledger.conservation_holds_exact() {
                    return Err(SaveError::InvalidStock);
                }
                Some(ledger)
            }
            None => None,
        };
        if !self.dining_ledger.item_conservation_holds()
            || !self.dining_ledger.cent_conservation_holds()
        {
            return Err(SaveError::InvalidStock);
        }

        s.npc_custody = NpcSubsystemCustody {
            hospital_lifts: self.npc_custody.hospital_lifts.into_iter().collect(),
            subway_lifts: self.npc_custody.subway_lifts.into_iter().collect(),
            escalators: self.npc_custody.escalators.into_iter().collect(),
            trains: self.npc_custody.trains.into_iter().collect(),
            surface_rails: self.npc_custody.surface_rails.into_iter().collect(),
            ferries: self.npc_custody.ferries.into_iter().collect(),
            buses: self.npc_custody.buses.into_iter().collect(),
            airport_links: self.npc_custody.airport_links.into_iter().collect(),
            airport_coaches: self.npc_custody.airport_coaches.into_iter().collect(),
            airport_trips: self.npc_custody.airport_trips.into_iter().collect(),
            stretchers: self.npc_custody.stretchers.into_iter().collect(),
            laundry_carried: self.npc_custody.laundry_carried.into_iter().collect(),
            postal_carried: self.npc_custody.postal_carried.into_iter().collect(),
            boarded_vehicles: self.npc_custody.boarded_vehicles.into_iter().collect(),
            inventories: self.npc_custody.inventories.into_iter().collect(),
            player_vehicle: self.npc_custody.player_vehicle,
        };
        s.ai_state
            .affordances
            .restore_parts(self.aff_next_id, self.affordances);
        s.ai_state
            .blackboard
            .restore_parts(self.bb_next_id, self.blackboard_tickets);
        s.ai_state.brains = self.brains.into_iter().collect();
        s.routines.utilities = self.utilities;
        s.routines.agents = self.routine_agents.into_iter().collect();
        s.perception.sound_queue.restore(
            self.sound_events,
            self.sound_total_emitted,
            self.sound_dropped_overflow,
        );
        s.perception.memories.rings = self.memories.into_iter().collect();
        s.households.households = self.households;
        s.households.agent_to_household = self.agent_to_household.into_iter().collect();
        s.households.home_to_household = self.home_to_household.into_iter().collect();
        s.households.workplace_rosters = self.workplace_rosters.into_iter().collect();
        s.households.demographics = self.household_demographics.into_iter().collect();
        s.households.last_aged_year = self.household_last_aged_year;
        s.social.relations = self.social_relations.into_iter().collect();
        s.social.player_reputation.global_score = self.reputation_global;
        s.social.player_reputation.per_district = self.reputation_district.into_iter().collect();
        s.social.player_reputation.per_npc = self.reputation_npc.into_iter().collect();
        s.community.groups = self.community.groups;
        s.community.known_rumours = self.community.known_rumours.into_iter().collect();
        s.community.seasons_elapsed = self.community.seasons_elapsed;
        s.community.last_life_course_day = self.community.last_life_course_day;
        s.economy.accounts.balances = self.accounts_balances.into_iter().collect();
        s.economy.accounts.total_cents_issued = self.total_cents_issued;
        s.economy.accounts.total_transfers = self.total_transfers;
        s.economy.accounts.bank_deposits = self.bank_deposits.into_iter().collect();
        s.economy.prices.multipliers_bps = self.prices.into_iter().collect();
        s.economy.spoilage.batches = self.spoilage_batches;
        s.economy.spoilage.site_stocks = self
            .spoilage_site_stocks
            .into_iter()
            .map(|(site, vec)| (site, vec.into_iter().collect()))
            .collect();
        s.economy.spoilage.initial_seeded = self.spoilage_initial.into_iter().collect();
        s.economy.spoilage.produced_items = self.spoilage_produced.into_iter().collect();
        s.economy.spoilage.consumed_items = self.spoilage_consumed.into_iter().collect();
        s.economy.spoilage.spoiled_items = self.spoilage_spoiled.into_iter().collect();
        s.economy.waste.bins = self.waste_bins.into_iter().collect();
        s.economy.waste.total_collected = self.waste_collected;
        s.economy.production.factories = self.factories.into_iter().collect();
        s.economy.production.admissions = self.admissions.into_iter().collect();
        s.economy.production.total_discharged = self.total_discharged;
        s.economy.grocery_sites = self.grocery_sites;
        s.economy.blocked_grocery_trucks = self.blocked_grocery_trucks;
        s.economy.last_economy_tick = self.last_economy_tick;
        s.utilities_sim.districts = self.utility_districts.into_iter().collect();
        s.utilities_sim.global_reason = self.utility_global_reason;
        s.ownership.zone_overrides = self.zone_overrides.into_iter().collect();
        s.ownership.offense_counts = self.offense_counts.into_iter().collect();
        s.ownership.crime_reports = self.crime_reports;
        s.ownership.unseen_thefts = self.unseen_thefts;
        s.ownership.blockage_ticks = self.blockage_ticks.into_iter().collect();
        s.fauna.restore(self.animals, self.fauna_next_id);
        s.pasture_yields = self.pasture_yields.into_iter().collect();
        s.ontology.assemblage_events = self.assemblage_events.into_iter().collect();
        while s.ontology.assemblage_events.len() > crate::ontology::MAX_ASSEMBLAGE_LOG {
            s.ontology.assemblage_events.pop_front();
        }
        s.ontology.icatus_minutes = self.icatus_minutes.into_iter().collect();
        s.ontology.isic_value_cents = self.isic_value_cents.into_iter().collect();
        s.gameplay_loop = self.gameplay_loop;
        s.sku_custody = decoded_sku_custody;
        s.dining_ledger = self.dining_ledger;
        s.county_shards = decoded_county_shards;
        for (id, drives) in self.agent_drives {
            s.agents.restore_slot_drives(id, drives);
        }
        for (id, atomic) in self.agent_current_atomic {
            s.agents.restore_slot_atomic(id, atomic);
        }
        for (id, desire) in self.agent_current_desire {
            s.agents.restore_slot_desire(id, desire);
        }
        for (id, ring) in self.agent_trajectories {
            s.agents.restore_slot_trajectory(id, ring);
        }
        if !self.agent_apparel.is_empty() {
            s.agents.restore_stable_apparel(self.agent_apparel);
        }
        // JSON has live actors here. Binary has reserved slots whose chunks
        // may stay cold across several saves. Restore the original owner in
        // both cases. The parallel drive flags already came from the save.
        let mut previous = None;
        for (slot, wear) in self
            .player_apparel
            .map(|w| (AgentId(0), w))
            .into_iter()
            .chain(self.slot_apparel)
        {
            if s.agents
                .warm
                .get(slot.0 as usize)
                .is_none_or(|warm| warm.stable_id != 0)
                || previous.is_some_and(|p| slot.0 <= p)
            {
                return Err(SaveError::InvalidLife("invalid apparel slot".into()));
            }
            s.agents.apparel_wear.insert(slot, wear);
            previous = Some(slot.0);
        }
        if !self.toiletry_stocks.is_empty() {
            s.economy.toiletry_stocks = self.toiletry_stocks.into_iter().collect();
        }
        if !self.routine_facility_roles.is_empty() {
            s.routines.facility_roles = self.routine_facility_roles.into_iter().collect();
        }
        crate::save::BusinessSnapshot::restore(self.businesses, s)?;
        if let Some(directory) = self.venues {
            if !directory.valid() {
                return Err(SaveError::InvalidLife(
                    "invalid or repeated service address".into(),
                ));
            }
            s.routines.venues = *directory;
        } else {
            // Before the ordered directory was stored we only kept each
            // address and role. Rebuild lookups without opening stock.
            let mut roles: Vec<_> = s
                .routines
                .facility_roles
                .iter()
                .map(|(&site, &role)| (site, role))
                .collect();
            roles.sort_unstable_by_key(|&(site, _)| site);
            for (site, role) in roles {
                s.routines.venues.publish(site, role);
                if role.is_retail_or_service()
                    && s.economy.toiletry_stocks.contains_key(&site)
                    && s.is_indoor_or_building_tile(site)
                    && s.is_non_grid_door_street_connected(site)
                {
                    s.routines.venues.public_restrooms.push(site);
                }
            }
        }
        if let Some((labor, utility)) = self.service_ticks {
            s.economy.labor_market.last_pulse_tick =
                s.economy.labor_market.last_pulse_tick.max(labor);
            s.routines.last_utility_fault_tick = utility;
        }
        if let Some(active_id) = self.active_protagonist_id {
            s.set_active_protagonist_id_for_restore(active_id);
        }
        if !self.actor_fixture_pockets.is_empty() {
            s.restore_actor_fixture_pockets(self.actor_fixture_pockets);
        }
        if layout.needs_refit(s)
            || (self.department_revision < TOWN_SERVICE_REVISION && !s.town_layout().is_unfitted())
        {
            s.refit_town_bindings(layout);
        }
        s.routines
            .unit_index
            .reserve(s.households.households.iter().map(|h| h.building));
        s.households.pantry_to_household = s
            .households
            .households
            .iter()
            .enumerate()
            .map(|(i, h)| (h.home.point, i))
            .collect();
        if self.department_revision < GRID_SERVICE_REVISION {
            s.refit_grid_services();
            s.refit_public_directory();
            s.reconcile_home_storage();
        }
        s.restore_spans();
        Ok(())
    }
}

/// Borrowing global snapshot body (contains only non-chunked metadata; chunked edits
/// and SoA agents live in dirty `16x16` blocks).
#[derive(Serialize)]
struct GlobalSnapshotBody<'a> {
    schema_version: u32,
    generator_version: u32,
    #[serde(skip_serializing_if = "crate::save::TownLayout::is_unfitted")]
    town_layout: crate::save::TownLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    world_features: Option<crate::save::SavedWorldFeatures>,
    seed: u64,
    player: Point,
    #[serde(skip_serializing_if = "is_ground_floor")]
    player_level: i8,
    #[serde(skip_serializing_if = "Option::is_none")]
    bed_rest: Option<crate::BedRest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    home_activity: Option<crate::home_activity::HomeActivityUse>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stretcher_edits: Vec<crate::stretcher::StretcherEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hospital_lifts: Vec<crate::hospital_lift::LiftEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    subway_lifts: Vec<crate::subway_lift::SubwayLiftEdit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    escalator_ride: Option<crate::hotel_escalator::EscalatorRide>,
    #[serde(skip_serializing_if = "crate::transit::TransitSnapshot::is_empty")]
    transit: crate::transit::TransitSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    train_ride: Option<crate::rail::TrainRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_rail_ride: Option<crate::surface_rail::SurfaceRailRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ferry_ride: Option<crate::ferry::FerryRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    airport_trip: Option<crate::AirportTrip>,
    #[serde(skip_serializing_if = "crate::airport_link::AirportLinkSnapshot::is_empty")]
    airport_link: crate::airport_link::AirportLinkSnapshot,
    #[serde(skip_serializing_if = "crate::airport_coach_service::AirportCoachSnapshot::is_empty")]
    airport_coach: crate::airport_coach_service::AirportCoachSnapshot,
    #[serde(skip_serializing_if = "crate::postal::PostalSnapshot::is_empty")]
    postal: crate::postal::PostalSnapshot,
    #[serde(skip_serializing_if = "crate::laundry::LaundrySnapshot::is_empty")]
    laundry: crate::laundry::LaundrySnapshot,
    #[serde(skip_serializing_if = "crate::library_print::LibraryPrintSnapshot::is_empty")]
    library_print: crate::library_print::LibraryPrintSnapshot,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    desk_documents: Vec<(StoreyPosition, crate::home_activity::DeskDocument)>,
    opened_doors: Vec<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    opened_storey_doors: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    changed_door_locks: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hotel_stays: Vec<crate::hotel_reception::SavedStay>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    closed_curtains: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    televisions: Vec<crate::television::TelevisionEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    radios: Vec<crate::radio::RadioEdit>,
    #[serde(skip_serializing_if = "crate::clock::ClockSnapshot::is_default")]
    clock: crate::clock::ClockSnapshot,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    plant_moves: Vec<crate::houseplants::PlantEdit>,
    emptied_caches: Vec<Point>,
    relay_active: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    seen_hall_rooms: Vec<crate::hall_discovery::SeenHallRooms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stock: Option<StockSnapshot>,
    #[serde(skip_serializing_if = "crate::inhabitants::LifeState::is_empty")]
    life: &'a crate::inhabitants::LifeState,
    #[serde(skip_serializing_if = "crate::world_time::TickPhase::is_zero")]
    tick_phase: crate::world_time::TickPhase,
    #[serde(skip_serializing_if = "crate::weather::WeatherSnapshot::is_default")]
    weather: crate::weather::WeatherSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pinned_legacy_building: Option<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    resident_dna: Vec<(u64, crate::resident_dna::ResidentDNA)>,
}

fn is_ground_floor(level: &i8) -> bool {
    *level == 0
}

#[inline]
pub fn block_coord(p: Point) -> (i32, i32) {
    (
        p.x.div_euclid(SAVE_BLOCK_SIZE),
        p.y.div_euclid(SAVE_BLOCK_SIZE),
    )
}

#[inline]
fn write_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}

#[inline]
fn write_i8(out: &mut Vec<u8>, v: i8) {
    out.push(v as u8);
}

#[inline]
fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_i16(out: &mut Vec<u8>, v: i16) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline]
fn write_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SaveError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| SaveError::Binary("binary offset overflow".into()))?;
        if end > self.bytes.len() {
            return Err(SaveError::Binary("unexpected EOF in binary save".into()));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, SaveError> {
        Ok(self.take(1)?[0])
    }

    fn read_i8(&mut self) -> Result<i8, SaveError> {
        Ok(self.take(1)?[0] as i8)
    }

    fn read_u16(&mut self) -> Result<u16, SaveError> {
        let b: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid u16".into()))?;
        Ok(u16::from_le_bytes(b))
    }

    fn read_i16(&mut self) -> Result<i16, SaveError> {
        let b: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid i16".into()))?;
        Ok(i16::from_le_bytes(b))
    }

    fn read_u32(&mut self) -> Result<u32, SaveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid u32".into()))?;
        Ok(u32::from_le_bytes(b))
    }

    fn read_i32(&mut self) -> Result<i32, SaveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid i32".into()))?;
        Ok(i32::from_le_bytes(b))
    }

    fn read_u64(&mut self) -> Result<u64, SaveError> {
        let b: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid u64".into()))?;
        Ok(u64::from_le_bytes(b))
    }

    fn read_hash(&mut self) -> Result<[u8; 32], SaveError> {
        self.take(32)?
            .try_into()
            .map_err(|_| SaveError::Binary("invalid hash".into()))
    }
}

fn compress_deflate_into(
    comp_opt: &mut Option<Compress>,
    raw: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), SaveError> {
    out.clear();
    // Small sparse chunk blocks (< 512 B) pay more CPU zeroing miniz_oxide's 64 KiB LZ77
    // dictionary than the ~90 B saved. Emit a standard RFC-1951 stored deflate block directly.
    if raw.len() < 512 {
        let len = raw.len() as u16;
        out.push(0x01); // BFINAL=1, BTYPE=00 (stored)
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(raw);
        return Ok(());
    }
    let comp = comp_opt.get_or_insert_with(|| Compress::new(Compression::fast(), false));
    comp.reset();
    out.reserve(raw.len() + 64);
    loop {
        let consumed = comp.total_in() as usize;
        if out.len() == out.capacity() {
            out.reserve(raw.len().saturating_sub(consumed).max(64) + 64);
        }
        let status = comp
            .compress_vec(&raw[consumed..], out, FlushCompress::Finish)
            .map_err(|e| SaveError::Binary(format!("deflate write failed: {e}")))?;
        match status {
            Status::StreamEnd => return Ok(()),
            Status::Ok | Status::BufError => {
                if consumed == raw.len() && out.len() == out.capacity() {
                    out.reserve(64);
                }
            }
        }
    }
}

fn compress_deflate(raw: &[u8]) -> Result<Vec<u8>, SaveError> {
    let mut enc = DeflateEncoder::new(Vec::with_capacity(raw.len() / 2 + 32), Compression::fast());
    enc.write_all(raw)
        .map_err(|e| SaveError::Binary(format!("deflate write failed: {e}")))?;
    enc.finish()
        .map_err(|e| SaveError::Binary(format!("deflate finish failed: {e}")))
}

fn decompress_deflate(compressed: &[u8], expected_len: usize) -> Result<Vec<u8>, SaveError> {
    if expected_len > MAX_BLOCK_UNCOMPRESSED_BYTES {
        return Err(SaveError::Binary(
            "decompressed block exceeds size limit".into(),
        ));
    }
    let dec = DeflateDecoder::new(compressed);
    let mut limited = dec.take(expected_len as u64 + 1);
    let mut out = Vec::with_capacity(expected_len.min(1024 * 1024));
    limited
        .read_to_end(&mut out)
        .map_err(|e| SaveError::Binary(format!("deflate decode failed: {e}")))?;
    if out.len() != expected_len {
        return Err(SaveError::Binary(format!(
            "decompressed length mismatch: expected {expected_len}, got {}",
            out.len()
        )));
    }
    Ok(out)
}

fn encode_chunk_block_into(
    tiles: Option<&DirtyTileBlock>,
    agent_indices: &[(i32, i32, u32)],
    agents: &AgentStore,
    raw: &mut Vec<u8>,
) {
    raw.clear();
    if let Some(t) = tiles {
        write_u32(raw, t.opened_doors.len() as u32);
        for &p in &t.opened_doors {
            write_i32(raw, p.x);
            write_i32(raw, p.y);
        }
        write_u32(raw, t.opened_storey_doors.len() as u32);
        for &pos in &t.opened_storey_doors {
            write_i32(raw, pos.point.x);
            write_i32(raw, pos.point.y);
            write_i8(raw, pos.level);
        }
        write_u32(raw, t.changed_door_locks.len() as u32);
        for &pos in &t.changed_door_locks {
            write_i32(raw, pos.point.x);
            write_i32(raw, pos.point.y);
            write_i8(raw, pos.level);
        }
        write_u32(raw, t.closed_curtains.len() as u32);
        for &pos in &t.closed_curtains {
            write_i32(raw, pos.point.x);
            write_i32(raw, pos.point.y);
            write_i8(raw, pos.level);
        }
        write_u32(raw, t.emptied_caches.len() as u32);
        for &p in &t.emptied_caches {
            write_i32(raw, p.x);
            write_i32(raw, p.y);
        }
    } else {
        for _ in 0..5 {
            write_u32(raw, 0);
        }
    }
    write_u32(raw, agent_indices.len() as u32);
    for &(_, _, idx_u32) in agent_indices {
        let idx = idx_u32 as usize;
        let k = &agents.kinematics[idx];
        let w = &agents.warm[idx];
        let id = AgentId(idx_u32);
        let n = agents.needs_of(id);
        let cond = agents.conditions_of(id);
        // 4 B exact slot id
        write_u32(raw, idx_u32);
        // 32 B kinematic
        write_i32(raw, k.pos_x);
        write_i32(raw, k.pos_y);
        write_i16(raw, k.sub_x);
        write_i16(raw, k.sub_y);
        write_i16(raw, k.vel_x);
        write_i16(raw, k.vel_y);
        write_i32(raw, k.goal_x);
        write_i32(raw, k.goal_y);
        write_i8(raw, k.level);
        write_u8(raw, k.facing);
        write_u8(raw, k.tier);
        write_u8(raw, k.activity);
        write_u8(raw, k.blocked_ticks);
        write_u8(raw, k.hold);
        write_u16(raw, k.flags);
        // 24 B warm
        write_u64(raw, w.stable_id);
        write_u8(raw, w.hunger);
        write_u8(raw, w.fatigue);
        write_u8(raw, w.temperament);
        write_u8(raw, w.age_years);
        write_u16(raw, w.carrying);
        write_u16(raw, w.flags);
        write_u32(raw, w.meals);
        write_u32(raw, w.jobs);
        // 10 B cold needs + condition flags
        write_u8(raw, n.hunger);
        write_u8(raw, n.thirst);
        write_u8(raw, n.fatigue);
        write_u8(raw, n.warmth);
        write_u8(raw, n.hygiene);
        write_u8(raw, n.health);
        write_u8(raw, n.stress);
        write_u8(raw, n.morale);
        write_u16(raw, cond.0);
        // Sparse cold: bag
        let bag = agents.bag_of(id);
        write_u16(raw, bag.len() as u16);
        for stack in bag {
            write_u16(raw, item_to_u16(stack.item));
            write_u16(raw, stack.quantity);
        }
        // Sparse cold: work order
        if let Some(order) = agents.work_order(id) {
            write_u8(raw, 1);
            write_i32(raw, order.target.point.x);
            write_i32(raw, order.target.point.y);
            write_i8(raw, order.target.level);
            write_u64(raw, order.started_tick);
            write_u64(raw, order.due_tick);
            write_u16(raw, order.work_buffer.len() as u16);
            for stack in &order.work_buffer {
                write_u16(raw, item_to_u16(stack.item));
                write_u16(raw, stack.quantity);
            }
        } else {
            write_u8(raw, 0);
        }
        // Sparse cold: relations (capped <= 32)
        if let Some(rel) = agents.relations_of(id) {
            write_u8(raw, rel.len() as u8);
            for edge in rel.edges() {
                write_u64(raw, edge.other_id);
                write_u32(raw, edge.greetings);
                write_u64(raw, edge.last_tick);
                write_u8(raw, u8::from(edge.same_household));
            }
        } else {
            write_u8(raw, 0);
        }
        // Sparse cold: episodic memories
        if let Some(mems) = agents.memories_of_raw(id) {
            write_u16(raw, mems.len() as u16);
            for m in mems {
                write_u64(raw, m.tick);
                write_i32(raw, m.place_x);
                write_i32(raw, m.place_y);
                write_u64(raw, m.subject_id);
                write_u8(raw, m.kind);
                write_u8(raw, m.salience);
            }
        } else {
            write_u16(raw, 0);
        }
        // Sparse cold: cached path
        if let Some(path) = agents.path_of(id) {
            write_u8(raw, 1);
            write_u16(raw, path.cursor);
            write_u8(raw, path.blocked_ticks);
            write_u64(raw, path.nav_epoch);
            write_i32(raw, path.goal.point.x);
            write_i32(raw, path.goal.point.y);
            write_i8(raw, path.goal.level);
            write_u16(raw, path.waypoints.len() as u16);
            for wp in &path.waypoints {
                write_i32(raw, wp.point.x);
                write_i32(raw, wp.point.y);
                write_i8(raw, wp.level);
            }
        } else {
            write_u8(raw, 0);
        }
    }
}

struct DecodedAgent {
    slot_id: u32,
    kinematic: AgentKinematic,
    warm: AgentWarm,
    needs: NeedsPacked,
    conditions: ConditionFlags,
    bag: SmallVec<[ItemStack; 4]>,
    order: Option<WorkOrder>,
    rels: Vec<(u64, u32, u64, bool)>,
    memories: Vec<AgentMemory>,
    cold_path: Option<AgentColdPath>,
}

struct DecodedChunk {
    opened_doors: Vec<Point>,
    opened_storey_doors: Vec<StoreyPosition>,
    changed_door_locks: Vec<StoreyPosition>,
    closed_curtains: Vec<StoreyPosition>,
    emptied_caches: Vec<Point>,
    agents: Vec<DecodedAgent>,
}

/// Check directory structure before a cold restore can start expensive world generation.
/// Per-block payload validation stays lazy. Each entry needs a 52-byte header and data.
fn read_block_table(
    cur: &mut Cursor<'_>,
    chunk_count: usize,
    total_slots: usize,
) -> Result<Vec<LazyChunkBlock>, SaveError> {
    if chunk_count > cur.bytes.len().saturating_sub(cur.pos) / 53 {
        return Err(SaveError::Binary("truncated save block table".into()));
    }
    let mut blocks = Vec::with_capacity(chunk_count.min(4096));
    let mut seen_blocks = BTreeSet::new();
    let mut remaining_slots = total_slots;
    for _ in 0..chunk_count {
        let bx = cur.read_i32()?;
        let by = cur.read_i32()?;
        let agent_count = cur.read_u32()?;
        let uncompressed_len = cur.read_u32()?;
        let compressed_len = cur.read_u32()? as usize;
        if !seen_blocks.insert((bx, by))
            || uncompressed_len < 24
            || uncompressed_len as usize > MAX_BLOCK_UNCOMPRESSED_BYTES
            || compressed_len == 0
            || bx.checked_mul(SAVE_BLOCK_SIZE).is_none()
            || by.checked_mul(SAVE_BLOCK_SIZE).is_none()
        {
            return Err(SaveError::Binary("invalid or duplicate save block".into()));
        }
        remaining_slots = remaining_slots
            .checked_sub(agent_count as usize)
            .ok_or_else(|| SaveError::Binary("too many agents in chunk table".into()))?;
        let chunk_blake3 = cur.read_hash()?;
        let compressed_bytes = cur.take(compressed_len)?.to_vec();
        let block = LazyChunkBlock {
            block: (bx, by),
            refit_town: None,
            agent_count,
            uncompressed_len,
            chunk_blake3,
            compressed_bytes,
        };
        blocks.push(block);
    }
    if cur.pos != cur.bytes.len() {
        return Err(SaveError::Binary("trailing bytes after chunk table".into()));
    }
    Ok(blocks)
}

fn decode_chunk_block(
    block: &LazyChunkBlock,
    world: &crate::Sandbox,
) -> Result<DecodedChunk, SaveError> {
    let raw = decompress_deflate(&block.compressed_bytes, block.uncompressed_len as usize)?;
    if *blake3::hash(&raw).as_bytes() != block.chunk_blake3 {
        return Err(SaveError::CorruptChecksum);
    }
    let mut cur = Cursor::new(&raw);

    let doors_n = cur.read_u32()? as usize;
    let mut opened_doors = Vec::with_capacity(doors_n.min(4096));
    for _ in 0..doors_n {
        let p = Point::new(cur.read_i32()?, cur.read_i32()?);
        if !p.in_bounds() {
            return Err(SaveError::OutOfBounds(p));
        }
        opened_doors.push(p);
    }

    let storey_doors_n = cur.read_u32()? as usize;
    let mut opened_storey_doors = Vec::with_capacity(storey_doors_n.min(4096));
    for _ in 0..storey_doors_n {
        let p = Point::new(cur.read_i32()?, cur.read_i32()?);
        let level = cur.read_i8()?;
        if !p.in_bounds() {
            return Err(SaveError::OutOfBounds(p));
        }
        opened_storey_doors.push(StoreyPosition { point: p, level });
    }

    let locks_n = cur.read_u32()? as usize;
    let mut changed_door_locks = Vec::with_capacity(locks_n.min(4096));
    for _ in 0..locks_n {
        let p = Point::new(cur.read_i32()?, cur.read_i32()?);
        let level = cur.read_i8()?;
        if !p.in_bounds() {
            return Err(SaveError::OutOfBounds(p));
        }
        changed_door_locks.push(StoreyPosition { point: p, level });
    }

    let curtains_n = cur.read_u32()? as usize;
    let mut closed_curtains = Vec::with_capacity(curtains_n.min(4096));
    for _ in 0..curtains_n {
        let p = Point::new(cur.read_i32()?, cur.read_i32()?);
        let level = cur.read_i8()?;
        if !p.in_bounds() {
            return Err(SaveError::OutOfBounds(p));
        }
        closed_curtains.push(StoreyPosition { point: p, level });
    }

    let caches_n = cur.read_u32()? as usize;
    let mut emptied_caches = Vec::with_capacity(caches_n.min(4096));
    for _ in 0..caches_n {
        let p = Point::new(cur.read_i32()?, cur.read_i32()?);
        if !p.in_bounds() {
            return Err(SaveError::OutOfBounds(p));
        }
        emptied_caches.push(p);
    }

    let agents_n = cur.read_u32()? as usize;
    if agents_n > crate::agents::MAX_SIM_AGENTS || agents_n != block.agent_count as usize {
        return Err(SaveError::Binary("invalid chunk agent count".into()));
    }
    let mut agents = Vec::with_capacity(agents_n.min(4096));
    for _ in 0..agents_n {
        let slot_id = cur.read_u32()?;
        let k = AgentKinematic {
            pos_x: cur.read_i32()?,
            pos_y: cur.read_i32()?,
            sub_x: cur.read_i16()?,
            sub_y: cur.read_i16()?,
            vel_x: cur.read_i16()?,
            vel_y: cur.read_i16()?,
            goal_x: cur.read_i32()?,
            goal_y: cur.read_i32()?,
            level: cur.read_i8()?,
            facing: cur.read_u8()?,
            tier: cur.read_u8()?,
            activity: cur.read_u8()?,
            blocked_ticks: cur.read_u8()?,
            hold: cur.read_u8()?,
            flags: cur.read_u16()?,
        };
        if !Point::new(k.pos_x, k.pos_y).in_bounds() {
            return Err(SaveError::OutOfBounds(Point::new(k.pos_x, k.pos_y)));
        }
        if block_coord(Point::new(k.pos_x, k.pos_y)) != block.block {
            return Err(SaveError::Binary("agent stored in wrong block".into()));
        }
        let w = AgentWarm {
            stable_id: cur.read_u64()?,
            hunger: cur.read_u8()?,
            fatigue: cur.read_u8()?,
            temperament: cur.read_u8()?,
            age_years: cur.read_u8()?,
            carrying: cur.read_u16()?,
            flags: cur.read_u16()?,
            meals: cur.read_u32()?,
            jobs: cur.read_u32()?,
        };
        if w.carrying != AgentWarm::CARRY_NONE && item_from_u16(w.carrying).is_none() {
            return Err(SaveError::Binary("invalid carried item code".into()));
        }
        let needs = NeedsPacked {
            hunger: cur.read_u8()?,
            thirst: cur.read_u8()?,
            fatigue: cur.read_u8()?,
            warmth: cur.read_u8()?,
            hygiene: cur.read_u8()?,
            health: cur.read_u8()?,
            stress: cur.read_u8()?,
            morale: cur.read_u8()?,
        };
        let conditions = ConditionFlags(cur.read_u16()?);
        let bag_len = usize::from(cur.read_u16()?);
        let mut bag = SmallVec::with_capacity(bag_len.min(16));
        for _ in 0..bag_len {
            let code = cur.read_u16()?;
            let item =
                item_from_u16(code).ok_or_else(|| SaveError::Binary("invalid bag item".into()))?;
            let quantity = cur.read_u16()?;
            bag.push(ItemStack { item, quantity });
        }
        let has_order = cur.read_u8()?;
        let order = if has_order == 1 {
            let target = StoreyPosition {
                point: Point::new(cur.read_i32()?, cur.read_i32()?),
                level: cur.read_i8()?,
            };
            let started_tick = cur.read_u64()?;
            let due_tick = cur.read_u64()?;
            let buf_len = usize::from(cur.read_u16()?);
            let mut work_buffer = SmallVec::with_capacity(buf_len.min(8));
            for _ in 0..buf_len {
                let code = cur.read_u16()?;
                let item = item_from_u16(code)
                    .ok_or_else(|| SaveError::Binary("invalid work buffer item".into()))?;
                let quantity = cur.read_u16()?;
                work_buffer.push(ItemStack { item, quantity });
            }
            Some(WorkOrder {
                target,
                started_tick,
                due_tick,
                work_buffer,
            })
        } else {
            None
        };
        let rel_len = usize::from(cur.read_u8()?);
        if rel_len > crate::agents::relations::MAX_RELATIONS_PER_AGENT {
            return Err(SaveError::Binary("relation count exceeds cap".into()));
        }
        let mut rels = Vec::with_capacity(rel_len);
        for _ in 0..rel_len {
            let other_id = cur.read_u64()?;
            let greetings = cur.read_u32()?;
            let last_tick = cur.read_u64()?;
            let same_household = cur.read_u8()? != 0;
            rels.push((other_id, greetings, last_tick, same_household));
        }
        let mem_len = usize::from(cur.read_u16()?);
        let mut memories = Vec::with_capacity(mem_len.min(32));
        for _ in 0..mem_len {
            memories.push(AgentMemory {
                tick: cur.read_u64()?,
                place_x: cur.read_i32()?,
                place_y: cur.read_i32()?,
                subject_id: cur.read_u64()?,
                kind: cur.read_u8()?,
                salience: cur.read_u8()?,
            });
        }
        let has_path = cur.read_u8()?;
        let cold_path = if has_path == 1 {
            let cursor = cur.read_u16()?;
            let blocked_ticks = cur.read_u8()?;
            let nav_epoch = cur.read_u64()?;
            let goal = StoreyPosition {
                point: Point::new(cur.read_i32()?, cur.read_i32()?),
                level: cur.read_i8()?,
            };
            let wp_len = usize::from(cur.read_u16()?);
            let mut waypoints = SmallVec::with_capacity(wp_len.min(32));
            for _ in 0..wp_len {
                waypoints.push(StoreyPosition {
                    point: Point::new(cur.read_i32()?, cur.read_i32()?),
                    level: cur.read_i8()?,
                });
            }
            Some(AgentColdPath {
                waypoints,
                cursor,
                blocked_ticks,
                nav_epoch,
                goal,
            })
        } else {
            None
        };
        agents.push(DecodedAgent {
            slot_id,
            kinematic: k,
            warm: w,
            needs,
            conditions,
            bag,
            order,
            rels,
            memories,
            cold_path,
        });
    }
    if cur.pos != raw.len() {
        return Err(SaveError::Binary("trailing bytes in chunk block".into()));
    }
    if let Some(source) = block.refit_town {
        for agent in &mut agents {
            if world.refit_resident(&mut agent.kinematic, source) {
                agent.cold_path = None;
            }
        }
    }
    Ok(DecodedChunk {
        opened_doors,
        opened_storey_doors,
        changed_door_locks,
        closed_curtains,
        emptied_caches,
        agents,
    })
}

impl crate::Sandbox {
    /// Serialize the entire world state directly from `&self` (zero `self.life.clone()`)
    /// into a compressed `SLSAVE01` binary envelope with dirty-only `16x16` chunk blocks
    /// and BLAKE3 integrity checksums.
    pub fn to_binary(&self) -> Result<Vec<u8>, SaveError> {
        self.encode_binary(true)
    }

    /// Saving from a frame must not wake the global Rayon pool.
    pub fn to_binary_serial(&self) -> Result<Vec<u8>, SaveError> {
        self.encode_binary(false)
    }

    fn encode_binary(&self, parallel: bool) -> Result<Vec<u8>, SaveError> {
        if let Some(coord) = self.rejected_lazy_chunks.first() {
            return Err(SaveError::Binary(format!(
                "Save blocked. Resident data at {coord:?} failed validation. Keep the original and recover from a verified backup."
            )));
        }
        let stock = self.stock_snapshot();
        let default_recipe = crate::stock::RecipeVersion::for_version(self.generation_version());
        let body = GlobalSnapshotBody {
            schema_version: SAVE_SCHEMA_VERSION,
            generator_version: self.generation_version(),
            town_layout: self.town_layout(),
            world_features: self.saved_world_features(),
            seed: self.seed(),
            player: self.player,
            player_level: self.player_level(),
            bed_rest: self.player_bed_rest(),
            home_activity: self.player_home_activity(),
            stretcher_edits: self.stretcher_edits(),
            hospital_lifts: self.hospital_lift_edits(),
            subway_lifts: self.subway_lift_edits(),
            escalator_ride: match self.activity {
                crate::PlayerActivity::Escalator(ride) => Some(ride),
                _ => None,
            },
            transit: self.transit.snapshot(match self.activity {
                crate::PlayerActivity::Bus(ride) => Some(ride),
                _ => None,
            }),
            train_ride: match self.activity {
                crate::PlayerActivity::Train(ride) => Some(ride),
                _ => None,
            },
            surface_rail_ride: match self.activity {
                crate::PlayerActivity::SurfaceRail(ride) => Some(ride),
                _ => None,
            },
            ferry_ride: match self.activity {
                crate::PlayerActivity::Ferry(ride) => Some(ride),
                _ => None,
            },
            airport_trip: self.airport_trip,
            airport_link: self.airport_link.snapshot(match self.activity {
                crate::PlayerActivity::AirportLink(ride) => Some(ride),
                _ => None,
            }),
            airport_coach: self.airport_coach_service.snapshot(match self.activity {
                crate::PlayerActivity::AirportCoach(ride) => Some(ride),
                _ => None,
            }),
            postal: self.postal.snapshot(),
            laundry: self.laundry.snapshot(),
            library_print: self.library_print.snapshot(),
            desk_documents: self
                .desk_documents
                .iter()
                .map(|(&a, d)| (a, d.clone()))
                .collect(),
            opened_doors: self.opened_doors.iter().copied().collect(),
            opened_storey_doors: self.opened_storey_doors.iter().copied().collect(),
            changed_door_locks: self.changed_door_locks.iter().copied().collect(),
            hotel_stays: self.saved_stays().collect(),
            closed_curtains: self.closed_curtains.iter().copied().collect(),
            televisions: self
                .televisions
                .iter()
                .map(|(&at, &state)| crate::television::TelevisionEdit { at, state })
                .collect(),
            radios: self.radio_edits(),
            clock: self.clock_snapshot(),
            plant_moves: self.plants.snapshot(),
            emptied_caches: self.emptied_caches.iter().copied().collect(),
            relay_active: self.relay_active,
            seen_hall_rooms: self
                .seen_hall_rooms
                .iter()
                .map(|(at, &mask)| crate::hall_discovery::SeenHallRooms {
                    entrance: at.point,
                    level: at.level,
                    mask,
                })
                .collect(),
            stock: (!stock.is_empty(default_recipe)).then_some(stock),
            life: &self.life,
            tick_phase: self.tick_phase,
            weather: self.weather.snapshot(),
            pinned_legacy_building: self.pinned_legacy_building,
            resident_dna: self.agents.saved_dnas(),
        };
        let global_env = GlobalBinarySnapshot {
            snapshot: body,
            unfitted_blocks: self
                .lazy_chunks
                .values()
                .filter_map(|block| {
                    block
                        .refit_town
                        .map(|layout| DeferredLayout(block.block.0, block.block.1, layout))
                })
                .collect(),
            parking: &self.parking,
            tiers: &self.tiers,
            total_agent_slots: self.agents.slot_len() as u32,
            living_world: LivingWorldBinarySnapshot::from_sandbox(self, parallel)?,
        };
        let global_raw = serde_json::to_vec(&global_env)?;
        if global_raw.len() > MAX_BLOCK_UNCOMPRESSED_BYTES {
            return Err(SaveError::Binary(
                "global state exceeds the load limit".into(),
            ));
        }
        let global_hash = *blake3::hash(&global_raw).as_bytes();
        let global_compressed = compress_deflate(&global_raw)?;

        // Partition SoA agents into 16x16 blocks (tile edits are validated in GlobalSnapshotBody).
        let tile_blocks: FxHashMap<(i32, i32), DirtyTileBlock> = FxHashMap::default();

        let mut agent_entries: Vec<(i32, i32, u32)> = Vec::with_capacity(self.agents.len());
        let mut seen_ids = rustc_hash::FxHashSet::default();
        for (idx, k) in self.agents.kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let id = self.agents.warm[idx].stable_id;
            if id != 0 && !seen_ids.insert(id) {
                return Err(SaveError::Binary("duplicate resident identity".into()));
            }
            let (bx, by) = block_coord(Point::new(k.pos_x, k.pos_y));
            agent_entries.push((bx, by, idx as u32));
        }
        agent_entries.sort_unstable_by_key(|&(bx, by, _)| (bx, by));

        // Build contiguous slice spans into `agent_entries` (+ any tile-only blocks).
        let mut block_spans: Vec<((i32, i32), usize, usize)> = Vec::new();
        let mut i = 0usize;
        while i < agent_entries.len() {
            let (bx, by, _) = agent_entries[i];
            let start = i;
            i += 1;
            while i < agent_entries.len() && agent_entries[i].0 == bx && agent_entries[i].1 == by {
                i += 1;
            }
            block_spans.push(((bx, by), start, i));
        }
        for &coord in tile_blocks.keys() {
            if block_spans
                .binary_search_by_key(&coord, |&(c, _, _)| c)
                .is_err()
            {
                block_spans.push((coord, 0, 0));
            }
        }
        block_spans.sort_unstable_by_key(|&(c, _, _)| c);

        // The interactive path uses one scratch buffer and never initializes Rayon.
        let scratch = || {
            (
                None::<Compress>,
                Vec::with_capacity(4096),
                Vec::with_capacity(4096),
            )
        };
        let encode_batch =
            |(comp_opt, raw, comp_buf): &mut (Option<Compress>, Vec<u8>, Vec<u8>),
             chunk: &[((i32, i32), usize, usize)]|
             -> Result<Vec<u8>, SaveError> {
                let mut batch = Vec::with_capacity(chunk.len() * 360);
                for &(coord, start, end) in chunk {
                    let tiles = tile_blocks.get(&coord);
                    encode_chunk_block_into(tiles, &agent_entries[start..end], &self.agents, raw);
                    if raw.len() > MAX_BLOCK_UNCOMPRESSED_BYTES {
                        return Err(SaveError::Binary("chunk exceeds the load limit".into()));
                    }
                    let chunk_blake3 = *blake3::hash(raw).as_bytes();
                    compress_deflate_into(comp_opt, raw, comp_buf)?;
                    write_i32(&mut batch, coord.0);
                    write_i32(&mut batch, coord.1);
                    write_u32(&mut batch, (end - start) as u32);
                    write_u32(&mut batch, raw.len() as u32);
                    write_u32(&mut batch, comp_buf.len() as u32);
                    batch.extend_from_slice(&chunk_blake3);
                    batch.extend_from_slice(comp_buf);
                }
                Ok(batch)
            };
        let batch_bufs: Vec<Vec<u8>> = if parallel && block_spans.len() > 256 {
            block_spans
                .par_chunks(256)
                .map_init(scratch, encode_batch)
                .collect::<Result<_, _>>()?
        } else {
            let mut buffers = scratch();
            block_spans
                .chunks(256)
                .map(|chunk| encode_batch(&mut buffers, chunk))
                .collect::<Result<_, _>>()?
        };

        let mut extra_lazy: Vec<&LazyChunkBlock> = Vec::new();
        if !self.lazy_chunks.is_empty() {
            for (coord, lazy) in &self.lazy_chunks {
                if block_spans
                    .binary_search_by_key(coord, |&(c, _, _)| c)
                    .is_err()
                {
                    extra_lazy.push(lazy);
                } else {
                    // Writing just the active residents would silently erase the deferred ones.
                    return Err(SaveError::Binary(format!(
                        "Promote deferred block {coord:?} before saving its active residents"
                    )));
                }
            }
            extra_lazy.sort_unstable_by_key(|b| b.block);
        }

        let total_chunks = block_spans.len() + extra_lazy.len();
        let batches_bytes: usize = batch_bufs.iter().map(Vec::len).sum();
        let lazy_bytes: usize = extra_lazy
            .iter()
            .map(|b| 52 + b.compressed_bytes.len())
            .sum();
        // A write must never replace a valid save with bytes the reader rejects.
        let est_size = 80 + global_compressed.len() + batches_bytes + lazy_bytes + 32;
        if total_chunks > MAX_BINARY_CHUNKS || est_size > MAX_BINARY_SAVE_BYTES {
            return Err(SaveError::Binary(
                "binary save exceeds the load limit".into(),
            ));
        }
        let mut out = Vec::with_capacity(est_size);
        out.extend_from_slice(&BINARY_SAVE_MAGIC);
        write_u32(&mut out, BINARY_FORMAT_VERSION);
        write_u32(&mut out, SAVE_SCHEMA_VERSION);
        write_u32(&mut out, self.generation_version());
        write_u64(&mut out, self.seed());
        write_u64(&mut out, self.inhabitant_tick());
        write_u32(&mut out, global_raw.len() as u32);
        write_u32(&mut out, global_compressed.len() as u32);
        out.extend_from_slice(&global_hash);
        write_u32(&mut out, total_chunks as u32);
        out.extend_from_slice(&global_compressed);

        for batch in &batch_bufs {
            out.extend_from_slice(batch);
        }
        for b in &extra_lazy {
            write_i32(&mut out, b.block.0);
            write_i32(&mut out, b.block.1);
            write_u32(&mut out, b.agent_count);
            write_u32(&mut out, b.uncompressed_len);
            write_u32(&mut out, b.compressed_bytes.len() as u32);
            out.extend_from_slice(&b.chunk_blake3);
            out.extend_from_slice(&b.compressed_bytes);
        }

        let file_hash = blake3::hash(&out);
        out.extend_from_slice(file_hash.as_bytes());
        Ok(out)
    }

    /// Atomic write-temp-fsync-rename of `SLSAVE01` binary save to `path`.
    pub fn save_binary_to_path(&self, path: &Path) -> Result<usize, SaveError> {
        let bytes = self.to_binary()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| SaveError::Io(e.to_string()))?;

        let seq = SAVE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("save.slsave");
        let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));

        {
            let file = File::create(&tmp_path).map_err(|e| SaveError::Io(e.to_string()))?;
            let mut writer = BufWriter::new(file);
            if let Err(e) = writer.write_all(&bytes) {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::Io(e.to_string()));
            }
            let inner = match writer.into_inner() {
                Ok(f) => f,
                Err(e) => {
                    let msg = e.error().to_string();
                    let _ = fs::remove_file(&tmp_path);
                    return Err(SaveError::Io(msg));
                }
            };
            if let Err(e) = inner.sync_all() {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveError::Io(e.to_string()));
            }
        }
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveError::Io(e.to_string()));
        }
        Ok(bytes.len())
    }

    /// Bounded read + load of `SLSAVE01` binary save from `path` (no TOCTOU).
    pub fn load_binary_from_path(path: &Path) -> Result<Self, SaveError> {
        let file = File::open(path).map_err(|e| SaveError::Io(e.to_string()))?;
        let mut limited = file.take(MAX_BINARY_SAVE_BYTES as u64 + 1);
        let mut bytes = Vec::new();
        limited
            .read_to_end(&mut bytes)
            .map_err(|e| SaveError::Io(e.to_string()))?;
        if bytes.len() > MAX_BINARY_SAVE_BYTES {
            return Err(SaveError::Binary("binary save exceeds max size".into()));
        }
        Self::from_binary(&bytes)
    }

    /// Cold load from `SLSAVE01` binary bytes with whole-file BLAKE3 verification and
    /// lazy per-chunk deferral for Tier 2 blocks (`> 650 m` from player).
    pub fn from_binary(bytes: &[u8]) -> Result<Self, SaveError> {
        Self::decode_binary(bytes, None, None)
    }

    /// Use the interactive client's atlas cache after source and checksum validation.
    pub fn from_binary_cached(bytes: &[u8], cache: &Path) -> Result<Self, SaveError> {
        Self::decode_binary(bytes, None, Some(cache))
    }

    /// Quick loads keep the existing immutable generator and refuse unrelated slots.
    pub fn restore_matching_binary(&self, bytes: &[u8]) -> Result<Self, SaveError> {
        Self::decode_binary(bytes, Some(self), None)
    }

    fn decode_binary(
        bytes: &[u8],
        existing: Option<&Self>,
        cache: Option<&Path>,
    ) -> Result<Self, SaveError> {
        if bytes.len() < 80 + 32 || bytes.len() > MAX_BINARY_SAVE_BYTES {
            return Err(SaveError::Binary(
                "invalid or truncated binary save size".into(),
            ));
        }
        let (payload, trailing_hash) = bytes.split_at(bytes.len() - 32);
        if blake3::hash(payload).as_bytes() != trailing_hash {
            return Err(SaveError::CorruptChecksum);
        }

        let mut cur = Cursor::new(payload);
        let magic = cur.take(8)?;
        if magic != BINARY_SAVE_MAGIC {
            return Err(SaveError::Binary("invalid binary save magic".into()));
        }
        let format_version = cur.read_u32()?;
        if format_version != BINARY_FORMAT_VERSION {
            return Err(SaveError::UnsupportedSchema(format_version));
        }
        let schema_version = cur.read_u32()?;
        if schema_version != SAVE_SCHEMA_VERSION {
            return Err(SaveError::UnsupportedSchema(schema_version));
        }
        let generator_version = cur.read_u32()?;
        let seed = cur.read_u64()?;
        let clock = cur.read_u64()?;
        let global_uncompressed_len = cur.read_u32()? as usize;
        let global_compressed_len = cur.read_u32()? as usize;
        let global_hash = cur.read_hash()?;
        let chunk_count = cur.read_u32()? as usize;
        if chunk_count > MAX_BINARY_CHUNKS {
            return Err(SaveError::Binary("binary chunk count exceeds cap".into()));
        }

        let global_compressed = cur.take(global_compressed_len)?;
        let global_raw = decompress_deflate(global_compressed, global_uncompressed_len)?;
        if *blake3::hash(&global_raw).as_bytes() != global_hash {
            return Err(SaveError::CorruptChecksum);
        }

        let mut global_owned: GlobalBinarySnapshotOwned = serde_json::from_slice(&global_raw)?;
        if existing.is_some_and(|world| !global_owned.snapshot.same_source(world)) {
            return Err(SaveError::Binary(
                "This save belongs to another world. Use a different slot.".into(),
            ));
        }
        let total_slots = global_owned.total_agent_slots as usize;
        if total_slots > crate::agents::MAX_SIM_AGENTS {
            return Err(SaveError::Binary("agent slots exceed cap".into()));
        }
        if !global_owned
            .snapshot
            .matches_header(seed, generator_version, clock)
        {
            return Err(SaveError::Binary(
                "binary save header and snapshot disagree".into(),
            ));
        }
        let blocks = read_block_table(&mut cur, chunk_count, total_slots)?;
        let layout = global_owned.snapshot.town_layout;
        // Parked bodies and vacated generated bays both affect player footing.
        // The binary envelope carries the same ledger outside the JSON snapshot.
        global_owned.snapshot.parking = Some(global_owned.parking);
        let mut sandbox = Self::decode_snapshot(global_owned.snapshot, existing, cache)?;
        sandbox.tiers = global_owned.tiers;
        sandbox
            .agents
            .reserve_dead_slots(global_owned.total_agent_slots as usize);
        if let Some(lw) = global_owned.living_world {
            lw.apply_to_sandbox(&mut sandbox, layout)?;
        }

        let player = sandbox.player();
        let active_limit_sq = (TIER1_DEMOTE_M + 32) * (TIER1_DEMOTE_M + 32);
        let mut lazy_chunks = FxHashMap::default();
        let mut eager_doors = BTreeSet::new();
        let mut eager_storey_doors = BTreeSet::new();
        let mut eager_locks = BTreeSet::new();
        let mut eager_curtains = BTreeSet::new();
        let mut eager_caches = BTreeSet::new();

        let passengers = sandbox.rail_passenger_blocks();
        let mut pending = FxHashMap::default();
        for DeferredLayout(x, y, source) in global_owned.unfitted_blocks {
            if pending.insert((x, y), source).is_some() {
                return Err(SaveError::Binary(
                    "conflicting deferred town layouts".into(),
                ));
            }
        }
        for mut block in blocks {
            let source = pending.remove(&block.block).unwrap_or(layout);
            block.refit_town = source.needs_refit(&sandbox).then_some(source);
            let (bx, by) = block.block;
            let cx = i64::from(bx) * i64::from(SAVE_BLOCK_SIZE) + i64::from(SAVE_BLOCK_SIZE / 2);
            let cy = i64::from(by) * i64::from(SAVE_BLOCK_SIZE) + i64::from(SAVE_BLOCK_SIZE / 2);
            let dx = cx - i64::from(player.x);
            let dy = cy - i64::from(player.y);
            let dist_sq = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));

            if dist_sq <= active_limit_sq || passengers.contains(&block.block) {
                let decoded = decode_chunk_block(&block, &sandbox)?;
                sandbox.apply_decoded_chunk(
                    decoded,
                    &mut eager_doors,
                    &mut eager_storey_doors,
                    &mut eager_locks,
                    &mut eager_curtains,
                    &mut eager_caches,
                )?;
            } else {
                lazy_chunks.insert((bx, by), block);
            }
        }

        for d in eager_doors {
            if !d.in_bounds() {
                return Err(SaveError::OutOfBounds(d));
            }
            sandbox.opened_doors.insert(sandbox.ground_door_anchor(d));
        }
        for c in eager_caches {
            if !c.in_bounds() {
                return Err(SaveError::OutOfBounds(c));
            }
            sandbox.emptied_caches.insert(c);
        }
        for door in eager_storey_doors {
            if !sandbox.valid_storey_door(door) {
                return Err(SaveError::InvalidStoreyDoor(door));
            }
            sandbox.opened_storey_doors.insert(door);
        }
        for lock in eager_locks {
            if sandbox.generated_private_lock(lock).is_none() {
                return Err(SaveError::InvalidDoorLock(lock));
            }
            sandbox.changed_door_locks.insert(lock);
        }
        for wall in eager_curtains {
            if !sandbox.valid_curtain(wall) {
                return Err(SaveError::InvalidCurtain(wall));
            }
            sandbox.closed_curtains.insert(wall);
        }
        sandbox.lazy_chunks = lazy_chunks;
        sandbox.promote_saved_actor(sandbox.active_protagonist_id())?;
        let active_protag = sandbox.active_protagonist_id();
        if sandbox.agents.is_alive(active_protag) {
            sandbox.agents.set_input_controller(active_protag);
        }
        sandbox.align_controlled_position();
        sandbox.restore_rail_passengers()?;
        sandbox.agents.rebuild_spatial();
        sandbox.validate_lodging()?;
        Ok(sandbox)
    }

    /// A reserved slot can be a distant character. Resolve only explicit
    /// controller requests, never a polling query for an agent's status.
    /// Old saves have no reverse index, so try the home block first and
    /// admit only the block containing the actor. The original controller
    /// can also be outside the eager radius after a legacy relocation.
    pub(super) fn promote_saved_actor(&mut self, id: AgentId) -> Result<(), SaveError> {
        if self.agents.is_alive(id) || id.0 as usize >= self.agents.slot_len() {
            return Ok(());
        }
        let mut keys: Vec<_> = self
            .lazy_chunks
            .values()
            .filter(|b| b.agent_count > 0)
            .map(|b| b.block)
            .collect();
        let home = self.household_of(id).map(|h| block_coord(h.home.point));
        keys.sort_unstable_by_key(|&k| (Some(k) != home, k));
        // A zero slot without the controller flag can be an old site NPC
        // only when zero was the original input controller on load.
        let player_on_load = id == AgentId(0) && id == self.active_protagonist_id();
        let mut failure = None;
        for key in keys {
            if self.rejected_lazy_chunks.contains(&key) {
                failure = Some(SaveError::Binary(format!(
                    "Previously rejected resident block {key:?}"
                )));
                continue;
            }
            let decoded = match decode_chunk_block(&self.lazy_chunks[&key], self) {
                Ok(decoded) => decoded,
                Err(err) => {
                    self.rejected_lazy_chunks.insert(key);
                    failure = Some(err);
                    continue;
                }
            };
            if decoded.agents.iter().any(|a| {
                a.slot_id == id.0
                    && (!player_on_load
                        || a.warm.flags & crate::agents::WARM_FLAG_INPUT_CONTROLLER != 0)
            }) {
                if let Err(err) = self.promote_decoded_block(key, decoded) {
                    self.rejected_lazy_chunks.insert(key);
                    return Err(err);
                }
                return Ok(());
            }
        }
        failure.map_or(Ok(()), Err)
    }

    fn apply_decoded_chunk(
        &mut self,
        mut decoded: DecodedChunk,
        doors: &mut BTreeSet<Point>,
        storey_doors: &mut BTreeSet<StoreyPosition>,
        locks: &mut BTreeSet<StoreyPosition>,
        curtains: &mut BTreeSet<StoreyPosition>,
        caches: &mut BTreeSet<Point>,
    ) -> Result<(), SaveError> {
        // Validate the entire block before claiming any reserved slot.
        let mut slots = BTreeSet::new();
        let mut identities = BTreeSet::new();
        let mut resident_in_player_slot = false;
        for agent in &mut decoded.agents {
            let key = agent.warm.stable_id;
            // Early site-only saves could spawn a resident before the player.
            // Restrict repair to a proven roster identity. Generic crowd slots
            // and saves with an existing input controller keep their numbering.
            if agent.slot_id == 0
                && self.active_protagonist_id() == AgentId(0)
                && key != 0
                && agent.warm.flags & crate::agents::WARM_FLAG_INPUT_CONTROLLER == 0
                && self.life.recover_site_resident(
                    self.seed(),
                    &mut agent.kinematic,
                    &mut agent.warm,
                    &mut agent.needs,
                )
            {
                if self.agents.slot_len() >= crate::agents::MAX_SIM_AGENTS {
                    return Err(SaveError::Binary(
                        "no spare slot for legacy site resident".into(),
                    ));
                }
                resident_in_player_slot = true;
            }
            if key != 0
                && self
                    .agents
                    .apparel_wear
                    .contains_key(&AgentId(agent.slot_id))
            {
                return Err(SaveError::InvalidLife(
                    "stable resident has an anonymous wardrobe".into(),
                ));
            }
            if key != 0
                && (self.agents.slot_for_stable_id(key).is_some() || !identities.insert(key))
            {
                return Err(SaveError::Binary("duplicate resident identity".into()));
            }
            if agent.slot_id as usize >= self.agents.slot_len()
                || self.agents.is_alive(AgentId(agent.slot_id))
                || !slots.insert(agent.slot_id)
            {
                return Err(SaveError::Binary("invalid or occupied agent slot".into()));
            }
        }
        doors.extend(decoded.opened_doors);
        storey_doors.extend(decoded.opened_storey_doors);
        locks.extend(decoded.changed_door_locks);
        curtains.extend(decoded.closed_curtains);
        caches.extend(decoded.emptied_caches);
        for agent in decoded.agents {
            let id = self
                .agents
                .spawn_at_slot(
                    agent.slot_id,
                    agent.kinematic,
                    agent.warm,
                    agent.needs,
                    agent.conditions,
                )
                .map_err(|e| SaveError::Binary(e.to_string()))?;
            for stack in agent.bag {
                self.agents.add_bag_item(id, stack.item, stack.quantity);
            }
            if agent.order.is_some() {
                self.agents.set_work_order(id, agent.order);
            }
            for (other, greetings, last_tick, same_home) in agent.rels {
                self.agents
                    .relations
                    .entry(id)
                    .or_default()
                    .restore_edge(other, greetings, last_tick, same_home);
            }
            for mem in agent.memories {
                self.agents.restore_memory_raw(id, mem);
            }
            if let Some(path) = agent.cold_path {
                self.agents.restore_path(id, path);
            }
        }
        if resident_in_player_slot {
            // Relocate only after the bag, DNA, path, needs and memories are
            // present. The standard relocation also updates the stable ID map.
            self.ensure_player_agent();
        }
        Ok(())
    }

    /// Number of cold Tier 2 chunk blocks awaiting lazy per-chunk validation.
    pub fn lazy_chunk_count(&self) -> usize {
        self.lazy_chunks.len()
    }

    /// Total agents currently loaded in `AgentStore` plus deferred in `lazy_chunks`.
    pub fn total_saved_agent_count(&self) -> usize {
        self.agents.len()
            + self
                .lazy_chunks
                .values()
                .map(|c| c.agent_count as usize)
                .sum::<usize>()
    }

    /// Lazily decompress, BLAKE3-validate, and promote a cold `16x16` chunk block
    /// on Tier 2 -> Tier 1 promotion. Returns `Err(SaveError)` on corrupt checksum or data.
    pub fn promote_lazy_chunk(&mut self, block_coord: (i32, i32)) -> Result<bool, SaveError> {
        if self.rejected_lazy_chunks.contains(&block_coord) {
            return Err(SaveError::Binary(format!(
                "Previously rejected resident block {block_coord:?}"
            )));
        }
        let result = self.try_promote_lazy_chunk(block_coord);
        if result.is_err() {
            self.rejected_lazy_chunks.insert(block_coord);
        }
        result
    }

    /// Invalid compressed records are retained, never retried each tick or written as fresh data.
    pub fn rejected_lazy_chunk_count(&self) -> usize {
        self.rejected_lazy_chunks.len()
    }

    fn try_promote_lazy_chunk(&mut self, block_coord: (i32, i32)) -> Result<bool, SaveError> {
        let Some(block) = self.lazy_chunks.get(&block_coord) else {
            return Ok(false);
        };
        let decoded = decode_chunk_block(block, self)?;
        self.promote_decoded_block(block_coord, decoded)?;
        Ok(true)
    }

    fn promote_decoded_block(
        &mut self,
        block_coord: (i32, i32),
        decoded: DecodedChunk,
    ) -> Result<(), SaveError> {
        // Leave the deferred bytes intact on any validation failure.
        for &d in &decoded.opened_storey_doors {
            if !self.valid_storey_door(d) {
                return Err(SaveError::InvalidStoreyDoor(d));
            }
        }
        for &l in &decoded.changed_door_locks {
            if self.generated_private_lock(l).is_none() {
                return Err(SaveError::InvalidDoorLock(l));
            }
        }
        for &w in &decoded.closed_curtains {
            if !self.valid_curtain(w) {
                return Err(SaveError::InvalidCurtain(w));
            }
        }
        let mut doors = BTreeSet::new();
        let mut storey_doors = BTreeSet::new();
        let mut locks = BTreeSet::new();
        let mut curtains = BTreeSet::new();
        let mut caches = BTreeSet::new();
        self.apply_decoded_chunk(
            decoded,
            &mut doors,
            &mut storey_doors,
            &mut locks,
            &mut curtains,
            &mut caches,
        )?;
        for d in doors {
            self.opened_doors.insert(self.ground_door_anchor(d));
        }
        self.opened_storey_doors.extend(storey_doors);
        self.changed_door_locks.extend(locks);
        self.closed_curtains.extend(curtains);
        self.emptied_caches.extend(caches);
        self.lazy_chunks.remove(&block_coord);
        Ok(())
    }

    /// Promote and validate all lazy chunks within `radius_m` of `focus`.
    pub fn promote_lazy_chunks_near(
        &mut self,
        focus: Point,
        radius_m: i64,
    ) -> Result<usize, SaveError> {
        if self.lazy_chunks.is_empty() {
            return Ok(0);
        }
        let r2 = radius_m.saturating_mul(radius_m);
        let coords: Vec<(i32, i32)> = self
            .lazy_chunks
            .keys()
            .copied()
            .filter(|c| !self.rejected_lazy_chunks.contains(c))
            .filter(|&(bx, by)| {
                let cx =
                    i64::from(bx) * i64::from(SAVE_BLOCK_SIZE) + i64::from(SAVE_BLOCK_SIZE / 2);
                let cy =
                    i64::from(by) * i64::from(SAVE_BLOCK_SIZE) + i64::from(SAVE_BLOCK_SIZE / 2);
                let dx = cx - i64::from(focus.x);
                let dy = cy - i64::from(focus.y);
                dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= r2
            })
            .collect();
        self.promote_selection(coords)
    }

    /// Materialize and validate every remaining lazy chunk (e.g. for full verification).
    pub fn materialize_all_lazy_chunks(&mut self) -> Result<usize, SaveError> {
        let coords: Vec<(i32, i32)> = self.lazy_chunks.keys().copied().collect();
        self.promote_selection(coords)
    }

    fn promote_selection(&mut self, mut coords: Vec<(i32, i32)>) -> Result<usize, SaveError> {
        coords.sort_unstable();
        let mut promoted = 0;
        let mut first_error = None;
        for coord in coords {
            match self.promote_lazy_chunk(coord) {
                Ok(true) => promoted += 1,
                Ok(false) => {}
                Err(e) => {
                    first_error.get_or_insert_with(|| {
                        SaveError::Binary(format!("Cannot restore block {coord:?}: {e}"))
                    });
                }
            }
        }
        // A bad block must not starve its neighbors or leave their spatial index stale.
        if promoted > 0 {
            self.agents.rebuild_spatial();
        }
        first_error.map_or(Ok(promoted), Err)
    }

    /// Test helper: corrupt a deferred lazy chunk's compressed bytes to verify
    /// lazy per-chunk validation catches corruption cleanly on Tier 2 -> Tier 1 promotion.
    #[doc(hidden)]
    pub fn corrupt_lazy_chunk_for_test(&mut self, block_coord: (i32, i32)) -> bool {
        if let Some(chunk) = self.lazy_chunks.get_mut(&block_coord)
            && let Some(first) = chunk.compressed_bytes.first_mut()
        {
            *first ^= 0xFF;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{TrajectorySample, atomic_code, venue_tag};
    use crate::needs::DesireTag;

    #[test]
    fn a_switch_loads_only_the_selected_block_and_never_hands_control_to_a_bad_record() {
        use crate::ProtagonistSwitchError as Switch;
        let mut w = crate::Sandbox::new(42);
        let original = w.ensure_player_agent();
        let here = w.player();
        let mut spawn = |dx| {
            let p = Point::new(here.x + dx, here.y);
            let id = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: p.x,
                        pos_y: p.y,
                        goal_x: p.x,
                        goal_y: p.y,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("distant actor");
            (id, p)
        };
        let (a, p) = spawn(-3500);
        let (b, q) = spawn(3500);
        w.agents.add_bag_item(b, crate::stock::ItemKind::Cloth, 3);
        let bytes = w.to_binary().expect("scattered population");
        let mut loaded = w.restore_matching_binary(&bytes).expect("reload");
        assert!(!loaded.agents.is_alive(a) && !loaded.agents.is_alive(b));
        let deferred = loaded.lazy_chunk_count();
        let population = loaded.total_saved_agent_count();
        loaded
            .set_active_protagonist(b)
            .expect("select the far resident");
        assert_eq!(loaded.lazy_chunk_count() + 1, deferred);
        assert!(!loaded.agents.is_alive(a));
        assert_eq!(loaded.total_saved_agent_count(), population);
        assert_eq!(loaded.player(), q);
        assert_eq!(loaded.agents.bag_of(b), w.agents.bag_of(b));
        let bytes = loaded.to_binary().expect("resave");
        let mut again = w
            .restore_matching_binary(&bytes)
            .expect("reload as the resident");
        assert_eq!(again.active_protagonist_id(), b);
        assert!(!again.agents.is_alive(original));
        again
            .set_active_protagonist(original)
            .expect("switch back to slot zero");
        assert_eq!(again.player(), here);
        assert_eq!(again.total_saved_agent_count(), population);
        assert!(again.corrupt_lazy_chunk_for_test(block_coord(p)));
        let before = again.lazy_chunk_count();
        for _ in 0..2 {
            assert_eq!(
                again.set_active_protagonist(a),
                Err(Switch::InvalidSavedActor)
            );
            assert_eq!(again.active_protagonist_id(), original);
            assert_eq!(again.player(), here);
            assert_eq!(again.total_saved_agent_count(), population);
            assert_eq!(again.lazy_chunk_count(), before);
            assert_eq!(again.rejected_lazy_chunk_count(), 1);
        }
    }

    #[test]
    fn a_private_employer_stays_private_but_an_old_directory_can_be_rebuilt() {
        let mut world = crate::Sandbox::new(42);
        let site = world.first_outpost();
        world
            .routines
            .facility_roles
            .insert(site, crate::economy::FacilityRole::Library);
        let json = world.to_json().expect("private employer");
        let bin = world.to_binary().expect("private employer");
        for restored in [
            crate::Sandbox::from_json(&json).expect("json"),
            crate::Sandbox::from_binary(&bin).expect("binary"),
        ] {
            assert_eq!(
                restored.routines.facility_roles,
                world.routines.facility_roles
            );
            assert!(restored.routines.venues.libraries.is_empty());
            assert_eq!(restored.economy.production.role_of(site), None);
            assert_eq!(restored.to_json().expect("re-encode"), json);
        }
        let mut old: serde_json::Value = serde_json::from_str(&json).expect("old save");
        let snapshot = old["living_world"].as_object_mut().expect("world");
        snapshot.remove("venues").expect("explicit directory");
        snapshot.remove("businesses").expect("explicit accounts");
        let inferred = crate::Sandbox::from_json(&old.to_string()).expect("before directories");
        assert_eq!(inferred.routines.venues.libraries, vec![site]);
        assert_eq!(
            inferred.economy.production.role_of(site),
            Some(crate::economy::FacilityRole::Library)
        );
    }

    #[test]
    fn earlier_deferred_blocks_default_to_the_original_parcel_domain() {
        let old = serde_json::from_str::<DeferredLayout>("[-7,4]")
            .expect("read the original two-field layout");
        assert_eq!(old, DeferredLayout(-7, 4, TownLayout::Unfitted));
        assert_eq!(
            serde_json::to_string(&old).expect("re-encode an unchanged layout"),
            "[-7,4]"
        );
        let tagged = DeferredLayout(1, -3, TownLayout::FittedV2);
        let saved = serde_json::to_string(&tagged).expect("serialize the floor revision");
        assert_eq!(
            serde_json::from_str::<DeferredLayout>(&saved).expect("read the same floor revision"),
            tagged
        );
    }

    #[test]
    fn deferred_town_positions_survive_resave_and_json_export_without_loading_the_live_world() {
        let mut world =
            crate::Sandbox::new_region_version(42, worldgen::PCG_V3_REGION_GENERATOR_VERSION)
                .expect("regional save fixture");
        let handle = world.shared_worldgen();
        let crate::WorldSource::Region(region) = handle.as_ref() else {
            unreachable!()
        };
        let (blocked, expected) = region
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.storeys > 1 && b.door_world.x.abs_diff(world.player().x) > 2000)
            .find_map(|b| {
                let fx = region.shared_town_interior(b.id)?;
                fx.interior_tiles.iter().find_map(|&p| {
                    world
                        .refit_point(p, 1, TownLayout::FittedV2)
                        .map(|free| (p, free))
                })
            })
            .expect("blocked upper-storey point requiring a refit");
        world.ensure_player_agent();
        let npc = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: blocked.x,
                    pos_y: blocked.y,
                    goal_x: blocked.x,
                    goal_y: blocked.y,
                    level: 1,
                    ..Default::default()
                },
                Default::default(),
            )
            .expect("spawn the displaced actor");
        let clothes = crate::agents::ApparelWearState {
            wear_01: 0.31,
            soil_01: 0.42,
            ..Default::default()
        };
        world.agents.set_apparel(npc, clothes);
        world.agents.set_drives(
            npc,
            CharacterDrivesPacked {
                social: 37,
                ..Default::default()
            },
        );
        world
            .agents
            .set_current_atomic(npc, atomic_code::WORK_SHIFT);
        world.agents.set_current_desire(npc, DesireTag::Work);
        world.agents.record_trajectory_point(
            npc,
            TrajectorySample {
                tick: 77,
                x: blocked.x,
                y: blocked.y,
                level: 1,
                atomic: atomic_code::WORK_SHIFT,
                desire: DesireTag::Work.as_u8(),
                venue_tag: venue_tag::WORKPLACE,
            },
        );
        let mut deferred = world
            .restore_matching_binary(&world.to_binary().expect("save the distant actor"))
            .expect("defer the chunk");
        let coord = block_coord(blocked);
        deferred
            .lazy_chunks
            .get_mut(&coord)
            .expect("unloaded actor block")
            .refit_town = Some(TownLayout::FittedV2);
        let data = deferred.to_binary().expect("resave without promoting");
        let mut loaded = world
            .restore_matching_binary(&data)
            .expect("reload without promoting");
        assert!(!loaded.agents.is_alive(npc));
        assert_eq!(
            loaded.lazy_chunks[&coord].refit_town,
            Some(TownLayout::FittedV2)
        );
        let json = loaded.to_json().expect("export to JSON");
        let exported = world
            .restore_matching_json(&json)
            .expect("read the exported world");
        assert!(!loaded.agents.is_alive(npc));
        assert!(
            loaded
                .promote_lazy_chunk(coord)
                .expect("promote the previously deferred block")
        );
        for w in [&loaded, &exported] {
            assert_eq!(w.agents.apparel_of(npc), clothes);
            assert_eq!(w.agents.drives_of(npc).social, 37);
            assert_eq!(w.agents.current_atomic_of(npc), atomic_code::WORK_SHIFT);
            assert_eq!(w.agents.current_desire_of(npc), DesireTag::Work);
            assert_eq!(
                w.agents.trajectory_of(npc).map(TrajectoryRing24h::len),
                Some(1)
            );
            assert_eq!(
                w.agent_position(npc),
                StoreyPosition {
                    point: expected,
                    level: 1
                }
            );
            assert_eq!(w.total_saved_agent_count(), world.total_saved_agent_count());
        }
        assert!(deferred.corrupt_lazy_chunk_for_test(coord));
        assert!(deferred.to_json().is_err());
    }

    #[test]
    fn slsave01_and_json_roundtrip_preserve_drives_atomic_desire_and_trajectories() {
        let mut world = crate::Sandbox::new(42);
        let player = world.ensure_player_agent();
        let npc = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: world.player().x + 2,
                    pos_y: world.player().y + 1,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 99_101,
                    ..Default::default()
                },
            )
            .expect("spawn npc");

        let clothes = crate::agents::ApparelWearState {
            wear_01: 0.036,
            soil_01: 0.09,
            ..Default::default()
        };
        world.agents.set_apparel(player, clothes);
        let p_drives = CharacterDrivesPacked {
            bladder: 62,
            fun: 81,
            social: 55,
            novelty_trace: 24,
            ..CharacterDrivesPacked::default()
        };
        world.agents.set_drives(player, p_drives);
        world
            .agents
            .set_current_atomic(player, atomic_code::TAKE_SHOWER);
        world.agents.set_current_desire(player, DesireTag::Wash);
        world.agents.record_trajectory_point(
            player,
            TrajectorySample {
                tick: 120,
                x: world.player().x,
                y: world.player().y,
                level: 0,
                atomic: atomic_code::TAKE_SHOWER,
                desire: DesireTag::Wash.as_u8(),
                venue_tag: venue_tag::HOME,
            },
        );

        let n_drives = CharacterDrivesPacked {
            bladder: 90,
            fun: 22,
            sleep_debt: 35,
            drive_flags: CharacterDrivesPacked::DRIVE_FLAG_RESTROOM_URGENT,
            ..CharacterDrivesPacked::default()
        };
        world.agents.set_drives(npc, n_drives);
        world
            .agents
            .set_current_atomic(npc, atomic_code::USE_TOILET);
        world.agents.set_current_desire(npc, DesireTag::Restroom);
        world.agents.record_trajectory_point(
            npc,
            TrajectorySample {
                tick: 125,
                x: world.player().x + 2,
                y: world.player().y + 1,
                level: 0,
                atomic: atomic_code::USE_TOILET,
                desire: DesireTag::Restroom.as_u8(),
                venue_tag: venue_tag::RESTROOM,
            },
        );

        let bin = world.to_binary_serial().expect("to_binary_serial");
        let bin_restored = crate::Sandbox::from_binary(&bin).expect("from_binary");

        let json = world.to_json().expect("to_json");
        let json_restored = crate::Sandbox::from_json(&json).expect("from_json");
        assert_eq!(json_restored.to_json().expect("deterministic json"), json);

        for restored in [bin_restored, json_restored] {
            assert_eq!(restored.agents.apparel_of(player), clothes);
            assert_eq!(restored.agents.drives_of(player).bladder, 62);
            assert_eq!(restored.agents.drives_of(player).fun, 81);
            assert_eq!(restored.agents.drives_of(player).novelty_trace, 24);
            assert_eq!(
                restored.agents.current_atomic_of(player),
                atomic_code::TAKE_SHOWER
            );
            assert_eq!(restored.agents.current_desire_of(player), DesireTag::Wash);
            assert_eq!(
                restored
                    .agents
                    .trajectory_of(player)
                    .map(TrajectoryRing24h::len),
                Some(1)
            );

            let restored_npc = restored
                .agents
                .slot_for_stable_id(99_101)
                .expect("restored npc");
            assert_eq!(restored.agents.drives_of(restored_npc).bladder, 90);
            assert_eq!(restored.agents.drives_of(restored_npc).fun, 22);
            assert_eq!(
                restored.agents.current_atomic_of(restored_npc),
                atomic_code::USE_TOILET
            );
            assert_eq!(
                restored.agents.current_desire_of(restored_npc),
                DesireTag::Restroom
            );
            let traj = restored
                .agents
                .trajectory_of(restored_npc)
                .expect("npc trajectory");
            assert_eq!(traj.len(), 1);
            assert_eq!(
                traj.latest().map(|s| s.venue_tag),
                Some(venue_tag::RESTROOM)
            );
        }
    }

    #[test]
    fn legacy_saved_agent_record_without_drives_or_trajectory_deserializes_with_defaults() {
        let legacy = serde_json::json!({
            "slot_id": 0,
            "kinematic": AgentKinematic::default(),
            "warm": AgentWarm::default(),
            "needs": NeedsPacked::default(),
            "conditions": ConditionFlags::NONE
        });
        let rec: SavedAgentRecord =
            serde_json::from_value(legacy).expect("legacy SavedAgentRecord");
        assert_eq!(rec.drives, CharacterDrivesPacked::default());
        assert_eq!(rec.current_atomic, 0);
        assert_eq!(rec.current_desire, 0);
        assert!(rec.trajectory.is_empty());
    }
}
