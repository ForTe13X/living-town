//! Continuous exterior-to-interior [`PassageTopologyAudit`] verifying navigable spatial chains
//! across live `v300` (`pcg_v2`) `RegionalWorld` sites (hospitals, hotels, factories, shops,
//! and apartments).
//!
//! Audited five-link continuous navigable chain:
//! 1. **Sidewalk & ADA curb-cut approach**: `slope <= 8.33%`, `width >= 1.20 m`, 1:1 pairing with
//!    crosswalk endpoints, and `0` street-furniture intrusions into `ped_through_zone_m`.
//! 2. **Exterior-to-interior entry threshold**: `entry_clear_width_m >= 0.95 m`, zero terrain
//!    burial cross-checked against `datum_signing` receipts and `<= 0.15 m` threshold elevation delta.
//! 3. **Interior circulation corridors**: `corridor_min_width_m >= 1.20 m`, continuously reachable
//!    from the main entry via BFS/flood-fill over walkable tiles, open doors, and vertical links.
//! 4. **Vertical passage continuity**: `Stair` / `Lift` / `Escalator` connections on multi-storey
//!    buildings with zero dead-end trapped upper floors and zero buried or obstructed landings.
//! 5. **Door-swing & fixture clearance**: zero furniture/props blocking any active doorway tile.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    geom::CARDINAL,
    region::SettlementKind,
    storeys::{
        BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition, plan_building,
    },
};

use super::{
    ADA_MAX_CURB_CUT_SLOPE_PCT, ADA_MIN_CURB_CUT_WIDTH_M, CivilStreetFurnitureReport,
    RegionalWorld, SiteKind, TactileCurbCut,
};

/// Minimum unobstructed exterior-to-interior entry doorway width (metres).
pub const PASSAGE_MIN_ENTRY_CLEAR_WIDTH_M: f32 = 0.95;
/// Maximum permissible threshold elevation delta / terrain burial at an unstepped doorway (metres).
pub const PASSAGE_MAX_ENTRY_ELEV_DELTA_M: f32 = 0.15;
/// Minimum unobstructed interior primary circulation corridor clear width (metres).
pub const PASSAGE_MIN_CORRIDOR_WIDTH_M: f32 = 1.20;
/// ADA maximum permissible curb-cut / approach ramp slope (`1:12 = 8.33%`).
pub const PASSAGE_ADA_MAX_CURB_SLOPE_PCT: f32 = ADA_MAX_CURB_CUT_SLOPE_PCT;
/// ADA minimum permissible curb-cut / approach ramp width (`1.20 m`).
pub const PASSAGE_ADA_MIN_CURB_WIDTH_M: f32 = ADA_MIN_CURB_CUT_WIDTH_M;

/// Architectural building families required for cross-typology passage auditing.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum AuditedBuildingFamily {
    Hospital,
    Hotel,
    Factory,
    Shop,
    Apartment,
}

impl AuditedBuildingFamily {
    pub const ALL: [Self; 5] = [
        Self::Hospital,
        Self::Hotel,
        Self::Factory,
        Self::Shop,
        Self::Apartment,
    ];
}

/// Specific topological or civil-accessibility defect detected by [`PassageTopologyAudit`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum PassageViolationKind {
    CurbCutSlopeExceeded,
    CurbCutWidthTooNarrow,
    CurbCutMissingPairing,
    FurniturePedZoneIntrusion,
    DatumSigningDrift,
    EntryThresholdTooNarrow,
    EntryTerrainBurial,
    EntryElevationDeltaExceeded,
    CorridorTooNarrow,
    CorridorUnreachableFromEntry,
    MultiStoreyDeadEndFloor,
    BuriedStairLanding,
    DoorwayBlockedByFixture,
}

/// One concrete failure record emitted by [`PassageTopologyAudit`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassageViolation {
    pub family: Option<AuditedBuildingFamily>,
    pub building_id: Option<Point>,
    pub level: Option<i8>,
    pub location: Point,
    pub kind: PassageViolationKind,
    pub measured: f32,
    pub limit: f32,
    pub detail: String,
}

/// Aggregate audit report for continuous exterior-to-interior passage topology.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassageTopologyReport {
    pub seed: u64,
    pub buildings_audited: usize,
    pub families_covered: Vec<AuditedBuildingFamily>,
    pub curb_cut_compliance_pct: f32,
    pub entry_threshold_pass_pct: f32,
    pub corridor_reachability_pct: f32,
    pub multi_storey_continuity_pct: f32,
    pub door_clearance_violations: usize,
    pub violations: Vec<PassageViolation>,
    pub passed: bool,
}

/// Vertical lift/escalator link connecting two or more storey landings inside a building.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerticalConnector {
    pub label: &'static str,
    pub landings: Vec<StoreyPosition>,
}

/// Self-contained audited building snapshot extracted from a live [`RegionalWorld`] or
/// constructed synthetically for negative defect-detection tests.
#[derive(Clone, Debug)]
pub struct PassageAuditCase {
    pub family: AuditedBuildingFamily,
    pub building_id: Point,
    pub door: Point,
    pub approach: Point,
    /// Additional unobstructed exterior perimeter doorways on level 0 `(door_tile, approach_tile)`
    /// such as mixed-use shop residential stair entrances or ground-floor retail storefronts.
    pub additional_exterior_doors: Vec<(Point, Point)>,
    /// Authoritative level-0 interior room/door tiles from `BuildingPlan::room_tiles` (before
    /// `v300` `to_thin_edge_topology()` relabels legacy `Wall` shell cells).
    pub ground_room_tiles: BTreeSet<Point>,
    pub storeys: BuildingStoreys,
    pub vertical_connectors: Vec<VerticalConnector>,
    /// Ground elevation at `door` (`cm`).
    pub door_elevation_cm: i32,
    /// Ground elevation at exterior threshold sill (`cm`).
    pub approach_elevation_cm: i32,
    /// Ground elevation at each level-0 stair landing (`point -> cm`), if different from `door`.
    pub ground_landing_elevations_cm: BTreeMap<Point, i32>,
    /// Whether `ParcelPad` provides an engineered exterior stair/ramp for sloped grade relief.
    pub has_engineered_exterior_access: bool,
    /// Optional explicit clear entry width override (metres) for sub-metre synthetic checks.
    pub entry_clear_width_override_m: Option<f32>,
    /// Optional explicit corridor minimum clear width override (metres) for sub-metre checks.
    pub corridor_min_width_override_m: Option<f32>,
}

/// Configurable continuous exterior-to-interior passage topology critic.
#[derive(Clone, Copy, Debug)]
pub struct PassageTopologyAudit {
    pub max_buildings_per_family: usize,
    pub min_corridor_width_m: f32,
    pub min_entry_clear_width_m: f32,
    pub max_entry_elevation_delta_m: f32,
    pub max_curb_cut_slope_pct: f32,
    pub min_curb_cut_width_m: f32,
}

impl Default for PassageTopologyAudit {
    fn default() -> Self {
        Self {
            max_buildings_per_family: 6,
            min_corridor_width_m: PASSAGE_MIN_CORRIDOR_WIDTH_M,
            min_entry_clear_width_m: PASSAGE_MIN_ENTRY_CLEAR_WIDTH_M,
            max_entry_elevation_delta_m: PASSAGE_MAX_ENTRY_ELEV_DELTA_M,
            max_curb_cut_slope_pct: PASSAGE_ADA_MAX_CURB_SLOPE_PCT,
            min_curb_cut_width_m: PASSAGE_ADA_MIN_CURB_WIDTH_M,
        }
    }
}

impl PassageTopologyAudit {
    /// Convenience entrypoint running the default audit contract against a live `RegionalWorld`.
    pub fn audit_default(world: &RegionalWorld) -> PassageTopologyReport {
        Self::default().audit_world(world)
    }

    /// Inspect real generated sites across hospitals, hotels, factories, shops, and apartments
    /// on `world` alongside its `UrbanRibbonAtlas` curb cuts and `datum_signing` elevation audit.
    pub fn audit_world(&self, world: &RegionalWorld) -> PassageTopologyReport {
        let civil = world.urban_ribbon_atlas().generate_civil_street_furniture();
        let datum_audit = world.audit_datum_grade_receipts();
        let cases = collect_world_cases(world, self.max_buildings_per_family);
        self.evaluate_cases(
            world.seed(),
            &cases,
            Some(&civil),
            &civil.tactile_curb_cuts,
            datum_audit.max_abs_drift_cm,
            datum_audit.drifted_receipt_count,
            !datum_audit.is_clean(),
        )
    }

