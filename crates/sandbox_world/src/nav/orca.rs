//! Zero-allocation continuous 2D ORCA/HRVO reciprocal collision avoidance engine.
//!
//! Writes sub-tile continuous positions directly into the existing 32-byte `AgentKinematic`
//! (`sub_x/sub_y` in `[-512, +512)` `1/1024 m` fixed-point wrapping cleanly into `pos_x/pos_y`,
//! `vel_x/vel_y` in `cm/s` — 100% `SLSAVE01` backward-compatible!).
//!
//! Features:
//! - Flat generation-stamped `2 m` spatial hash (`<= 8` nearest neighbors, `0` per-tick heap allocs).
//! - 2D ORCA/HRVO linear program (`tau = 2.0 s`, `r_ped = 0.32 m`) with asymmetric `0.0 / 1.0`
//!   responsibility for manual WASD protagonist vs `0.5 / 0.5` reciprocal auto-walk.
//! - Right-hand `+0.35 m` sidewalk lane discipline relative to nearest road edge tangent.
//! - Moving vehicle capsule/OBB Velocity Obstacles (`tau_veh = 3.0 s`) + curb hold when
//!   oncoming vehicle TTC `< 2.5 s`.
//! - Analytic post-ORCA pushout against chunk `StaticObstacle2D` OBBs/circles (`0` wall/curb-car/tree clips).

#![warn(clippy::unwrap_used)]

use super::clearance::ChunkClearanceCache;
use crate::agents::{AgentKinematic, FLAG_ALIVE, FLAG_SEATED, FLAG_SLEEPING};
use worldgen::regional::RegionalWorld;

/// Pedestrian ORCA lookahead horizon (`2.0 s`).
pub const ORCA_TAU_PED_S: f32 = 2.0;
/// Dynamic moving-vehicle VO lookahead horizon (`3.0 s`).
pub const ORCA_TAU_VEH_S: f32 = 3.0;
/// Standard pedestrian collision radius (`0.32 m`).
pub const ORCA_PED_RADIUS_M: f32 = 0.32;
/// Maximum reciprocal pedestrian neighbors considered per agent (`<= 8`).
pub const ORCA_MAX_NEIGHBORS: usize = 8;
/// Right-hand sidewalk lane bias offset (`+0.35 m` relative to nearest road tangent).
pub const ORCA_RIGHT_LANE_BIAS_M: f32 = 0.35;
/// Oncoming vehicle time-to-collision curb-hold threshold (`2.5 s`).
pub const ORCA_VEHICLE_CURB_TTC_S: f32 = 2.5;
/// Fixed-point sub-tile resolution (`1/1024 m`).
pub const SUB_FIXED_SCALE: f32 = 1024.0;
/// Neighbor query search radius (`4.5 m`).
const ORCA_NEIGHBOR_DIST_M: f32 = 4.5;
/// Maximum ORCA half-plane constraints per agent on stack (8 peds + up to 16 vehicles).
const MAX_ORCA_LINES: usize = 24;
const ORCA_EPS: f32 = 1e-5;

/// Decode continuous 2D world `(x, z)` position from `AgentKinematic::{pos_x, pos_y, sub_x, sub_y}`.
#[inline]
pub fn kinematic_world_pos_2d(k: &AgentKinematic) -> [f32; 2] {
    [
        k.pos_x as f32 + f32::from(k.sub_x) * (1.0 / SUB_FIXED_SCALE),
        k.pos_y as f32 + f32::from(k.sub_y) * (1.0 / SUB_FIXED_SCALE),
    ]
}

/// Decode continuous 2D velocity (`m/s`) from `AgentKinematic::{vel_x, vel_y}` (`cm/s`).
#[inline]
pub fn kinematic_vel_mps_2d(k: &AgentKinematic) -> [f32; 2] {
    [f32::from(k.vel_x) * 0.01, f32::from(k.vel_y) * 0.01]
}

/// Encode continuous 2D world `(x, z)` and velocity `(vx, vz)` (`m/s`) directly into `AgentKinematic`:
/// wraps `sub_x/sub_y` strictly into `[-512, +512)` (`1/1024 m`), carries integer tile overflow into
/// `pos_x/pos_y`, writes `vel_x/vel_y` in `cm/s`, and updates cardinal `facing`.
#[inline]
pub fn write_kinematic_world_pos_vel(
    k: &mut AgentKinematic,
    world_xz: [f32; 2],
    vel_mps: [f32; 2],
) {
    if !world_xz[0].is_finite() || !world_xz[1].is_finite() {
        return;
    }
    let qx = (f64::from(world_xz[0]) * 1024.0).round() as i64;
    let qz = (f64::from(world_xz[1]) * 1024.0).round() as i64;
    let tile_x = (qx + 512).div_euclid(1024);
    let tile_z = (qz + 512).div_euclid(1024);
    let sub_x = (qx - tile_x * 1024).clamp(-512, 511) as i16;
    let sub_z = (qz - tile_z * 1024).clamp(-512, 511) as i16;
    k.pos_x = tile_x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    k.pos_y = tile_z.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    k.sub_x = sub_x;
    k.sub_y = sub_z;

    let vx = if vel_mps[0].is_finite() {
        vel_mps[0]
    } else {
        0.0
    };
    let vz = if vel_mps[1].is_finite() {
        vel_mps[1]
    } else {
        0.0
    };
    k.vel_x = (vx * 100.0)
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    k.vel_y = (vz * 100.0)
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;

    if vx.hypot(vz) > 0.05 {
        k.facing = if vx.abs() >= vz.abs() {
            if vx >= 0.0 { 1 } else { 3 }
        } else if vz >= 0.0 {
            2
        } else {
            0
        };
    }
}

/// Moving vehicle capsule/OBB velocity obstacle (buses, coaches, driven cars/RVs/bikes, ambient vans).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DynamicVehicleVo {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub forward: [f32; 2],
    pub half_length: f32,
    pub half_width: f32,
    pub speed_mps: f32,
}

