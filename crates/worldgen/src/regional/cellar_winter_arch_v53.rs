//! `v53` Priority `3` (`T1` / `T4`) worldgen extensions:
//! - `-2.60 m` subterranean stone-vaulted [`RootCellarPlan`]s (`level = -1`) beneath every `Q-011`
//!   `FarmlandHomestead` & `RuralGeneralStore` across all `24` default `v300` towns (`48` cellars),
//!   joined to the ground floor by a bidirectional [`BulkheadCellarStairLink`] and carrying `96`
//!   cold-storage aging-barrel & preserve-jar [`RootCellarStorageSocket`]s (`0.000 mm`, `0` SAT).
//! - Deterministic [`WinterSnowDriftProfile`] (roof snow cap, windward eave drift, cleared footpath
//!   trench) and [`WetWeatherPuddleProfile`] (coverage, `0.045` micro-roughness, `F0 = 0.02`,
//!   planar sky/facade reflection weights).
//! - Slim architectural [`ArchitecturalWallSpec`] (`0.18..=0.22 m` exterior, `0.10..=0.12 m`
//!   interior partitions) for every rotated urban, outer rural, and `Q-013` SKU interior class.
//! - Articulated 3-tier [`HighRiseMassingProfile`] (glazed podium, recessed mullion/balcony shaft,
//!   setback cornice + rooftop penthouse/HVAC anchor).
//!
//! Everything here is lazily derived from the `pcg_v2` atlases (empty on frozen `v215`), so cold
//! `RegionalWorld::new_v2(42)` and `G6 = 3717faedb8f96c1d` are untouched.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use super::{
    DefaultTownInteriorClass, OrientedBox, OuterRuralArchetype, OuterRuralInteriorPlan,
    OuterRuralVillageAtlas, RegionalWorld, RigidInteriorFrame, RotatedInteriorArchetype,
    RotatedInteriorPlan, SkuAtlasBatch, obb_overlaps_sat,
};

// =============================================================================
// -2.60 m Subterranean Stone-Vaulted Root Cellars
// =============================================================================

/// Exact root-cellar floor elevation below the host building ground floor (`-2.60 m`).
pub const ROOT_CELLAR_FLOOR_ELEVATION_M: f32 = -2.60;
/// Storey level index of the subterranean root cellar.
pub const ROOT_CELLAR_LEVEL: i8 = -1;
/// Stone barrel-vault crown height above the cellar floor (`m`).
pub const ROOT_CELLAR_VAULT_CROWN_HEIGHT_M: f32 = 2.30;
/// Number of uniform stair risers spanning the `2.60 m` bulkhead descent.
pub const ROOT_CELLAR_STAIR_RISERS: u8 = 12;
/// Horizontal tread depth (`m`) of the steep bulkhead cellar stair.
pub const ROOT_CELLAR_STAIR_TREAD_M: f64 = 0.24;

/// Cold-storage socket family inside a stone-vaulted root cellar.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum RootCellarStorageKind {
    /// Weathered timber chock rack with two iron-hooped charred-oak aging casks.
    OakAgingBarrelRack,
    /// Dovetailed pine crate of six glass harvest preserve mason jars.
    PreserveJarCrate,
}

impl RootCellarStorageKind {
    pub const ALL: [Self; 2] = [Self::OakAgingBarrelRack, Self::PreserveJarCrate];

    pub const fn label(self) -> &'static str {
        match self {
            Self::OakAgingBarrelRack => "Oak Aging Barrel Rack",
            Self::PreserveJarCrate => "Preserve Jar Crate",
        }
    }

    /// Bespoke `assets-v53` CC0 GLB bound to this socket.
    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::OakAgingBarrelRack => "kits/models/cellar_oak_aging_barrel_rack.glb",
            Self::PreserveJarCrate => "kits/models/cellar_preserve_jar_crate.glb",
        }
    }

    /// `(rack_half_w_m, rack_half_d_m, capacity_units)`.
    pub const fn rack_spec(self) -> (f64, f64, u16) {
        match self {
            Self::OakAgingBarrelRack => (0.55, 0.45, 2),
            Self::PreserveJarCrate => (0.40, 0.30, 6),
        }
    }
}

/// Cold-storage socket anchored on the `-2.60 m` cellar floor (`0.000 mm` socket error).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootCellarStorageSocket {
    pub socket_id: u64,
    pub building_id: u64,
    pub settlement_id: u32,
    pub kind: RootCellarStorageKind,
    pub local_pos_xz: [f64; 2],
    pub world_pos_xyz: [f32; 3],
    pub world_yaw_rad: f32,
    pub rack_obb: OrientedBox,
    pub capacity_units: u16,
    pub socket_error_mm: f32,
}

/// Bidirectional `level 0 <-> level -1` (`0.00 m <-> -2.60 m`) bulkhead cellar stair link.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BulkheadCellarStairLink {
    pub link_id: u64,
    pub building_id: u64,
    pub settlement_id: u32,
    pub upper_level: i8,
    pub lower_level: i8,
    pub local_top_xz: [f64; 2],
    pub local_bottom_xz: [f64; 2],
    /// Ground-floor bulkhead hatch landing `[wx, ground_y, wz]`.
    pub top_xyz: [f32; 3],
    /// Cellar floor landing `[wx, ground_y - 2.60, wz]`.
    pub bottom_xyz: [f32; 3],
    pub riser_count: u8,
    pub riser_height_m: f32,
    pub tread_depth_m: f32,
    pub stair_width_m: f32,
    pub descent_yaw_rad: f32,
    pub bidirectional: bool,
    pub socket_error_mm: f32,
}

