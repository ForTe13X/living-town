//! Mechanical oilseed presses on reserved county-road parcels.
mod interior;
mod site;

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use crate::{BuildingPlan, ChunkCoord, Point, RoomKind, region::RoadClass, sample};

use super::{
    GrainStation, RegionalWorld,
    roads::{Leg, bin_at as road_bin},
};

const SITE_ORDER: u64 = 0x38a7_5628_9cbc_5821;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum OilseedTier {
    Compact,
    Expanded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum OilseedTile {
    Ground,
    Crop,
    Vehicle,
    Staff,
    Wall,
    Door,
    Room(RoomKind),
    Fixture(RoomKind),
}

impl OilseedTile {
    pub const fn blocks(self) -> bool {
        matches!(self, Self::Wall | Self::Fixture(_))
    }

    pub const fn is_building(self) -> bool {
        matches!(
            self,
            Self::Wall | Self::Door | Self::Room(_) | Self::Fixture(_)
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OilseedPress {
    /// Staff entrance and grade BuildingPlan key.
    pub id: Point,
    pub mill: Point,
    pub raw: GrainStation,
    pub press: GrainStation,
    pub meal: GrainStation,
    pub oil: GrainStation,
    /// Retained county pavement from this press's exit to the named mill.
    pub delivery_route: Vec<Point>,
    pub entrance: Point,
    pub exit: Point,
    pub truck_route: Vec<Point>,
    pub receiving_truck: Point,
    pub dispatch_truck: Point,
    /// Separate pedestrian spur from the county road to the working aisle.
    pub staff_route: Vec<Point>,
    pub operating_route: Vec<Point>,
    pub receiving_door: Point,
    pub dispatch_door: Point,
    /// Handling routes connect each bay's working stand to its loading apron.
    pub receiving_route: Vec<Point>,
    pub dispatch_route: Vec<Point>,
    /// The arable strip that supports the press's initial raw lot.
    pub crop: Vec<Point>,
    pub building: BuildingPlan,
    pub inward: [i32; 2],
    /// Inclusive shell bounds along the world axes.
    pub min: Point,
    pub max: Point,
    /// Shell height in metres above grade.
    pub height: u8,
    pub tier: OilseedTier,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct OilseedChunk {
    tiles: BTreeMap<Point, (usize, OilseedTile)>,
    sites: BTreeSet<usize>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct OilseedAtlas {
    sites: Vec<OilseedPress>,
    chunks: FxHashMap<ChunkCoord, OilseedChunk>,
}

impl OilseedAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut mills: Vec<_> = world.feed_mills().iter().collect();
        mills.sort_unstable_by_key(|mill| {
            (
                sample(world.seed(), SITE_ORDER, mill.id.x, mill.id.y),
                mill.id,
            )
        });
        let half_width = RoadClass::Local.half_width_metres();
        let mut atlas = Self::default();
        for mill in mills {
            if let Some((press, cells)) = world
                .atlas()
                .county_segments_in_road_bin(road_bin(mill.exit))
                .map(|segment| Leg {
                    from: segment.from,
                    to: segment.to,
                    half_width,
                })
                .find_map(|road| {
                    if !road.covers(mill.entrance) || !road.covers(mill.exit) {
                        return None;
                    }
                    site::fit(world, &atlas, mill, road)
                })
            {
                atlas.insert(press, cells);
            }
        }
        atlas
    }

    fn insert(&mut self, site: OilseedPress, cells: BTreeMap<Point, OilseedTile>) {
        let index = self.sites.len();
        for (point, role) in cells {
            let chunk = self.chunks.entry(point.chunk()).or_default();
            let previous = chunk.tiles.insert(point, (index, role));
            debug_assert!(previous.is_none());
            chunk.sites.insert(index);
        }
        self.sites.push(site);
    }

    pub(super) fn sites(&self) -> &[OilseedPress] {
        &self.sites
    }

    pub(super) fn at(&self, point: Point) -> Option<(&OilseedPress, OilseedTile)> {
        let &(index, role) = self.chunks.get(&point.chunk())?.tiles.get(&point)?;
        Some((&self.sites[index], role))
    }

    pub(super) fn in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &OilseedPress> {
        self.chunks
            .get(&chunk)
            .into_iter()
            .flat_map(|plan| &plan.sites)
            .map(|&index| &self.sites[index])
    }
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
