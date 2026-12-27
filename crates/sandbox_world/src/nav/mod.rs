//! Scalable navigation: compact 576 B/chunk bitset `NavGrid`, `CachedPath`,
//! per-chunk static obstacle & `0.5 m` SDF `ChunkClearanceCache`, HPA* v2 continental
//! multimodal portal graph, unified `w=1.5` weighted A* + DDA funnel `UnifiedPathRouter`,
//! rolling `512 m` corridor-bounded long-horizon routing, bucketed Dial's weighted Dijkstra
//! Flow Fields, continuous reciprocal 2D ORCA/HRVO avoidance, doorway FIFO queues, and
//! `ParkingBay`/`ParkedVehicle` hooks.

#![warn(clippy::unwrap_used)]

pub mod clearance;
pub mod crowd_steer;
pub mod flow_field;
pub mod grid;
pub mod hpa;
pub mod long_route;
pub mod lru;
pub mod orca;
pub mod parking;
pub mod router;

pub use clearance::{
    CLEARANCE_CELL_M, CLEARANCE_CHUNK_LRU_CAP, CLEARANCE_GRID_LEN, CLEARANCE_GRID_SIDE,
    CLEARANCE_MAX_M, CLEARANCE_QUANT_SCALE, ChunkClearanceCache, ChunkClearanceData,
    ChunkDoorPortal,
};
pub use crowd_steer::{
    CrowdSteerScratch, CrowdStepStats, DoorwayQueueManager, step_crowd_movements,
    step_crowd_movements_with_scratch, vehicle_should_yield_on_crosswalks,
    vehicle_should_yield_to_pedestrians,
};
pub use flow_field::{
    FLOW_FIELD_CACHE_CAP, FlowField, FlowFieldCache, MAX_DIAL_STEP_COST, step_cost_with_crosswalk,
};
pub use grid::{
    AStarBudget, CHUNK_TILES, CachedPath, DIRS, EDGE_EAST, EDGE_NORTH, EDGE_SOUTH, EDGE_WEST,
    MAX_ASTAR_PER_TICK, NAV_CHUNK_LRU_CAP, NavGrid, NavGridChunk, ROADWAY_PENALTY_STEP_COST,
    SIDEWALK_BASE_STEP_COST, TILE_DOORWAY, TILE_INDOOR, TILE_ROAD, TILE_WALKABLE,
    WeightedAStarScratch, local_astar, local_astar_toward, local_astar_toward_weighted,
    local_astar_toward_weighted_with_scratch, local_astar_weighted,
    local_astar_weighted_with_scratch,
};
pub use hpa::{HpaGraph, HpaScratch, PortalEdge, PortalKind, PortalNode, PortalStep, TravelMode};
pub use long_route::{
    CORRIDOR_HALF_WIDTH_METRES, CORRIDOR_WINDOW_METRES, LongHorizonLeg, LongHorizonRoute,
    LongRouteMode,
};
pub use lru::BoundedLru;
pub use orca::{
    DynamicVehicleVo, ORCA_MAX_NEIGHBORS, ORCA_PED_RADIUS_M, ORCA_RIGHT_LANE_BIAS_M,
    ORCA_TAU_PED_S, ORCA_TAU_VEH_S, ORCA_VEHICLE_CURB_TTC_S, OrcaAgentInput, OrcaAvoidanceStep,
    OrcaStepStats, SUB_FIXED_SCALE, kinematic_vel_mps_2d, kinematic_world_pos_2d,
    step_orca_avoidance, write_kinematic_world_pos_vel,
};
pub use parking::{
    CarAppearance, ParkedVehicle, ParkingBay, ParkingIndex, ParkingLedger, VehicleKind,
};
pub use router::{
    FUNNEL_MIN_CLEARANCE_M, ROUTER_DIRECT_MESO_RANGE, ROUTER_MESO_MAX_EXPANSIONS,
    ROUTER_PARTIAL_MAX_EXPANSIONS, SmoothPath2D, UnifiedPathRouter, WEIGHTED_ASTAR_W_DEN,
    WEIGHTED_ASTAR_W_NUM,
};
