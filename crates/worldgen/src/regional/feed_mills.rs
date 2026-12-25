//! Road-served feed works connected to the existing grain network.
mod building;
pub(super) mod site;

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use crate::{BuildingPlan, ChunkCoord, Point, RoomKind, region::RoadClass, sample};

use super::{
    GrainStation, RegionalWorld,
    roads::{Leg, bin_at as road_bin},
};

const SITE_ORDER: u64 = 0x1b41_a66f_9cab_4563;
const TARGET_MILLS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FeedTier {
    Compact,
    County,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FeedZone {
    Receiving,
    Process,
    Dispatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FeedVolume {
    /// Inclusive world tile bounds.
    pub min: Point,
    pub max: Point,
    /// Roof eave in metres above the grade floor.
    pub height: u8,
    pub zone: FeedZone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FeedEquipmentKind {
    CornWeigher,
    SoyWeigher,
    Hammermill,
    Mixer,
    PelletPress,
    Packout,
    IngredientBin,
    FinishedStack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FeedEquipment {
    pub point: Point,
    pub facing: u8,
    pub kind: FeedEquipmentKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FeedTile {
    Ground,
    Vehicle,
    Staff,
    Wall,
    Door,
    Room(RoomKind),
    Fixture(RoomKind),
}

impl FeedTile {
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
pub struct FeedMill {
    /// Staff entrance and normal BuildingPlan key.
    pub id: Point,
    /// The retained grain elevator that supplies this mill.
    pub source: Point,
    pub corn: GrainStation,
    pub meal: GrainStation,
    pub process: GrainStation,
    pub finished: GrainStation,
    /// Separate upstream meal lot available to incoming freight.
    pub external_meal_capacity: u16,
    /// Unchanged county pavement between the elevator exit and mill entrance.
    pub delivery_route: Vec<Point>,
    pub entrance: Point,
    pub exit: Point,
    pub truck_route: Vec<Point>,
    pub corn_truck: Point,
    pub meal_truck: Point,
    pub finished_truck: Point,
    pub staff_route: Vec<Point>,
    /// Grade working route via both intake stations, grinder, mixer, press, and packout.
    pub operating_route: Vec<Point>,
    pub receiving_doors: [Point; 2],
    pub dispatch_door: Point,
    pub building: BuildingPlan,
    pub volumes: [FeedVolume; 3],
    pub equipment: Vec<FeedEquipment>,
    pub inward: [i32; 2],
    pub tier: FeedTier,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct FeedChunk {
    tiles: BTreeMap<Point, (usize, FeedTile)>,
    sites: BTreeSet<usize>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct FeedAtlas {
    sites: Vec<FeedMill>,
    chunks: FxHashMap<ChunkCoord, FeedChunk>,
}

impl FeedAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let mut sources: Vec<_> = world.grain_elevators().iter().collect();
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
        while idx < sources.len() && atlas.sites.len() < TARGET_MILLS {
            let end = (idx + BATCH_SIZE).min(sources.len());
            let batch = &sources[idx..end];
            let found = batch
                .par_iter()
                .enumerate()
                .find_map_first(|(rel_i, &source)| {
                    world
                        .atlas()
                        .county_segments_in_road_bin(road_bin(source.farm.access))
                        .map(|segment| Leg {
                            from: segment.from,
                            to: segment.to,
                            half_width,
                        })
                        .find_map(|road| {
                            (road.covers(source.farm.access)
                                && road.covers(source.entrance)
                                && road.covers(source.exit))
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

    fn insert(&mut self, plan: FeedMill, cells: BTreeMap<Point, FeedTile>) {
        let index = self.sites.len();
        for (point, role) in cells {
            let projection = self.chunks.entry(point.chunk()).or_default();
            let old = projection.tiles.insert(point, (index, role));
            debug_assert!(old.is_none());
            projection.sites.insert(index);
        }
        self.sites.push(plan);
    }

    pub(super) fn sites(&self) -> &[FeedMill] {
        &self.sites
    }

    pub(super) fn at(&self, point: Point) -> Option<(&FeedMill, FeedTile)> {
        let &(index, role) = self.chunks.get(&point.chunk())?.tiles.get(&point)?;
        Some((&self.sites[index], role))
    }

    pub(super) fn in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &FeedMill> {
        self.chunks
            .get(&chunk)
            .into_iter()
            .flat_map(|plan| &plan.sites)
            .map(|&index| &self.sites[index])
    }
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::{Terrain, storeys::StoreyPosition};

    fn consecutive(route: &[Point]) -> bool {
        route
            .windows(2)
            .all(|pair| pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1)
    }

    #[test]
    fn feed_wings_fit_existing_grain_roads_and_reachable_operating_sides() {
        let world = RegionalWorld::with_version(42, 158).unwrap();
        let atlas = FeedAtlas::fit(&world);
        assert!(atlas.sites().len() >= 4);
        assert!(atlas.sites().iter().any(|s| s.tier == FeedTier::Compact));
        assert!(atlas.sites().iter().any(|s| s.tier == FeedTier::County));
        let mut sources = BTreeSet::new();
        for mill in atlas.sites() {
            assert!(sources.insert(mill.source));
            let source = world.grain_elevator(mill.source).unwrap();
            assert_eq!(mill.delivery_route.first(), Some(&source.exit));
            assert_eq!(mill.delivery_route.last(), Some(&mill.entrance));
            for &point in &mill.delivery_route {
                assert!(atlas.at(point).is_none());
                assert!(world.atlas().county_road(point));
                assert_eq!(world.tile(point).terrain, Terrain::Road);
            }
            for route in [
                &mill.delivery_route,
                &mill.truck_route,
                &mill.staff_route,
                &mill.operating_route,
            ] {
                assert!(consecutive(route));
                assert!(route.windows(2).all(|pair| {
                    let grade = |p| world.atlas().sample(p).unwrap().elevation_m;
                    grade(pair[0]).abs_diff(grade(pair[1])) <= 1
                }));
            }
            assert_eq!(mill.truck_route.first(), Some(&mill.entrance));
            assert_eq!(mill.truck_route.last(), Some(&mill.exit));
            assert_ne!(mill.entrance, mill.exit);
            assert_eq!(mill.staff_route.last(), mill.operating_route.first());
            let stop_index = |point| mill.truck_route.iter().position(|p| *p == point).unwrap();
            let stops = [mill.corn_truck, mill.meal_truck, mill.finished_truck].map(stop_index);
            assert!(stops[0] < stops[1] && stops[1] < stops[2]);
            for pair in mill.truck_route.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                let perpendicular = [a.y - b.y, b.x - a.x];
                for end in [a, b] {
                    for offset in [-1, 0, 1] {
                        let p = Point::new(
                            end.x + perpendicular[0] * offset,
                            end.y + perpendicular[1] * offset,
                        );
                        if let Some((owner, role)) = atlas.at(p) {
                            assert_eq!(owner.id, mill.id);
                            assert_eq!(role, FeedTile::Vehicle);
                        } else {
                            assert_eq!(world.tile(p).terrain, Terrain::Road);
                        }
                    }
                }
            }
            let interior = mill.building.resolved_storeys.as_deref().unwrap();
            let reachable = interior.reachable_cells(
                StoreyPosition {
                    level: 0,
                    point: mill.id,
                },
                |_| true,
            );
            for door in mill.receiving_doors.into_iter().chain([mill.dispatch_door]) {
                assert_eq!(atlas.at(door).map(|(_, role)| role), Some(FeedTile::Door));
                assert!(reachable.contains(&StoreyPosition {
                    point: door,
                    level: 0
                }));
            }
            for station in [mill.corn, mill.meal, mill.process, mill.finished] {
                assert!(
                    atlas
                        .at(station.point)
                        .is_some_and(|(_, role)| role.blocks())
                );
                assert!(reachable.contains(&StoreyPosition {
                    point: station.stand,
                    level: 0
                }));
                assert!(mill.operating_route.contains(&station.stand));
            }
            assert_eq!(mill.building.door, mill.id);
            assert!(mill.volumes[1].height > mill.volumes[0].height);
            assert!(mill.volumes[1].height > mill.volumes[2].height);
        }
    }
}