/// Per-agent steering input for one [`step_orca_avoidance`] pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrcaAgentInput {
    /// Index into the caller's `kinematics: &mut [AgentKinematic]` slice.
    pub slot_idx: usize,
    /// Preferred velocity (`m/s`) aimed at the next smooth 2D waypoint (or WASD vector).
    pub pref_vel: [f32; 2],
    /// Maximum locomotion speed (`m/s`, e.g. `1.35 m/s` walk).
    pub max_speed_mps: f32,
    /// Collision radius (`m`, default [`ORCA_PED_RADIUS_M`] = `0.32 m`).
    pub radius_m: f32,
    /// A controlled actor signals motion to neighbours. Its controller
    /// alone advances it and owns its durable pose.
    pub is_protagonist_manual: bool,
    /// Optional target building ID exempted from static OBB pushout while entering/exiting.
    pub allow_building_id: Option<u64>,
    /// Nearest `NonGridRoadEdge` unit tangent for `+0.35 m` right-hand sidewalk lane bias.
    pub road_tangent: Option<[f32; 2]>,
    /// `true` if the pedestrian is stepping off a curb toward a carriageway.
    pub at_curb_edge: bool,
}

/// Telemetry counters returned by [`step_orca_avoidance`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OrcaStepStats {
    pub agents_stepped: usize,
    pub static_pushouts: usize,
    pub vehicle_curb_holds: usize,
    pub orca_constraints_active: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct OrcaLine {
    point: [f32; 2],
    dir: [f32; 2],
}

#[derive(Clone, Copy, Debug, Default)]
struct HashBucket {
    key: u64,
    generation: u32,
    head: i32,
}

/// Flat generation-stamped `2 m` open-addressed spatial hash (`0` per-tick heap allocations).
#[derive(Clone, Debug, Default)]
struct OrcaSpatialHash2m {
    buckets: Vec<HashBucket>,
    next_in_cell: Vec<i32>,
    generation: u32,
}