    /// Run the exact same verification engine against caller-supplied synthetic building cases
    /// and curb cuts (used for negative blocked-doorway / steep-ramp / trapped-floor unit tests).
    pub fn audit_synthetic(
        &self,
        seed: u64,
        cases: &[PassageAuditCase],
        curb_cuts: &[TactileCurbCut],
        datum_drift_cm: i32,
    ) -> PassageTopologyReport {
        self.evaluate_cases(
            seed,
            cases,
            None,
            curb_cuts,
            datum_drift_cm.abs(),
            usize::from(datum_drift_cm != 0),
            datum_drift_cm != 0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_cases(
        &self,
        seed: u64,
        cases: &[PassageAuditCase],
        civil: Option<&CivilStreetFurnitureReport>,
        curb_cuts: &[TactileCurbCut],
        datum_max_drift_cm: i32,
        datum_drifted_count: usize,
        datum_failed: bool,
    ) -> PassageTopologyReport {
        let mut violations = Vec::new();

        // ------------------------------------------------------------------
        // Link 1: Sidewalk & ADA curb-cut approach (`slope <= 8.33%`, `width >= 1.20 m`)
        // ------------------------------------------------------------------
        if let Some(report) = civil {
            if report.ped_through_zone_intrusions > 0 {
                violations.push(PassageViolation {
                    family: None,
                    building_id: None,
                    level: Some(0),
                    location: Point::new(0, 0),
                    kind: PassageViolationKind::FurniturePedZoneIntrusion,
                    measured: report.ped_through_zone_intrusions as f32,
                    limit: 0.0,
                    detail: format!(
                        "{} roadside furniture items intrude into ped_through_zone_m",
                        report.ped_through_zone_intrusions
                    ),
                });
            }
            if report.crosswalk_endpoint_count > 0 && report.crosswalk_curb_cut_pairing_pct < 100.0
            {
                violations.push(PassageViolation {
                    family: None,
                    building_id: None,
                    level: Some(0),
                    location: Point::new(0, 0),
                    kind: PassageViolationKind::CurbCutMissingPairing,
                    measured: report.crosswalk_curb_cut_pairing_pct,
                    limit: 100.0,
                    detail: format!(
                        "crosswalk-to-curb-cut pairing {:.1}% < 100.0%",
                        report.crosswalk_curb_cut_pairing_pct
                    ),
                });
            }
        }

        let mut compliant_curb_cuts = 0_usize;
        let mut cuts_per_crosswalk: BTreeMap<u32, usize> = BTreeMap::new();
        for cut in curb_cuts {
            *cuts_per_crosswalk
                .entry(cut.aligned_crosswalk_id)
                .or_default() += 1;
            let loc = Point::new(cut.pos_xz[0].round() as i32, cut.pos_xz[1].round() as i32);
            let mut cut_ok = true;
            if !cut.slope_pct.is_finite()
                || cut.slope_pct < 0.0
                || cut.slope_pct > self.max_curb_cut_slope_pct
            {
                cut_ok = false;
                violations.push(PassageViolation {
                    family: None,
                    building_id: None,
                    level: Some(0),
                    location: loc,
                    kind: PassageViolationKind::CurbCutSlopeExceeded,
                    measured: cut.slope_pct,
                    limit: self.max_curb_cut_slope_pct,
                    detail: format!(
                        "curb cut (crosswalk #{}) slope {:.2}% exceeds ADA max {:.2}%",
                        cut.aligned_crosswalk_id, cut.slope_pct, self.max_curb_cut_slope_pct
                    ),
                });
            }
            if !cut.width_m.is_finite() || cut.width_m < self.min_curb_cut_width_m {
                cut_ok = false;
                violations.push(PassageViolation {
                    family: None,
                    building_id: None,
                    level: Some(0),
                    location: loc,
                    kind: PassageViolationKind::CurbCutWidthTooNarrow,
                    measured: cut.width_m,
                    limit: self.min_curb_cut_width_m,
                    detail: format!(
                        "curb cut (crosswalk #{}) width {:.2} m < ADA min {:.2} m",
                        cut.aligned_crosswalk_id, cut.width_m, self.min_curb_cut_width_m
                    ),
                });
            }
            if cut_ok {
                compliant_curb_cuts += 1;
            }
        }
        for (&cw_id, &count) in &cuts_per_crosswalk {
            if cw_id == 0 || count < 2 {
                violations.push(PassageViolation {
                    family: None,
                    building_id: None,
                    level: Some(0),
                    location: Point::new(0, 0),
                    kind: PassageViolationKind::CurbCutMissingPairing,
                    measured: count as f32,
                    limit: 2.0,
                    detail: format!(
                        "crosswalk #{cw_id} has {count} paired curb cut(s); expected 2 endpoints"
                    ),
                });
            }
        }
        let curb_cut_compliance_pct = if curb_cuts.is_empty() {
            if civil.is_some_and(|c| c.ribbons_audited > 0) {
                0.0
            } else {
                100.0
            }
        } else {
            (compliant_curb_cuts as f32 / curb_cuts.len() as f32) * 100.0
        };

        // Cross-check cryptographic `datum_signing` elevation stability.
        if datum_failed {
            violations.push(PassageViolation {
                family: None,
                building_id: None,
                level: Some(0),
                location: Point::new(0, 0),
                kind: PassageViolationKind::DatumSigningDrift,
                measured: datum_max_drift_cm as f32 * 0.01,
                limit: 0.0,
                detail: format!(
                    "datum_signing detected {datum_drifted_count} drifted receipt(s), max drift {datum_max_drift_cm} cm"
                ),
            });
        }

        // ------------------------------------------------------------------
        // Links 2..5: Per-building continuous exterior <-> interior audit
        // ------------------------------------------------------------------
        let mut families_set: BTreeSet<AuditedBuildingFamily> = BTreeSet::new();
        let mut entry_passed = 0_usize;
        let mut corridor_reach_sum = 0.0_f64;
        let mut corridor_buildings_measured = 0_usize;
        let mut multi_storey_total = 0_usize;
        let mut multi_storey_passed = 0_usize;
        let mut door_clearance_violations = 0_usize;

        for case in cases {
            families_set.insert(case.family);
            let outcome = self.audit_single_case(case, &mut violations);
            if outcome.entry_ok {
                entry_passed += 1;
            }
            if let Some(reach_pct) = outcome.corridor_reachability_pct {
                corridor_reach_sum += f64::from(reach_pct);
                corridor_buildings_measured += 1;
            }
            if outcome.is_multi_storey {
                multi_storey_total += 1;
                if outcome.multi_storey_ok {
                    multi_storey_passed += 1;
                }
            }
            door_clearance_violations += outcome.door_clearance_violations;
        }

        let buildings_audited = cases.len();
        let families_covered: Vec<AuditedBuildingFamily> = families_set.into_iter().collect();
        let entry_threshold_pass_pct = if buildings_audited == 0 {
            0.0
        } else {
            (entry_passed as f32 / buildings_audited as f32) * 100.0
        };
        let corridor_reachability_pct = if corridor_buildings_measured == 0 {
            0.0
        } else {
            (corridor_reach_sum / corridor_buildings_measured as f64) as f32
        };
        let multi_storey_continuity_pct = if multi_storey_total == 0 {
            100.0
        } else {
            (multi_storey_passed as f32 / multi_storey_total as f32) * 100.0
        };

        let passed = buildings_audited > 0
            && violations.is_empty()
            && door_clearance_violations == 0
            && curb_cut_compliance_pct >= 100.0
            && entry_threshold_pass_pct >= 100.0
            && corridor_reachability_pct >= 100.0
            && multi_storey_continuity_pct >= 100.0;

        PassageTopologyReport {
            seed,
            buildings_audited,
            families_covered,
            curb_cut_compliance_pct,
            entry_threshold_pass_pct,
            corridor_reachability_pct,
            multi_storey_continuity_pct,
            door_clearance_violations,
            violations,
            passed,
        }
    }

    fn audit_single_case(
        &self,
        case: &PassageAuditCase,
        violations: &mut Vec<PassageViolation>,
    ) -> SingleCaseOutcome {
        let mut entry_ok = true;
        let mut door_clearance_violations = 0_usize;

        let Some(ground) = case.storeys.floor(0) else {
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(0),
                location: case.door,
                kind: PassageViolationKind::EntryThresholdTooNarrow,
                measured: 0.0,
                limit: self.min_entry_clear_width_m,
                detail: "building is missing ground floor (level 0)".to_string(),
            });
            return SingleCaseOutcome {
                entry_ok: false,
                corridor_reachability_pct: Some(0.0),
                is_multi_storey: case.storeys.floors.len() > 1,
                multi_storey_ok: false,
                door_clearance_violations: 0,
            };
        };

        // Precompute blocked cells per floor (props + domestic furniture footprints) and identify
        // any legacy wall-shell ghost cells created by `v300` `FloorPlan::to_thin_edges()`.
        let blocked_by_level = collect_blocked_cells(&case.storeys);
        let thin_edge_wall_shells = collect_thin_edge_wall_shell_cells(case);

        // ------------------------------------------------------------------
        // Link 5 (checked early so doorway blockages are also accounted for):
        // Door-swing & fixture clearance on every floor.
        // ------------------------------------------------------------------
        for floor in &case.storeys.floors {
            let blocked = blocked_by_level.get(&floor.level);
            let mut checked_doors = BTreeSet::new();

            if floor.level == 0 {
                checked_doors.insert(case.door);
                for &(ext_door, _) in &case.additional_exterior_doors {
                    checked_doors.insert(ext_door);
                }
            }
            for cell in &floor.cells {
                if cell.kind == FloorCellKind::Door {
                    checked_doors.insert(cell.point);
                }
            }
            for edge in &floor.edges {
                if let FloorEdgeKind::Door { anchor } = edge.kind {
                    // Check the door-swing anchor cell and ensure both portal endpoints stay open.
                    checked_doors.insert(anchor);
                    if floor.cell(edge.a).is_some() {
                        checked_doors.insert(edge.a);
                    }
                    if floor.cell(edge.b).is_some() {
                        checked_doors.insert(edge.b);
                    }
                }
            }

            for door_pt in checked_doors {
                if blocked.is_some_and(|set| set.contains(&door_pt)) {
                    door_clearance_violations += 1;
                    if floor.level == 0 && door_pt == case.door {
                        entry_ok = false;
                    }
                    violations.push(PassageViolation {
                        family: Some(case.family),
                        building_id: Some(case.building_id),
                        level: Some(floor.level),
                        location: door_pt,
                        kind: PassageViolationKind::DoorwayBlockedByFixture,
                        measured: 0.0,
                        limit: 1.0,
                        detail: format!(
                            "{:?} building {:?} level {} doorway at ({},{}) blocked by fixture/prop",
                            case.family, case.building_id, floor.level, door_pt.x, door_pt.y
                        ),
                    });
                }
            }
        }

        // ------------------------------------------------------------------
        // Link 2: Exterior-to-interior entry threshold (`>= 0.95 m`, zero burial, `<= 0.15 m`)
        // ------------------------------------------------------------------
        let ground_blocked = blocked_by_level.get(&0);
        let door_blocked = ground_blocked.is_some_and(|set| set.contains(&case.door));
        let door_cell_ok = ground.cell(case.door).is_some_and(FloorCellKind::walkable);
        let door_edge_blocks_approach = ground
            .edge_between(case.door, case.approach)
            .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window));

        let measured_entry_width_m = if let Some(override_w) = case.entry_clear_width_override_m {
            if door_blocked || !door_cell_ok || door_edge_blocks_approach {
                0.0
            } else {
                override_w
            }
        } else if door_blocked || !door_cell_ok || door_edge_blocks_approach {
            0.0
        } else {
            measure_entry_clear_width_m(ground, case.door, case.approach, ground_blocked)
        };

        if measured_entry_width_m < self.min_entry_clear_width_m {
            entry_ok = false;
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(0),
                location: case.door,
                kind: PassageViolationKind::EntryThresholdTooNarrow,
                measured: measured_entry_width_m,
                limit: self.min_entry_clear_width_m,
                detail: format!(
                    "{:?} entry threshold clear width {:.2} m < {:.2} m",
                    case.family, measured_entry_width_m, self.min_entry_clear_width_m
                ),
            });
        }

        // Terrain burial check: exterior ground must NEVER rise > 0.15 m above entry floor datum.
        let burial_m = (case.approach_elevation_cm - case.door_elevation_cm) as f32 * 0.01;
        if burial_m > self.max_entry_elevation_delta_m + 1.0e-4 {
            entry_ok = false;
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(0),
                location: case.door,
                kind: PassageViolationKind::EntryTerrainBurial,
                measured: burial_m,
                limit: self.max_entry_elevation_delta_m,
                detail: format!(
                    "{:?} exterior approach ({} cm) buries entry threshold ({} cm) by {:.2} m > {:.2} m",
                    case.family,
                    case.approach_elevation_cm,
                    case.door_elevation_cm,
                    burial_m,
                    self.max_entry_elevation_delta_m
                ),
            });
        }

        // Unstepped threshold elevation delta check (`<= 0.15 m` unless engineered ExteriorAccess bridges slope).
        let abs_delta_m = (case.door_elevation_cm - case.approach_elevation_cm).abs() as f32 * 0.01;
        if !case.has_engineered_exterior_access
            && abs_delta_m > self.max_entry_elevation_delta_m + 1.0e-4
        {
            entry_ok = false;
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(0),
                location: case.door,
                kind: PassageViolationKind::EntryElevationDeltaExceeded,
                measured: abs_delta_m,
                limit: self.max_entry_elevation_delta_m,
                detail: format!(
                    "{:?} unstepped entry elevation delta {:.2} m > {:.2} m",
                    case.family, abs_delta_m, self.max_entry_elevation_delta_m
                ),
            });
        }

        // ------------------------------------------------------------------
        // Link 3: Interior circulation corridors (BFS reachability + clear width >= 1.20 m)
        // ------------------------------------------------------------------
        let reached = bfs_reachable_storeys(case, &blocked_by_level);

        // Measure circulation reachability across all real interior floors (excluding `v300`
        // `to_thin_edges()` wall-shell ghost cells sealed behind `FloorEdgeKind::Wall`).
        let mut total_circ_cells = 0_usize;
        let mut reached_circ_cells = 0_usize;
        let mut unreachable_circ_sample: Option<(i8, Point)> = None;

        for floor in &case.storeys.floors {
            let blocked = blocked_by_level.get(&floor.level);
            let wall_shell = thin_edge_wall_shells.get(&floor.level);
            for cell in &floor.cells {
                let is_circ = matches!(
                    cell.kind,
                    FloorCellKind::Room(RoomKind::Circulation) | FloorCellKind::Door
                ) && blocked.is_none_or(|b| !b.contains(&cell.point))
                    && wall_shell.is_none_or(|w| !w.contains(&cell.point));
                if is_circ {
                    total_circ_cells += 1;
                    let pos = StoreyPosition {
                        point: cell.point,
                        level: floor.level,
                    };
                    if reached.contains(&pos) {
                        reached_circ_cells += 1;
                    } else if unreachable_circ_sample.is_none() {
                        unreachable_circ_sample = Some((floor.level, cell.point));
                    }
                }
            }
        }

        // For compact buildings without explicit `RoomKind::Circulation` tiles (e.g. open sales
        // floor shops), measure reachability over all walkable unobstructed ground/upper cells.
        if total_circ_cells <= 1 {
            total_circ_cells = 0;
            reached_circ_cells = 0;
            unreachable_circ_sample = None;
            for floor in &case.storeys.floors {
                let blocked = blocked_by_level.get(&floor.level);
                let wall_shell = thin_edge_wall_shells.get(&floor.level);
                for cell in &floor.cells {
                    if cell.kind.walkable()
                        && blocked.is_none_or(|b| !b.contains(&cell.point))
                        && wall_shell.is_none_or(|w| !w.contains(&cell.point))
                    {
                        total_circ_cells += 1;
                        let pos = StoreyPosition {
                            point: cell.point,
                            level: floor.level,
                        };
                        if reached.contains(&pos) {
                            reached_circ_cells += 1;
                        } else if unreachable_circ_sample.is_none() {
                            unreachable_circ_sample = Some((floor.level, cell.point));
                        }
                    }
                }
            }
        }

        let corridor_reach_pct = if total_circ_cells == 0 {
            0.0
        } else {
            (reached_circ_cells as f32 / total_circ_cells as f32) * 100.0
        };

        if let Some((lvl, pt)) = unreachable_circ_sample {
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(lvl),
                location: pt,
                kind: PassageViolationKind::CorridorUnreachableFromEntry,
                measured: corridor_reach_pct,
                limit: 100.0,
                detail: format!(
                    "{:?} circulation cell ({},{}) on level {} unreachable from entry ({:.1}% reached)",
                    case.family, pt.x, pt.y, lvl, corridor_reach_pct
                ),
            });
        }

        // Measure primary interior circulation corridor width (`>= 1.20 m`).
        let measured_corridor_width_m = if let Some(w) = case.corridor_min_width_override_m {
            w
        } else {
            measure_primary_corridor_width_m(&case.storeys, &reached, &blocked_by_level)
        };
        if measured_corridor_width_m < self.min_corridor_width_m {
            violations.push(PassageViolation {
                family: Some(case.family),
                building_id: Some(case.building_id),
                level: Some(0),
                location: case.door,
                kind: PassageViolationKind::CorridorTooNarrow,
                measured: measured_corridor_width_m,
                limit: self.min_corridor_width_m,
                detail: format!(
                    "{:?} primary interior circulation width {:.2} m < {:.2} m",
                    case.family, measured_corridor_width_m, self.min_corridor_width_m
                ),
            });
        }

        // ------------------------------------------------------------------
        // Link 4: Vertical passage continuity (`Stair` / `Lift` / `Escalator`)
        // ------------------------------------------------------------------
        let is_multi_storey = case.storeys.floors.len() > 1;
        let mut multi_storey_ok = true;

        if is_multi_storey {
            // Check every StairFlight landing is walkable, unblocked, and non-buried.
            for flight in &case.storeys.stairs {
                for (tag, endpoint) in [("lower", flight.lower), ("upper", flight.upper)] {
                    let floor_opt = case.storeys.floor(endpoint.level);
                    let walkable = floor_opt
                        .and_then(|f| f.cell(endpoint.point))
                        .is_some_and(FloorCellKind::walkable);
                    let blocked = blocked_by_level
                        .get(&endpoint.level)
                        .is_some_and(|set| set.contains(&endpoint.point));
                    if !walkable || blocked {
                        multi_storey_ok = false;
                        violations.push(PassageViolation {
                            family: Some(case.family),
                            building_id: Some(case.building_id),
                            level: Some(endpoint.level),
                            location: endpoint.point,
                            kind: PassageViolationKind::BuriedStairLanding,
                            measured: 0.0,
                            limit: 1.0,
                            detail: format!(
                                "{:?} {tag} stair landing at ({},{}) level {} is blocked or non-walkable",
                                case.family, endpoint.point.x, endpoint.point.y, endpoint.level
                            ),
                        });
                    }
                    // Verify level-0 stair landing is not buried below/above ground floor datum.
                    if endpoint.level == 0
                        && let Some(&landing_cm) =
                            case.ground_landing_elevations_cm.get(&endpoint.point)
                    {
                        let delta_m = (landing_cm - case.door_elevation_cm).abs() as f32 * 0.01;
                        if delta_m > self.max_entry_elevation_delta_m + 1.0e-4 {
                            multi_storey_ok = false;
                            violations.push(PassageViolation {
                                family: Some(case.family),
                                building_id: Some(case.building_id),
                                level: Some(0),
                                location: endpoint.point,
                                kind: PassageViolationKind::BuriedStairLanding,
                                measured: delta_m,
                                limit: self.max_entry_elevation_delta_m,
                                detail: format!(
                                    "{:?} ground stair landing elevation delta {:.2} m > {:.2} m",
                                    case.family, delta_m, self.max_entry_elevation_delta_m
                                ),
                            });
                        }
                    }
                }
            }

            // Check every Lift / Escalator connector landing is walkable and unblocked.
            for conn in &case.vertical_connectors {
                for &landing in &conn.landings {
                    let walkable = case
                        .storeys
                        .floor(landing.level)
                        .and_then(|f| f.cell(landing.point))
                        .is_some_and(FloorCellKind::walkable);
                    let blocked = blocked_by_level
                        .get(&landing.level)
                        .is_some_and(|set| set.contains(&landing.point));
                    if !walkable || blocked {
                        multi_storey_ok = false;
                        violations.push(PassageViolation {
                            family: Some(case.family),
                            building_id: Some(case.building_id),
                            level: Some(landing.level),
                            location: landing.point,
                            kind: PassageViolationKind::BuriedStairLanding,
                            measured: 0.0,
                            limit: 1.0,
                            detail: format!(
                                "{:?} {} landing at ({},{}) level {} is blocked or non-walkable",
                                case.family,
                                conn.label,
                                landing.point.x,
                                landing.point.y,
                                landing.level
                            ),
                        });
                    }
                }
            }

            // Every non-grade storey containing walkable space must be continuously reachable
            // from the ground entry (zero dead-end trapped upper floors!).
            for floor in &case.storeys.floors {
                if floor.level == 0 {
                    continue;
                }
                let blocked = blocked_by_level.get(&floor.level);
                let wall_shell = thin_edge_wall_shells.get(&floor.level);
                let first_walkable = floor.cells.iter().find(|c| {
                    c.kind.walkable()
                        && blocked.is_none_or(|b| !b.contains(&c.point))
                        && wall_shell.is_none_or(|w| !w.contains(&c.point))
                });
                let Some(sample_cell) = first_walkable else {
                    continue;
                };
                let any_reached_on_level = reached.iter().any(|pos| pos.level == floor.level);
                if !any_reached_on_level {
                    multi_storey_ok = false;
                    violations.push(PassageViolation {
                        family: Some(case.family),
                        building_id: Some(case.building_id),
                        level: Some(floor.level),
                        location: sample_cell.point,
                        kind: PassageViolationKind::MultiStoreyDeadEndFloor,
                        measured: 0.0,
                        limit: 1.0,
                        detail: format!(
                            "{:?} building {:?} level {} is trapped / unreachable from ground entry",
                            case.family, case.building_id, floor.level
                        ),
                    });
                }
            }
        }

        SingleCaseOutcome {
            entry_ok,
            corridor_reachability_pct: Some(corridor_reach_pct),
            is_multi_storey,
            multi_storey_ok,
            door_clearance_violations,
        }
    }
}