/// Explicit subterranean stone-vaulted root cellar beneath a `Q-011` homestead or general store.
#[derive(Clone, Debug, PartialEq)]
pub struct RootCellarPlan {
    pub building_id: u64,
    pub settlement_id: u32,
    pub host_archetype: OuterRuralArchetype,
    pub level: i8,
    /// Exact floor elevation relative to the host ground floor (`-2.60 m`).
    pub floor_elevation_m: f32,
    /// Exact world-space `Y` of the cellar floor (`ground_y - 2.60 m`).
    pub world_floor_y_m: f32,
    pub vault_crown_height_m: f32,
    pub cellar_obb: OrientedBox,
    pub stairwell_obb: OrientedBox,
    pub stair: BulkheadCellarStairLink,
    pub storage_sockets: Vec<RootCellarStorageSocket>,
    pub cold_storage_temp_c: f32,
    pub relative_humidity_pct: f32,
    pub max_socket_error_mm: f32,
    pub internal_sat_overlaps: usize,
    /// True when all 4 cellar corners lie strictly inside the host foundation footprint.
    pub contained_in_host_footprint: bool,
}

/// Continuous `level 0 <-> level -1` traversal through a [`BulkheadCellarStairLink`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellarVerticalTraversalPath {
    pub building_id: u64,
    pub settlement_id: u32,
    pub from_level: i8,
    pub to_level: i8,
    pub start_xyz: [f32; 3],
    pub stair_entry_xyz: [f32; 3],
    pub stair_exit_xyz: [f32; 3],
    pub goal_xyz: [f32; 3],
    pub waypoints_xyz: Vec<[f32; 3]>,
    pub vertical_delta_m: f32,
    pub uses_bulkhead_stair: bool,
}

impl CellarVerticalTraversalPath {
    /// Sample smooth `[x, y, z]`, `yaw_rad`, and active level (`0` or `-1`) along `t_01`.
    pub fn sample_pose_at_progress(&self, t_01: f32) -> ([f32; 3], f32, i8) {
        let u = if t_01.is_finite() {
            t_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.waypoints_xyz.len() < 2 {
            return (self.goal_xyz, 0.0, self.to_level);
        }
        let seg_count = self.waypoints_xyz.len() - 1;
        let scaled = u * (seg_count as f32);
        let seg_idx = (scaled.floor() as usize).min(seg_count - 1);
        let seg_u = (scaled - seg_idx as f32).clamp(0.0, 1.0);
        let a = self.waypoints_xyz[seg_idx];
        let b = self.waypoints_xyz[seg_idx + 1];
        let pos = [
            a[0] + (b[0] - a[0]) * seg_u,
            a[1] + (b[1] - a[1]) * seg_u,
            a[2] + (b[2] - a[2]) * seg_u,
        ];
        let dx = b[0] - a[0];
        let dz = b[2] - a[2];
        let yaw = if dx.hypot(dz) > 1.0e-4 {
            dz.atan2(dx)
        } else {
            0.0
        };
        let mid_y = 0.5 * (self.start_xyz[1] + self.goal_xyz[1]);
        let level = if self.from_level == self.to_level {
            self.to_level
        } else if pos[1] < mid_y {
            ROOT_CELLAR_LEVEL
        } else {
            0
        };
        (pos, yaw, level)
    }
}

#[inline]
fn roundtrip_error_mm(frame: &RigidInteriorFrame, local: [f64; 2]) -> (f32, [f64; 2]) {
    let w = frame.local_to_world(local);
    let rt = frame.world_to_local(w);
    let err_m = (rt[0] - local[0]).hypot(rt[1] - local[1]);
    let mm = if err_m < 1.0e-6 {
        0.0
    } else {
        (err_m * 1000.0) as f32
    };
    (mm, w)
}

/// Build the `-2.60 m` stone-vaulted root cellar for `FarmlandHomestead` / `RuralGeneralStore`.
pub(crate) fn build_root_cellar_plan(
    building_id: u64,
    settlement_id: u32,
    archetype: OuterRuralArchetype,
    frame: &RigidInteriorFrame,
    ground_elevation_m: f32,
) -> Option<RootCellarPlan> {
    if !matches!(
        archetype,
        OuterRuralArchetype::FarmlandHomestead | OuterRuralArchetype::RuralGeneralStore
    ) {
        return None;
    }
    let [hx, hz] = frame.obb.half_extents;
    let half_w = (hx * 0.40).clamp(1.8, 2.8);
    let half_d = (hz * 0.40).clamp(1.5, 2.0);
    // Rear-west corner beneath the kitchen / stockroom, keeping a `0.35 m` rubble foundation margin.
    let c_local = [-(hx - 0.35 - half_w), hz - 0.35 - half_d];
    let world_floor_y_m = ground_elevation_m + ROOT_CELLAR_FLOOR_ELEVATION_M;
    let angle = frame.obb.angle_rad;
    let yaw = angle as f32;

    let cellar_obb = OrientedBox {
        center: frame.local_to_world(c_local),
        half_extents: [half_w, half_d],
        angle_rad: angle,
    };

    // Steep bulkhead stair hugging the cellar's east wall, descending along local `+Z`.
    let stair_lx = c_local[0] + half_w - 0.55;
    let run_m = f64::from(ROOT_CELLAR_STAIR_RISERS - 1) * ROOT_CELLAR_STAIR_TREAD_M;
    let z_top = c_local[1] - half_d - 0.30;
    let z_bot = c_local[1] - half_d + run_m;
    let local_top = [stair_lx, z_top];
    let local_bot = [stair_lx, z_bot];
    let (err_top, w_top) = roundtrip_error_mm(frame, local_top);
    let (err_bot, w_bot) = roundtrip_error_mm(frame, local_bot);
    let stair_err = err_top.max(err_bot);
    let stair = BulkheadCellarStairLink {
        link_id: building_id ^ 0x4345_4c4c_4152_5333,
        building_id,
        settlement_id,
        upper_level: 0,
        lower_level: ROOT_CELLAR_LEVEL,
        local_top_xz: local_top,
        local_bottom_xz: local_bot,
        top_xyz: [w_top[0] as f32, ground_elevation_m, w_top[1] as f32],
        bottom_xyz: [w_bot[0] as f32, world_floor_y_m, w_bot[1] as f32],
        riser_count: ROOT_CELLAR_STAIR_RISERS,
        riser_height_m: -ROOT_CELLAR_FLOOR_ELEVATION_M / f32::from(ROOT_CELLAR_STAIR_RISERS),
        tread_depth_m: ROOT_CELLAR_STAIR_TREAD_M as f32,
        stair_width_m: 0.90,
        descent_yaw_rad: yaw + std::f32::consts::FRAC_PI_2,
        bidirectional: true,
        socket_error_mm: stair_err,
    };
    let stairwell_obb = OrientedBox {
        center: frame.local_to_world([stair_lx, 0.5 * (z_top + z_bot)]),
        half_extents: [0.45, 0.5 * (z_bot - z_top) + 0.05],
        angle_rad: angle,
    };

    // 2 cold-storage sockets along the west vault wall (barrel rack rear, jar crate front).
    let specs = [
        (
            RootCellarStorageKind::OakAgingBarrelRack,
            [c_local[0] - half_w + 0.70, c_local[1] + half_d - 0.70],
        ),
        (
            RootCellarStorageKind::PreserveJarCrate,
            [c_local[0] - half_w + 0.55, c_local[1] - half_d + 0.55],
        ),
    ];
    let mut storage_sockets = Vec::with_capacity(2);
    let mut max_err = stair_err;
    for (slot, (kind, local)) in specs.into_iter().enumerate() {
        let (err, w) = roundtrip_error_mm(frame, local);
        max_err = max_err.max(err);
        let (rhw, rhd, cap) = kind.rack_spec();
        storage_sockets.push(RootCellarStorageSocket {
            socket_id: (building_id << 4) ^ (0xCE11_A000 + slot as u64),
            building_id,
            settlement_id,
            kind,
            local_pos_xz: local,
            world_pos_xyz: [w[0] as f32, world_floor_y_m, w[1] as f32],
            world_yaw_rad: yaw,
            rack_obb: OrientedBox {
                center: w,
                half_extents: [rhw, rhd],
                angle_rad: angle,
            },
            capacity_units: cap,
            socket_error_mm: err,
        });
    }

    let mut internal_sat_overlaps = 0_usize;
    for i in 0..storage_sockets.len() {
        if obb_overlaps_sat(storage_sockets[i].rack_obb, stairwell_obb, 0.0) {
            internal_sat_overlaps += 1;
        }
        for other in storage_sockets.iter().skip(i + 1) {
            if obb_overlaps_sat(storage_sockets[i].rack_obb, other.rack_obb, 0.0) {
                internal_sat_overlaps += 1;
            }
        }
        // Every rack must sit wholly inside the vaulted cellar volume.
        let cf = RigidInteriorFrame::new(cellar_obb);
        if !RigidInteriorFrame::new(storage_sockets[i].rack_obb)
            .corners_world()
            .iter()
            .all(|&c| cf.contains_local(cf.world_to_local(c)))
        {
            internal_sat_overlaps += 1;
        }
    }

    let contained_in_host_footprint = RigidInteriorFrame::new(cellar_obb)
        .corners_world()
        .iter()
        .all(|&c| frame.contains_local(frame.world_to_local(c)));

    Some(RootCellarPlan {
        building_id,
        settlement_id,
        host_archetype: archetype,
        level: ROOT_CELLAR_LEVEL,
        floor_elevation_m: ROOT_CELLAR_FLOOR_ELEVATION_M,
        world_floor_y_m,
        vault_crown_height_m: ROOT_CELLAR_VAULT_CROWN_HEIGHT_M,
        cellar_obb,
        stairwell_obb,
        stair,
        storage_sockets,
        cold_storage_temp_c: 7.5,
        relative_humidity_pct: 88.0,
        max_socket_error_mm: max_err,
        internal_sat_overlaps,
        contained_in_host_footprint,
    })
}

impl OuterRuralInteriorPlan {
    /// Resolve walkable floor `Y` at `world_xz` on a signed `level` (`-1` cellar, `0` ground,
    /// `1` hayloft).
    pub fn resolve_cellar_aware_floor_y(&self, level: i8, world_xz: [f32; 2]) -> Option<f32> {
        match level {
            0 => self.resolve_floor_y_at_level(0, world_xz),
            1 => self.resolve_floor_y_at_level(1, world_xz),
            ROOT_CELLAR_LEVEL => {
                let cellar = self.root_cellar.as_ref()?;
                let pt = [f64::from(world_xz[0]), f64::from(world_xz[1])];
                let cf = RigidInteriorFrame::new(cellar.cellar_obb);
                if !cf.contains_local(cf.world_to_local(pt)) {
                    return None;
                }
                let blocked = cellar.storage_sockets.iter().any(|s| {
                    let rf = RigidInteriorFrame::new(s.rack_obb);
                    rf.contains_local(rf.world_to_local(pt))
                });
                (!blocked).then_some(cellar.world_floor_y_m)
            }
            _ => None,
        }
    }