impl OrcaSpatialHash2m {
    #[inline(always)]
    fn pack_cell_key(cx: i32, cz: i32, level: i8) -> u64 {
        let kx = ((i64::from(cx) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
        let kz = ((i64::from(cz) + (1_i64 << 24)) as u64) & 0x01FF_FFFF;
        let kl = (level as u8) as u64;
        (1_u64 << 63) | kx | (kz << 25) | (kl << 50)
    }

    #[inline(always)]
    fn fib_slot(key: u64, shift: u32) -> usize {
        let mixed = key ^ (key >> 25);
        (mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize
    }

    fn prepare(&mut self, agent_count: usize) {
        let needed_buckets = (agent_count.saturating_mul(4)).max(256).next_power_of_two();
        if self.buckets.len() < needed_buckets {
            self.buckets.clear();
            self.buckets.resize(needed_buckets, HashBucket::default());
            self.generation = 1;
        } else {
            self.generation = self.generation.wrapping_add(1);
            if self.generation == 0 {
                self.buckets.fill(HashBucket::default());
                self.generation = 1;
            }
        }
        if self.next_in_cell.len() < agent_count {
            self.next_in_cell.resize(agent_count, -1);
        }
    }

    #[inline(always)]
    fn insert(&mut self, local_idx: usize, pos: [f32; 2], level: i8) {
        let cx = (pos[0] * 0.5).floor() as i32;
        let cz = (pos[1] * 0.5).floor() as i32;
        let key = Self::pack_cell_key(cx, cz, level);
        let len = self.buckets.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let cur_gen = self.generation;
        let mut slot = Self::fib_slot(key, shift) & mask;
        loop {
            let b = self.buckets[slot];
            if b.generation != cur_gen {
                self.next_in_cell[local_idx] = -1;
                self.buckets[slot] = HashBucket {
                    key,
                    generation: cur_gen,
                    head: local_idx as i32,
                };
                return;
            }
            if b.key == key {
                self.next_in_cell[local_idx] = b.head;
                self.buckets[slot].head = local_idx as i32;
                return;
            }
            slot = (slot + 1) & mask;
        }
    }

    #[inline(always)]
    fn cell_head(&self, cx: i32, cz: i32, level: i8) -> i32 {
        let key = Self::pack_cell_key(cx, cz, level);
        let len = self.buckets.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let cur_gen = self.generation;
        let mut slot = Self::fib_slot(key, shift) & mask;
        loop {
            let b = self.buckets[slot];
            if b.generation != cur_gen {
                return -1;
            }
            if b.key == key {
                return b.head;
            }
            slot = (slot + 1) & mask;
        }
    }

    fn heap_capacity_bytes(&self) -> usize {
        self.buckets.capacity() * std::mem::size_of::<HashBucket>()
            + self.next_in_cell.capacity() * std::mem::size_of::<i32>()
    }
}

/// Reusable zero-allocation scratch state for [`step_orca_avoidance`].
#[derive(Clone, Debug, Default)]
pub struct OrcaAvoidanceStep {
    spatial: OrcaSpatialHash2m,
    snap_pos: Vec<[f32; 2]>,
    snap_vel: Vec<[f32; 2]>,
    snap_level: Vec<i8>,
    snap_active: Vec<bool>,
    out_vel: Vec<[f32; 2]>,
}

impl OrcaAvoidanceStep {
    pub fn new() -> Self {
        Self::with_capacity(256)
    }

    pub fn with_capacity(agent_cap: usize) -> Self {
        let mut s = Self::default();
        s.ensure_capacity(agent_cap);
        s
    }

    fn ensure_capacity(&mut self, count: usize) {
        self.spatial.prepare(count);
        if self.snap_pos.len() < count {
            self.snap_pos.resize(count, [0.0, 0.0]);
            self.snap_vel.resize(count, [0.0, 0.0]);
            self.snap_level.resize(count, 0);
            self.snap_active.resize(count, false);
            self.out_vel.resize(count, [0.0, 0.0]);
        }
    }

    /// Total heap bytes retained across internal reusable buffers (assert zero growth after warmup).
    pub fn heap_capacity_bytes(&self) -> usize {
        self.spatial.heap_capacity_bytes()
            + self.snap_pos.capacity() * std::mem::size_of::<[f32; 2]>()
            + self.snap_vel.capacity() * std::mem::size_of::<[f32; 2]>()
            + self.snap_level.capacity() * std::mem::size_of::<i8>()
            + self.snap_active.capacity() * std::mem::size_of::<bool>()
            + self.out_vel.capacity() * std::mem::size_of::<[f32; 2]>()
    }

    /// Convenience method delegating to [`step_orca_avoidance`].
    #[inline]
    pub fn step(
        &mut self,
        kinematics: &mut [AgentKinematic],
        inputs: &[OrcaAgentInput],
        vehicles: &[DynamicVehicleVo],
        dt_s: f32,
        clearance: Option<(&mut ChunkClearanceCache, Option<&RegionalWorld>)>,
    ) -> OrcaStepStats {
        step_orca_avoidance(kinematics, inputs, vehicles, dt_s, clearance, self)
    }
}

#[inline(always)]
fn v2_add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

#[inline(always)]
fn v2_sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

#[inline(always)]
fn v2_scale(a: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] * s, a[1] * s]
}

#[inline(always)]
fn v2_dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline(always)]
fn v2_det(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

#[inline(always)]
fn v2_len_sq(a: [f32; 2]) -> f32 {
    a[0] * a[0] + a[1] * a[1]
}

#[inline(always)]
fn v2_clamp_len(a: [f32; 2], max_len: f32) -> [f32; 2] {
    let l2 = v2_len_sq(a);
    let m2 = max_len * max_len;
    if l2 > m2 && l2 > 1e-10 {
        let s = max_len / l2.sqrt();
        [a[0] * s, a[1] * s]
    } else {
        a
    }
}

/// Construct one 2D ORCA/HRVO half-plane constraint avoiding disc obstacle `b` at `(pos_b, vel_b, rad_b)`.
///
/// Feasible velocities satisfy `v2_det(line.dir, v - line.point) >= 0`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn build_orca_line(
    pos_a: [f32; 2],
    vel_a: [f32; 2],
    rad_a: f32,
    pos_b: [f32; 2],
    vel_b: [f32; 2],
    rad_b: f32,
    tau_s: f32,
    inv_dt: f32,
    responsibility: f32,
) -> Option<OrcaLine> {
    let rel_pos = v2_sub(pos_b, pos_a);
    let rel_vel = v2_sub(vel_a, vel_b);
    let dist_sq = v2_len_sq(rel_pos);
    let comb_rad = (rad_a + rad_b).max(0.05);
    let comb_rad_sq = comb_rad * comb_rad;
    let inv_tau = 1.0 / tau_s.max(0.1);

    let (dir, u) = if dist_sq > comb_rad_sq {
        let w = v2_sub(rel_vel, v2_scale(rel_pos, inv_tau));
        let w_len_sq = v2_len_sq(w);
        let dot_p = v2_dot(w, rel_pos);

        if dot_p < 0.0 && dot_p * dot_p > comb_rad_sq * w_len_sq {
            // Project onto cutoff circle.
            let w_len = w_len_sq.sqrt();
            if w_len <= 1e-6 {
                return None;
            }
            let unit_w = v2_scale(w, 1.0 / w_len);
            let line_dir = [unit_w[1], -unit_w[0]];
            let u_vec = v2_scale(unit_w, comb_rad * inv_tau - w_len);
            (line_dir, u_vec)
        } else {
            // Project onto VO legs (deterministic right-hand HRVO tie-break on collinear head-on!).
            let leg = (dist_sq - comb_rad_sq).max(0.0).sqrt();
            let det_pw = v2_det(rel_pos, w);
            let line_dir = if det_pw >= -1e-4 {
                // `+right` leg in XZ plane (`+X` East, `+Z` South) -> both opposing agents pass right!
                [
                    (rel_pos[0] * leg - rel_pos[1] * comb_rad) / dist_sq,
                    (rel_pos[0] * comb_rad + rel_pos[1] * leg) / dist_sq,
                ]
            } else {
                [
                    -(rel_pos[0] * leg + rel_pos[1] * comb_rad) / dist_sq,
                    -(-rel_pos[0] * comb_rad + rel_pos[1] * leg) / dist_sq,
                ]
            };
            let proj = v2_scale(line_dir, v2_dot(rel_vel, line_dir));
            let u_vec = v2_sub(proj, rel_vel);
            (line_dir, u_vec)
        }
    } else {
        // Already overlapping: resolve separation within `dt_s`.
        let w = v2_sub(rel_vel, v2_scale(rel_pos, inv_dt));
        let w_len = v2_len_sq(w).sqrt();
        let unit_w = if w_len > 1e-5 {
            v2_scale(w, 1.0 / w_len)
        } else if dist_sq > 1e-8 {
            let d = dist_sq.sqrt();
            [-rel_pos[0] / d, -rel_pos[1] / d]
        } else {
            // Exact overlap tie-break to +X.
            [1.0, 0.0]
        };
        let line_dir = [unit_w[1], -unit_w[0]];
        let u_vec = v2_scale(unit_w, comb_rad * inv_dt - w_len);
        (line_dir, u_vec)
    };

    Some(OrcaLine {
        point: v2_add(vel_a, v2_scale(u, responsibility)),
        dir,
    })
}

/// 1D LP along constraint line `line_no` subject to `||v|| <= radius` and lines `0..line_no`.
fn linear_program_1(
    lines: &[OrcaLine],
    line_no: usize,
    radius: f32,
    opt_vel: [f32; 2],
    direction_opt: bool,
    result: &mut [f32; 2],
) -> bool {
    let line = lines[line_no];
    let dot_p = v2_dot(line.point, line.dir);
    let disc = dot_p * dot_p + radius * radius - v2_len_sq(line.point);
    if disc < 0.0 {
        return false;
    }
    let sqrt_disc = disc.sqrt();
    let mut t_left = -dot_p - sqrt_disc;
    let mut t_right = -dot_p + sqrt_disc;

    for prev in &lines[..line_no] {
        let denom = v2_det(line.dir, prev.dir);
        let numer = v2_det(prev.dir, v2_sub(line.point, prev.point));
        if denom.abs() <= ORCA_EPS {
            if numer < 0.0 {
                return false;
            }
            continue;
        }
        let t = numer / denom;
        if denom >= 0.0 {
            t_right = t_right.min(t);
        } else {
            t_left = t_left.max(t);
        }
        if t_left > t_right {
            return false;
        }
    }

    if direction_opt {
        let t = if v2_dot(opt_vel, line.dir) > 0.0 {
            t_right
        } else {
            t_left
        };
        *result = v2_add(line.point, v2_scale(line.dir, t));
    } else {
        let t = v2_dot(line.dir, v2_sub(opt_vel, line.point)).clamp(t_left, t_right);
        *result = v2_add(line.point, v2_scale(line.dir, t));
    }
    true
}

