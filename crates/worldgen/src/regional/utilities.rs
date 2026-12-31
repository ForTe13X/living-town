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

#[derive(Clone, Copy)]
enum Query {
    All,
    Obstacles,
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
        if !self.enabled {
            return false;
        }
        self.spacings
            .as_ref()
            .and_then(|sp| Self::evaluate_point(world, point, sp, Query::Obstacles))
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
                if let Some(u) = Self::evaluate_point(world, p, sp, Query::All) {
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
        Self::evaluate_point(world, point, sp, Query::All)
    }

    fn evaluate_point(
        world: &RegionalWorld,
        point: Point,
        sp: &UtilitySpacingsConfig,
        query: Query,
    ) -> Option<StreetUtility> {
        // The spacing schedule is independent of the terrain. Most addresses
        // cannot host a utility. In particular a step need not survey the
        // street and its neighbours to rule out a flush grate.
        let pole_step = sp.power_pole_m.max(8);
        let pole = point.y.rem_euclid(6) == 1 && point.x.rem_euclid(pole_step) == 0;
        let hydrant = point.x.rem_euclid(17) == 3 && point.y.rem_euclid(sp.hydrant_m.max(12)) == 2;
        let sign = point.y.rem_euclid(29) == 5 && point.x.rem_euclid(sp.road_sign_m.max(16)) == 4;
        let upright = pole || hydrant || sign;
        let include_road = matches!(query, Query::All);
        if !upright && !include_road {
            return None;
        }
        let manhole = include_road
            && point.x.rem_euclid(sp.manhole_m) == 0
            && point.y.rem_euclid(sp.manhole_m) == 0;
        let grate = include_road && (point.x + point.y).rem_euclid(sp.storm_grate_m) == 0;
        // A culvert takes precedence over an upright object on the same
        // shoulder. Keep that test for collision queries as well.
        let culvert = (point.x ^ point.y).rem_euclid(8) == 0;
        if !(upright || manhole || grate || culvert) || world.rail_reserves_point(point, 0.88) {
            return None;
        }
        let tile = world.unfitted_corner_tile(point);
        if tile.feature.is_some() || world.building_id_at(point).is_some() {
            return None;
        }
        let fixture = |kind, facing, connected_to| {
            Some(StreetUtility {
                point,
                kind,
                facing,
                connected_to,
            })
        };
        let neighbour =
            |[dx, dy]: [i32; 2]| world.unfitted_corner_tile(Point::new(point.x + dx, point.y + dy));
        if tile.terrain == Terrain::Road {
            if manhole {
                return fixture(UtilityKind::Manhole, 0, None);
            }
            if grate
                && let Some(facing) = crate::geom::CARDINAL
                    .iter()
                    .position(|&d| neighbour(d).terrain == Terrain::Pavement)
            {
                return fixture(UtilityKind::StormGrate, facing as u8, None);
            }
            return None;
        }
        if culvert
            && tile.terrain == Terrain::Grass
            && world.atlas().is_dry_ground(point)
            && crate::geom::CARDINAL
                .iter()
                .any(|&d| neighbour(d).terrain == Terrain::Bridge)
        {
            return fixture(UtilityKind::Culvert, 0, None);
        }
        if !matches!(tile.terrain, Terrain::Grass | Terrain::Pavement) {
            return None;
        }
        let (kind, connection) = if pole {
            let kind = if sample(world.seed(), UTILITY_SALT, point.x, point.y).is_multiple_of(5) {
                UtilityKind::Transformer
            } else {
                UtilityKind::PowerPole
            };
            (kind, Some(Point::new(point.x + pole_step, point.y)))
        } else if hydrant && tile.terrain == Terrain::Pavement {
            (UtilityKind::FireHydrant, None)
        } else if sign {
            (UtilityKind::RoadSign, None)
        } else {
            return None;
        };

        // Preserve the first road facing in cardinal order. A door in any
        // direction still vetoes a pole, hydrant or sign.
        let mut facing = None;
        for (i, &dir) in crate::geom::CARDINAL.iter().enumerate() {
            let next = neighbour(dir);
            if next.feature == Some(crate::Feature::Door) {
                return None;
            }
            if next.terrain == Terrain::Road && facing.is_none() {
                facing = Some(i as u8);
            }
        }
        let facing = facing?;
        if world.features.non_grid_towns && inside_non_grid_road_or_building(world, point) {
            return None;
        }
        fixture(kind, facing, connection)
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