    /// Query a bidirectional `level 0 <-> level -1` (`0.00 m <-> -2.60 m`) root-cellar traversal.
    pub fn query_root_cellar_vertical_traversal(
        &self,
        from_level: i8,
        from_world_xz: [f32; 2],
        to_level: i8,
        to_world_xz: [f32; 2],
    ) -> Option<CellarVerticalTraversalPath> {
        let cellar = self.root_cellar.as_ref()?;
        if !matches!(from_level, 0 | ROOT_CELLAR_LEVEL)
            || !matches!(to_level, 0 | ROOT_CELLAR_LEVEL)
        {
            return None;
        }
        let start_y = self.resolve_cellar_aware_floor_y(from_level, from_world_xz)?;
        let goal_y = self.resolve_cellar_aware_floor_y(to_level, to_world_xz)?;
        let start_xyz = [from_world_xz[0], start_y, from_world_xz[1]];
        let goal_xyz = [to_world_xz[0], goal_y, to_world_xz[1]];
        if from_level == to_level {
            return Some(CellarVerticalTraversalPath {
                building_id: self.id,
                settlement_id: self.settlement_id,
                from_level,
                to_level,
                start_xyz,
                stair_entry_xyz: start_xyz,
                stair_exit_xyz: goal_xyz,
                goal_xyz,
                waypoints_xyz: vec![start_xyz, goal_xyz],
                vertical_delta_m: 0.0,
                uses_bulkhead_stair: false,
            });
        }
        let (entry, exit) = if from_level == 0 {
            (cellar.stair.top_xyz, cellar.stair.bottom_xyz)
        } else {
            (cellar.stair.bottom_xyz, cellar.stair.top_xyz)
        };
        Some(CellarVerticalTraversalPath {
            building_id: self.id,
            settlement_id: self.settlement_id,
            from_level,
            to_level,
            start_xyz,
            stair_entry_xyz: entry,
            stair_exit_xyz: exit,
            goal_xyz,
            waypoints_xyz: vec![start_xyz, entry, exit, goal_xyz],
            vertical_delta_m: goal_y - start_y,
            uses_bulkhead_stair: true,
        })
    }
}

/// Aggregate `(cellars, sockets, max_err_mm, sat_overlaps, all_traversable)` across rural interiors.
pub(crate) fn audit_root_cellars(
    interiors: &[OuterRuralInteriorPlan],
) -> (usize, usize, f32, usize, bool) {
    let mut count = 0_usize;
    let mut sockets = 0_usize;
    let mut max_err = 0.0_f32;
    let mut overlaps = 0_usize;
    let mut all_ok = true;
    for b in interiors {
        let Some(c) = b.root_cellar.as_ref() else {
            continue;
        };
        count += 1;
        sockets += c.storage_sockets.len();
        max_err = max_err.max(c.max_socket_error_mm);
        overlaps += c.internal_sat_overlaps + usize::from(!c.contained_in_host_footprint);
        let ground = [b.frame.obb.center[0] as f32, b.frame.obb.center[1] as f32];
        let cellar_pt = [c.stair.bottom_xyz[0] + 0.0, c.stair.bottom_xyz[2] + 0.0];
        // Walk from ground-floor center to cellar vault center (offset from the stair landing).
        let vault_center = [c.cellar_obb.center[0] as f32, c.cellar_obb.center[1] as f32];
        let target = if b
            .resolve_cellar_aware_floor_y(ROOT_CELLAR_LEVEL, vault_center)
            .is_some()
        {
            vault_center
        } else {
            cellar_pt
        };
        let down_ok = b
            .query_root_cellar_vertical_traversal(0, ground, ROOT_CELLAR_LEVEL, target)
            .is_some_and(|p| {
                p.uses_bulkhead_stair
                    && (p.vertical_delta_m - ROOT_CELLAR_FLOOR_ELEVATION_M).abs() < 1.0e-4
            });
        let up_ok = b
            .query_root_cellar_vertical_traversal(ROOT_CELLAR_LEVEL, target, 0, ground)
            .is_some_and(|p| {
                p.uses_bulkhead_stair
                    && (p.vertical_delta_m + ROOT_CELLAR_FLOOR_ELEVATION_M).abs() < 1.0e-4
            });
        if !down_ok || !up_ok {
            all_ok = false;
        }
    }
    if count == 0 {
        all_ok = false;
    }
    (count, sockets, max_err, overlaps, all_ok)
}

impl OuterRuralVillageAtlas {
    /// All `-2.60 m` root cellars across the `24` default towns (`48` when fully populated).
    pub fn root_cellars(&self) -> Vec<&RootCellarPlan> {
        self.rural_interiors()
            .iter()
            .filter_map(|b| b.root_cellar.as_ref())
            .collect()
    }

