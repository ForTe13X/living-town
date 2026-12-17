//! Compile-time site validation & 6-DoF PCG settling gate (`worldgen::site_oracle`).
//!
//! Wires `physics_oracle::{AssemblyBvh, DirectStiffnessTruss, settle_slope_props, settle_crate_goods}`
//! directly into `regional.rs` and `citadel.rs` site compilation & validation:
//! - `0` structural BVH overlaps (`AssemblyBvh::find_overlaps(0.02)`)
//! - `FoS >= 1.45` on general / long-span trusses and `FoS >= 2.0` on Alpine SIA-261 roof trusses
//! - `< 2.0 mm` max ground clip and `0` pairwise overlaps on settled slope clutter & retail crates
//! - Bit-exact 1-thread vs N-thread Rayon BLAKE3 parity via deterministic ordering & keying.
#![warn(clippy::unwrap_used)]

use rayon::prelude::*;
use serde::Serialize;

use crate::{
    ChunkCoord, Point,
    citadel::CitadelPlan,
    physics_oracle::{
        AssemblyBvh, BvhPart, DirectStiffnessTruss, OverlapDefect, SettledPropPose, SettlingAudit,
        SettlingPropInput, StructuralTrussVerdict, settle_crate_goods, settle_slope_props,
        verify_alpine_sia261_snow_roof_truss, verify_megastructure_cantilever_toroid,
        verify_peak_castle_buttress_arch,
    },
    region::geology::sample_geology,
    regional::RegionalWorld,
    sample,
};

pub const MAX_GROUND_CLIP_MM: f32 = 2.0;
pub const MAX_GROUND_GAP_MM: f32 = 2.0;
pub const MAX_STRUCTURAL_OVERLAPS: usize = 0;
pub const MIN_GENERAL_FOS: f64 = 1.45;
pub const MIN_ALPINE_ROOF_FOS: f64 = 2.0;

/// Settled slope clutter (boulders, moraine talus, rural boundary stones) for a regional site.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SettledSlopeSite {
    pub site_label: &'static str,
    pub anchor: Point,
    pub chunk: ChunkCoord,
    pub poses: Vec<SettledPropPose>,
    pub audit: SettlingAudit,
}

/// Settled retail/market crate display goods for a commercial/market site.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SettledCrateDisplay {
    pub site_label: &'static str,
    pub anchor: Point,
    pub chunk: ChunkCoord,
    pub poses: Vec<SettledPropPose>,
    pub audit: SettlingAudit,
}

/// Compile-time structural & 6-DoF settling verdict for an Alpine Peak Castle [`CitadelPlan`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CitadelOracleVerdict {
    pub anchor: Point,
    pub bvh_part_count: usize,
    pub structural_overlaps: Vec<OverlapDefect>,
    pub alpine_roof_truss: StructuralTrussVerdict,
    pub great_hall_vault: StructuralTrussVerdict,
    pub barbican_bridge_truss: StructuralTrussVerdict,
    pub slope_scree: SettledSlopeSite,
    pub blake3_digest: [u8; 32],
    pub passed: bool,
}

impl CitadelOracleVerdict {
    pub fn validate(&self) -> Result<(), String> {
        if self.structural_overlaps.len() > MAX_STRUCTURAL_OVERLAPS {
            return Err(format!(
                "citadel structural BVH reported {} overlaps",
                self.structural_overlaps.len()
            ));
        }
        if !self.alpine_roof_truss.passed
            || self.alpine_roof_truss.factor_of_safety < MIN_ALPINE_ROOF_FOS
        {
            return Err(format!(
                "citadel Alpine SIA-261 roof truss failed: FoS={:.3} (< {MIN_ALPINE_ROOF_FOS})",
                self.alpine_roof_truss.factor_of_safety
            ));
        }
        if !self.great_hall_vault.passed || self.great_hall_vault.factor_of_safety < MIN_GENERAL_FOS
        {
            return Err(format!(
                "citadel Great Hall vault failed: FoS={:.3} (< {MIN_GENERAL_FOS})",
                self.great_hall_vault.factor_of_safety
            ));
        }
        if !self.barbican_bridge_truss.passed
            || self.barbican_bridge_truss.factor_of_safety < MIN_GENERAL_FOS
        {
            return Err(format!(
                "citadel Barbican bridge truss failed: FoS={:.3} (< {MIN_GENERAL_FOS})",
                self.barbican_bridge_truss.factor_of_safety
            ));
        }
        if self.slope_scree.audit.remaining_overlaps > 0 {
            return Err(format!(
                "citadel slope scree has {} overlaps",
                self.slope_scree.audit.remaining_overlaps
            ));
        }
        if self.slope_scree.audit.max_ground_clip_mm >= MAX_GROUND_CLIP_MM {
            return Err(format!(
                "citadel slope scree ground clip {:.3} mm >= {MAX_GROUND_CLIP_MM} mm",
                self.slope_scree.audit.max_ground_clip_mm
            ));
        }
        if self.slope_scree.audit.max_ground_gap_mm > MAX_GROUND_GAP_MM {
            return Err(format!(
                "citadel slope scree ground gap {:.3} mm > {MAX_GROUND_GAP_MM} mm",
                self.slope_scree.audit.max_ground_gap_mm
            ));
        }
        Ok(())
    }
}