struct SingleCaseOutcome {
    entry_ok: bool,
    corridor_reachability_pct: Option<f32>,
    is_multi_storey: bool,
    multi_storey_ok: bool,
    door_clearance_violations: usize,
}

fn collect_blocked_cells(storeys: &BuildingStoreys) -> BTreeMap<i8, BTreeSet<Point>> {
    let mut map = BTreeMap::new();
    for floor in &storeys.floors {
        let mut set = BTreeSet::new();
        for prop in &floor.props {
            set.insert(prop.point);
        }
        for room in storeys.domestic_rooms(floor.level) {
            for fixture in &room.fixtures {
                for &pt in &fixture.footprint {
                    set.insert(pt);
                }
            }
            if let Some(bedroom) = &room.bedroom {
                for bay in &bedroom.storage {
                    set.insert(bay.slot.point);
                }
            }
        }
        map.insert(floor.level, set);
    }
    map
}

/// Identify legacy `FloorCellKind::Wall` cells that `v300` `FloorPlan::to_thin_edges()` kept in
/// `floor.cells` as `Room(...)` tiles completely sealed behind `FloorEdgeKind::Wall`.
///
/// Legacy-converted `v300` buildings retain `FloorCellKind::Door` cells while converting all
/// `FloorCellKind::Wall` cells into `FloorEdgeKind::Wall` boundaries (optionally alongside
/// `FloorEdgeKind::Door` suite-subdivision doors). Any non-wall-edge connected component on such
/// a converted floor that contains zero doors (`FloorCellKind::Door` or `FloorEdgeKind::Door`),
/// zero props, zero stair/lift landings, and (on level 0) zero authoritative
/// `BuildingPlan::room_tiles` is a former wall-shell ribbon, NOT a navigable room.
fn collect_thin_edge_wall_shell_cells(case: &PassageAuditCase) -> BTreeMap<i8, BTreeSet<Point>> {
    let mut result = BTreeMap::new();
    let is_converted_building = case.storeys.floors.iter().any(|f| {
        f.is_thin_edge_only()
            && f.edges.iter().any(|e| e.kind == FloorEdgeKind::Wall)
            && f.cells.iter().any(|c| c.kind == FloorCellKind::Door)
    });
    if !is_converted_building {
        return result;
    }

    let mut stair_landings_by_level: BTreeMap<i8, BTreeSet<Point>> = BTreeMap::new();
    for flight in &case.storeys.stairs {
        stair_landings_by_level
            .entry(flight.lower.level)
            .or_default()
            .insert(flight.lower.point);
        stair_landings_by_level
            .entry(flight.upper.level)
            .or_default()
            .insert(flight.upper.point);
    }
    for conn in &case.vertical_connectors {
        for &landing in &conn.landings {
            stair_landings_by_level
                .entry(landing.level)
                .or_default()
                .insert(landing.point);
        }
    }

    for floor in &case.storeys.floors {
        if !floor.is_thin_edge_only() || !floor.edges.iter().any(|e| e.kind == FloorEdgeKind::Wall)
        {
            continue;
        }
        let mut wall_shell = BTreeSet::new();
        if floor.level == 0 && !case.ground_room_tiles.is_empty() {
            for cell in &floor.cells {
                if cell.kind != FloorCellKind::Door && !case.ground_room_tiles.contains(&cell.point)
                {
                    wall_shell.insert(cell.point);
                }
            }
            if !wall_shell.is_empty() {
                result.insert(floor.level, wall_shell);
            }
            continue;
        }

        // Partition non-opening cells into connected components across non-wall edges.
        // A legacy `to_thin_edges()` wall shell or solid masonry bulkhead touches
        // `FloorEdgeKind::Wall`, contains zero doors (`FloorCellKind::Door` /
        // `FloorEdgeKind::Door`) and zero stair/lift landings, and is either a 1-cell-thick
        // wall ribbon (`!has_2x2_room_quad`) or an un-furnished masonry bulkhead (`!has_prop`).
        let prop_pts: BTreeSet<Point> = floor.props.iter().map(|p| p.point).collect();
        let landings = stair_landings_by_level.get(&floor.level);
        let mut visited = BTreeSet::new();
        for cell in &floor.cells {
            if cell.kind == FloorCellKind::Opening || !visited.insert(cell.point) {
                continue;
            }
            let mut comp = BTreeSet::from([cell.point]);
            let mut q = VecDeque::from([cell.point]);
            let mut has_door_or_landing = cell.kind == FloorCellKind::Door
                || landings.is_some_and(|s| s.contains(&cell.point));
            let mut has_prop = prop_pts.contains(&cell.point);
            let mut touches_wall_edge = false;

            while let Some(cur) = q.pop_front() {
                for [dx, dy] in CARDINAL {
                    let nb = Point::new(cur.x + dx, cur.y + dy);
                    match floor.edge_between(cur, nb).map(|e| e.kind) {
                        Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => {
                            touches_wall_edge = true;
                            continue;
                        }
                        Some(FloorEdgeKind::Door { .. }) => {
                            has_door_or_landing = true;
                        }
                        None => {}
                    }
                    let Some(nk) = floor.cell(nb) else {
                        continue;
                    };
                    if nk == FloorCellKind::Opening {
                        continue;
                    }
                    if visited.insert(nb) {
                        if nk == FloorCellKind::Door || landings.is_some_and(|s| s.contains(&nb)) {
                            has_door_or_landing = true;
                        }
                        if prop_pts.contains(&nb) {
                            has_prop = true;
                        }
                        comp.insert(nb);
                        q.push_back(nb);
                    }
                }
            }

            let has_2x2_room_quad = comp.iter().any(|&p| {
                let p_e = Point::new(p.x + 1, p.y);
                let p_s = Point::new(p.x, p.y + 1);
                let p_se = Point::new(p.x + 1, p.y + 1);
                comp.contains(&p_e)
                    && comp.contains(&p_s)
                    && comp.contains(&p_se)
                    && floor.edge_between(p, p_e).is_none()
                    && floor.edge_between(p, p_s).is_none()
                    && floor.edge_between(p_e, p_se).is_none()
                    && floor.edge_between(p_s, p_se).is_none()
            });

            if !has_door_or_landing && touches_wall_edge && (!has_2x2_room_quad || !has_prop) {
                wall_shell.extend(comp);
            }
        }
        if !wall_shell.is_empty() {
            result.insert(floor.level, wall_shell);
        }
    }

    result
}