/// 2D LP minimizing `||v - opt_vel||` subject to `||v|| <= radius` and `lines`.
/// Returns the first failing constraint index (or `lines.len()` if feasible).
fn linear_program_2(
    lines: &[OrcaLine],
    radius: f32,
    opt_vel: [f32; 2],
    direction_opt: bool,
    result: &mut [f32; 2],
) -> usize {
    if direction_opt {
        *result = v2_scale(opt_vel, radius);
    } else {
        *result = v2_clamp_len(opt_vel, radius);
    }
    for i in 0..lines.len() {
        if v2_det(lines[i].dir, v2_sub(lines[i].point, *result)) > 0.0 {
            let temp = *result;
            if !linear_program_1(lines, i, radius, opt_vel, direction_opt, result) {
                *result = temp;
                return i;
            }
        }
    }
    lines.len()
}

/// Infeasible-crowd fallback minimizing worst-case constraint violation on the stack (`0` allocs).
fn linear_program_3(lines: &[OrcaLine], begin_line: usize, radius: f32, result: &mut [f32; 2]) {
    let mut distance = 0.0_f32;
    let mut proj_lines = [OrcaLine::default(); MAX_ORCA_LINES];

    for i in begin_line..lines.len() {
        if v2_det(lines[i].dir, v2_sub(lines[i].point, *result)) > distance {
            let mut proj_len = 0usize;
            for prev in &lines[..i] {
                if proj_len >= MAX_ORCA_LINES {
                    break;
                }
                let det = v2_det(lines[i].dir, prev.dir);
                let point = if det.abs() <= ORCA_EPS {
                    if v2_dot(lines[i].dir, prev.dir) > 0.0 {
                        continue;
                    }
                    v2_scale(v2_add(lines[i].point, prev.point), 0.5)
                } else {
                    let s = v2_det(prev.dir, v2_sub(lines[i].point, prev.point)) / det;
                    v2_add(lines[i].point, v2_scale(lines[i].dir, s))
                };
                let raw_dir = v2_sub(prev.dir, lines[i].dir);
                let dlen = v2_len_sq(raw_dir).sqrt();
                if dlen <= ORCA_EPS {
                    continue;
                }
                proj_lines[proj_len] = OrcaLine {
                    point,
                    dir: v2_scale(raw_dir, 1.0 / dlen),
                };
                proj_len += 1;
            }
            let temp = *result;
            let opt_dir = [-lines[i].dir[1], lines[i].dir[0]];
            if linear_program_2(&proj_lines[..proj_len], radius, opt_dir, true, result) < proj_len {
                *result = temp;
            }
            distance = v2_det(lines[i].dir, v2_sub(lines[i].point, *result));
        }
    }
}

/// A pedestrian yielding to a vehicle must retain their current space in
/// the crowd pass. Check the same time-to-contact rule before a following
/// pedestrian can take that tile.
pub(crate) fn wait_at_curb(
    k: &AgentKinematic,
    at_curb: bool,
    vehicles: &[DynamicVehicleVo],
) -> bool {
    let origin = kinematic_world_pos_2d(k);
    let desired = [k.goal_x as f32 - origin[0], k.goal_y as f32 - origin[1]];
    let scale = 0.96 / desired[0].hypot(desired[1]).max(0.96);
    vehicles.iter().any(|v| {
        evaluate_vehicle_vo_and_curb_hold(
            origin,
            v2_scale(desired, scale),
            ORCA_PED_RADIUS_M,
            at_curb,
            v,
        )
        .0
    })
}

/// Keep the continuous correction inside the cell won in the occupancy pass.
/// A lateral push must never steal a second tile or undo a chain of moves.
pub(crate) fn align_reserved_tile(k: &mut AgentKinematic, won: worldgen::Point) {
    let offset = |raw: i32, cell: i32, sub: i16| {
        ((i64::from(raw) - i64::from(cell)) * 1024 + i64::from(sub)).clamp(-460, 460) as i16
    };
    k.sub_x = offset(k.pos_x, won.x, k.sub_x);
    k.sub_y = offset(k.pos_y, won.y, k.sub_y);
    k.pos_x = won.x;
    k.pos_y = won.y;
}

