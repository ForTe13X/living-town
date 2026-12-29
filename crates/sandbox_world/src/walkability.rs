//! Terrain slope walkability, bridge traversal, foundation access, and water-table checks.

mod costs;
mod ground;
pub(crate) use costs::WalkingCosts;
pub(crate) use ground::GroundLink;

use crate::{Sandbox, WorldSource};
use worldgen::{
    Feature, Point, Terrain,
    regional::{BridgeSpan, FoundationKind, ParcelPad},
    storeys::FloorEdgeKind,
};

/// Maximum elevation delta in centimetres permitted for a single 1 m cardinal step
/// on unassisted natural terrain (~24.2 deg / 450 permille, aligned with
/// `worldgen::region::ROCK_CLIFF_SLOPE_PERMILLE = 420`).
pub const MAX_WALKABLE_GRADE_CM: i32 = 45;

/// Maximum step delta in centimetres permitted across a `SteppedSkirt` foundation
/// transition perimeter.
pub const STEPPED_SKIRT_MAX_GRADE_CM: i32 = 120;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TerrainStepKind {
    Normal,
    Bridge,
    ExteriorStairOrRamp,
    SteppedSkirt,
    InteriorFloorOrDoor,
    RoadCorridor,
}

/// Pure slope-grade check for a 1 m cardinal step between two elevations in centimetres.
pub const fn is_walkable_grade_cm(rise_cm: i32) -> bool {
    rise_cm.abs() <= MAX_WALKABLE_GRADE_CM
}

/// Evaluates whether a cardinal ground step is permitted given elevation, step context,
/// water-table flooding, and bridge coverage.
pub(crate) const fn evaluate_step_grade(
    from_cm: i32,
    to_cm: i32,
    kind: TerrainStepKind,
    to_flooded: bool,
    to_bridged: bool,
) -> bool {
    if to_flooded && !to_bridged {
        return false;
    }
    match kind {
        TerrainStepKind::Bridge
        | TerrainStepKind::ExteriorStairOrRamp
        | TerrainStepKind::InteriorFloorOrDoor
        | TerrainStepKind::RoadCorridor => true,
        TerrainStepKind::SteppedSkirt => {
            from_cm.abs_diff(to_cm) <= STEPPED_SKIRT_MAX_GRADE_CM as u32
        }
        TerrainStepKind::Normal => is_walkable_grade_cm(to_cm.saturating_sub(from_cm)),
    }
}

/// Returns `true` when `point` lies on the bridge deck or within its `RAMP_LENGTH`
/// longitudinal approach zone.
pub(crate) fn bridge_deck_or_ramp_covers(span: BridgeSpan, point: Point) -> bool {
    if span.covers_tile(point) {
        return true;
    }
    let dx = span.end[0] - span.start[0];
    let dy = span.end[1] - span.start[1];
    let length = dx.hypot(dy);
    if length <= 1.0e-6 {
        return false;
    }
    let dir_x = dx / length;
    let dir_y = dy / length;
    let rel_x = f64::from(point.x) - span.start[0];
    let rel_y = f64::from(point.y) - span.start[1];
    let along = rel_x * dir_x + rel_y * dir_y;
    let lateral = (rel_x * dir_y - rel_y * dir_x).abs();
    along >= -BridgeSpan::RAMP_LENGTH
        && along <= length + BridgeSpan::RAMP_LENGTH
        && lateral <= span.half_width + 0.5
}

fn collect_pads_for_step(
    region: &worldgen::regional::RegionalWorld,
    from: Point,
    to: Point,
) -> Vec<ParcelPad> {
    let from_chunk = from.chunk();
    let mut pads = region.parcel_pads_in_chunk(from_chunk);
    let to_chunk = to.chunk();
    if to_chunk != from_chunk {
        for pad in region.parcel_pads_in_chunk(to_chunk) {
            if !pads.iter().any(|p| p.building_id == pad.building_id) {
                pads.push(pad);
            }
        }
    }
    pads
}