    /// Query `level 0 <-> level -1` traversal beneath a town's homestead or general store.
    pub fn query_town_root_cellar_vertical_traversal(
        &self,
        settlement_id: u32,
        host: OuterRuralArchetype,
        from_level: i8,
        from_world_xz: [f32; 2],
        to_level: i8,
        to_world_xz: [f32; 2],
    ) -> Option<CellarVerticalTraversalPath> {
        let b = self
            .rural_interiors()
            .iter()
            .find(|b| b.settlement_id == settlement_id && b.archetype == host)?;
        b.query_root_cellar_vertical_traversal(from_level, from_world_xz, to_level, to_world_xz)
    }
}

impl RegionalWorld {
    /// All `-2.60 m` subterranean root cellars across the `24` default `v300` towns.
    pub fn root_cellar_plans(&self) -> Vec<&RootCellarPlan> {
        self.outer_rural_village_atlas().root_cellars()
    }

    /// Query bidirectional `level 0 <-> level -1` (`0.00 m <-> -2.60 m`) bulkhead cellar traversal.
    pub fn query_root_cellar_vertical_traversal(
        &self,
        settlement_id: u32,
        host: OuterRuralArchetype,
        from_level: i8,
        from_world_xz: [f32; 2],
        to_level: i8,
        to_world_xz: [f32; 2],
    ) -> Option<CellarVerticalTraversalPath> {
        self.outer_rural_village_atlas()
            .query_town_root_cellar_vertical_traversal(
                settlement_id,
                host,
                from_level,
                from_world_xz,
                to_level,
                to_world_xz,
            )
    }

    /// Engine-wide slim-wall audit over every `Q-010` rotated, `Q-011` rural, and `Q-013` SKU interior.
    pub fn architectural_wall_audit(&self) -> ArchitecturalWallAudit {
        let mut audit = ArchitecturalWallAudit::new();
        for b in self.urban_ribbon_atlas().interiors() {
            audit.observe(b.wall_spec());
            audit.rotated_interiors_checked += 1;
        }
        for b in self.outer_rural_village_atlas().rural_interiors() {
            audit.observe(b.wall_spec());
            audit.rural_interiors_checked += 1;
        }
        for b in self.default_town_sku_atlas().sku_batches() {
            audit.observe(b.wall_spec());
            audit.sku_interiors_checked += 1;
        }
        audit.finish()
    }

    /// Deterministic articulated massing descriptors for every multi-storey default-town building
    /// (`Q-010` rotated interiors + `v400` non-grid towns when enabled).
    pub fn high_rise_massing_profiles(&self) -> Vec<HighRiseMassingProfile> {
        let mut out = Vec::new();
        for b in self.urban_ribbon_atlas().interiors() {
            let [hx, hz] = b.frame.obb.half_extents;
            out.push(HighRiseMassingProfile::for_footprint(
                b.id,
                b.storeys,
                (hx * 2.0) as f32,
                (hz * 2.0) as f32,
                b.id.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b.archetype as u64),
            ));
        }
        for town in self.non_grid_towns() {
            for nb in &town.buildings {
                let [hx, hz] = nb.obb.half_extents;
                out.push(HighRiseMassingProfile::for_footprint(
                    nb.id,
                    nb.storeys,
                    (hx * 2.0) as f32,
                    (hz * 2.0) as f32,
                    nb.style_hash,
                ));
            }
        }
        out
    }
}

