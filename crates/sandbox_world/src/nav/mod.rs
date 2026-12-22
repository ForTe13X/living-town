//! Scalable navigation: compact 576 B/chunk bitset `NavGrid`, `CachedPath`,
//! HPA* multimodal portal graph, shared Dijkstra Flow Fields, ORCA/swap-move,
//! doorway FIFO queues, and `ParkingBay`/`ParkedVehicle` hooks.

#![warn(clippy::unwrap_used)]

pub mod crowd_steer;
pub mod flow_field;
pub mod grid;
pub mod hpa;
pub mod lru;

pub use crowd_steer::{
    CrowdSteerScratch, CrowdStepStats, DoorwayQueueManager, ParkedVehicle, ParkingBay,
    ParkingLedger, VehicleKind, step_crowd_movements, step_crowd_movements_with_scratch,
    vehicle_should_yield_to_pedestrians,
};
pub use flow_field::{FLOW_FIELD_CACHE_CAP, FlowField, FlowFieldCache};
pub use grid::{
    AStarBudget, CHUNK_TILES, CachedPath, DIRS, EDGE_EAST, EDGE_NORTH, EDGE_SOUTH, EDGE_WEST,
    MAX_ASTAR_PER_TICK, NAV_CHUNK_LRU_CAP, NavGrid, NavGridChunk, TILE_DOORWAY, TILE_INDOOR,
    TILE_ROAD, TILE_WALKABLE, local_astar, local_astar_toward,
};
pub use hpa::{HpaGraph, PortalEdge, PortalKind, PortalNode, PortalStep, TravelMode};
pub use lru::BoundedLru;