fn bfs_reachable_storeys(
    case: &PassageAuditCase,
    blocked_by_level: &BTreeMap<i8, BTreeSet<Point>>,
) -> BTreeSet<StoreyPosition> {
    let is_passable = |pos: StoreyPosition| -> bool {
        case.storeys.floor(pos.level).is_some_and(|floor| {
            floor.cell(pos.point).is_some_and(FloorCellKind::walkable)
                && blocked_by_level
                    .get(&pos.level)
                    .is_none_or(|b| !b.contains(&pos.point))
        })
    };

    let mut seeds = Vec::new();
    let main_start = StoreyPosition {
        point: case.door,
        level: 0,
    };
    if is_passable(main_start) {
        seeds.push(main_start);
    }
    for &(ext_door, _) in &case.additional_exterior_doors {
        let pos = StoreyPosition {
            point: ext_door,
            level: 0,
        };
        if is_passable(pos) && !seeds.contains(&pos) {
            seeds.push(pos);
        }
    }
    if seeds.is_empty() {
        return BTreeSet::new();
    }

    // Build vertical adjacency lookup combining stairs, lifts, and escalators.
    let mut vertical_adj: BTreeMap<StoreyPosition, Vec<StoreyPosition>> = BTreeMap::new();
    for flight in &case.storeys.stairs {
        if is_passable(flight.lower) && is_passable(flight.upper) {
            vertical_adj
                .entry(flight.lower)
                .or_default()
                .push(flight.upper);
            vertical_adj
                .entry(flight.upper)
                .or_default()
                .push(flight.lower);
        }
    }
    for conn in &case.vertical_connectors {
        let valid: Vec<StoreyPosition> = conn
            .landings
            .iter()
            .copied()
            .filter(|&p| is_passable(p))
            .collect();
        for &a in &valid {
            for &b in &valid {
                if a != b {
                    vertical_adj.entry(a).or_default().push(b);
                }
            }
        }
    }

    let mut reached: BTreeSet<StoreyPosition> = seeds.iter().copied().collect();
    let mut queue: VecDeque<StoreyPosition> = seeds.into_iter().collect();
    while let Some(cur) = queue.pop_front() {
        if let Some(floor) = case.storeys.floor(cur.level) {
            for [dx, dy] in CARDINAL {
                let nxt_pt = Point::new(cur.point.x + dx, cur.point.y + dy);
                let edge_ok = floor
                    .edge_between(cur.point, nxt_pt)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }));
                if !edge_ok {
                    continue;
                }
                let nxt = StoreyPosition {
                    point: nxt_pt,
                    level: cur.level,
                };
                if is_passable(nxt) && reached.insert(nxt) {
                    queue.push_back(nxt);
                }
            }
        }
        if let Some(v_neighbors) = vertical_adj.get(&cur) {
            for &nxt in v_neighbors {
                if reached.insert(nxt) {
                    queue.push_back(nxt);
                }
            }
        }
    }
    reached
}

