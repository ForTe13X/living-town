//! Integrate rail into the same transportation survey as roads. Track
//! cannot create a road under itself. Water keeps its own elevation,
//! even below an operating train on a viaduct.
use super::{RailSegment, RailTileKind, SurfaceRailNetwork};
use crate::{
    Point, Terrain, Tile,
    regional::{BridgeSpan, RegionalWorld, bridges::BridgeIndex},
};

impl SurfaceRailNetwork {
    pub(in crate::regional) fn tracks(&self) -> &[RailSegment] {
        self.fitted.as_ref().map_or(&[], |r| &r.segments)
    }
    pub(in crate::regional) fn set_crossings(&mut self, crossings: BridgeIndex) {
        if let Some(plan) = self.fitted.as_mut() {
            plan.bridges = crossings;
        }
    }
    pub(in crate::regional) fn spans_in_window(
        &self,
        first: Point,
        last: Point,
    ) -> Vec<BridgeSpan> {
        self.fitted
            .as_ref()
            .map_or_else(Vec::new, |r| r.bridges.in_window(first, last))
    }
    pub(in crate::regional) fn near_deck(&self, p: Point) -> bool {
        self.fitted.as_ref().is_some_and(|r| r.bridges.near_deck(p))
    }
}

impl RegionalWorld {
    /// Look beneath the rail layer without consulting projected tiles,
    /// street furniture, parking or any other consumer of this decision.
    pub(in crate::regional) fn road_beneath_rail(&self, p: Point) -> bool {
        if self.point_inside_non_grid_vehicle_lane(p) {
            return true;
        }
        let Some(sample) = self.atlas().sample(p) else {
            return false;
        };
        let terrain = self
            .layer_registry
            .before_rail(self, p, sample.elevation_m)
            .filter(|tile| tile.terrain != Terrain::Floor)
            .unwrap_or_else(|| self.compose(p, sample, None))
            .terrain;
        if terrain == Terrain::Bridge {
            return true;
        }
        terrain == Terrain::Road && !self.street_footprint(p.chunk()).covers(p, terrain)
    }

    pub(in crate::regional) fn rail_ground_tile(&self, p: Point, elevation: u16) -> Option<Tile> {
        if self.surface_rail.fitted.is_none() {
            return self.surface_rail.tile_at(p, elevation);
        }
        let role = self.surface_rail.role_at(p)?;
        let station = self
            .surface_rail
            .stations()
            .iter()
            .any(|st| st.contains(p, 0));
        let terrain = if self.atlas().is_open_water(p) {
            Terrain::Water
        } else if !station && role != RailTileKind::Platform && self.road_beneath_rail(p) {
            Terrain::Road
        } else {
            Terrain::Pavement
        };
        Some(Tile {
            terrain,
            elevation: elevation.min(255) as u8,
            feature: None,
        })
    }
}
