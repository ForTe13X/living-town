//! Road-fed grain handling compounds paired with retained county farmsteads.
mod site;

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use crate::{ChunkCoord, Point, region::RoadClass, sample};

use super::{
    FarmsteadSite, RegionalWorld,
    roads::{Leg, bin_at as road_bin},
};

const SITE_ORDER: u64 = 0x4582_1c7d_faff_3d0b;
const TARGET_SITES: usize = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GrainTier {
    Compact,
    County,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GrainTile {
    Ground,
    Vehicle,
    Scale,
    Staff,
    Crop,
    Intake,
    Loadout,
    Silo,
    Tower,
}

impl GrainTile {
    pub const fn blocks(self) -> bool {
        matches!(
            self,
            Self::Intake | Self::Loadout | Self::Silo | Self::Tower
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GrainSilo {
    pub center: Point,
    pub radius: u8,
    /// Eave height in metres.
    pub height: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GrainStation {
    pub point: Point,
    pub stand: Point,
    /// With the same cardinal orientation as a furnishing slot.
    pub facing: u8,
    pub capacity: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GrainElevator {
    pub id: Point,
    pub farm: FarmsteadSite,
    /// The existing farm's adjacent crop strip supplies this outdoor reserve.
    pub field: Point,
    pub field_capacity: u16,
    /// The planted portions of the field, including the reserve address.
    pub field_rows: Vec<Point>,
    pub intake: GrainStation,
    pub loadout: GrainStation,
    /// Consecutive drive cells from one mouth to the other, including both
    /// retained county-road contacts.
    pub truck_route: Vec<Point>,
    pub entrance: Point,
    pub exit: Point,
    pub scale: Vec<Point>,
    /// Independent signed road-to-loadout walk.
    pub staff_route: Vec<Point>,
    pub intake_route: Vec<Point>,
    pub bins: Vec<GrainSilo>,
    pub tower: Point,
    pub inward: [i32; 2],
    pub tier: GrainTier,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct GrainChunk {
    tiles: BTreeMap<Point, (usize, GrainTile)>,
    sites: BTreeSet<usize>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct GrainAtlas {
    sites: Vec<GrainElevator>,
    chunks: FxHashMap<ChunkCoord, GrainChunk>,
}

impl GrainAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let seed = world.seed();
        let mut farms = world.farmsteads().to_vec();
        farms
            .sort_unstable_by_key(|farm| (sample(seed, SITE_ORDER, farm.id.x, farm.id.y), farm.id));
        let half_width = RoadClass::Local.half_width_metres();
        let mut atlas = Self::default();
        let mut idx = 0_usize;
        const BATCH_SIZE: usize = 16;
        while idx < farms.len() && atlas.sites.len() < TARGET_SITES {
            let end = (idx + BATCH_SIZE).min(farms.len());
            let batch = &farms[idx..end];
            let found = batch
                .par_iter()
                .enumerate()
                .find_map_first(|(rel_i, &farm)| {
                    world
                        .atlas()
                        .county_segments_in_road_bin(road_bin(farm.access))
                        .map(|segment| Leg {
                            from: segment.from,
                            to: segment.to,
                            half_width,
                        })
                        .filter(|leg| leg.covers(farm.access))
                        .find_map(|leg| site::fit(world, &atlas, farm, leg))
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

    fn insert(&mut self, plan: GrainElevator, cells: BTreeMap<Point, GrainTile>) {
        let index = self.sites.len();
        for (point, role) in cells {
            let projection = self.chunks.entry(point.chunk()).or_default();
            let old = projection.tiles.insert(point, (index, role));
            debug_assert!(old.is_none());
            projection.sites.insert(index);
        }
        self.sites.push(plan);
    }

    pub(super) fn sites(&self) -> &[GrainElevator] {
        &self.sites
    }

    pub(super) fn at(&self, point: Point) -> Option<(&GrainElevator, GrainTile)> {
        let &(index, role) = self.chunks.get(&point.chunk())?.tiles.get(&point)?;
        Some((&self.sites[index], role))
    }

    pub(super) fn in_chunk(&self, chunk: ChunkCoord) -> impl Iterator<Item = &GrainElevator> {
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
    use crate::Terrain;
    use crate::regional::GRAIN_ELEVATOR_REGION_GENERATOR_VERSION;

    #[test]
    fn fitted_grain_sites_keep_the_original_farms_and_open_routes() {
        let version = GRAIN_ELEVATOR_REGION_GENERATOR_VERSION;
        let seed = 83557;
        let old = RegionalWorld::with_version(seed, version - 1).unwrap();
        let world = RegionalWorld::with_version(seed, version).unwrap();
        assert_eq!(old.farmsteads(), world.farmsteads());
        assert!(old.grain_elevators().is_empty());

        let sites = world.grain_elevators();
        assert!(sites.len() >= 4, "only {} sites", sites.len());
        for tier in [GrainTier::Compact, GrainTier::County] {
            assert!(sites.iter().any(|site| site.tier == tier), "{tier:?}");
        }
        for site in sites {
            assert!(world.farmsteads().contains(&site.farm));
            assert_eq!(site.field_capacity, site.field_rows.len() as u16);
            assert!(site.field_rows.binary_search(&site.field).is_ok());
            assert_ne!(site.entrance, site.exit);
            assert_eq!(site.truck_route.first(), Some(&site.entrance));
            assert_eq!(site.truck_route.last(), Some(&site.exit));
            for mouth in [site.entrance, site.exit, site.staff_route[0]] {
                assert_eq!(world.tile(mouth), old.tile(mouth));
                assert!(world.atlas().county_road(mouth));
            }
            // A three-metre clear width covers the 2.3 m truck with room
            // for the cardinal turn raster's shoulders. Each contact joins
            // the adjacent stage on both sides of every centreline segment.
            for segment in site.truck_route.windows(2) {
                let [a, b] = [segment[0], segment[1]];
                let side = [a.y - b.y, b.x - a.x];
                for end in [a, b] {
                    for offset in [-1, 0, 1] {
                        let clear = Point::new(end.x + side[0] * offset, end.y + side[1] * offset);
                        assert_eq!(world.tile(clear).terrain, Terrain::Road);
                        assert!(!world.ground_detail_blocks_at(clear));
                    }
                }
            }
            for &point in &site.truck_route {
                let tile = world.tile(point);
                assert_eq!(tile.terrain, Terrain::Road);
                assert!(tile.walkable());
            }
            assert!(site.scale.iter().all(|&point| {
                world.grain_elevator_at(point) == Some((site, GrainTile::Scale))
            }));
            for (route, station) in [
                (&site.staff_route, site.loadout),
                (&site.intake_route, site.intake),
            ] {
                assert_eq!(route.last(), Some(&station.stand));
                assert_eq!(
                    station.point.x.abs_diff(station.stand.x)
                        + station.point.y.abs_diff(station.stand.y),
                    1
                );
                assert!(world.ground_detail_blocks_at(station.point));
                assert!(route.iter().all(|&point| {
                    world.tile(point).walkable() && !world.ground_detail_blocks_at(point)
                }));
            }
            for silo in &site.bins {
                assert_eq!(
                    world.grain_elevator_at(silo.center),
                    Some((site, GrainTile::Silo))
                );
                assert!(world.ground_detail_blocks_at(silo.center));
                let corner = Point::new(
                    silo.center.x + i32::from(silo.radius),
                    silo.center.y + i32::from(silo.radius),
                );
                assert!(world.grain_elevator_at(corner) != Some((site, GrainTile::Silo)));
                assert!(
                    world
                        .grain_elevators_in_chunk(silo.center.chunk())
                        .any(|s| s.id == site.id)
                );
            }
        }
    }
}