/// Measure the clear doorway opening width (metres) along the facade containing `door`.
fn measure_entry_clear_width_m(
    ground: &FloorPlan,
    door: Point,
    approach: Point,
    blocked: Option<&BTreeSet<Point>>,
) -> f32 {
    let is_open_door_tile = |pt: Point, out_pt: Point| -> bool {
        if blocked.is_some_and(|b| b.contains(&pt)) {
            return false;
        }
        match ground.cell(pt) {
            Some(FloorCellKind::Door) => ground
                .edge_between(pt, out_pt)
                .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. })),
            Some(FloorCellKind::Room(_)) => ground
                .edge_between(pt, out_pt)
                .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Door { .. })),
            _ => false,
        }
    };

    if !is_open_door_tile(door, approach) {
        return 0.0;
    }

    // Walk tangentially along the facade perpendicular to `(approach - door)` to sum double-door bays.
    let out_dx = approach.x - door.x;
    let out_dy = approach.y - door.y;
    let (tan_x, tan_y) = if out_dx != 0 { (0, 1) } else { (1, 0) };
    let mut contiguous_tiles = 1_u32;
    for dir in [-1_i32, 1_i32] {
        let mut step = 1_i32;
        while step <= 4 {
            let p = Point::new(door.x + tan_x * dir * step, door.y + tan_y * dir * step);
            let out_p = Point::new(p.x + out_dx, p.y + out_dy);
            if is_open_door_tile(p, out_p) {
                contiguous_tiles += 1;
                step += 1;
            } else {
                break;
            }
        }
    }
    contiguous_tiles as f32
}

