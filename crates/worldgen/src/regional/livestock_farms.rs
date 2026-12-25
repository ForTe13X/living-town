//! Road-served grow–finish barns that draw feed from established mills.
mod building;
mod site;

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use crate::{BuildingPlan, ChunkCoord, Point, RoomKind, region::RoadClass, sample};

use super::{
    GrainStation, RegionalWorld,
    roads::{Leg, bin_at as road_bin},
};

const SITE_ORDER: u64 = 0x6a05_bd7a_8cee_47d6;
const TARGET_FARMS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LivestockTier {
    Compact,
    County,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivestockVolume {
    /// Inclusive world tile bounds of the barn.
    pub min: Point,
    pub max: Point,
    /// Eave height in metres above the grade floor.
    pub height: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivestockFence {
    pub point: Point,
    /// The rail has a segment along the east–west axis.
    pub x_axis: bool,
    /// The rail has a segment along the north–south axis.
    pub y_axis: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivestockPen {
    /// Stable pen key at the gate on the central staff aisle.
    pub id: Point,
    pub gate: Point,
    /// Neighbouring clear point of the central staff aisle.
    pub aisle: Point,
    pub cells: Vec<Point>,
    pub fence: Vec<Point>,
    pub feeder: GrainStation,
    pub drinker: GrainStation,
    /// Clear interior available to the herd, including both working sides.
    pub animal_cells: Vec<Point>,
    /// Disjoint two-cell tracks, with the feeder and drinker on the first two.
    pub animal_tracks: Vec<Vec<Point>>,
    /// Wet rear strip for a durable slatted floor treatment.
    pub slatted_cells: Vec<Point>,
    pub herd_size: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivestockHandling {
    pub gate: Point,
    pub door: Point,
    pub stand: Point,
    pub truck: Point,
    /// Handler route between the central aisle and the load-out threshold.
    pub route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LivestockTile {
    Ground,
    Vehicle,
    Staff,
    Wall,
    Door,
    Fence,
    Gate,
    Room(RoomKind),
    Fixture(RoomKind),
}

impl LivestockTile {
    pub const fn blocks(self) -> bool {
        matches!(self, Self::Wall | Self::Fence | Self::Fixture(_))
    }

    pub const fn is_building(self) -> bool {
        matches!(
            self,
            Self::Wall | Self::Door | Self::Fence | Self::Gate | Self::Room(_) | Self::Fixture(_)
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LivestockFarm {
    /// Staff entrance and ordinary building key.
    pub id: Point,
    /// Source feed mill key.
    pub source: Point,
    pub feed: GrainStation,
    pub feed_door: Point,
    pub feed_truck: Point,
    /// Side apron, freight threshold, working side, and connection to the aisle.
    pub feed_route: Vec<Point>,
    /// Preserved county asphalt from the source mill exit to this farm entrance.
    pub delivery_route: Vec<Point>,
    pub entrance: Point,
    pub exit: Point,
    pub truck_route: Vec<Point>,
    pub staff_route: Vec<Point>,
    pub aisle: Vec<Point>,
    pub pens: Vec<LivestockPen>,
    pub fences: Vec<LivestockFence>,
    pub handling: Option<LivestockHandling>,
    pub building: BuildingPlan,
    pub volume: LivestockVolume,
    pub inward: [i32; 2],
    pub tier: LivestockTier,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct LivestockChunk {
    tiles: BTreeMap<Point, (usize, LivestockTile)>,
    sites: BTreeSet<usize>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct LivestockAtlas {
    sites: Vec<LivestockFarm>,
    chunks: FxHashMap<ChunkCoord, LivestockChunk>,
}

impl LivestockAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let mut sources: Vec<_> = world.feed_mills().iter().collect();
        sources.sort_unstable_by_key(|source| {
            (
                sample(world.seed(), SITE_ORDER, source.id.x, source.id.y),
                source.id,
            )
        });
        let half_width = RoadClass::Local.half_width_metres();
        let mut atlas = Self::default();
        let mut idx = 0_usize;
        const BATCH_SIZE: usize = 4;
        while idx < sources.len() && atlas.sites.len() < TARGET_FARMS {
            let end = (idx + BATCH_SIZE).min(sources.len());
            let batch = &sources[idx..end];
            let found = batch
                .par_iter()
                .enumerate()
                .find_map_first(|(rel_i, &source)| {
                    world
                        .atlas()
                        .county_segments_in_road_bin(road_bin(source.exit))
                        .map(|segment| Leg {
                            from: segment.from,
                            to: segment.to,
                            half_width,
                        })
                        .find_map(|road| {
                            (road.covers(source.entrance) && road.covers(source.exit))
                                .then(|| site::fit(world, &atlas, source, road))
                                .flatten()
                        })
                        .map(|res| (rel_i, res))
                });
            if let Some((rel_i, (plan, cells))) = found {
                idx += rel_i + 1;
                atlas.insert(plan, cells);
            } else {
                idx = end;
            }
        }
        atlas
    }

    fn insert(&mut self, plan: LivestockFarm, cells: BTreeMap<Point, LivestockTile>) {
        let index = self.sites.len();
        for (point, role) in cells {
            let projection = self.chunks.entry(point.chunk()).or_default();
            let old = projection.tiles.insert(point, (index, role));
            debug_assert!(old.is_none());
            projection.sites.insert(index);
        }
        self.sites.push(plan);
    }

    pub(super) fn sites(&self) -> &[LivestockFarm] {
        &self.sites
    }

    pub(super) fn at(&self, point: Point) -> Option<(&LivestockFarm, LivestockTile)> {
        let &(index, role) = self.chunks.get(&point.chunk())?.tiles.get(&point)?;
        Some((&self.sites[index], role))
    }

    pub(super) fn in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &LivestockFarm> {
        self.chunks
            .get(&chunk)
            .into_iter()
            .flat_map(|plan| &plan.sites)
            .map(|&index| &self.sites[index])
    }
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