// =============================================================================
// Winter Roof Snow-Drifts & Wet-Weather Puddles
// =============================================================================

#[inline]
fn hash01(seed: u64, salt: u64) -> f32 {
    let mut x = seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    ((x >> 40) as f32) / ((1_u64 << 24) as f32)
}

/// True on northern-hemisphere meteorological winter calendar days (`Dec 1 .. Feb 28`).
#[inline]
pub const fn is_winter_calendar_day(season_day: u16) -> bool {
    let d = season_day % 365;
    d >= 335 || d < 60
}

/// Deterministic winter roof snow-cap, windward eave drift, and cleared footpath trench geometry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WinterSnowDriftProfile {
    pub season_day: u16,
    pub active: bool,
    pub ground_snow_depth_m: f32,
    pub roof_snow_cap_thickness_m: f32,
    pub windward_eave_drift_height_m: f32,
    pub windward_eave_drift_length_m: f32,
    pub leeward_cornice_overhang_m: f32,
    pub footpath_trench_cleared_width_m: f32,
    pub footpath_trench_berm_height_m: f32,
    /// `1.0` inside the cleared footpath trench (no snow), `0.0` on untouched drift.
    pub footpath_cleared_mask_01: f32,
    pub snow_albedo_01: f32,
    pub snow_roughness_01: f32,
}

impl WinterSnowDriftProfile {
    /// Evaluate deterministic snow geometry. Spring/summer/autumn (no cold snap) melt to `0.0 m`.
    pub fn evaluate(
        season_day: u16,
        ambient_temp_c: f32,
        wind_exposure_01: f32,
        roof_pitch_deg: f32,
        cold_snap: bool,
        seed: u64,
    ) -> Self {
        let day = season_day % 365;
        let temp = if ambient_temp_c.is_finite() {
            ambient_temp_c
        } else {
            0.0
        };
        let wind = if wind_exposure_01.is_finite() {
            wind_exposure_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pitch = if roof_pitch_deg.is_finite() {
            roof_pitch_deg.clamp(0.0, 75.0)
        } else {
            30.0
        };
        let winter = is_winter_calendar_day(day);
        // Active throughout winter below 2.5 °C and during cold snaps up to 2.5 °C so marginal
        // daytime +1 °C winter cold snaps keep snowpack, roof snow-caps, and windward eave drifts
        // without activating on warm non-winter days.
        let active = (winter && temp <= 2.5) || (cold_snap && temp <= 2.5);
        if !active {
            return Self {
                season_day: day,
                snow_albedo_01: 0.0,
                snow_roughness_01: 0.0,
                ..Self::default()
            };
        }
        // Accumulation peaks near day 25 (late January); cold snaps add fresh powder.
        let days_from_peak = {
            let d = i32::from(day);
            let delta = (d - 25).rem_euclid(365);
            delta.min(365 - delta) as f32
        };
        let seasonal = (1.0 - days_from_peak / 75.0).clamp(0.20, 1.0);
        let cold_bonus = ((-temp).max(0.0) * 0.012).min(0.12) + if cold_snap { 0.06 } else { 0.0 };
        let jitter = 0.9 + 0.2 * hash01(seed, u64::from(day) ^ 0x534e_4f57);
        let ground = ((0.08 + 0.30 * seasonal + cold_bonus) * jitter).clamp(0.05, 0.48);
        // Snow slides off steep roofs: retention falls with pitch, vanishing near 60 deg.
        let retention = (1.0 - (pitch / 60.0).powf(1.6)).clamp(0.0, 1.0);
        let roof_cap = ground * (0.55 + 0.45 * retention) * retention.max(0.08);
        let drift_h = ground * (1.0 + 1.8 * wind);
        Self {
            season_day: day,
            active: true,
            ground_snow_depth_m: ground,
            roof_snow_cap_thickness_m: roof_cap,
            windward_eave_drift_height_m: drift_h,
            windward_eave_drift_length_m: drift_h * 3.6,
            leeward_cornice_overhang_m: (0.06 + 0.22 * wind) * retention.max(0.2),
            footpath_trench_cleared_width_m: 1.20,
            footpath_trench_berm_height_m: ground * 1.35,
            footpath_cleared_mask_01: 1.0,
            snow_albedo_01: 0.86,
            snow_roughness_01: 0.62,
        }
    }
}

/// Deterministic post-rain / raining puddle coverage and planar reflection weights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WetWeatherPuddleProfile {
    pub coverage_01: f32,
    pub water_film_depth_mm: f32,
    /// GGX micro-roughness of the liquid water film (`0.045`).
    pub micro_roughness: f32,
    /// Normal-incidence Fresnel reflectance of water (`F0 = 0.02`).
    pub water_fresnel_f0: f32,
    pub planar_reflection_weight_01: f32,
    pub sky_reflection_weight_01: f32,
    pub facade_reflection_weight_01: f32,
    pub drying_hours_remaining: f32,
    pub frozen: bool,
}

/// GGX micro-roughness of a still water film on paving.
pub const PUDDLE_WATER_MICRO_ROUGHNESS: f32 = 0.045;
/// Water normal-incidence Fresnel reflectance (`IOR 1.333`).
pub const PUDDLE_WATER_FRESNEL_F0: f32 = 0.02;