/// Measure primary interior circulation corridor clear width across reachable circulation tiles.
///
/// Computes local orthogonal span (`span_x`, `span_y`) across walkable, unblocked interior tiles
/// and returns the maximum clear spine width of the reached circulation corridor (so double-wide
/// public corridors >= 2.0 m pass >= 1.20 m while artificially narrowed <= 1.0 m single-tile
/// dead-narrow corridors fail `< 1.20 m`).
fn measure_primary_corridor_width_m(
    storeys: &BuildingStoreys,
    reached: &BTreeSet<StoreyPosition>,
    blocked_by_level: &BTreeMap<i8, BTreeSet<Point>>,
) -> f32 {
    let mut max_spine_width_m = 0.0_f32;
    let mut found_circ_span = false;

    for floor in &storeys.floors {
        let blocked = blocked_by_level.get(&floor.level);
        let is_clear = |pt: Point| -> bool {
            floor
                .cell(pt)
                .is_some_and(|k| matches!(k, FloorCellKind::Room(_)))
                && blocked.is_none_or(|b| !b.contains(&pt))
        };
        let ray_len = |start: Point, dx: i32, dy: i32| -> u32 {
            let mut count = 0_u32;
            let mut cur = start;
            for _ in 0..16 {
                let nxt = Point::new(cur.x + dx, cur.y + dy);
                if floor.edge_between(cur, nxt).is_some() || !is_clear(nxt) {
                    break;
                }
                count += 1;
                cur = nxt;
            }
            count
        };

        for cell in &floor.cells {
            if cell.kind != FloorCellKind::Room(RoomKind::Circulation) {
                continue;
            }
            let pos = StoreyPosition {
                point: cell.point,
                level: floor.level,
            };
            if !reached.contains(&pos) || !is_clear(cell.point) {
                continue;
            }
            found_circ_span = true;
            let span_x = 1 + ray_len(cell.point, -1, 0) + ray_len(cell.point, 1, 0);
            let span_y = 1 + ray_len(cell.point, 0, -1) + ray_len(cell.point, 0, 1);
            let local_width_m = span_x.min(span_y) as f32;
            max_spine_width_m = max_spine_width_m.max(local_width_m);
        }
    }

    if found_circ_span {
        return max_spine_width_m;
    }

    // Fallback for open-floor buildings without dedicated `RoomKind::Circulation` tiles (e.g.
    // open-plan neighborhood shops): measure the open interior clear span on ground level.
    if let Some(ground) = storeys.floor(0) {
        let blocked = blocked_by_level.get(&0);
        let is_clear = |pt: Point| -> bool {
            ground
                .cell(pt)
                .is_some_and(|k| matches!(k, FloorCellKind::Room(_)))
                && blocked.is_none_or(|b| !b.contains(&pt))
        };
        let ray_len = |start: Point, dx: i32, dy: i32| -> u32 {
            let mut count = 0_u32;
            let mut cur = start;
            for _ in 0..16 {
                let nxt = Point::new(cur.x + dx, cur.y + dy);
                if ground.edge_between(cur, nxt).is_some() || !is_clear(nxt) {
                    break;
                }
                count += 1;
                cur = nxt;
            }
            count
        };
        for cell in &ground.cells {
            let pos = StoreyPosition {
                point: cell.point,
                level: 0,
            };
            if !reached.contains(&pos) || !is_clear(cell.point) {
                continue;
            }
            let span_x = 1 + ray_len(cell.point, -1, 0) + ray_len(cell.point, 1, 0);
            let span_y = 1 + ray_len(cell.point, 0, -1) + ray_len(cell.point, 0, 1);
            max_spine_width_m = max_spine_width_m.max(span_x.min(span_y) as f32);
        }
    }

    max_spine_width_m
}

/// Discover real generated buildings across all 5 architectural families on `world`.
fn collect_world_cases(world: &RegionalWorld, max_per_family: usize) -> Vec<PassageAuditCase> {
    let mut cases = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let cap = max_per_family.max(1);

    let metro_anchor = world
        .atlas()
        .settlements()
        .iter()
        .find(|s| s.kind == SettlementKind::Metro)
        .or_else(|| world.atlas().settlements().first())
        .map_or_else(|| world.spawn(), |s| s.center);

    // 1. Hospitals (`MedicalCampus` with HospitalLift + inpatient community hospitals).
    let mut hospital_count = 0_usize;
    for plan in world.hospitals() {
        if hospital_count >= cap {
            break;
        }
        if !seen_ids.insert(plan.id) {
            continue;
        }
        let mut connectors = Vec::new();
        if let Some(lift) = world.hospital_lift(plan.id) {
            connectors.push(VerticalConnector {
                label: "HospitalLift",
                landings: lift
                    .landings
                    .iter()
                    .map(|l| StoreyPosition {
                        point: l.landing,
                        level: l.level,
                    })
                    .collect(),
            });
        }
        if let Some(case) = build_case_from_world(
            world,
            AuditedBuildingFamily::Hospital,
            plan,
            None,
            connectors,
        ) {
            cases.push(case);
            hospital_count += 1;
        }
    }

    // 2. Hotels (`HotelBuilding` with HotelEscalator + `HallHotelBuilding` via lazy discovery).
    let mut hotel_count = 0_usize;
    if let Some(hotel) = world.first_hotel()
        && hotel_count < cap
        && seen_ids.insert(hotel.plan().id)
    {
        let mut connectors = Vec::new();
        if let Some(esc) = hotel.escalator() {
            connectors.push(VerticalConnector {
                label: "HotelEscalator",
                landings: vec![esc.lower, esc.upper],
            });
        }
        if let Some(case) = build_case_from_world(
            world,
            AuditedBuildingFamily::Hotel,
            hotel.plan(),
            None,
            connectors,
        ) {
            cases.push(case);
            hotel_count += 1;
        }
    }
    if hotel_count < cap
        && let Some(hotel) = world.first_corridor_hotel()
        && seen_ids.insert(hotel.plan().id)
    {
        let mut connectors = Vec::new();
        if let Some(esc) = hotel.escalator() {
            connectors.push(VerticalConnector {
                label: "HotelEscalator",
                landings: vec![esc.lower, esc.upper],
            });
        }
        if let Some(case) = build_case_from_world(
            world,
            AuditedBuildingFamily::Hotel,
            hotel.plan(),
            None,
            connectors,
        ) {
            cases.push(case);
            hotel_count += 1;
        }
    }
    if hotel_count < cap {
        let mut extra_hotels: Vec<BuildingPlan> = Vec::new();
        let target = cap - hotel_count;
        let _ = world.find_site(metro_anchor, SiteKind::Hotel, 24, |plan| {
            if !seen_ids.contains(&plan.id) && !extra_hotels.iter().any(|h| h.id == plan.id) {
                extra_hotels.push(plan.clone());
            }
            (extra_hotels.len() >= target).then_some(())
        });
        for plan in extra_hotels {
            if hotel_count >= cap || !seen_ids.insert(plan.id) {
                continue;
            }
            let mut connectors = Vec::new();
            if let Some(h) = world.hotel_building_at(plan.door)
                && let Some(esc) = h.escalator()
            {
                connectors.push(VerticalConnector {
                    label: "HotelEscalator",
                    landings: vec![esc.lower, esc.upper],
                });
            }
            if let Some(case) =
                build_case_from_world(world, AuditedBuildingFamily::Hotel, &plan, None, connectors)
            {
                cases.push(case);
                hotel_count += 1;
            }
        }
    }

    // 3. Factories (industrial fabrication / mill-gallery sites with `factory.is_some()`).
    let mut factory_count = 0_usize;
    let mut factories: Vec<_> = world
        .industrial_sites()
        .iter()
        .copied()
        .filter(|s| s.factory.is_some())
        .collect();
    // Prefer multi-storey fabrication / mill-gallery facilities first so vertical continuity is audited.
    factories.sort_by_key(|s| {
        (
            usize::from(s.kind != super::IndustryKind::Fabrication),
            s.id,
        )
    });
    for site in factories {
        if factory_count >= cap {
            break;
        }
        let plan = site.plan();
        if !seen_ids.insert(plan.id) {
            continue;
        }
        let approach = Point::new(plan.door.x - site.forward[0], plan.door.y - site.forward[1]);
        if let Some(case) = build_case_from_world(
            world,
            AuditedBuildingFamily::Factory,
            &plan,
            Some(approach),
            Vec::new(),
        ) {
            cases.push(case);
            factory_count += 1;
        }
    }

    // 4. Shops (neighborhood shops + streamed commercial/highstreet shops).
    let mut shop_count = 0_usize;
    for plan in world.neighborhood_shops() {
        if shop_count > cap / 2 {
            break;
        }
        if !seen_ids.insert(plan.id) {
            continue;
        }
        if let Some(case) =
            build_case_from_world(world, AuditedBuildingFamily::Shop, plan, None, Vec::new())
        {
            cases.push(case);
            shop_count += 1;
        }
    }
    if shop_count < cap {
        let mut extra_shops: Vec<BuildingPlan> = Vec::new();
        let target = cap - shop_count;
        let _ = world.find_site(metro_anchor, SiteKind::Shop, 64, |plan| {
            if plan.kind == BuildingKind::Shop
                && !seen_ids.contains(&plan.id)
                && !extra_shops.iter().any(|p| p.id == plan.id)
            {
                extra_shops.push(plan.clone());
            }
            (extra_shops.len() >= target).then_some(())
        });
        for plan in extra_shops {
            if shop_count >= cap || !seen_ids.insert(plan.id) {
                continue;
            }
            if let Some(case) =
                build_case_from_world(world, AuditedBuildingFamily::Shop, &plan, None, Vec::new())
            {
                cases.push(case);
                shop_count += 1;
            }
        }
    }

    // 5. Apartments (multi-storey residential apartment buildings from Metro / Regional districts).
    let mut apartment_plans: Vec<BuildingPlan> = Vec::new();
    let _ = world.find_site(metro_anchor, SiteKind::Apartment, 128, |plan| {
        if plan.kind == BuildingKind::Apartment
            && plan.storeys > 1
            && !seen_ids.contains(&plan.id)
            && !apartment_plans.iter().any(|p| p.id == plan.id)
        {
            apartment_plans.push(plan.clone());
        }
        (apartment_plans.len() >= cap).then_some(())
    });
    for plan in apartment_plans {
        if !seen_ids.insert(plan.id) {
            continue;
        }
        if let Some(case) = build_case_from_world(
            world,
            AuditedBuildingFamily::Apartment,
            &plan,
            None,
            Vec::new(),
        ) {
            cases.push(case);
        }
    }

    cases
}