/// Evaluate capsule closest-point and curb-hold TTC against a moving vehicle VO.
#[inline]
fn evaluate_vehicle_vo_and_curb_hold(
    ped_pos: [f32; 2],
    ped_pref_vel: [f32; 2],
    ped_rad: f32,
    at_curb_edge: bool,
    veh: &DynamicVehicleVo,
) -> (bool, [f32; 2], f32) {
    let f_len = veh.forward[0].hypot(veh.forward[1]);
    let fwd = if f_len > 1e-4 {
        [veh.forward[0] / f_len, veh.forward[1] / f_len]
    } else if veh.speed_mps > 1e-4 {
        let vl = veh.vel[0].hypot(veh.vel[1]).max(1e-4);
        [veh.vel[0] / vl, veh.vel[1] / vl]
    } else {
        [1.0, 0.0]
    };

    let rel = v2_sub(ped_pos, veh.pos);
    let along = v2_dot(rel, fwd);
    let lateral = (rel[0] * fwd[1] - rel[1] * fwd[0]).abs();
    let spine_half = (veh.half_length - veh.half_width).max(0.0);
    let clamped_along = along.clamp(-spine_half, spine_half);
    let closest_spine = v2_add(veh.pos, v2_scale(fwd, clamped_along));
    let capsule_rad = veh.half_width.max(0.5) + 0.15;

    // Curb hold if an oncoming moving vehicle reaches the pedestrian's path within `< 2.5 s`.
    let mut should_hold = false;
    if veh.speed_mps > 0.5 && along > -veh.half_length {
        let dist_ahead = (along - veh.half_length).max(0.0);
        let ttc = dist_ahead / veh.speed_mps;
        if ttc < ORCA_VEHICLE_CURB_TTC_S {
            // Check whether pedestrian is about to step into the vehicle corridor (`lat <= half_width + r + 0.5`).
            let pred_pos = v2_add(ped_pos, v2_scale(ped_pref_vel, ttc.min(1.0)));
            let pred_rel = v2_sub(pred_pos, veh.pos);
            let pred_lat = (pred_rel[0] * fwd[1] - pred_rel[1] * fwd[0]).abs();
            let lane_guard = veh.half_width + ped_rad + 0.50;
            let entering_lane = pred_lat <= lane_guard && pred_lat < lateral + 0.05;
            if (at_curb_edge && lateral <= lane_guard + 1.25) || entering_lane {
                should_hold = true;
            }
        }
    }

    (should_hold, closest_spine, capsule_rad)
}

/// Apply gentle `+0.35 m` right-hand sidewalk lane bias relative to the nearest road tangent.
#[inline]
fn apply_right_hand_lane_bias(
    pref_vel: [f32; 2],
    max_speed: f32,
    road_tangent: Option<[f32; 2]>,
) -> [f32; 2] {
    let Some(raw_t) = road_tangent else {
        return pref_vel;
    };
    let speed = pref_vel[0].hypot(pref_vel[1]);
    if speed < 0.15 {
        return pref_vel;
    }
    let t_len = raw_t[0].hypot(raw_t[1]);
    if t_len < 1e-4 {
        return pref_vel;
    }
    let mut tx = raw_t[0] / t_len;
    let mut tz = raw_t[1] / t_len;
    if pref_vel[0] * tx + pref_vel[1] * tz < 0.0 {
        tx = -tx;
        tz = -tz;
    }
    // Right-hand perpendicular in world XZ (`+X` East, `+Z` South): `right = [-tz, tx]`.
    let rx = -tz;
    let rz = tx;
    let bias_mps = (ORCA_RIGHT_LANE_BIAS_M * 0.45).min(speed * 0.25);
    v2_clamp_len(
        [pref_vel[0] + rx * bias_mps, pref_vel[1] + rz * bias_mps],
        max_speed,
    )
}