impl WetWeatherPuddleProfile {
    /// Evaluate puddle coverage from precipitation intensity (`0..1`), hours since rain stopped,
    /// ambient temperature, and insolation (`0..1`, faster drying in sun).
    pub fn evaluate(
        precipitation_01: f32,
        hours_since_rain: f32,
        ambient_temp_c: f32,
        insolation_01: f32,
    ) -> Self {
        let clean = |x: f32, d: f32| if x.is_finite() { x } else { d };
        let precip = clean(precipitation_01, 0.0).clamp(0.0, 1.0);
        let hours = clean(hours_since_rain, 99.0).max(0.0);
        let temp = clean(ambient_temp_c, 12.0);
        let sun = clean(insolation_01, 0.5).clamp(0.0, 1.0);
        let drying_tau_h = (7.5 - 4.5 * sun + (12.0 - temp).max(0.0) * 0.15).clamp(1.5, 10.0);
        let coverage = if precip > 0.02 {
            (0.30 + 0.62 * precip).clamp(0.0, 0.92)
        } else {
            (0.62 * (-hours / drying_tau_h).exp()).clamp(0.0, 0.92)
        };
        let coverage = if coverage < 0.01 { 0.0 } else { coverage };
        let frozen = coverage > 0.0 && temp <= 0.0;
        let micro_roughness = if frozen {
            0.12
        } else {
            PUDDLE_WATER_MICRO_ROUGHNESS
        };
        let planar = (coverage * (1.0 - 4.0 * micro_roughness)).clamp(0.0, 1.0);
        Self {
            coverage_01: coverage,
            water_film_depth_mm: coverage * 4.0,
            micro_roughness,
            water_fresnel_f0: PUDDLE_WATER_FRESNEL_F0,
            planar_reflection_weight_01: planar,
            sky_reflection_weight_01: planar * 0.62,
            facade_reflection_weight_01: planar * 0.38,
            drying_hours_remaining: if coverage > 0.0 {
                drying_tau_h * (coverage / 0.01).ln().max(0.0)
            } else {
                0.0
            },
            frozen,
        }
    }

    /// Schlick Fresnel reflectance of the water film at `cos_theta` (view-normal cosine).
    pub fn fresnel_schlick(&self, cos_theta: f32) -> f32 {
        let c = if cos_theta.is_finite() {
            cos_theta.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.water_fresnel_f0 + (1.0 - self.water_fresnel_f0) * (1.0 - c).powi(5)
    }
}

// =============================================================================
// Slim Architectural Walls & Articulated 3-Tier High-Rise Massing
// =============================================================================

/// Canonical slim exterior structural wall thickness (`m`).
pub const ARCH_EXTERIOR_WALL_THICKNESS_M: f32 = 0.20;
/// Canonical slim interior stud partition thickness (`m`).
pub const ARCH_INTERIOR_PARTITION_THICKNESS_M: f32 = 0.11;
/// Allowed slim exterior band (`m`).
pub const ARCH_EXTERIOR_WALL_RANGE_M: (f32, f32) = (0.18, 0.22);
/// Allowed slim interior partition band (`m`).
pub const ARCH_INTERIOR_PARTITION_RANGE_M: (f32, f32) = (0.10, 0.12);

/// Crisp architectural wall descriptor consumed by isometric cutaway renderers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArchitecturalWallSpec {
    pub exterior_wall_thickness_m: f32,
    pub interior_partition_thickness_m: f32,
    pub baseboard_height_m: f32,
    pub section_cut_cap_thickness_m: f32,
    pub section_cut_cap_linear_rgb: [f32; 3],
}

impl ArchitecturalWallSpec {
    pub const SLIM_DEFAULT: Self = Self {
        exterior_wall_thickness_m: ARCH_EXTERIOR_WALL_THICKNESS_M,
        interior_partition_thickness_m: ARCH_INTERIOR_PARTITION_THICKNESS_M,
        baseboard_height_m: 0.09,
        section_cut_cap_thickness_m: 0.012,
        section_cut_cap_linear_rgb: [0.045, 0.042, 0.040],
    };

    #[inline]
    pub const fn with(exterior_m: f32, partition_m: f32) -> Self {
        Self {
            exterior_wall_thickness_m: exterior_m,
            interior_partition_thickness_m: partition_m,
            ..Self::SLIM_DEFAULT
        }
    }

    /// True when both thicknesses sit in the crisp architectural bands.
    pub fn is_slim_architectural(&self) -> bool {
        (ARCH_EXTERIOR_WALL_RANGE_M.0..=ARCH_EXTERIOR_WALL_RANGE_M.1)
            .contains(&self.exterior_wall_thickness_m)
            && (ARCH_INTERIOR_PARTITION_RANGE_M.0..=ARCH_INTERIOR_PARTITION_RANGE_M.1)
                .contains(&self.interior_partition_thickness_m)
    }

    /// Inward inset of the wall centerline from a footprint edge (`half exterior thickness`).
    #[inline]
    pub fn wall_center_inset_m(&self) -> f32 {
        0.5 * self.exterior_wall_thickness_m
    }
}

impl RotatedInteriorPlan {
    /// Slim architectural wall descriptor for this rotated urban interior.
    pub fn wall_spec(&self) -> ArchitecturalWallSpec {
        match self.archetype {
            RotatedInteriorArchetype::OakAndBrassTavern
            | RotatedInteriorArchetype::CivicGalleryHall => ArchitecturalWallSpec::with(0.22, 0.12),
            RotatedInteriorArchetype::CornerBistroCafe
            | RotatedInteriorArchetype::ArtisanAtelierShop => {
                ArchitecturalWallSpec::with(0.20, 0.11)
            }
            RotatedInteriorArchetype::CourtyardTownhouse => ArchitecturalWallSpec::with(0.20, 0.10),
        }
    }
}

impl OuterRuralInteriorPlan {
    /// Slim architectural wall descriptor for this outer rural compound.
    pub fn wall_spec(&self) -> ArchitecturalWallSpec {
        match self.archetype {
            OuterRuralArchetype::FarmlandHomestead | OuterRuralArchetype::GrainSiloGranary => {
                ArchitecturalWallSpec::with(0.22, 0.11)
            }
            OuterRuralArchetype::TimberBarn => ArchitecturalWallSpec::with(0.18, 0.10),
            OuterRuralArchetype::RuralGeneralStore => ArchitecturalWallSpec::with(0.20, 0.11),
        }
    }
}