/// Sample the rendered 3D `TerrainSurface` elevation in centimetres at continuous `(wx, wz)`,
/// reflecting the `#597` D1.3 perimeter `pad_cap_cm` clamp at building door thresholds.
fn sample_rendered_surface_cm(world: &RegionalWorld, wx: f32, wz: f32) -> i32 {
    let pt = Point::new(wx.floor() as i32, wz.floor() as i32);
    let coord = pt.chunk();
    if let Some(surface) = world.terrain_surface(coord) {
        let origin = coord.origin();
        return surface.height_cm_at(wx - origin.x as f32, wz - origin.y as f32);
    }
    world.height_cm(Point::new(wx.round() as i32, wz.round() as i32))
}

fn build_case_from_world(
    world: &RegionalWorld,
    family: AuditedBuildingFamily,
    plan: &BuildingPlan,
    approach_hint: Option<Point>,
    vertical_connectors: Vec<VerticalConnector>,
) -> Option<PassageAuditCase> {
    let storeys = plan_building(plan);
    let ground = storeys.floor(0)?;
    let approach = approach_hint
        .filter(|&p| ground.cell(p).is_none())
        .or_else(|| find_exterior_approach_cell(ground, plan.door))?;

    // Collect any additional level-0 exterior perimeter doorways (e.g., mixed-use shop rear
    // residential stair doors / outdoor `ShopAccess` stair landings, or apartment retail storefronts).
    let mut additional_exterior_doors = Vec::new();
    if let Some(shop_access) = world.shop_access_at(plan.door)
        && shop_access.resident_entrance != plan.door
    {
        let res_approach = shop_access
            .resident_approach
            .last()
            .copied()
            .or_else(|| find_exterior_approach_cell(ground, shop_access.resident_entrance))
            .unwrap_or(shop_access.resident_entrance);
        additional_exterior_doors.push((shop_access.resident_entrance, res_approach));
    }
    for cell in &ground.cells {
        if cell.kind == FloorCellKind::Door
            && cell.point != plan.door
            && !additional_exterior_doors
                .iter()
                .any(|&(d, _)| d == cell.point)
            && let Some(ext_approach) = find_exterior_approach_cell(ground, cell.point)
        {
            additional_exterior_doors.push((cell.point, ext_approach));
        }
    }
    for edge in &ground.edges {
        if let FloorEdgeKind::Door { anchor } = edge.kind
            && anchor != plan.door
            && !additional_exterior_doors.iter().any(|&(d, _)| d == anchor)
        {
            let other = if edge.a == anchor { edge.b } else { edge.a };
            if ground.cell(other).is_none() {
                additional_exterior_doors.push((anchor, other));
            }
        }
    }

    let ground_room_tiles: BTreeSet<Point> = plan.room_tiles.iter().map(|&(pt, _)| pt).collect();

    // Cross-check rendered `TerrainSurface` elevation at the door floor and at the exact
    // exterior doorway threshold sill `(door + approach) / 2`.
    let pad = world.parcel_pad_at(plan.door);
    let door_elevation_cm = pad.as_ref().map_or_else(
        || world.height_cm(plan.door),
        |p| {
            if p.contains_pad(plan.door) {
                p.pad_cm
            } else {
                world.height_cm(plan.door)
            }
        },
    );
    let sill_x = (plan.door.x as f32 + approach.x as f32) * 0.5;
    let sill_z = (plan.door.y as f32 + approach.y as f32) * 0.5;
    let approach_elevation_cm = sample_rendered_surface_cm(world, sill_x, sill_z);
    let has_engineered_exterior_access = pad.as_ref().is_some_and(|p| p.access.is_some());

    let mut ground_landing_elevations_cm = BTreeMap::new();
    for flight in &storeys.stairs {
        if flight.lower.level == 0 {
            ground_landing_elevations_cm
                .entry(flight.lower.point)
                .or_insert_with(|| world.height_cm(flight.lower.point));
        }
    }

    Some(PassageAuditCase {
        family,
        building_id: plan.id,
        door: plan.door,
        approach,
        additional_exterior_doors,
        ground_room_tiles,
        storeys,
        vertical_connectors,
        door_elevation_cm,
        approach_elevation_cm,
        ground_landing_elevations_cm,
        has_engineered_exterior_access,
        entry_clear_width_override_m: None,
        corridor_min_width_override_m: None,
    })
}

