//! Paired aggregate-recovery yards and precast works.
mod finishes;
mod layout;
mod site;

use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingPlan, ChunkCoord, Point, RoomKind,
    region::{RoadClass, SettlementKind},
    sample,
};

use super::{GrainStation, RegionalWorld, roads::Leg};

const ORDER: u64 = 0x0d75_6b18_56bf_65ca;
const TARGET_PAIRS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ConstructionKind {
    Reclamation,
    Precast,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ConstructionTier {
    Compact,
    Standard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ConstructionTile {
    Ground,
    Vehicle,
    Staff,
    Wall,
    Door,
    Room(RoomKind),
    Fixture(RoomKind),
    OutdoorFixture,
}

impl ConstructionTile {
    pub const fn blocks(self) -> bool {
        matches!(self, Self::Wall | Self::Fixture(_) | Self::OutdoorFixture)
    }

    pub const fn is_building(self) -> bool {
        matches!(
            self,
            Self::Wall | Self::Door | Self::Room(_) | Self::Fixture(_)
        )
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ConstructionFinish {
    GravelApron,
    CrusherPad,
    ServiceConcrete,
    PedestrianConcrete,
    TruckPavement,
    Drainage,
    Verge,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConstructionYard {
    /// Staff entrance and, for the precast hall, grade BuildingPlan key.
    pub id: Point,
    pub kind: ConstructionKind,
    pub tier: ConstructionTier,
    pub intake: GrainStation,
    pub machine: GrainStation,
    pub output: GrainStation,
    pub auxiliary: GrainStation,
    /// The work stand and rack in the precast hall's distinct curing room.
    pub curing: Option<GrainStation>,
    pub inward: [i32; 2],
    /// Inclusive equipment court or enclosed shell bounds.
    pub min: Point,
    pub max: Point,
    /// Roof eave in metres above grade, zero for the open yard.
    pub height: u8,
    pub entrance: Point,
    pub exit: Point,
    /// Grade contact on the truck route beside aggregate dispatch or receiving.
    pub dock: Point,
    pub truck_route: Vec<Point>,
    pub staff_route: Vec<Point>,
    pub operating_route: Vec<Point>,
    pub service_route: Vec<Point>,
    pub service_door: Option<Point>,
    pub building: Option<BuildingPlan>,
    finishes: finishes::FinishZones,
}

impl ConstructionYard {
    /// The outdoor finish for a cell owned by this yard. Pass the observed
    /// point and role from RegionalWorld::construction_at.
    pub fn finish(&self, point: Point, role: ConstructionTile) -> Option<ConstructionFinish> {
        use ConstructionFinish::*;
        let fallback = match role {
            ConstructionTile::Ground => GravelApron,
            ConstructionTile::Vehicle => return Some(TruckPavement),
            ConstructionTile::Staff => PedestrianConcrete,
            ConstructionTile::OutdoorFixture => ServiceConcrete,
            _ => return None,
        };
        Some(self.finishes.get(point).unwrap_or(fallback))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConstructionPair {
    pub reclamation: ConstructionYard,
    pub precast: ConstructionYard,
    /// Retained county pavement between the source exit and receiver entrance.
    pub haul_route: Vec<Point>,
}

impl ConstructionPair {
    fn yard(&self, kind: ConstructionKind) -> &ConstructionYard {
        match kind {
            ConstructionKind::Reclamation => &self.reclamation,
            ConstructionKind::Precast => &self.precast,
        }
    }
}

type YardCells = BTreeMap<Point, ConstructionTile>;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
struct Owner {
    index: usize,
    receiver: bool,
}

impl Owner {
    fn kind(self) -> ConstructionKind {
        if self.receiver {
            ConstructionKind::Precast
        } else {
            ConstructionKind::Reclamation
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ConstructionChunk {
    cells: BTreeMap<Point, (Owner, ConstructionTile)>,
    yards: BTreeSet<Owner>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ConstructionAtlas {
    pairs: Vec<ConstructionPair>,
    chunks: FxHashMap<ChunkCoord, ConstructionChunk>,
}

impl ConstructionAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let mut anchors: Vec<_> = world
            .atlas()
            .settlements()
            .iter()
            .filter(|town| town.kind >= SettlementKind::Town)
            .collect();
        anchors.sort_unstable_by_key(|town| (distance_sq(town.center, Point::new(0, 0)), town.id));

        const BIN_M: i32 = 4_096;
        let mut road_bins: FxHashMap<(i32, i32), Vec<(Leg, Point)>> = FxHashMap::default();
        for segment in world.atlas().county_segments() {
            let leg = Leg {
                from: segment.from,
                to: segment.to,
                half_width: RoadClass::Local.half_width_metres(),
            };
            let mid = Point::new((leg.from.x + leg.to.x) / 2, (leg.from.y + leg.to.y) / 2);
            road_bins
                .entry((mid.x.div_euclid(BIN_M), mid.y.div_euclid(BIN_M)))
                .or_default()
                .push((leg, mid));
        }

        let mut atlas = Self::default();
        let mut served = Vec::new();
        for town in anchors {
            if served
                .iter()
                .any(|&center| distance_sq(town.center, center) < 8_000_i64.pow(2))
            {
                continue;
            }
            let preferred = if atlas.pairs.len().is_multiple_of(2) {
                ConstructionTier::Compact
            } else {
                ConstructionTier::Standard
            };
            let outer_r = town.radius + 3_000;
            let min = i64::from(town.radius + 350).pow(2);
            let max = i64::from(outer_r).pow(2);
            let bx_lo = (town.center.x - outer_r).div_euclid(BIN_M);
            let bx_hi = (town.center.x + outer_r).div_euclid(BIN_M);
            let by_lo = (town.center.y - outer_r).div_euclid(BIN_M);
            let by_hi = (town.center.y + outer_r).div_euclid(BIN_M);
            let mut candidates = Vec::new();
            for by in by_lo..=by_hi {
                for bx in bx_lo..=bx_hi {
                    if let Some(bucket) = road_bins.get(&(bx, by)) {
                        for &(leg, mid) in bucket {
                            let distance = distance_sq(town.center, mid);
                            if (min..=max).contains(&distance) {
                                candidates.push((
                                    distance,
                                    sample(world.seed(), ORDER, mid.x, mid.y),
                                    (leg, mid),
                                ));
                            }
                        }
                    }
                }
            }
            candidates.sort_unstable_by_key(|&(distance, order, (leg, _))| {
                (distance, order, leg.from, leg.to)
            });
            candidates.truncate(12);
            if let Some(fit) =
                candidates
                    .par_iter()
                    .copied()
                    .find_map_first(|(_, _, (leg, mid))| {
                        site::fit_pair(world, &atlas, leg, mid, preferred)
                    })
            {
                atlas.insert(fit);
                served.push(town.center);
                if atlas.pairs.len() == TARGET_PAIRS {
                    break;
                }
            }
        }
        atlas
    }

    fn insert(&mut self, (pair, source, receiver): (ConstructionPair, YardCells, YardCells)) {
        let index = self.pairs.len();
        for (receiver, cells) in [(false, source), (true, receiver)] {
            let owner = Owner { index, receiver };
            for (point, role) in cells {
                let chunk = self.chunks.entry(point.chunk()).or_default();
                let replaced = chunk.cells.insert(point, (owner, role));
                debug_assert!(replaced.is_none());
                chunk.yards.insert(owner);
            }
        }
        self.pairs.push(pair);
    }

    pub(super) fn pairs(&self) -> &[ConstructionPair] {
        &self.pairs
    }

    pub(super) fn at(
        &self,
        point: Point,
    ) -> Option<(&ConstructionPair, &ConstructionYard, ConstructionTile)> {
        let &(owner, role) = self.chunks.get(&point.chunk())?.cells.get(&point)?;
        let pair = &self.pairs[owner.index];
        Some((pair, pair.yard(owner.kind()), role))
    }

    pub(super) fn in_chunk(
        &self,
        chunk: ChunkCoord,
    ) -> impl Iterator<Item = (&ConstructionPair, &ConstructionYard)> {
        self.chunks
            .get(&chunk)
            .into_iter()
            .flat_map(|chunk| &chunk.yards)
            .map(|owner| {
                let pair = &self.pairs[owner.index];
                (pair, pair.yard(owner.kind()))
            })
    }
}

fn distance_sq(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