impl SkuAtlasBatch {
    /// Slim architectural wall descriptor for this `Q-013` default-town SKU interior.
    pub fn wall_spec(&self) -> ArchitecturalWallSpec {
        match self.interior_class {
            DefaultTownInteriorClass::RetailShop => ArchitecturalWallSpec::with(0.20, 0.11),
            DefaultTownInteriorClass::ResidentialHome => ArchitecturalWallSpec::with(0.20, 0.10),
            DefaultTownInteriorClass::CivicInterior => ArchitecturalWallSpec::with(0.22, 0.12),
        }
    }
}

/// Engine-wide slim wall audit result.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArchitecturalWallAudit {
    pub rotated_interiors_checked: usize,
    pub rural_interiors_checked: usize,
    pub sku_interiors_checked: usize,
    pub min_exterior_m: f32,
    pub max_exterior_m: f32,
    pub min_partition_m: f32,
    pub max_partition_m: f32,
    pub non_slim_count: usize,
    pub all_slim: bool,
}

impl ArchitecturalWallAudit {
    fn new() -> Self {
        Self {
            rotated_interiors_checked: 0,
            rural_interiors_checked: 0,
            sku_interiors_checked: 0,
            min_exterior_m: f32::INFINITY,
            max_exterior_m: 0.0,
            min_partition_m: f32::INFINITY,
            max_partition_m: 0.0,
            non_slim_count: 0,
            all_slim: false,
        }
    }

    fn observe(&mut self, spec: ArchitecturalWallSpec) {
        self.min_exterior_m = self.min_exterior_m.min(spec.exterior_wall_thickness_m);
        self.max_exterior_m = self.max_exterior_m.max(spec.exterior_wall_thickness_m);
        self.min_partition_m = self
            .min_partition_m
            .min(spec.interior_partition_thickness_m);
        self.max_partition_m = self
            .max_partition_m
            .max(spec.interior_partition_thickness_m);
        if !spec.is_slim_architectural() {
            self.non_slim_count += 1;
        }
    }

    fn finish(mut self) -> Self {
        let total = self.rotated_interiors_checked
            + self.rural_interiors_checked
            + self.sku_interiors_checked;
        if total == 0 {
            self.min_exterior_m = 0.0;
            self.min_partition_m = 0.0;
        }
        self.all_slim = total > 0 && self.non_slim_count == 0;
        self
    }
}

/// Rooftop penthouse / elevator-overrun / HVAC GLB authored by `assets-v53`.
pub const HIGHRISE_ROOFTOP_PENTHOUSE_ASSET: &str =
    "kits/models/highrise_rooftop_penthouse_hvac.glb";

/// Deterministic articulated 3-tier facade & rooftop massing descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct HighRiseMassingProfile {
    pub building_id: u64,
    pub storeys: u8,
    pub footprint_m: [f32; 2],
    pub total_height_m: f32,
    // Tier 1: glazed ground-floor retail / lobby podium.
    pub podium_storeys: u8,
    pub glazed_podium_height_m: f32,
    pub podium_glazing_ratio_01: f32,
    pub storefront_mullion_spacing_m: f32,
    // Tier 2: recessed mullioned window / balcony shaft.
    pub shaft_storeys: u8,
    pub shaft_floor_to_floor_m: f32,
    pub shaft_bay_width_m: f32,
    pub shaft_bay_count: u8,
    pub window_recess_depth_m: f32,
    pub balcony_every_n_bays: u8,
    pub balcony_depth_m: f32,
    // Tier 3: setback cornice crown + rooftop penthouse / HVAC.
    pub crown_storeys: u8,
    pub cornice_height_m: f32,
    pub cornice_setback_m: f32,
    pub parapet_height_m: f32,
    pub penthouse_anchor_local_xz: [f32; 2],
    pub penthouse_footprint_m: [f32; 2],
    pub penthouse_height_m: f32,
    pub hvac_unit_count: u8,
    pub rooftop_asset: &'static str,
}

impl HighRiseMassingProfile {
    /// Derive a deterministic articulated massing descriptor from storeys, footprint, and style hash.
    pub fn for_footprint(
        building_id: u64,
        storeys: u8,
        width_m: f32,
        depth_m: f32,
        style_hash: u64,
    ) -> Self {
        let storeys = storeys.clamp(1, 60);
        let w = if width_m.is_finite() {
            width_m.clamp(4.0, 120.0)
        } else {
            12.0
        };
        let d = if depth_m.is_finite() {
            depth_m.clamp(4.0, 120.0)
        } else {
            10.0
        };
        let h = |salt: u64| hash01(style_hash ^ building_id, salt);
        let tall = storeys >= 4;
        let podium_storeys: u8 = if tall { 2 } else { 1 };
        let crown_storeys: u8 = if storeys >= 6 { 1 } else { 0 };
        let shaft_storeys = storeys.saturating_sub(podium_storeys + crown_storeys);
        let glazed_podium_height_m = 4.6 + f32::from(podium_storeys - 1) * 4.0;
        let shaft_floor_to_floor_m = 3.15 + 0.15 * h(1);
        let bay_count = ((w / 3.1).round() as u8).max(1);
        let bay_w = (w / f32::from(bay_count)).clamp(2.4, 4.2);
        let cornice_setback_m = if tall { 0.9 + 0.9 * h(2) } else { 0.35 };
        let pent_w = if tall { (w * 0.42).max(3.0) } else { 0.0 };
        let pent_d = if tall { (d * 0.36).max(2.6) } else { 0.0 };
        let total_height_m = glazed_podium_height_m
            + f32::from(shaft_storeys) * shaft_floor_to_floor_m
            + f32::from(crown_storeys) * 3.4;
        Self {
            building_id,
            storeys,
            footprint_m: [w, d],
            total_height_m,
            podium_storeys,
            glazed_podium_height_m,
            podium_glazing_ratio_01: if tall {
                0.74 + 0.12 * h(3)
            } else {
                0.58 + 0.12 * h(3)
            },
            storefront_mullion_spacing_m: 1.5 + 0.3 * h(4),
            shaft_storeys,
            shaft_floor_to_floor_m,
            shaft_bay_width_m: bay_w,
            shaft_bay_count: bay_count,
            window_recess_depth_m: 0.18 + 0.08 * h(5),
            balcony_every_n_bays: if h(6) < 0.5 { 2 } else { 3 },
            balcony_depth_m: if tall { 1.2 + 0.4 * h(7) } else { 0.0 },
            crown_storeys,
            cornice_height_m: if tall { 0.85 } else { 0.45 },
            cornice_setback_m,
            parapet_height_m: 1.05,
            penthouse_anchor_local_xz: [0.0, d * 0.18],
            penthouse_footprint_m: [pent_w, pent_d],
            penthouse_height_m: if tall { 3.6 } else { 0.0 },
            hvac_unit_count: if tall { 2 + (h(8) * 2.99) as u8 } else { 1 },
            rooftop_asset: HIGHRISE_ROOFTOP_PENTHOUSE_ASSET,
        }
    }

