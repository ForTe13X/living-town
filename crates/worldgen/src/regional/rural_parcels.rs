//! P3.6 Quarter-section rural fields with hedgerows, windbreaks, fences, ditches, and irrigation.

use crate::{
    Feature, Point, Terrain, Tile,
    region::{LandUse, RegionAtlas},
    sample,
};

const PARCEL_CELL_M: i32 = 256;
const PARCEL_SALT: u64 = 0x3b71_9d2e_64c8_0a15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuralFeatureKind {
    Cropland,
    Hedgerow,
    Windbreak,
    Fence,
    FenceGate,
    Ditch,
    IrrigationChannel,
}

#[derive(Default)]
pub struct RuralParcelsPass {
    enabled: bool,
    seed: u64,
}

impl RuralParcelsPass {
    pub(crate) fn new(seed: u64, enabled: bool) -> Self {
        Self { enabled, seed }
    }

    pub fn role_at(&self, atlas: &RegionAtlas, point: Point) -> Option<RuralFeatureKind> {
        if !self.enabled || !atlas.is_unsettled_dry_ground(point) {
            return None;
        }
        let sample_at = atlas.sample(point)?;
        if !matches!(sample_at.land_use, LandUse::Cropland | LandUse::Pasture)
            || sample_at.road.is_some()
            || atlas.county_road(point)
        {
            return None;
        }
        let cx = point.x.div_euclid(PARCEL_CELL_M);
        let cy = point.y.div_euclid(PARCEL_CELL_M);
        let lx = point.x.rem_euclid(PARCEL_CELL_M);
        let ly = point.y.rem_euclid(PARCEL_CELL_M);
        let draw = sample(self.seed, PARCEL_SALT, cx, cy);
        if draw % 4 == 3 {
            return None;
        }

        // Quarter-section subdivision inside 256m x 256m rural cell (4 quadrants of 128m).
        let qx = lx % 128;
        let qy = ly % 128;
        let irrigated = (draw & 1) == 0 && sample_at.land_use == LandUse::Cropland;

        if qx == 0 || qy == 0 {
            // Ditch / hedgerow / windbreak / fence along quarter-section boundary.
            if (draw >> 4) & 3 == 0 && (qx == 0 && (16..112).contains(&qy)) {
                return Some(RuralFeatureKind::Windbreak);
            }
            if qy == 0 && (32..96).contains(&qx) {
                return Some(RuralFeatureKind::Hedgerow);
            }
            if qx == 64 || qy == 64 {
                return Some(RuralFeatureKind::FenceGate);
            }
            if (qx == 1 && (4..124).contains(&qy)) || (qy == 1 && (4..124).contains(&qx)) {
                return Some(RuralFeatureKind::Ditch);
            }
            return Some(if qx == 64 || qy == 64 {
                RuralFeatureKind::FenceGate
            } else {
                RuralFeatureKind::Fence
            });
        }
        if irrigated && (qy == 32 || qy == 96) && (8..120).contains(&qx) {
            return Some(RuralFeatureKind::IrrigationChannel);
        }
        if sample_at.land_use == LandUse::Cropland {
            Some(RuralFeatureKind::Cropland)
        } else {
            None
        }
    }

    pub fn tile_at(
        &self,
        _world: &super::RegionalWorld,
        _point: Point,
        _elevation_m: u16,
    ) -> Option<Tile> {
        // Rural parcel overlays apply on natural cropland/pasture tiles after district composition
        // via `apply_rural_feature` or direct `role_at` queries so roads/sites always take priority.
        None
    }

    pub fn apply_to_natural_tile(&self, atlas: &RegionAtlas, point: Point, base: Tile) -> Tile {
        if !self.enabled
            || base.feature.is_some()
            || !matches!(base.terrain, Terrain::Field | Terrain::Grass)
        {
            return base;
        }
        let Some(role) = self.role_at(atlas, point) else {
            return base;
        };
        Self::apply_role(role, base)
    }

    /// Bit-exact fast path reusing an already-fetched `RegionSample`, avoiding redundant
    /// `atlas.sample(point)` and `is_unsettled_dry_ground` calls on every tile.
    pub(crate) fn apply_to_natural_tile_with_sample(
        &self,
        atlas: &RegionAtlas,
        point: Point,
        sample_at: crate::region::RegionSample,
        base: Tile,
    ) -> Tile {
        if !self.enabled
            || base.feature.is_some()
            || !matches!(base.terrain, Terrain::Field | Terrain::Grass)
            || sample_at.settlement.is_some()
            || sample_at.road.is_some()
            || sample_at.water
            || !matches!(sample_at.land_use, LandUse::Cropland | LandUse::Pasture)
        {
            return base;
        }
        let cx = point.x.div_euclid(PARCEL_CELL_M);
        let cy = point.y.div_euclid(PARCEL_CELL_M);
        let lx = point.x.rem_euclid(PARCEL_CELL_M);
        let ly = point.y.rem_euclid(PARCEL_CELL_M);
        let draw = sample(self.seed, PARCEL_SALT, cx, cy);
        if draw % 4 == 3 {
            return base;
        }
        let qx = lx % 128;
        let qy = ly % 128;
        let irrigated = (draw & 1) == 0 && sample_at.land_use == LandUse::Cropland;
        let is_boundary = qx == 0 || qy == 0;
        let is_irrig = irrigated && (qy == 32 || qy == 96) && (8..120).contains(&qx);
        if !is_boundary && !is_irrig {
            if sample_at.land_use == LandUse::Cropland && base.terrain == Terrain::Field {
                return base;
            }
            if sample_at.land_use != LandUse::Cropland {
                return base;
            }
        }
        if !atlas.is_dry_ground(point) || atlas.county_road(point) {
            return base;
        }
        let role = if is_boundary {
            if (draw >> 4) & 3 == 0 && (qx == 0 && (16..112).contains(&qy)) {
                RuralFeatureKind::Windbreak
            } else if qy == 0 && (32..96).contains(&qx) {
                RuralFeatureKind::Hedgerow
            } else if qx == 64 || qy == 64 {
                RuralFeatureKind::FenceGate
            } else if (qx == 1 && (4..124).contains(&qy)) || (qy == 1 && (4..124).contains(&qx)) {
                RuralFeatureKind::Ditch
            } else {
                RuralFeatureKind::Fence
            }
        } else if is_irrig {
            RuralFeatureKind::IrrigationChannel
        } else {
            RuralFeatureKind::Cropland
        };
        Self::apply_role(role, base)
    }

    #[inline]
    fn apply_role(role: RuralFeatureKind, base: Tile) -> Tile {
        match role {
            RuralFeatureKind::Hedgerow | RuralFeatureKind::Windbreak => Tile {
                terrain: Terrain::Forest,
                ..base
            },
            RuralFeatureKind::Fence => Tile {
                feature: Some(Feature::Wall),
                ..base
            },
            RuralFeatureKind::FenceGate => Tile {
                feature: Some(Feature::Door),
                ..base
            },
            RuralFeatureKind::Ditch => Tile {
                terrain: Terrain::Sand,
                ..base
            },
            RuralFeatureKind::IrrigationChannel => Tile {
                terrain: Terrain::Water,
                ..base
            },
            RuralFeatureKind::Cropland => Tile {
                terrain: Terrain::Field,
                ..base
            },
        }
    }

    pub fn blocks_ground(&self, _point: Point) -> bool {
        false
    }

    pub fn reserves_habitat(&self, _point: Point) -> bool {
        false
    }
}