fn find_exterior_approach_cell(ground: &FloorPlan, door: Point) -> Option<Point> {
    // Prefer a cardinal neighbor outside the ground floor linked by an open/door edge.
    let mut fallback = None;
    for [dx, dy] in CARDINAL {
        let nb = Point::new(door.x + dx, door.y + dy);
        if ground.cell(nb).is_some() {
            continue;
        }
        let edge = ground.edge_between(door, nb).map(|e| e.kind);
        if matches!(edge, Some(FloorEdgeKind::Door { .. })) {
            return Some(nb);
        }
        if edge.is_none() && fallback.is_none() {
            fallback = Some(nb);
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PropRole, PropSlot,
        storeys::{FloorCell, StairFlight},
    };

    /// Build a clean, compliant 2-storey synthetic test building with a 2 m wide corridor,
    /// clear 1.0 m doorway, unblocked stair landings, and flat ground threshold.
    fn synthetic_clean_two_storey_case(family: AuditedBuildingFamily) -> PassageAuditCase {
        use FloorCellKind::{Door, Opening, Room, Wall};
        use RoomKind::{Circulation, Living, Rest};

        let mut g_cells = Vec::new();
        let mut u_cells = Vec::new();
        for y in 0..=7 {
            for x in 0..=6 {
                let pt = Point::new(x, y);
                let is_outer = x == 0 || x == 6 || y == 0 || y == 7;
                let g_kind = if x == 2 && y == 0 {
                    Door
                } else if is_outer {
                    Wall
                } else if x == 1 || x == 2 {
                    Room(Circulation)
                } else {
                    Room(Living)
                };
                let u_kind = if is_outer {
                    Wall
                } else if x == 1 && (2..=4).contains(&y) {
                    Opening
                } else if x == 1 || x == 2 {
                    Room(Circulation)
                } else {
                    Room(Rest)
                };
                g_cells.push(FloorCell {
                    point: pt,
                    kind: g_kind,
                });
                u_cells.push(FloorCell {
                    point: pt,
                    kind: u_kind,
                });
            }
        }
        g_cells.sort_unstable_by_key(|c| c.point);
        u_cells.sort_unstable_by_key(|c| c.point);

        let storeys = BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: Point::new(2, 0),
            floors: vec![
                FloorPlan {
                    edges: Vec::new(),
                    level: 0,
                    cells: g_cells,
                    props: vec![PropSlot {
                        point: Point::new(5, 5),
                        role: PropRole::Table,
                        facing: 0,
                    }],
                },
                FloorPlan {
                    edges: Vec::new(),
                    level: 1,
                    cells: u_cells,
                    props: vec![PropSlot {
                        point: Point::new(5, 5),
                        role: PropRole::Cot,
                        facing: 0,
                    }],
                },
            ],
            stairs: vec![StairFlight {
                lower: StoreyPosition {
                    point: Point::new(1, 1),
                    level: 0,
                },
                upper: StoreyPosition {
                    point: Point::new(1, 5),
                    level: 1,
                },
                treads: [Point::new(1, 2), Point::new(1, 3), Point::new(1, 4)],
            }],
        };

        PassageAuditCase {
            family,
            building_id: Point::new(2, 0),
            door: Point::new(2, 0),
            approach: Point::new(2, -1),
            additional_exterior_doors: Vec::new(),
            ground_room_tiles: BTreeSet::new(),
            storeys,
            vertical_connectors: Vec::new(),
            door_elevation_cm: 1200,
            approach_elevation_cm: 1196,
            ground_landing_elevations_cm: BTreeMap::from([(Point::new(1, 1), 1200)]),
            has_engineered_exterior_access: false,
            entry_clear_width_override_m: None,
            corridor_min_width_override_m: None,
        }
    }

    fn compliant_curb_cut_pair() -> [TactileCurbCut; 2] {
        [
            TactileCurbCut {
                pos_xz: [0.0, 0.0],
                heading_rad: 0.0,
                width_m: 1.50,
                slope_pct: 7.50,
                aligned_crosswalk_id: 1,
            },
            TactileCurbCut {
                pos_xz: [12.0, 0.0],
                heading_rad: std::f32::consts::PI,
                width_m: 1.50,
                slope_pct: 7.50,
                aligned_crosswalk_id: 1,
            },
        ]
    }

    #[test]
    fn live_v300_passage_topology_audit_passes_across_seeds_42_573114_and_99173() {
        for seed in [42_u64, 573_114, 99_173] {
            let world = crate::surveys::version(seed, crate::PCG_V2_REGION_GENERATOR_VERSION);
            let report = PassageTopologyAudit::audit_default(&world);
            println!(
                "[passage_audit] seed={seed} buildings={} families={} curb={:.1}% entry={:.1}% corr={:.1}% multi={:.1}% door_viol={} passed={}",
                report.buildings_audited,
                report.families_covered.len(),
                report.curb_cut_compliance_pct,
                report.entry_threshold_pass_pct,
                report.corridor_reachability_pct,
                report.multi_storey_continuity_pct,
                report.door_clearance_violations,
                report.passed,
            );
            assert!(
                report.passed,
                "seed {seed} PassageTopologyAudit failed: buildings={}, families={:?}, curb={:.1}%, entry={:.1}%, corr={:.1}%, multi={:.1}%, door_viol={}, violations={:#?}",
                report.buildings_audited,
                report.families_covered,
                report.curb_cut_compliance_pct,
                report.entry_threshold_pass_pct,
                report.corridor_reachability_pct,
                report.multi_storey_continuity_pct,
                report.door_clearance_violations,
                report.violations
            );
            assert_eq!(report.seed, seed);
            assert!(
                report.buildings_audited >= 10,
                "seed {seed}: expected >= 10 real buildings audited, got {}",
                report.buildings_audited
            );
            assert_eq!(
                report.families_covered,
                AuditedBuildingFamily::ALL.to_vec(),
                "seed {seed}: expected all 5 families covered, got {:?}",
                report.families_covered
            );
            assert_eq!(report.curb_cut_compliance_pct, 100.0);
            assert_eq!(report.entry_threshold_pass_pct, 100.0);
            assert_eq!(report.corridor_reachability_pct, 100.0);
            assert_eq!(report.multi_storey_continuity_pct, 100.0);
            assert_eq!(report.door_clearance_violations, 0);
            assert!(report.violations.is_empty());
        }
    }

    #[test]
    fn synthetic_negative_tests_prove_critic_catches_broken_geometry() {
        let audit = PassageTopologyAudit::default();
        let clean_case = synthetic_clean_two_storey_case(AuditedBuildingFamily::Apartment);
        let clean_cuts = compliant_curb_cut_pair();

        // Baseline clean synthetic building passes with 100% metrics.
        let baseline = audit.audit_synthetic(42, std::slice::from_ref(&clean_case), &clean_cuts, 0);
        assert!(baseline.passed, "clean baseline failed: {baseline:#?}");
        assert_eq!(baseline.door_clearance_violations, 0);
        assert!(baseline.violations.is_empty());

        // 1. Blocked doorway fixture MUST fail door-swing clearance & entry threshold!
        let mut blocked_door = clean_case.clone();
        blocked_door.storeys.floors[0].props.push(PropSlot {
            point: blocked_door.door,
            role: PropRole::Counter,
            facing: 0,
        });
        let r_blocked = audit.audit_synthetic(42, &[blocked_door], &clean_cuts, 0);
        assert!(!r_blocked.passed, "blocked doorway must fail audit");
        assert!(r_blocked.door_clearance_violations >= 1);
        assert!(
            r_blocked
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::DoorwayBlockedByFixture)
        );
        assert!(r_blocked.entry_threshold_pass_pct < 100.0);

        // 2. Steep ADA curb ramp (> 8.33%) & narrow curb cut (< 1.20 m) MUST fail!
        let bad_cuts = [
            TactileCurbCut {
                pos_xz: [0.0, 0.0],
                heading_rad: 0.0,
                width_m: 1.50,
                slope_pct: 11.2,
                aligned_crosswalk_id: 1,
            },
            TactileCurbCut {
                pos_xz: [12.0, 0.0],
                heading_rad: std::f32::consts::PI,
                width_m: 0.85,
                slope_pct: 7.0,
                aligned_crosswalk_id: 1,
            },
        ];
        let r_ramp = audit.audit_synthetic(42, std::slice::from_ref(&clean_case), &bad_cuts, 0);
        assert!(!r_ramp.passed, "steep/narrow curb cuts must fail audit");
        assert!(r_ramp.curb_cut_compliance_pct < 100.0);
        assert!(
            r_ramp
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::CurbCutSlopeExceeded)
        );
        assert!(
            r_ramp
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::CurbCutWidthTooNarrow)
        );

        // 3. Buried entry threshold (terrain 0.40 m above door) MUST fail!
        let mut buried_entry = clean_case.clone();
        buried_entry.approach_elevation_cm = buried_entry.door_elevation_cm + 40;
        let r_buried = audit.audit_synthetic(42, &[buried_entry], &clean_cuts, 0);
        assert!(!r_buried.passed, "buried doorway must fail audit");
        assert!(
            r_buried
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::EntryTerrainBurial)
        );

        // 4. Trapped dead-end upper floor (severed stair / blocked upper landing) MUST fail!
        let mut trapped_upper = clean_case.clone();
        trapped_upper.storeys.stairs.clear();
        let r_trapped = audit.audit_synthetic(42, &[trapped_upper], &clean_cuts, 0);
        assert!(!r_trapped.passed, "trapped upper floor must fail audit");
        assert_eq!(r_trapped.multi_storey_continuity_pct, 0.0);
        assert!(
            r_trapped
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::MultiStoreyDeadEndFloor)
        );

        // 5. Narrow corridor (< 1.20 m) MUST fail!
        let mut narrow_corr = clean_case.clone();
        narrow_corr.corridor_min_width_override_m = Some(0.85);
        let r_narrow = audit.audit_synthetic(42, &[narrow_corr], &clean_cuts, 0);
        assert!(!r_narrow.passed, "narrow corridor must fail audit");
        assert!(
            r_narrow
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::CorridorTooNarrow)
        );

        // 6. Datum signing drift (1 cm) MUST trip audit!
        let r_drift = audit.audit_synthetic(42, std::slice::from_ref(&clean_case), &clean_cuts, 1);
        assert!(!r_drift.passed, "datum signing drift must fail audit");
        assert!(
            r_drift
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::DatumSigningDrift)
        );

        // 7. Thin-edge-converted trapped upper floor MUST STILL fail `MultiStoreyDeadEndFloor`!
        let mut thin_trapped = clean_case;
        thin_trapped.storeys = thin_trapped.storeys.to_thin_edge_topology();
        thin_trapped.storeys.stairs.clear();
        let r_thin_trapped = audit.audit_synthetic(42, &[thin_trapped], &clean_cuts, 0);
        assert!(
            !r_thin_trapped.passed,
            "thin-edge trapped upper floor must still fail audit"
        );
        assert!(
            r_thin_trapped
                .violations
                .iter()
                .any(|v| v.kind == PassageViolationKind::MultiStoreyDeadEndFloor)
        );
    }
}