    /// True when the massing is a genuine 3-tier articulated composition (not a flat shoebox).
    pub fn is_articulated_three_tier(&self) -> bool {
        let base = self.glazed_podium_height_m >= 4.2
            && self.storefront_mullion_spacing_m > 0.0
            && self.window_recess_depth_m >= 0.15
            && self.shaft_bay_count >= 1
            && self.cornice_height_m > 0.0
            && self.parapet_height_m >= 0.9
            && self.hvac_unit_count >= 1
            && self.total_height_m.is_finite();
        if self.storeys < 4 {
            return base && self.podium_glazing_ratio_01 >= 0.55;
        }
        let pent_fits = self.penthouse_footprint_m[0] > 0.0
            && self.penthouse_footprint_m[1] > 0.0
            && self.penthouse_footprint_m[0] + 2.0 * self.cornice_setback_m <= self.footprint_m[0]
            && self.penthouse_anchor_local_xz[1].abs() + 0.5 * self.penthouse_footprint_m[1]
                <= 0.5 * self.footprint_m[1] - self.cornice_setback_m * 0.5;
        base && self.podium_glazing_ratio_01 >= 0.70
            && self.cornice_setback_m >= 0.6
            && self.balcony_depth_m >= 1.0
            && self.penthouse_height_m >= 3.0
            && pent_fits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v53_snow_drift_winter_vs_melt_and_puddle_profile_are_deterministic_and_bounded() {
        let jan = WinterSnowDriftProfile::evaluate(20, -6.0, 0.7, 30.0, false, 42);
        assert!(jan.active);
        assert!(jan.roof_snow_cap_thickness_m > 0.03);
        assert!(jan.windward_eave_drift_height_m > jan.ground_snow_depth_m);
        assert!((jan.footpath_trench_cleared_width_m - 1.2).abs() < 1e-6);
        assert_eq!(
            jan,
            WinterSnowDriftProfile::evaluate(20, -6.0, 0.7, 30.0, false, 42)
        );
        for day in [100_u16, 200, 290] {
            let melt = WinterSnowDriftProfile::evaluate(day, 14.0, 0.5, 30.0, false, 42);
            assert!(!melt.active);
            assert_eq!(melt.roof_snow_cap_thickness_m, 0.0);
            assert_eq!(melt.windward_eave_drift_height_m, 0.0);
            assert_eq!(melt.ground_snow_depth_m, 0.0);
        }
        let steep = WinterSnowDriftProfile::evaluate(20, -6.0, 0.7, 62.0, false, 42);
        assert!(steep.roof_snow_cap_thickness_m < jan.roof_snow_cap_thickness_m);

        // Marginal daytime +1 °C winter/shoulder cold snap preserves snowpack & roof caps while
        // warm spring/summer days with cold_snap=false still melt cleanly to 0.0 m.
        let marginal_winter_cold_snap =
            WinterSnowDriftProfile::evaluate(25, 1.0, 0.6, 28.0, true, 42);
        assert!(marginal_winter_cold_snap.active);
        assert!(marginal_winter_cold_snap.ground_snow_depth_m >= 0.12);
        assert!(marginal_winter_cold_snap.roof_snow_cap_thickness_m > 0.05);
        assert!(
            marginal_winter_cold_snap.windward_eave_drift_height_m
                > marginal_winter_cold_snap.ground_snow_depth_m
        );
        let marginal_shoulder_cold_snap =
            WinterSnowDriftProfile::evaluate(70, 1.0, 0.5, 28.0, true, 42);
        assert!(marginal_shoulder_cold_snap.active);
        let warm_non_winter = WinterSnowDriftProfile::evaluate(196, 22.0, 0.5, 28.0, false, 42);
        assert!(!warm_non_winter.active);
        assert_eq!(warm_non_winter.ground_snow_depth_m, 0.0);

        let rain = WetWeatherPuddleProfile::evaluate(0.8, 0.0, 11.0, 0.2);
        assert!(rain.coverage_01 > 0.6);
        assert!((rain.micro_roughness - 0.045).abs() < 1e-6);
        assert!((rain.water_fresnel_f0 - 0.02).abs() < 1e-6);
        assert!(rain.planar_reflection_weight_01 > 0.4);
        let dry = WetWeatherPuddleProfile::evaluate(0.0, 48.0, 20.0, 0.9);
        assert_eq!(dry.coverage_01, 0.0);
        assert_eq!(dry.planar_reflection_weight_01, 0.0);
        assert!(
            rain.fresnel_schlick(0.0) > 0.99 && (rain.fresnel_schlick(1.0) - 0.02).abs() < 1e-6
        );
    }

    #[test]
    fn v53_slim_walls_and_articulated_high_rise_massing() {
        assert!(ArchitecturalWallSpec::SLIM_DEFAULT.is_slim_architectural());
        assert!(!ArchitecturalWallSpec::with(0.55, 0.11).is_slim_architectural());
        for storeys in 1..=24_u8 {
            for style in 0..8_u64 {
                let p = HighRiseMassingProfile::for_footprint(
                    1_000 + u64::from(storeys),
                    storeys,
                    18.0,
                    14.0,
                    style * 77,
                );
                assert!(
                    p.is_articulated_three_tier(),
                    "{storeys}F style {style}: {p:?}"
                );
                assert_eq!(
                    p.podium_storeys + p.shaft_storeys + p.crown_storeys,
                    storeys.max(p.podium_storeys + p.crown_storeys)
                );
            }
        }
    }
}