/// Run one zero-allocation continuous 2D ORCA/HRVO reciprocal avoidance + dynamic vehicle VO +
/// analytic static OBB/circle pushout step across `inputs`, writing directly into `kinematics`.
pub fn step_orca_avoidance(
    kinematics: &mut [AgentKinematic],
    inputs: &[OrcaAgentInput],
    vehicles: &[DynamicVehicleVo],
    dt_s: f32,
    mut clearance: Option<(&mut ChunkClearanceCache, Option<&RegionalWorld>)>,
    scratch: &mut OrcaAvoidanceStep,
) -> OrcaStepStats {
    let mut stats = OrcaStepStats::default();
    let count = inputs.len();
    if count == 0 || !dt_s.is_finite() || dt_s <= 1e-4 {
        return stats;
    }
    let dt = dt_s.clamp(1.0 / 120.0, 1.5);
    let inv_dt = 1.0 / dt;

    scratch.ensure_capacity(count);

    // 1. Snapshot positions/velocities and populate flat generation-stamped 2 m spatial hash.
    for (local_i, inp) in inputs.iter().enumerate() {
        let Some(k) = kinematics.get(inp.slot_idx) else {
            scratch.snap_active[local_i] = false;
            continue;
        };
        let alive = (k.flags & FLAG_ALIVE) != 0;
        let mobile = (k.flags & (FLAG_SEATED | FLAG_SLEEPING)) == 0;
        scratch.snap_active[local_i] = alive;
        if !alive {
            continue;
        }
        let pos = kinematic_world_pos_2d(k);
        let vel = if mobile && inp.is_protagonist_manual {
            v2_clamp_len(inp.pref_vel, inp.max_speed_mps.max(0.05))
        } else if mobile {
            kinematic_vel_mps_2d(k)
        } else {
            [0.0, 0.0]
        };
        scratch.snap_pos[local_i] = pos;
        scratch.snap_vel[local_i] = vel;
        scratch.snap_level[local_i] = k.level;
        scratch.spatial.insert(local_i, pos, k.level);
    }

    let neighbor_dist_sq = ORCA_NEIGHBOR_DIST_M * ORCA_NEIGHBOR_DIST_M;

    // 2. Solve per-agent 2D ORCA/HRVO linear program (stack-only, 0 heap allocs).
    for (local_i, inp) in inputs.iter().enumerate() {
        if !scratch.snap_active[local_i] {
            scratch.out_vel[local_i] = [0.0, 0.0];
            continue;
        }
        let Some(k) = kinematics.get(inp.slot_idx) else {
            continue;
        };
        if (k.flags & (FLAG_SEATED | FLAG_SLEEPING)) != 0 {
            scratch.out_vel[local_i] = [0.0, 0.0];
            continue;
        }

        let pos_a = scratch.snap_pos[local_i];
        let vel_a = scratch.snap_vel[local_i];
        let level_a = scratch.snap_level[local_i];
        let rad_a = if inp.radius_m > 0.05 {
            inp.radius_m
        } else {
            ORCA_PED_RADIUS_M
        };
        let max_speed = inp.max_speed_mps.max(0.05);

        if inp.is_protagonist_manual {
            // Already moved by its controller. Only the predicted velocity
            // participates in the neighbours' avoidance constraints.
            scratch.out_vel[local_i] = scratch.snap_vel[local_i];
            continue;
        }

        let pref_vel = apply_right_hand_lane_bias(inp.pref_vel, max_speed, inp.road_tangent);

        // Gather up to `ORCA_MAX_NEIGHBORS = 8` closest same-level neighbors from `3x3` 2 m cells.
        let cx = (pos_a[0] * 0.5).floor() as i32;
        let cz = (pos_a[1] * 0.5).floor() as i32;
        let mut neighbors: [(f32, usize); ORCA_MAX_NEIGHBORS] =
            [(f32::MAX, usize::MAX); ORCA_MAX_NEIGHBORS];
        let mut nb_count = 0usize;

        for dz in -2..=2 {
            for dx in -2..=2 {
                let mut cur = scratch.spatial.cell_head(cx + dx, cz + dz, level_a);
                while cur >= 0 {
                    let local_j = cur as usize;
                    cur = scratch.spatial.next_in_cell[local_j];
                    if local_j == local_i || !scratch.snap_active[local_j] {
                        continue;
                    }
                    let d2 = v2_len_sq(v2_sub(scratch.snap_pos[local_j], pos_a));
                    if d2 > neighbor_dist_sq {
                        continue;
                    }
                    // Deterministic insertion sorted by `(dist_sq, slot_idx)`.
                    let cand_slot = inputs[local_j].slot_idx;
                    if nb_count < ORCA_MAX_NEIGHBORS {
                        neighbors[nb_count] = (d2, local_j);
                        nb_count += 1;
                        let mut p = nb_count - 1;
                        while p > 0 {
                            let (pd, pj) = neighbors[p - 1];
                            let pslot = inputs[pj].slot_idx;
                            if (d2, cand_slot) < (pd, pslot) {
                                neighbors.swap(p - 1, p);
                                p -= 1;
                            } else {
                                break;
                            }
                        }
                    } else {
                        let (last_d, last_j) = neighbors[ORCA_MAX_NEIGHBORS - 1];
                        let last_slot = inputs[last_j].slot_idx;
                        if (d2, cand_slot) < (last_d, last_slot) {
                            neighbors[ORCA_MAX_NEIGHBORS - 1] = (d2, local_j);
                            let mut p = ORCA_MAX_NEIGHBORS - 1;
                            while p > 0 {
                                let (pd, pj) = neighbors[p - 1];
                                let pslot = inputs[pj].slot_idx;
                                if (d2, cand_slot) < (pd, pslot) {
                                    neighbors.swap(p - 1, p);
                                    p -= 1;
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut lines = [OrcaLine::default(); MAX_ORCA_LINES];
        let mut num_lines = 0usize;
        let mut curb_hold = false;

        // 2a. Moving vehicle VOs (`tau_veh = 3.0 s`, `alpha = 1.0`) + curb hold (`TTC < 2.5 s`).
        if level_a == 0 {
            for veh in vehicles {
                let (hold, closest_spine, cap_rad) = evaluate_vehicle_vo_and_curb_hold(
                    pos_a,
                    pref_vel,
                    rad_a,
                    inp.at_curb_edge,
                    veh,
                );
                if hold {
                    curb_hold = true;
                    break;
                }
                let d2 = v2_len_sq(v2_sub(closest_spine, pos_a));
                let range = cap_rad + rad_a + veh.speed_mps * ORCA_TAU_VEH_S + 2.0;
                if d2 > range * range || num_lines >= MAX_ORCA_LINES {
                    continue;
                }
                if let Some(line) = build_orca_line(
                    pos_a,
                    vel_a,
                    rad_a,
                    closest_spine,
                    veh.vel,
                    cap_rad,
                    ORCA_TAU_VEH_S,
                    inv_dt,
                    1.0,
                ) {
                    lines[num_lines] = line;
                    num_lines += 1;
                }
            }
        }

        if curb_hold {
            scratch.out_vel[local_i] = [0.0, 0.0];
            stats.vehicle_curb_holds += 1;
            stats.agents_stepped += 1;
            continue;
        }

        // 2b. Reciprocal pedestrian ORCA/HRVO constraints (`tau_ped = 2.0 s`, `<= 8` neighbors).
        for &(_, local_j) in &neighbors[..nb_count] {
            if num_lines >= MAX_ORCA_LINES {
                break;
            }
            let inp_b = &inputs[local_j];
            let rad_b = if inp_b.radius_m > 0.05 {
                inp_b.radius_m
            } else {
                ORCA_PED_RADIUS_M
            };
            let vel_b = scratch.snap_vel[local_j];
            let pref_b_sq = v2_len_sq(inp_b.pref_vel);
            let responsibility = if inp_b.is_protagonist_manual {
                1.0
            } else if v2_len_sq(vel_b) < 0.0025 && pref_b_sq < 0.0025 {
                0.85
            } else {
                0.5
            };
            if let Some(line) = build_orca_line(
                pos_a,
                vel_a,
                rad_a,
                scratch.snap_pos[local_j],
                vel_b,
                rad_b,
                ORCA_TAU_PED_S,
                inv_dt,
                responsibility,
            ) {
                lines[num_lines] = line;
                num_lines += 1;
            }
        }

        let mut solved_vel = pref_vel;
        if num_lines > 0 {
            stats.orca_constraints_active += num_lines;
            let fail_idx = linear_program_2(
                &lines[..num_lines],
                max_speed,
                pref_vel,
                false,
                &mut solved_vel,
            );
            if fail_idx < num_lines {
                linear_program_3(&lines[..num_lines], fail_idx, max_speed, &mut solved_vel);
            }
        } else {
            solved_vel = v2_clamp_len(pref_vel, max_speed);
        }
        scratch.out_vel[local_i] = solved_vel;
        stats.agents_stepped += 1;
    }

    // 3. Integrate continuous position + analytic post-ORCA pushout from static OBBs/circles
    //    + write directly into `AgentKinematic::{pos_x, pos_y, sub_x, sub_y, vel_x, vel_y}`.
    for (local_i, inp) in inputs.iter().enumerate() {
        if !scratch.snap_active[local_i] || inp.is_protagonist_manual {
            continue;
        }
        let Some(k) = kinematics.get_mut(inp.slot_idx) else {
            continue;
        };
        if (k.flags & (FLAG_SEATED | FLAG_SLEEPING)) != 0 {
            continue;
        }
        let cur_pos = scratch.snap_pos[local_i];
        let mut vel = scratch.out_vel[local_i];
        let mut next_pos = v2_add(cur_pos, v2_scale(vel, dt));

        if k.level == 0
            && let Some((cache, reg)) = clearance.as_mut()
        {
            let rad_a = if inp.radius_m > 0.05 {
                inp.radius_m
            } else {
                ORCA_PED_RADIUS_M
            };
            let (pushed, did_push) =
                cache.pushout_static_2d(*reg, next_pos, rad_a, inp.allow_building_id);
            if did_push {
                next_pos = pushed;
                vel = v2_clamp_len(
                    v2_scale(v2_sub(next_pos, cur_pos), inv_dt),
                    inp.max_speed_mps.max(0.05),
                );
                stats.static_pushouts += 1;
            }
        }

        write_kinematic_world_pos_vel(k, next_pos, vel);
    }

    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::clearance::{ChunkClearanceCache, ChunkClearanceData};
    use smallvec::SmallVec;
    use worldgen::{
        ChunkCoord,
        regional::nav_topology::{StaticObstacle2D, StaticObstacleKind, StaticObstacleShape2D},
    };

    #[test]
    fn sub_fixed_point_wraps_cleanly_across_positive_and_negative_tile_boundaries() {
        let mut k = AgentKinematic::default();
        for &wx in &[-10.75, -0.501, -0.500, -0.499, 0.0, 0.499, 0.500, 12.625] {
            for &wz in &[-3.25, -0.500, 0.499, 4.75] {
                write_kinematic_world_pos_vel(&mut k, [wx, wz], [1.25, -0.75]);
                assert!(
                    (-512..512).contains(&k.sub_x),
                    "sub_x out of [-512, 512): {}",
                    k.sub_x
                );
                assert!(
                    (-512..512).contains(&k.sub_y),
                    "sub_y out of [-512, 512): {}",
                    k.sub_y
                );
                let dec = kinematic_world_pos_2d(&k);
                assert!(
                    (dec[0] - wx).abs() < 0.002,
                    "x roundtrip {wx} -> {}",
                    dec[0]
                );
                assert!(
                    (dec[1] - wz).abs() < 0.002,
                    "z roundtrip {wz} -> {}",
                    dec[1]
                );
                assert_eq!(k.vel_x, 125);
                assert_eq!(k.vel_y, -75);
            }
        }
    }

    #[test]
    fn orca_head_on_pedestrians_pass_cleanly_without_collision_or_deadlock() {
        let mut kins = vec![
            AgentKinematic {
                pos_x: 0,
                pos_y: 5,
                goal_x: 10,
                goal_y: 5,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentKinematic {
                pos_x: 10,
                pos_y: 5,
                goal_x: 0,
                goal_y: 5,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
        ];
        let mut scratch = OrcaAvoidanceStep::new();
        let mut min_dist = f32::MAX;
        let dt = 0.1_f32;

        for _ in 0..120 {
            let p0 = kinematic_world_pos_2d(&kins[0]);
            let p1 = kinematic_world_pos_2d(&kins[1]);
            let pref = |p: [f32; 2], g: [f32; 2]| -> [f32; 2] {
                let dx = g[0] - p[0];
                let dz = g[1] - p[1];
                let d = dx.hypot(dz);
                if d < 0.1 {
                    [0.0, 0.0]
                } else {
                    let spd = 1.2_f32.min(d / dt);
                    [dx / d * spd, dz / d * spd]
                }
            };
            let inputs = [
                OrcaAgentInput {
                    slot_idx: 0,
                    pref_vel: pref(p0, [10.0, 5.0]),
                    max_speed_mps: 1.35,
                    radius_m: ORCA_PED_RADIUS_M,
                    is_protagonist_manual: false,
                    allow_building_id: None,
                    road_tangent: Some([1.0, 0.0]),
                    at_curb_edge: false,
                },
                OrcaAgentInput {
                    slot_idx: 1,
                    pref_vel: pref(p1, [0.0, 5.0]),
                    max_speed_mps: 1.35,
                    radius_m: ORCA_PED_RADIUS_M,
                    is_protagonist_manual: false,
                    allow_building_id: None,
                    road_tangent: Some([1.0, 0.0]),
                    at_curb_edge: false,
                },
            ];
            let _ = step_orca_avoidance(&mut kins, &inputs, &[], dt, None, &mut scratch);
            let q0 = kinematic_world_pos_2d(&kins[0]);
            let q1 = kinematic_world_pos_2d(&kins[1]);
            min_dist = min_dist.min((q0[0] - q1[0]).hypot(q0[1] - q1[1]));
        }

        let end0 = kinematic_world_pos_2d(&kins[0]);
        let end1 = kinematic_world_pos_2d(&kins[1]);
        assert!(
            min_dist >= 2.0 * ORCA_PED_RADIUS_M - 0.04,
            "head-on ORCA agents collided: min_dist={min_dist:.3} m < {:.3} m",
            2.0 * ORCA_PED_RADIUS_M
        );
        assert!(
            (end0[0] - 10.0).hypot(end0[1] - 5.0) < 0.5,
            "agent 0 failed to reach goal: {end0:?}"
        );
        assert!(
            (end1[0] - 0.0).hypot(end1[1] - 5.0) < 0.5,
            "agent 1 failed to reach goal: {end1:?}"
        );
    }

    #[test]
    fn a_crossing_controller_changes_avoidance_without_being_moved_twice() {
        let trial = |speed: f32| {
            let controlled = AgentKinematic {
                pos_x: -1,
                pos_y: -2,
                goal_x: -1,
                goal_y: -2,
                flags: FLAG_ALIVE,
                ..Default::default()
            };
            let mut actors = [
                controlled,
                AgentKinematic {
                    pos_x: -1,
                    pos_y: 0,
                    vel_y: -90,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
            ];
            let inputs = [
                OrcaAgentInput {
                    slot_idx: 0,
                    pref_vel: [0., speed],
                    max_speed_mps: 4.,
                    is_protagonist_manual: true,
                    ..Default::default()
                },
                OrcaAgentInput {
                    slot_idx: 1,
                    pref_vel: [0., -0.9],
                    max_speed_mps: 1.,
                    ..Default::default()
                },
            ];
            let mut scratch = OrcaAvoidanceStep::new();
            step_orca_avoidance(&mut actors, &inputs, &[], 0.1, None, &mut scratch);
            assert_eq!(actors[0], controlled);
            actors[1]
        };
        assert_ne!(trial(1.43), trial(-1.43));
    }

    #[test]
    fn reciprocal_correction_preserves_an_accepted_or_blocked_tile() {
        let mut k = AgentKinematic {
            pos_x: -7,
            pos_y: 4,
            sub_x: 70,
            sub_y: -18,
            ..Default::default()
        };
        align_reserved_tile(&mut k, worldgen::Point::new(-8, 4));
        assert_eq!((k.pos_x, k.pos_y, k.sub_x, k.sub_y), (-8, 4, 460, -18));
        align_reserved_tile(&mut k, worldgen::Point::new(-8, 5));
        assert_eq!((k.pos_x, k.pos_y, k.sub_x, k.sub_y), (-8, 5, 460, -460));
    }

    #[test]
    fn orca_curb_hold_stops_pedestrian_when_oncoming_vehicle_ttc_below_2_5s() {
        let mut kins = vec![AgentKinematic {
            pos_x: 10,
            pos_y: 8,
            goal_x: 10,
            goal_y: 4,
            flags: FLAG_ALIVE,
            ..Default::default()
        }];
        let mut scratch = OrcaAvoidanceStep::new();
        // Vehicle at (4.0, 6.0) moving East at 6.0 m/s -> reaches x=10 in ~0.62 s (< 2.5 s).
        let veh = DynamicVehicleVo {
            pos: [4.0, 6.0],
            vel: [6.0, 0.0],
            forward: [1.0, 0.0],
            half_length: 2.3,
            half_width: 1.0,
            speed_mps: 6.0,
        };
        let inputs = [OrcaAgentInput {
            slot_idx: 0,
            pref_vel: [0.0, -1.2],
            max_speed_mps: 1.35,
            radius_m: ORCA_PED_RADIUS_M,
            is_protagonist_manual: false,
            allow_building_id: None,
            road_tangent: None,
            at_curb_edge: true,
        }];
        assert!(wait_at_curb(&kins[0], true, &[veh]));
        let stats = step_orca_avoidance(&mut kins, &inputs, &[veh], 0.25, None, &mut scratch);
        assert_eq!(stats.vehicle_curb_holds, 1);
        assert_eq!((kins[0].vel_x, kins[0].vel_y), (0, 0));
    }

    #[test]
    fn orca_static_pushout_prevents_curb_car_clipping_and_has_zero_heap_growth() {
        let coord = ChunkCoord::new(0, 0);
        let car = StaticObstacle2D {
            id: 500,
            kind: StaticObstacleKind::CurbCarObb,
            shape: StaticObstacleShape2D::Obb {
                center: [8.0, 8.0],
                half_extents: [2.30, 1.00],
                angle_rad: 0.25,
            },
            door_world: None,
            approach_world: None,
        };
        let mut obs = SmallVec::new();
        obs.push(car);
        let mut cache = ChunkClearanceCache::new();
        cache.insert_custom(
            coord,
            ChunkClearanceData::build_from_parts(coord, 1, obs, SmallVec::new(), SmallVec::new()),
        );

        let build_world = || {
            let mut ks = Vec::with_capacity(64);
            for i in 0..64 {
                ks.push(AgentKinematic {
                    pos_x: 4 + (i % 8),
                    pos_y: 4 + (i / 8),
                    flags: FLAG_ALIVE,
                    ..Default::default()
                });
            }
            ks
        };

        let mut ks_a = build_world();
        let mut ks_b = build_world();
        let mut scratch_a = OrcaAvoidanceStep::with_capacity(64);
        let mut scratch_b = OrcaAvoidanceStep::with_capacity(64);

        let inputs: Vec<OrcaAgentInput> = (0..64)
            .map(|i| OrcaAgentInput {
                slot_idx: i,
                pref_vel: [1.0, 0.25],
                max_speed_mps: 1.35,
                radius_m: ORCA_PED_RADIUS_M,
                is_protagonist_manual: i == 0,
                allow_building_id: None,
                road_tangent: Some([1.0, 0.0]),
                at_curb_edge: false,
            })
            .collect();

        // Warmup 1 step, record scratch capacity.
        let _ = step_orca_avoidance(
            &mut ks_a,
            &inputs,
            &[],
            0.2,
            Some((&mut cache, None)),
            &mut scratch_a,
        );
        let _ = step_orca_avoidance(
            &mut ks_b,
            &inputs,
            &[],
            0.2,
            Some((&mut cache, None)),
            &mut scratch_b,
        );
        let cap = scratch_a.heap_capacity_bytes();

        for _ in 0..20 {
            let _ = step_orca_avoidance(
                &mut ks_a,
                &inputs,
                &[],
                0.2,
                Some((&mut cache, None)),
                &mut scratch_a,
            );
            let _ = step_orca_avoidance(
                &mut ks_b,
                &inputs,
                &[],
                0.2,
                Some((&mut cache, None)),
                &mut scratch_b,
            );
            for k in &ks_a {
                let p = kinematic_world_pos_2d(k);
                assert!(
                    car.signed_distance(f64::from(p[0]), f64::from(p[1]))
                        >= f64::from(ORCA_PED_RADIUS_M) - 0.02,
                    "agent clipped curb car OBB at {p:?}"
                );
            }
        }
        assert_eq!(
            scratch_a.heap_capacity_bytes(),
            cap,
            "OrcaAvoidanceStep must incur zero per-tick heap allocations"
        );
        assert_eq!(ks_a, ks_b, "ORCA avoidance must be bit-exact deterministic");
    }
}
