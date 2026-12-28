//! P3.5 Deterministic, collision-clear street utilities pass.

use crate::{CHUNK_SIZE, ChunkCoord, Point, Terrain, config::UtilitySpacingsConfig, sample};

use super::RegionalWorld;

const UTILITY_SALT: u64 = 0x8a31_57f4_d02c_9b17;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum UtilityKind {
    PowerPole,
    PowerLine,
    Transformer,
    FireHydrant,
    StormGrate,
    Manhole,
    Culvert,
    RoadSign,
}

impl UtilityKind {
    pub const fn blocks_ground(self) -> bool {
        matches!(
            self,
            Self::PowerPole | Self::Transformer | Self::FireHydrant | Self::RoadSign
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreetUtility {
    pub point: Point,
    pub kind: UtilityKind,
    pub facing: u8,
    pub connected_to: Option<Point>,
}

#[derive(Clone, Debug, Default)]
pub struct UtilitiesPass {
    enabled: bool,
    spacings: Option<UtilitySpacingsConfig>,
}

impl UtilitiesPass {
    pub(crate) fn new(enabled: bool, spacings: UtilitySpacingsConfig) -> Self {
        Self {
            enabled,
            spacings: Some(spacings),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn blocks_ground(&self, world: &RegionalWorld, point: Point) -> bool {
        self.at(world, point)
            .is_some_and(|u| u.kind.blocks_ground())
    }

    pub fn in_chunk(&self, world: &RegionalWorld, coord: ChunkCoord) -> Vec<StreetUtility> {
        if !self.enabled {
            return Vec::new();
        }
        let Some(sp) = &self.spacings else {
            return Vec::new();
        };
        let origin = coord.origin();
        let mut out = Vec::new();
        for dy in 0..CHUNK_SIZE {
            for dx in 0..CHUNK_SIZE {
                let p = Point::new(origin.x + dx, origin.y + dy);
                if let Some(u) = self.evaluate_point(world, p, sp) {
                    out.push(u);
                }
            }
        }
        out
    }

    pub fn at(&self, world: &RegionalWorld, point: Point) -> Option<StreetUtility> {
        if !self.enabled {
            return None;
        }
        let sp = self.spacings.as_ref()?;
        self.evaluate_point(world, point, sp)
    }

    fn evaluate_point(
        &self,
        world: &RegionalWorld,
        point: Point,
        sp: &UtilitySpacingsConfig,
    ) -> Option<StreetUtility> {
        if world.rail_reserves_point(point, 0.88) {
            return None;
        }
        let tile = world.unfitted_corner_tile(point);
        if tile.feature.is_some() || world.building_id_at(point).is_some() {
            return None;
        }

        // Flush road utilities: manholes, storm grates, culverts.
        if tile.terrain == Terrain::Road {
            if point.x.rem_euclid(sp.manhole_m) == 0 && point.y.rem_euclid(sp.manhole_m) == 0 {
                return Some(StreetUtility {
                    point,
                    kind: UtilityKind::Manhole,
                    facing: 0,
                    connected_to: None,
                });
            }
            // Storm grate on road edge adjacent to pavement.
            let near_curb = crate::geom::CARDINAL.iter().position(|&[dx, dy]| {
                world
                    .unfitted_corner_tile(Point::new(point.x + dx, point.y + dy))
                    .terrain
                    == Terrain::Pavement
            });
            if let Some(facing) = near_curb
                && (point.x + point.y).rem_euclid(sp.storm_grate_m) == 0
            {
                return Some(StreetUtility {
                    point,
                    kind: UtilityKind::StormGrate,
                    facing: facing as u8,
                    connected_to: None,
                });
            }
            return None;
        }

        // Bridge/river-adjacent culvert marker on shoulder.
        if tile.terrain == Terrain::Grass
            && world.atlas().is_dry_ground(point)
            && crate::geom::CARDINAL.iter().any(|&[dx, dy]| {
                world
                    .unfitted_corner_tile(Point::new(point.x + dx, point.y + dy))
                    .terrain
                    == Terrain::Bridge
            })
            && (point.x ^ point.y).rem_euclid(8) == 0
        {
            return Some(StreetUtility {
                point,
                kind: UtilityKind::Culvert,
                facing: 0,
                connected_to: None,
            });
        }

        // Upright sidewalk / roadside utilities (collision-clear: never in doorways or roads).
        if !matches!(tile.terrain, Terrain::Pavement | Terrain::Grass) {
            return None;
        }
        let adj_road = crate::geom::CARDINAL.iter().position(|&[dx, dy]| {
            let n = Point::new(point.x + dx, point.y + dy);
            world.unfitted_corner_tile(n).terrain == Terrain::Road
        });
        let road_dir = adj_road?;
        // Avoid placing upright utility in front of a door or driveway.
        let blocks_door = crate::geom::CARDINAL.iter().any(|&[dx, dy]| {
            world
                .unfitted_corner_tile(Point::new(point.x + dx, point.y + dy))
                .feature
                == Some(crate::Feature::Door)
        });
        if blocks_door {
            return None;
        }
        // In organic non-grid towns (`v400`), suppress legacy grid upright utilities that fall
        // inside non-grid roadway capsules or building OBBs (`#597` Phase A2).
        if world.features.non_grid_towns && inside_non_grid_road_or_building(world, point) {
            return None;
        }

        let facing = road_dir as u8;
        let pole_step = sp.power_pole_m.max(8);
        if point.x.rem_euclid(pole_step) == 0 && (point.y.rem_euclid(6) == 1) {
            let connected_to = Some(Point::new(point.x + pole_step, point.y));
            let kind = if sample(world.seed(), UTILITY_SALT, point.x, point.y).is_multiple_of(5) {
                UtilityKind::Transformer
            } else {
                UtilityKind::PowerPole
            };
            return Some(StreetUtility {
                point,
                kind,
                facing,
                connected_to,
            });
        }
        if tile.terrain == Terrain::Pavement
            && point.y.rem_euclid(sp.hydrant_m.max(12)) == 2
            && point.x.rem_euclid(17) == 3
        {
            return Some(StreetUtility {
                point,
                kind: UtilityKind::FireHydrant,
                facing,
                connected_to: None,
            });
        }
        if point.x.rem_euclid(sp.road_sign_m.max(16)) == 4 && point.y.rem_euclid(29) == 5 {
            return Some(StreetUtility {
                point,
                kind: UtilityKind::RoadSign,
                facing,
                connected_to: None,
            });
        }
        None
    }
}

fn inside_non_grid_road_or_building(world: &RegionalWorld, point: Point) -> bool {
    if world.point_blocked_by_non_grid_building(point, None)
        || world.non_grid_building_at_door_or_interior(point).is_some()
    {
        return true;
    }
    let px = f64::from(point.x) + 0.5;
    let pz = f64::from(point.y) + 0.5;
    let coord = point.chunk();
    for edge in world.non_grid_road_edges_iter_in_chunk(coord) {
        let lim = f64::from(edge.tier.half_width_m()) + 0.9;
        let lim2 = lim * lim;
        for seg in edge.points.windows(2) {
            let abx = seg[1][0] - seg[0][0];
            let abz = seg[1][1] - seg[0][1];
            let denom = abx * abx + abz * abz;
            let t = if denom <= 1e-9 {
                0.0
            } else {
                (((px - seg[0][0]) * abx + (pz - seg[0][1]) * abz) / denom).clamp(0.0, 1.0)
            };
            let dx = px - (seg[0][0] + abx * t);
            let dz = pz - (seg[0][1] + abz * t);
            if dx * dx + dz * dz < lim2 {
                return true;
            }
        }
    }
    for dy in -1..=1 {
        for dx in -1..=1 {
            for b in world.non_grid_buildings_in_chunk(ChunkCoord::new(coord.x + dx, coord.y + dy))
            {
                if b.use_kind != super::ParcelUse::PocketPark && b.contains_padded(px, pz, 0.85) {
                    return true;
                }
            }
        }
    }
    false
}