impl Sandbox {
    /// Returns whether ground terrain geometry, slope grade, water table, bridges,
    /// and foundation stairs/ramps permit a 1 m cardinal step from `from` to `to`.
    ///
    /// On upper storeys (`player_level != 0`), delegates to storey walkability and
    /// edge boundaries.
    pub fn can_step_terrain(&self, from: Point, to: Point) -> bool {
        self.terrain_step_without_stretcher(from, to)
    }

    /// Checks whether `point` is covered by any trunk, rural county, or `CableStayedCrossing`
    /// `BridgeSpan` / deck footprint, or carries `Terrain::Bridge`.
    pub(crate) fn is_bridge_tile(&self, point: Point) -> bool {
        if self.base_tile(point).terrain == Terrain::Bridge {
            return true;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        !region.features().non_grid_towns && region.bridge_at(point).is_some()
    }
    pub(crate) fn is_citadel_graded_surface(&self, point: Point) -> bool {
        matches!(self.worldgen(), crate::WorldSource::Region(region) if region.is_citadel_graded_surface(point))
    }

    /// Evaluates terrain slope, bridge ramp transitions, foundation stairs/ramps/skirts,
    /// and water-table blocking for ground-level (`level == 0`) cardinal steps.
    pub(crate) fn terrain_grade_allows_step(&self, from: Point, to: Point) -> bool {
        if !from.in_bounds() || !to.in_bounds() {
            return false;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            // Expedition worlds are flat outside authored buildings.
            return true;
        };

        if let Some(passable) = region.deck_step(from, to) {
            return passable;
        }
        let from_tile = self.tile(from);
        let to_tile = self.tile(to);
        // The fitted deck query above covers the entire modern crossing,
        // including its widened approaches. Only legacy spans need a second lookup.
        let legacy = |p| {
            if region.features().non_grid_towns {
                None
            } else {
                region.bridge_at(p)
            }
        };
        let from_bridge = legacy(from);
        let to_bridge = legacy(to);
        let from_bridged = from_tile.terrain == Terrain::Bridge || from_bridge.is_some();
        let to_bridged = to_tile.terrain == Terrain::Bridge || to_bridge.is_some();

        let pcg_v2 = region.features().pcg_v2;
        let to_flooded = if pcg_v2 {
            region.water_table_depth_cm(to) <= 0
        } else {
            to_tile.terrain == Terrain::Water
        };

        // Crossing along a bridge deck (trunk or rural county).
        if from_bridged && to_bridged {
            return evaluate_step_grade(0, 0, TerrainStepKind::Bridge, to_flooded, true);
        }

        // Entering or exiting a bridge via road, pavement, dry riverbank approach, or longitudinal ramp.
        if from_bridged && !to_bridged {
            let ramp_or_road = matches!(
                to_tile.terrain,
                Terrain::Road | Terrain::Pavement | Terrain::Grass | Terrain::Field | Terrain::Sand
            ) || from_bridge
                .is_some_and(|span| bridge_deck_or_ramp_covers(span, to))
                || self.is_bridge_tile(from);
            if ramp_or_road && to_tile.terrain != Terrain::Water {
                return evaluate_step_grade(0, 0, TerrainStepKind::Bridge, to_flooded, false);
            }
        }
        if !from_bridged && to_bridged {
            let ramp_or_road = matches!(
                from_tile.terrain,
                Terrain::Road | Terrain::Pavement | Terrain::Grass | Terrain::Field | Terrain::Sand
            ) || to_bridge
                .is_some_and(|span| bridge_deck_or_ramp_covers(span, from))
                || self.is_bridge_tile(to);
            if ramp_or_road && from_tile.terrain != Terrain::Water {
                return evaluate_step_grade(0, 0, TerrainStepKind::Bridge, to_flooded, true);
            }
        }

        // Preserve exact v215 baseline walkability parity (v215 has legacy 43 m floodplain
        // steps in `elevation()`).
        if !pcg_v2 {
            return true;
        }

        // In v300+, flooded / surface-water-table cells block walking unless bridged.
        if to_flooded && !to_bridged {
            return false;
        }

        // Check sideways bridge deck drops when stepping off/onto a deck away from a road ramp.
        if from_bridged ^ to_bridged {
            let bridge_pt = if from_bridged { from } else { to };
            let ground_pt = if from_bridged { to } else { from };
            let deck_cm = region
                .ground_patch(bridge_pt.chunk(), self.pinned_legacy_building())
                .bridge(f64::from(bridge_pt.x), f64::from(bridge_pt.y))
                .map_or_else(
                    || region.height_cm(bridge_pt) + 90,
                    |c| (c.height_m * 100.).round() as i32,
                );
            return evaluate_step_grade(
                deck_cm,
                region.height_cm(ground_pt),
                TerrainStepKind::Normal,
                to_flooded,
                to_bridged,
            );
        }

        let from_cm = region.height_cm(from);
        let to_cm = region.height_cm(to);

        // Building floors, non-grid building doors/interiors, and doorway thresholds are flat/graded locally.
        if (from_tile.terrain == Terrain::Floor && to_tile.terrain == Terrain::Floor)
            || self.is_non_grid_door_or_interior(from)
            || self.is_non_grid_door_or_interior(to)
            || matches!(
                self.floor_edge(from, to, 0).map(|e| e.kind),
                Some(FloorEdgeKind::Door { .. })
            )
            || from_tile.feature == Some(Feature::Door)
            || to_tile.feature == Some(Feature::Door)
        {
            return evaluate_step_grade(
                from_cm,
                to_cm,
                TerrainStepKind::InteriorFloorOrDoor,
                to_flooded,
                to_bridged,
            );
        }

        // A continuous finished walk carries the pedestrian over the DEM.
        // Compare the walking surfaces, including their steps. At the edge
        // of a platform the normal access and foundation rules still apply.
        let finish = |p: Point| {
            let sample = region.sample_plaza_or_terrace_surface([p.x as f32, p.y as f32]);
            (sample.walkable && sample.kind != worldgen::PlazaSurfaceKind::FlatTerrain)
                .then_some((sample.surface_y * 100.).round() as i32)
        };
        if let Some(a) = finish(from)
            && let Some(b) = finish(to)
        {
            return evaluate_step_grade(a, b, TerrainStepKind::Normal, to_flooded, to_bridged);
        }

        // Parcel pads: exterior stairs/ramps, stepped foundation skirts, and retaining walls.
        let pads = collect_pads_for_step(region, from, to);
        for pad in &pads {
            if self.is_suppressed_legacy_building_id(pad.building_id) {
                continue;
            }
            if pad.access.as_ref().is_some_and(|a| a.covers_step(from, to)) {
                return evaluate_step_grade(
                    from_cm,
                    to_cm,
                    TerrainStepKind::ExteriorStairOrRamp,
                    to_flooded,
                    to_bridged,
                );
            }
            if pad.contains_pad(from) && pad.contains_pad(to) {
                return evaluate_step_grade(
                    pad.pad_cm,
                    pad.pad_cm,
                    TerrainStepKind::InteriorFloorOrDoor,
                    to_flooded,
                    to_bridged,
                );
            }
        }
        for pad in &pads {
            if self.is_suppressed_legacy_building_id(pad.building_id) {
                continue;
            }
            if pad.foundation_kind == FoundationKind::SteppedSkirt && pad.covers_step(from, to) {
                return evaluate_step_grade(
                    from_cm,
                    to_cm,
                    TerrainStepKind::SteppedSkirt,
                    to_flooded,
                    to_bridged,
                );
            }
            if pad.foundation_kind == FoundationKind::RetainingWall
                && (pad.contains_pad(from) ^ pad.contains_pad(to))
            {
                let eff_from = if pad.contains_pad(from) {
                    pad.pad_cm
                } else {
                    from_cm
                };
                let eff_to = if pad.contains_pad(to) {
                    pad.pad_cm
                } else {
                    to_cm
                };
                return evaluate_step_grade(
                    eff_from,
                    eff_to,
                    TerrainStepKind::Normal,
                    to_flooded,
                    to_bridged,
                );
            }
        }

        // Graded road corridors, non-grid paved vehicle lanes, and Alpine Citadel switchbacks
        // maintain drivable/walkable engineered grades (still rejecting flooded unbridged cells).
        if self.is_citadel_graded_surface(from) && self.is_citadel_graded_surface(to) {
            return evaluate_step_grade(
                from_cm,
                to_cm,
                TerrainStepKind::RoadCorridor,
                to_flooded,
                to_bridged,
            );
        }
        let from_engineered_road = matches!(from_tile.terrain, Terrain::Road | Terrain::Bridge)
            || self.point_on_non_grid_road_surface(from);
        let to_engineered_road = matches!(to_tile.terrain, Terrain::Road | Terrain::Bridge)
            || self.point_on_non_grid_road_surface(to);
        if from_engineered_road && to_engineered_road {
            return evaluate_step_grade(
                from_cm,
                to_cm,
                TerrainStepKind::RoadCorridor,
                to_flooded,
                to_bridged,
            );
        }

        // Standard DEM terrain slope check.
        evaluate_step_grade(
            from_cm,
            to_cm,
            TerrainStepKind::Normal,
            to_flooded,
            to_bridged,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_step_grade_enforces_cliff_blocks_and_permits_ramps_stairs_and_bridges() {
        // Gentle terrain within MAX_WALKABLE_GRADE_CM passes.
        assert!(evaluate_step_grade(
            1000,
            1000 + MAX_WALKABLE_GRADE_CM,
            TerrainStepKind::Normal,
            false,
            false,
        ));
        assert!(evaluate_step_grade(
            1000,
            1000 - MAX_WALKABLE_GRADE_CM,
            TerrainStepKind::Normal,
            false,
            false,
        ));

        // Steep cliff (> MAX_WALKABLE_GRADE_CM) blocks normal terrain walking.
        assert!(!evaluate_step_grade(
            1000,
            1000 + MAX_WALKABLE_GRADE_CM + 1,
            TerrainStepKind::Normal,
            false,
            false,
        ));
        assert!(!evaluate_step_grade(
            1000,
            1000 - MAX_WALKABLE_GRADE_CM - 200,
            TerrainStepKind::Normal,
            false,
            false,
        ));

        // Stairs, ramps, and bridges cleanly permit large vertical transitions.
        assert!(evaluate_step_grade(
            1000,
            1350,
            TerrainStepKind::ExteriorStairOrRamp,
            false,
            false,
        ));
        assert!(evaluate_step_grade(
            1000,
            1500,
            TerrainStepKind::Bridge,
            true,
            true,
        ));

        // Stepped foundation skirt permits stepped drop up to STEPPED_SKIRT_MAX_GRADE_CM, blocks sheer drops.
        assert!(evaluate_step_grade(
            1000,
            1110,
            TerrainStepKind::SteppedSkirt,
            false,
            false,
        ));
        assert!(!evaluate_step_grade(
            1000,
            1250,
            TerrainStepKind::SteppedSkirt,
            false,
            false,
        ));

        // Flooded / water-table cells block unless bridged.
        assert!(!evaluate_step_grade(
            1000,
            1000,
            TerrainStepKind::Normal,
            true,
            false,
        ));
        assert!(!evaluate_step_grade(
            1000,
            1000,
            TerrainStepKind::RoadCorridor,
            true,
            false,
        ));
        assert!(evaluate_step_grade(
            1000,
            1000,
            TerrainStepKind::Bridge,
            true,
            true,
        ));
    }
}