/// Complete regional site compilation & physics-oracle gate report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SiteOracleReport {
    pub seed: u64,
    pub version: u32,
    pub structural_bvh_part_count: usize,
    pub structural_overlaps: Vec<OverlapDefect>,
    pub truss_verdicts: Vec<StructuralTrussVerdict>,
    pub slope_sites: Vec<SettledSlopeSite>,
    pub crate_displays: Vec<SettledCrateDisplay>,
    pub citadel: Option<CitadelOracleVerdict>,
    pub max_ground_clip_mm: f32,
    pub max_ground_gap_mm: f32,
    pub min_general_fos: f64,
    pub min_alpine_roof_fos: f64,
    pub blake3_digest: [u8; 32],
    pub passed: bool,
}

impl SiteOracleReport {
    pub fn pending(seed: u64, version: u32) -> Self {
        Self {
            seed,
            version,
            structural_bvh_part_count: 0,
            structural_overlaps: Vec::new(),
            truss_verdicts: Vec::new(),
            slope_sites: Vec::new(),
            crate_displays: Vec::new(),
            citadel: None,
            max_ground_clip_mm: 0.0,
            max_ground_gap_mm: 0.0,
            min_general_fos: 0.0,
            min_alpine_roof_fos: 0.0,
            blake3_digest: [0u8; 32],
            passed: false,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.structural_overlaps.len() > MAX_STRUCTURAL_OVERLAPS {
            return Err(format!(
                "regional structural BVH reported {} overlaps",
                self.structural_overlaps.len()
            ));
        }
        if self.max_ground_clip_mm >= MAX_GROUND_CLIP_MM {
            return Err(format!(
                "regional max ground clip {:.3} mm >= {MAX_GROUND_CLIP_MM} mm",
                self.max_ground_clip_mm
            ));
        }
        if self.max_ground_gap_mm > MAX_GROUND_GAP_MM {
            return Err(format!(
                "regional max ground gap {:.3} mm > {MAX_GROUND_GAP_MM} mm",
                self.max_ground_gap_mm
            ));
        }
        for site in &self.slope_sites {
            if site.audit.remaining_overlaps > 0 {
                return Err(format!(
                    "slope site '{}' has {} overlaps",
                    site.site_label, site.audit.remaining_overlaps
                ));
            }
            if site.audit.max_ground_clip_mm >= MAX_GROUND_CLIP_MM {
                return Err(format!(
                    "slope site '{}' ground clip {:.3} mm >= {MAX_GROUND_CLIP_MM} mm",
                    site.site_label, site.audit.max_ground_clip_mm
                ));
            }
            if site.audit.max_ground_gap_mm > MAX_GROUND_GAP_MM {
                return Err(format!(
                    "slope site '{}' ground gap {:.3} mm > {MAX_GROUND_GAP_MM} mm",
                    site.site_label, site.audit.max_ground_gap_mm
                ));
            }
        }
        for crate_disp in &self.crate_displays {
            if crate_disp.audit.remaining_overlaps > 0 {
                return Err(format!(
                    "crate display '{}' has {} overlaps",
                    crate_disp.site_label, crate_disp.audit.remaining_overlaps
                ));
            }
            if crate_disp.audit.max_ground_clip_mm >= MAX_GROUND_CLIP_MM {
                return Err(format!(
                    "crate display '{}' ground clip {:.3} mm >= {MAX_GROUND_CLIP_MM} mm",
                    crate_disp.site_label, crate_disp.audit.max_ground_clip_mm
                ));
            }
            if crate_disp.audit.max_ground_gap_mm > MAX_GROUND_GAP_MM {
                return Err(format!(
                    "crate display '{}' ground gap {:.3} mm > {MAX_GROUND_GAP_MM} mm",
                    crate_disp.site_label, crate_disp.audit.max_ground_gap_mm
                ));
            }
        }
        for v in &self.truss_verdicts {
            let required_fos = if v.structure_name.contains("SIA-261") {
                MIN_ALPINE_ROOF_FOS
            } else {
                MIN_GENERAL_FOS
            };
            if !v.passed || v.factor_of_safety < required_fos {
                return Err(format!(
                    "truss '{}' failed: passed={}, FoS={:.3} (< {required_fos})",
                    v.structure_name, v.passed, v.factor_of_safety
                ));
            }
        }
        if let Some(citadel) = &self.citadel {
            citadel.validate()?;
        }
        if !self.passed {
            return Err("site oracle report flagged failed".to_string());
        }
        Ok(())
    }
}

/// Build and solve a Pratt steel-and-timber market pavilion / civic hall truss via [`DirectStiffnessTruss`].
pub fn verify_market_pavilion_truss() -> StructuralTrussVerdict {
    // 10.0 m clear-span pitched Pratt truss (5 bays x 2.0 m, 1.8 m central depth), S275 steel
    let e_steel = 210.0e9_f64;
    let fy_steel = 275.0e6_f64;
    let a_chord = 0.0028_f64;
    let a_web = 0.0016_f64;
    let node_load = -18_000.0_f64;

    let mut truss = DirectStiffnessTruss::new();
    // Bottom chord: 0..=5 at y = 0
    for i in 0..=5 {
        let x = i as f64 * 2.0;
        let fix_x = i == 0;
        let fix_y = i == 0 || i == 5;
        truss.add_node(x, 0.0, fix_x, fix_y, 0.0, 0.0);
    }
    // Top chord: 6..=8 at x = 2.5, 5.0, 7.5
    let n_tl = truss.add_node(2.5, 1.1, false, false, 0.0, node_load);
    let n_pk = truss.add_node(5.0, 1.8, false, false, 0.0, node_load * 1.2);
    let n_tr = truss.add_node(7.5, 1.1, false, false, 0.0, node_load);

    for i in 0..5 {
        truss.add_member(i, i + 1, a_chord, e_steel, fy_steel);
    }
    truss.add_member(0, n_tl, a_chord, e_steel, fy_steel);
    truss.add_member(n_tl, n_pk, a_chord, e_steel, fy_steel);
    truss.add_member(n_pk, n_tr, a_chord, e_steel, fy_steel);
    truss.add_member(n_tr, 5, a_chord, e_steel, fy_steel);

    // Web bracing
    truss.add_member(1, n_tl, a_web, e_steel, fy_steel);
    truss.add_member(2, n_tl, a_web, e_steel, fy_steel);
    truss.add_member(2, n_pk, a_web, e_steel, fy_steel);
    truss.add_member(3, n_pk, a_web, e_steel, fy_steel);
    truss.add_member(3, n_tr, a_web, e_steel, fy_steel);
    truss.add_member(4, n_tr, a_web, e_steel, fy_steel);

    truss.solve(
        "Regional Market Pavilion Pratt Roof Truss",
        16.0,
        MIN_GENERAL_FOS,
    )
}

/// Build and solve the Alpine Citadel Barbican viaduct span truss via [`DirectStiffnessTruss`].
pub fn verify_citadel_barbican_span_truss() -> StructuralTrussVerdict {
    // 12.0 m stone-and-iron viaduct arch-tie truss supporting Barbican motor approach
    let e_iron = 200.0e9_f64;
    let fy_iron = 250.0e6_f64;
    let a_arch = 0.0085_f64;
    let a_tie = 0.0062_f64;
    let load = -45_000.0_f64;

    let mut truss = DirectStiffnessTruss::new();
    let n0 = truss.add_node(0.0, 0.0, true, true, 0.0, 0.0);
    let n1 = truss.add_node(4.0, 0.0, false, false, 0.0, load);
    let n2 = truss.add_node(8.0, 0.0, false, false, 0.0, load);
    let n3 = truss.add_node(12.0, 0.0, false, true, 0.0, 0.0);
    let n4 = truss.add_node(4.0, 2.4, false, false, 0.0, load * 0.6);
    let n5 = truss.add_node(8.0, 2.4, false, false, 0.0, load * 0.6);

    truss.add_member(n0, n1, a_tie, e_iron, fy_iron);
    truss.add_member(n1, n2, a_tie, e_iron, fy_iron);
    truss.add_member(n2, n3, a_tie, e_iron, fy_iron);
    truss.add_member(n0, n4, a_arch, e_iron, fy_iron);
    truss.add_member(n4, n5, a_arch, e_iron, fy_iron);
    truss.add_member(n5, n3, a_arch, e_iron, fy_iron);
    truss.add_member(n1, n4, a_tie, e_iron, fy_iron);
    truss.add_member(n2, n5, a_tie, e_iron, fy_iron);
    truss.add_member(n1, n5, a_tie * 0.7, e_iron, fy_iron);

    truss.solve("Citadel Barbican Viaduct Span Truss", 12.0, MIN_GENERAL_FOS)
}

/// Compile and validate an Alpine Peak Castle [`CitadelPlan`] with `AssemblyBvh`,
/// `DirectStiffnessTruss`, and `settle_slope_props`.
pub fn compile_and_validate_citadel(plan: &CitadelPlan) -> CitadelOracleVerdict {
    let mut parts = Vec::with_capacity(plan.graph.zones.len() + 2);
    for z in &plan.graph.zones {
        if z.is_atrium_void {
            continue;
        }
        let [min_x, min_z, max_x, max_z] = z.footprint_m;
        let (y_min, y_max) = if z.ceiling_height_m > 0.0 {
            // Leave 5 cm structural bearing joint between stacked floors so adjacent slabs don't false-overlap.
            (
                z.elevation_m,
                z.elevation_m + (z.ceiling_height_m - 0.05).max(0.5),
            )
        } else {
            (z.elevation_m - 0.85, z.elevation_m)
        };
        parts.push(BvhPart {
            id: z.id as u32,
            label: z.name,
            min: [
                plan.anchor.x as f32 + min_x + 0.03,
                y_min,
                plan.anchor.y as f32 + min_z + 0.03,
            ],
            max: [
                plan.anchor.x as f32 + max_x - 0.03,
                y_max,
                plan.anchor.y as f32 + max_z - 0.03,
            ],
            layer_mask: 0b01,
        });
    }
    let bvh = AssemblyBvh::build(parts);
    let structural_overlaps = bvh.find_overlaps(0.02);

    let alpine_roof_truss = verify_alpine_sia261_snow_roof_truss(true);
    let great_hall_vault = verify_peak_castle_buttress_arch(true);
    let barbican_bridge_truss = verify_citadel_barbican_span_truss();

    // Settle 16 alpine granite talus boulders along the West Cliff flank using `geology_v3` heightfield.
    let scree_anchor = Point::new(plan.anchor.x - 28, plan.anchor.y);
    let seed = plan.seed;
    let height_fn = |wx: f32, wz: f32| -> f32 {
        bilinear_height_m(wx, wz, |px, pz| {
            sample_geology(seed, Point::new(px, pz)).elevation_m
        })
    };
    let normal_fn = |wx: f32, wz: f32| -> [f32; 3] { finite_diff_normal(wx, wz, height_fn) };

    let scree_inputs: Vec<SettlingPropInput> = (0..16u32)
        .map(|i| {
            let col = (i % 4) as f32;
            let row = (i / 4) as f32;
            let x = scree_anchor.x as f32 - 3.6 + col * 2.2;
            let z = scree_anchor.y as f32 - 3.6 + row * 2.2;
            let h = sample(seed, 0xC17A_DE11, i as i32, col as i32);
            let yaw = ((h & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
            SettlingPropInput {
                id: 1000 + i,
                pos: [x, height_fn(x, z) + 0.80, z],
                half_extents: [0.42, 0.28, 0.36],
                yaw_rad: yaw,
                mass_kg: 165.0,
            }
        })
        .collect();
    let (scree_poses, scree_audit) = settle_slope_props(&scree_inputs, height_fn, normal_fn, 90);
    let slope_scree = SettledSlopeSite {
        site_label: "citadel_west_talus",
        anchor: scree_anchor,
        chunk: scree_anchor.chunk(),
        poses: scree_poses,
        audit: scree_audit,
    };

    let mut verdict = CitadelOracleVerdict {
        anchor: plan.anchor,
        bvh_part_count: bvh.part_count(),
        structural_overlaps,
        alpine_roof_truss,
        great_hall_vault,
        barbican_bridge_truss,
        slope_scree,
        blake3_digest: [0u8; 32],
        passed: false,
    };
    verdict.passed = verdict.validate().is_ok();
    verdict.blake3_digest = hash_citadel_verdict(&verdict);
    verdict
}

/// Compile and validate all regional site assemblies, trusses, slope clutter, and retail crate
/// displays for `world`, keeping 1-thread vs N-thread Rayon BLAKE3 parity bit-identical.
pub fn compile_and_validate_regional(world: &RegionalWorld) -> SiteOracleReport {
    let seed = world.seed();
    let version = world.version();

    // 1. Structural BVH across compiled regional landmarks & transport shelters
    let mut parts = Vec::new();
    let mut next_id = 1u32;

    for mp in world.megaprojects() {
        let cx = mp.anchor.x as f32;
        let cz = mp.anchor.y as f32;
        let base_y = mp.water_level_m;
        // Deck span slab
        parts.push(BvhPart::from_center_size(
            next_id,
            "MegaprojectDeck",
            [cx, base_y + mp.deck_clearance_m + 0.8, cz],
            [mp.width_m.min(18.0), 1.4, (mp.main_span_m * 0.45).max(8.0)],
            0b01,
        ));
        next_id += 1;
        // Twin pylon caissons offset clear of deck span
        let half_s = (mp.main_span_m * 0.48).max(16.0);
        let sin_y = mp.yaw_rad.sin() as f32;
        let cos_y = mp.yaw_rad.cos() as f32;
        for sign in [-1.0_f32, 1.0] {
            parts.push(BvhPart::from_center_size(
                next_id,
                "MegaprojectPylon",
                [
                    cx + sin_y * half_s * sign,
                    base_y + mp.pylon_height_m * 0.5,
                    cz + cos_y * half_s * sign,
                ],
                [2.8, mp.pylon_height_m, 2.8],
                0b01,
            ));
            next_id += 1;
        }
    }

    for (idx, pavilion) in world.market_pavilions().iter().take(8).enumerate() {
        let base_y = world.atlas().base_height_cm(pavilion.court.id) as f32 * 0.01;
        parts.push(BvhPart::from_center_size(
            next_id + idx as u32,
            "MarketPavilionCanopy",
            [
                pavilion.court.id.x as f32,
                base_y + 3.4,
                pavilion.court.id.y as f32,
            ],
            [6.0, 0.5, 6.0],
            0b10,
        ));
    }
    next_id += 8;

    for (idx, bus_loop) in world.bus_loops().take(8).enumerate() {
        for (s_idx, stop) in bus_loop.stops.iter().enumerate() {
            let base_y = world.atlas().base_height_cm(stop.pole) as f32 * 0.01;
            parts.push(BvhPart::from_center_size(
                next_id + (idx * 2 + s_idx) as u32,
                "BusStopPole",
                [stop.pole.x as f32, base_y + 1.5, stop.pole.y as f32],
                [0.24, 3.0, 0.24],
                0b100,
            ));
        }
    }

    // Ensure at least the spawn objective building pad is entered into the structural BVH.
    let spawn = world.spawn();
    let spawn_y = world.atlas().base_height_cm(spawn) as f32 * 0.01;
    parts.push(BvhPart::from_center_size(
        90_000,
        "SpawnSurveyPad",
        [spawn.x as f32, spawn_y + 0.15, spawn.y as f32],
        [1.8, 0.3, 1.8],
        0b1000,
    ));

    let bvh = AssemblyBvh::build(parts);
    let structural_overlaps = bvh.find_overlaps(0.02);

    // 2. Compile-time DSM truss suite
    let mut truss_verdicts = vec![
        verify_market_pavilion_truss(),
        verify_alpine_sia261_snow_roof_truss(true),
    ];
    if world.features().megaprojects && !world.megaprojects().is_empty() {
        truss_verdicts.push(verify_megastructure_cantilever_toroid(true));
    }

    // 3. Deterministic parallel slope clutter settling (sorted by total key for 1-thread == N-thread parity)
    let mut slope_anchors: Vec<(&'static str, Point)> = vec![
        (
            "spawn_outskirts_hill",
            Point::new(spawn.x + 36, spawn.y + 36),
        ),
        (
            "relay_ridge_margin",
            Point::new(world.relay().x + 18, world.relay().y - 18),
        ),
    ];
    for (idx, settlement) in world.atlas().settlements().iter().take(2).enumerate() {
        let label = if idx == 0 {
            "metro_perimeter_scree"
        } else {
            "regional_outskirt_talus"
        };
        let off = settlement.radius.max(32) + 18;
        slope_anchors.push((
            label,
            Point::new(settlement.center.x + off, settlement.center.y),
        ));
    }
    slope_anchors.sort_unstable_by_key(|(lbl, pt)| (*lbl, pt.x, pt.y));

    let mut slope_sites: Vec<SettledSlopeSite> = slope_anchors
        .par_iter()
        .enumerate()
        .map(|(site_idx, &(label, anchor))| {
            let height_fn = |wx: f32, wz: f32| -> f32 {
                bilinear_height_m(wx, wz, |px, pz| {
                    let pt = Point::new(px, pz);
                    if world.features().geology_v3 {
                        sample_geology(seed, pt).elevation_m
                    } else {
                        world.atlas().base_height_cm(pt) as f32 * 0.01
                    }
                })
            };
            let normal_fn =
                |wx: f32, wz: f32| -> [f32; 3] { finite_diff_normal(wx, wz, height_fn) };

            let inputs: Vec<SettlingPropInput> = (0..12u32)
                .map(|i| {
                    let col = (i % 4) as f32;
                    let row = (i / 4) as f32;
                    let x = anchor.x as f32 - 3.0 + col * 2.0;
                    let z = anchor.y as f32 - 2.0 + row * 2.0;
                    let h = sample(seed, 0x510F_E000 ^ site_idx as u64, i as i32, anchor.x);
                    let yaw = ((h & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
                    SettlingPropInput {
                        id: (site_idx as u32) * 100 + i,
                        pos: [x, height_fn(x, z) + 0.75, z],
                        half_extents: [0.38, 0.25, 0.34],
                        yaw_rad: yaw,
                        mass_kg: 110.0,
                    }
                })
                .collect();
            let (poses, audit) = settle_slope_props(&inputs, height_fn, normal_fn, 90);
            SettledSlopeSite {
                site_label: label,
                anchor,
                chunk: anchor.chunk(),
                poses,
                audit,
            }
        })
        .collect();
    slope_sites.sort_unstable_by_key(|s| (s.site_label, s.anchor.x, s.anchor.y));

    // 4. Deterministic parallel retail/market crate goods settling
    let mut crate_anchors: Vec<(&'static str, Point)> = world
        .market_pavilions()
        .iter()
        .take(3)
        .map(|m| ("market_produce_crate", m.court.id))
        .collect();
    if crate_anchors.is_empty() {
        crate_anchors.push(("spawn_commissary_crate", world.first_outpost()));
    }
    crate_anchors.sort_unstable_by_key(|(lbl, pt)| (*lbl, pt.x, pt.y));

    let mut crate_displays: Vec<SettledCrateDisplay> = crate_anchors
        .par_iter()
        .enumerate()
        .map(|(idx, &(label, anchor))| {
            let items: Vec<SettlingPropInput> = (0..12u32)
                .map(|i| {
                    let h = sample(seed, 0xC8A7_E001 ^ idx as u64, i as i32, anchor.y);
                    let yaw = ((h & 0xffff) as f32 / 65535.0) * std::f32::consts::TAU;
                    SettlingPropInput {
                        id: (idx as u32) * 100 + i,
                        pos: [
                            -0.12 + (i % 3) as f32 * 0.12,
                            0.20 + (i / 3) as f32 * 0.10,
                            -0.10 + ((i / 3) % 2) as f32 * 0.14,
                        ],
                        half_extents: [0.045, 0.045, 0.045],
                        yaw_rad: yaw,
                        mass_kg: 0.45,
                    }
                })
                .collect();
            let (poses, audit) =
                settle_crate_goods([-0.22, 0.02, -0.17], [0.22, 0.35, 0.17], &items, 60);
            SettledCrateDisplay {
                site_label: label,
                anchor,
                chunk: anchor.chunk(),
                poses,
                audit,
            }
        })
        .collect();
    crate_displays.sort_unstable_by_key(|c| (c.site_label, c.anchor.x, c.anchor.y));

    // 5. Optional Alpine Peak Castle Citadel compilation & validation (`geology_v3`)
    let citadel = world
        .features()
        .geology_v3
        .then(|| crate::citadel::peak_castle_for_seed(seed).oracle);

    let max_ground_clip_mm = slope_sites
        .iter()
        .map(|s| s.audit.max_ground_clip_mm)
        .chain(crate_displays.iter().map(|c| c.audit.max_ground_clip_mm))
        .chain(
            citadel
                .iter()
                .map(|c| c.slope_scree.audit.max_ground_clip_mm),
        )
        .fold(0.0_f32, f32::max);

    let max_ground_gap_mm = slope_sites
        .iter()
        .map(|s| s.audit.max_ground_gap_mm)
        .chain(crate_displays.iter().map(|c| c.audit.max_ground_gap_mm))
        .chain(
            citadel
                .iter()
                .map(|c| c.slope_scree.audit.max_ground_gap_mm),
        )
        .fold(0.0_f32, f32::max);

    let mut min_general_fos = f64::INFINITY;
    let mut min_alpine_roof_fos = f64::INFINITY;
    for v in truss_verdicts.iter().chain(citadel.iter().flat_map(|c| {
        [
            &c.alpine_roof_truss,
            &c.great_hall_vault,
            &c.barbican_bridge_truss,
        ]
    })) {
        if v.structure_name.contains("SIA-261") {
            min_alpine_roof_fos = min_alpine_roof_fos.min(v.factor_of_safety);
        } else {
            min_general_fos = min_general_fos.min(v.factor_of_safety);
        }
    }

    let mut report = SiteOracleReport {
        seed,
        version,
        structural_bvh_part_count: bvh.part_count(),
        structural_overlaps,
        truss_verdicts,
        slope_sites,
        crate_displays,
        citadel,
        max_ground_clip_mm,
        max_ground_gap_mm,
        min_general_fos,
        min_alpine_roof_fos,
        blake3_digest: [0u8; 32],
        passed: false,
    };

    let mut check_ok = report.structural_overlaps.is_empty()
        && report.max_ground_clip_mm < MAX_GROUND_CLIP_MM
        && report.max_ground_gap_mm <= MAX_GROUND_GAP_MM
        && report.min_general_fos >= MIN_GENERAL_FOS
        && report.min_alpine_roof_fos >= MIN_ALPINE_ROOF_FOS
        && report.slope_sites.iter().all(|s| {
            s.audit.remaining_overlaps == 0
                && s.audit.max_ground_clip_mm < MAX_GROUND_CLIP_MM
                && s.audit.max_ground_gap_mm <= MAX_GROUND_GAP_MM
        })
        && report.crate_displays.iter().all(|c| {
            c.audit.remaining_overlaps == 0
                && c.audit.max_ground_clip_mm < MAX_GROUND_CLIP_MM
                && c.audit.max_ground_gap_mm <= MAX_GROUND_GAP_MM
        })
        && report.truss_verdicts.iter().all(|v| v.passed)
        && report.citadel.as_ref().is_none_or(|c| c.passed);

    // Avoid unused warning if no trusses were added (truss_verdicts always has >= 2)
    if report.truss_verdicts.is_empty() {
        check_ok = false;
    }

    report.passed = check_ok;
    report.blake3_digest = hash_regional_report(&report);
    report
}

fn bilinear_height_m(wx: f32, wz: f32, sample_pt: impl Fn(i32, i32) -> f32) -> f32 {
    let x0 = wx.floor() as i32;
    let z0 = wz.floor() as i32;
    let tx = wx - x0 as f32;
    let tz = wz - z0 as f32;
    let h00 = sample_pt(x0, z0);
    let h10 = sample_pt(x0 + 1, z0);
    let h01 = sample_pt(x0, z0 + 1);
    let h11 = sample_pt(x0 + 1, z0 + 1);
    let hx0 = h00 + (h10 - h00) * tx;
    let hx1 = h01 + (h11 - h01) * tx;
    hx0 + (hx1 - hx0) * tz
}

fn finite_diff_normal(wx: f32, wz: f32, height_fn: impl Fn(f32, f32) -> f32) -> [f32; 3] {
    let eps = 0.5_f32;
    let hx = height_fn(wx + eps, wz) - height_fn(wx - eps, wz);
    let hz = height_fn(wx, wz + eps) - height_fn(wx, wz - eps);
    let nx = -hx / (2.0 * eps);
    let ny = 1.0_f32;
    let nz = -hz / (2.0 * eps);
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
    [nx / len, ny / len, nz / len]
}

fn hash_truss(hasher: &mut blake3::Hasher, v: &StructuralTrussVerdict) {
    hasher.update(v.structure_name.as_bytes());
    hasher.update(&[u8::from(v.passed)]);
    hasher.update(&(v.member_count as u64).to_le_bytes());
    hasher.update(&((v.max_deflection_mm * 1_000.0).round() as i64).to_le_bytes());
    hasher.update(&((v.factor_of_safety * 1_000.0).round() as i64).to_le_bytes());
}

fn hash_poses(hasher: &mut blake3::Hasher, poses: &[SettledPropPose]) {
    hasher.update(&(poses.len() as u64).to_le_bytes());
    for p in poses {
        hasher.update(&p.id.to_le_bytes());
        for v in p.pos.iter().chain(p.rot_xyzw.iter()) {
            hasher.update(&((*v * 10_000.0).round() as i64).to_le_bytes());
        }
    }
}

fn hash_citadel_verdict(v: &CitadelOracleVerdict) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&v.anchor.x.to_le_bytes());
    h.update(&v.anchor.y.to_le_bytes());
    h.update(&(v.bvh_part_count as u64).to_le_bytes());
    h.update(&(v.structural_overlaps.len() as u64).to_le_bytes());
    hash_truss(&mut h, &v.alpine_roof_truss);
    hash_truss(&mut h, &v.great_hall_vault);
    hash_truss(&mut h, &v.barbican_bridge_truss);
    h.update(v.slope_scree.site_label.as_bytes());
    h.update(&v.slope_scree.audit.determinism_hash64.to_le_bytes());
    hash_poses(&mut h, &v.slope_scree.poses);
    *h.finalize().as_bytes()
}

fn hash_regional_report(r: &SiteOracleReport) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&r.seed.to_le_bytes());
    h.update(&r.version.to_le_bytes());
    h.update(&(r.structural_bvh_part_count as u64).to_le_bytes());
    h.update(&(r.structural_overlaps.len() as u64).to_le_bytes());
    for v in &r.truss_verdicts {
        hash_truss(&mut h, v);
    }
    for s in &r.slope_sites {
        h.update(s.site_label.as_bytes());
        h.update(&s.anchor.x.to_le_bytes());
        h.update(&s.anchor.y.to_le_bytes());
        h.update(&s.audit.determinism_hash64.to_le_bytes());
        hash_poses(&mut h, &s.poses);
    }
    for c in &r.crate_displays {
        h.update(c.site_label.as_bytes());
        h.update(&c.anchor.x.to_le_bytes());
        h.update(&c.anchor.y.to_le_bytes());
        h.update(&c.audit.determinism_hash64.to_le_bytes());
        hash_poses(&mut h, &c.poses);
    }
    if let Some(citadel) = &r.citadel {
        h.update(&citadel.blake3_digest);
    }
    *h.finalize().as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::{
        PCG_V2_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION, WorldFeatures,
    };

    #[test]
    fn site_oracle_validates_citadel_and_regional_worlds_with_zero_overlaps_and_sub_2mm_clip() {
        let w215 = RegionalWorld::new(42).expect("v215 world");
        let rep215 = w215.site_oracle();
        assert!(rep215.validate().is_ok(), "v215 oracle failed: {rep215:?}");
        assert_eq!(rep215.structural_overlaps.len(), 0);
        assert!(rep215.max_ground_clip_mm < 2.0);
        assert!(rep215.min_general_fos >= 1.45);
        assert!(rep215.min_alpine_roof_fos >= 2.0);
        assert!(!rep215.slope_sites.is_empty());
        assert!(!rep215.crate_displays.is_empty());

        let w300 = RegionalWorld::new_v2(42).expect("v300 world");
        let rep300 = w300.site_oracle();
        assert!(rep300.validate().is_ok(), "v300 oracle failed: {rep300:?}");

        let geo_features = WorldFeatures {
            megaprojects: true,
            geology_v3: true,
            ..WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION)
        };
        let w_geo = RegionalWorld::with_features(42, PCG_V2_REGION_GENERATOR_VERSION, geo_features)
            .expect("geology_v3 world");
        let rep_geo = w_geo.site_oracle();
        assert!(rep_geo.validate().is_ok(), "geo oracle failed: {rep_geo:?}");
        assert!(rep_geo.citadel.is_some());
        let cit = rep_geo.citadel.as_ref().expect("citadel verdict present");
        assert!(cit.passed);
        assert_eq!(cit.structural_overlaps.len(), 0);
        assert!(cit.alpine_roof_truss.factor_of_safety >= 2.0);
        assert!(cit.great_hall_vault.factor_of_safety >= 1.45);
        assert!(cit.slope_scree.audit.max_ground_clip_mm < 2.0);
    }

    #[test]
    fn site_oracle_preserves_1_thread_vs_n_thread_rayon_blake3_parity() {
        let pool_1 = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("1-thread pool");
        let w1 = pool_1
            .install(|| RegionalWorld::new(REGION_GENERATOR_VERSION as u64 + 42).expect("1T"));
        let h1 = w1.site_oracle().blake3_digest;

        let wn = RegionalWorld::new(REGION_GENERATOR_VERSION as u64 + 42).expect("NT");
        let hn = wn.site_oracle().blake3_digest;
        assert_eq!(h1, hn);
    }

    #[test]
    fn site_oracle_rejects_defective_truss_or_clip_or_overlap() {
        let w = RegionalWorld::new(42).expect("v215 world");
        let mut bad = w.site_oracle().clone();
        bad.max_ground_clip_mm = 2.5;
        assert!(bad.validate().is_err());

        let mut bad_gap = w.site_oracle().clone();
        bad_gap.max_ground_gap_mm = 2.5;
        assert!(bad_gap.validate().is_err());

        let mut bad_site_gap = w.site_oracle().clone();
        bad_site_gap.slope_sites[0].audit.max_ground_gap_mm = 2.5;
        assert!(bad_site_gap.validate().is_err());

        let mut bad_overlap = w.site_oracle().clone();
        bad_overlap.structural_overlaps.push(OverlapDefect {
            id_a: 1,
            label_a: "A",
            id_b: 2,
            label_b: "B",
            min_axis_penetration_m: 0.15,
        });
        assert!(bad_overlap.validate().is_err());

        let mut bad_truss = w.site_oracle().clone();
        bad_truss.truss_verdicts[1].factor_of_safety = 1.85; // < 2.0 for SIA-261
        assert!(bad_truss.validate().is_err());
    }
}
