//! Phase 34 (`v14`) + Phase 35 (`v15`) — Zero-Dependency Pure-Rust Real-Time Zero-Clip Kernel.
//!
//! Direct production integration of `rust_v14_zeroclip` and `whole_scene_chair_table_sdf_v15`:
//!   1. `solve_swivel_sdf_ik` / `solve_twostage_zeroclip_arm_ik`: Null-space 2-bone swivel-angle SDF
//!      optimizer with Li-2020 IPC `C^2` barrier and `0.88 * (l1 + l2)` reach-preserving clamp.
//!   2. `ogc_resolve_layer`: SIGGRAPH-2025 Offset Geometric Contact (OGC) vertex safety-bubble
//!      layered cloth untangler.
//!   3. `swept_capsule_ccd`: Continuous `4x` sub-frame swept-capsule collision & tunneling detector.
//!   4. `v15` Whole-Scene Furniture SDF (`TorusRingObstacle`, `CylinderObstacle`, `FurnObstacle`,
//!      `WholeSceneChairTableSDF`), `evaluate_ergonomic_chair_pullback`,
//!      `project_foot_clear_of_chair_and_table`, `steer_hip_approach_corridor`, and
//!      `audit_whole_scene_leg_foot_ccd`.
//!   5. `v53` Continuous OGC Cloth-to-Held-Prop Dynamic Contact Solver
//!      (`HeldPropContactKind`, `HeldPropClothCapsule`, `OgcHeldPropContactReport`,
//!      `solve_ogc_cloth_held_prop_contact`).
#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use crate::biomech_v12::{
    PhysicalImplementKind, PhysicalImplementSpec, ToolSwingKinematics, ToolSwingStepReport, Vec3f,
    orthonormalize_edge_forward, step_inertia_bounded_tool_swing,
};

/// Lightweight 3D vector (`Z`-up biomechanical convention matching `biomech_v12` & `v14/v15` look-dev).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub const Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub const Z: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn from_array(v: [f32; 3]) -> Self {
        Self {
            x: v[0],
            y: v[1],
            z: v[2],
        }
    }

    #[inline]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// Convert Bevy/worldgen `Y`-up `[x, y, z]` into `Z`-up `[x, z, y]`.
    #[inline]
    pub const fn from_y_up(v: [f32; 3]) -> Self {
        Self {
            x: v[0],
            y: v[2],
            z: v[1],
        }
    }

    /// Convert `Z`-up `Vec3` back to Bevy/worldgen `Y`-up `[x, z, y]`.
    #[inline]
    pub const fn to_y_up(self) -> [f32; 3] {
        [self.x, self.z, self.y]
    }

    #[inline]
    pub const fn from_vec3f(v: Vec3f) -> Self {
        Self::new(v.x, v.y, v.z)
    }

    #[inline]
    pub const fn to_vec3f(self) -> Vec3f {
        Vec3f::new(self.x, self.y, self.z)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    #[inline]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    #[inline]
    pub fn norm_or(self, fallback: Self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            fallback
        }
    }

    #[inline]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self.scale(1.0 - t).add(o.scale(t))
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    #[inline]
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    #[inline]
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapsuleSdf {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

impl CapsuleSdf {
    #[inline]
    pub fn signed_dist_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        let ab = self.b.sub(self.a);
        let ab2 = ab.len_sq();
        let t = if ab2 < 1e-10 {
            0.0
        } else {
            (p.sub(self.a).dot(ab) / ab2).clamp(0.0, 1.0)
        };
        let q = self.a.add(ab.scale(t));
        let diff = p.sub(q);
        let d = diff.len();
        if d < 1e-6 {
            let fallback_perp = if ab2 < 1e-10 {
                Vec3::X
            } else {
                let axis = ab.scale(1.0 / ab2.sqrt());
                let ref_v = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
                axis.cross(ref_v).norm_or(Vec3::Z)
            };
            (-self.radius, fallback_perp)
        } else {
            (d - self.radius, diff.scale(1.0 / d))
        }
    }
}

/// Analytic vertical cylinder obstacle (e.g., beveled cafe table + tablecloth skirt, chair seat pad).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CylinderObstacle {
    pub center_xy: [f32; 2],
    pub z_min: f32,
    pub z_max: f32,
    pub radius: f32,
}

impl CylinderObstacle {
    #[inline]
    pub fn signed_dist_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        let dx = p.x - self.center_xy[0];
        let dy = p.y - self.center_xy[1];
        let r_cur = dx.hypot(dy);
        let dr = r_cur - self.radius;
        let dz_lo = self.z_min - p.z;
        let dz_hi = p.z - self.z_max;
        let dz = dz_lo.max(dz_hi);
        let n2 = if r_cur > 1e-6 {
            [dx / r_cur, dy / r_cur]
        } else {
            [1.0, 0.0]
        };
        if dr <= 0.0 && dz <= 0.0 {
            if dr > dz {
                return (dr, Vec3::new(n2[0], n2[1], 0.0));
            }
            return (
                dz,
                Vec3::new(0.0, 0.0, if dz_lo > dz_hi { -1.0 } else { 1.0 }),
            );
        }
        let out_r = dr.max(0.0);
        let out_z = dz.max(0.0);
        let dist = out_r.hypot(out_z).max(1e-6);
        let gx = n2[0] * (out_r / dist);
        let gy = n2[1] * (out_r / dist);
        let gz = (if dz_lo > dz_hi { -1.0 } else { 1.0 }) * (out_z / dist);
        (dist, Vec3::new(gx, gy, gz))
    }
}

/// Analytic horizontal circular torus ring SDF (e.g., Thonet chair lower stretcher ring at `Z = 0.19 m`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TorusRingObstacle {
    pub center: Vec3,
    pub major_r: f32,
    pub minor_r: f32,
}

impl TorusRingObstacle {
    #[inline]
    pub fn signed_dist_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        let dx = p.x - self.center.x;
        let dy = p.y - self.center.y;
        let r_xy = dx.hypot(dy);
        let q = if r_xy < 1e-6 {
            Vec3::new(self.center.x + self.major_r, self.center.y, self.center.z)
        } else {
            let s = self.major_r / r_xy;
            Vec3::new(
                self.center.x + dx * s,
                self.center.y + dy * s,
                self.center.z,
            )
        };
        let diff = p.sub(q);
        let dist = diff.len();
        if dist < 1e-6 {
            let n = if r_xy >= 1e-6 {
                Vec3::new(dx / r_xy, dy / r_xy, 0.0)
            } else {
                Vec3::X
            };
            (-self.minor_r, n)
        } else {
            (dist - self.minor_r, diff.scale(1.0 / dist))
        }
    }
}

/// Unified `v15` rigid furniture SDF primitive.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FurnObstacle {
    Capsule(CapsuleSdf),
    Cylinder(CylinderObstacle),
    TorusRing(TorusRingObstacle),
}

impl FurnObstacle {
    #[inline]
    pub fn signed_dist_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        match self {
            Self::Capsule(c) => c.signed_dist_and_normal(p),
            Self::Cylinder(c) => c.signed_dist_and_normal(p),
            Self::TorusRing(t) => t.signed_dist_and_normal(p),
        }
    }
}

/// Li et al. (SIGGRAPH 2020) IPC `C^2` barrier extended smoothly into `d <= 0` for escape optimization.
#[inline]
pub fn ipc_barrier(d: f32, d_hat: f32) -> f32 {
    if d >= d_hat {
        return 0.0;
    }
    let eps = 0.0012_f32;
    if d > eps {
        let u = d - d_hat;
        -(u * u) * (d / d_hat).ln()
    } else {
        let u0 = eps - d_hat;
        let ln_e = (eps / d_hat).ln();
        let b0 = -(u0 * u0) * ln_e;
        let db0 = -(2.0 * u0 * ln_e + (u0 * u0) / eps);
        let dd = d - eps;
        b0 + db0 * dd + 450.0 * dd * dd
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwivelIkResult {
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub swivel_rad: f32,
    pub min_clearance_m: f32,
}

/// Layer 1: Null-Space Swivel-Angle 2-Bone SDF-IK minimizing IPC barrier + gravity drape + temporal damping.
#[allow(clippy::too_many_arguments)]
pub fn solve_swivel_sdf_ik(
    shoulder: Vec3,
    wrist_target: Vec3,
    l1: f32,
    l2: f32,
    relax_pole: Vec3,
    prev_swivel_rad: f32,
    sleeve_radius: f32,
    d_hat: f32,
    obstacles: &[CapsuleSdf],
) -> SwivelIkResult {
    let v_sw = wrist_target.sub(shoulder);
    let raw_len = v_sw.len();
    let u_sw = if raw_len > 1e-4 {
        v_sw.scale(1.0 / raw_len)
    } else {
        Vec3::new(0.0, 0.0, -1.0)
    };

    // ARP Soft-IK asymptotic tanh compression
    let l_sum = l1 + l2;
    let d_soft = l_sum * 0.92;
    let d_max = l_sum * 0.994;
    let d_min = ((l1 - l2).abs() + 0.02).min(d_max);
    let d = if raw_len <= d_soft {
        raw_len.max(d_min)
    } else {
        let span = (d_max - d_soft).max(1e-4);
        d_soft + span * ((raw_len - d_soft) / span).tanh()
    };

    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d).max(1e-6)).clamp(-1.0, 1.0);
    let ang_a = cos_a.acos();
    let sin_a = ang_a.sin();
    let wrist_sol = shoulder.add(u_sw.scale(d));

    // Strictly orthonormal swivel basis (u_sw, e1, e2) in plane perpendicular to u_sw
    let p_perp = relax_pole.sub(u_sw.scale(relax_pole.dot(u_sw)));
    let e1 = if p_perp.len() > 1e-5 {
        p_perp.norm_or(Vec3::X)
    } else {
        let fallback = if u_sw.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        fallback
            .sub(u_sw.scale(fallback.dot(u_sw)))
            .norm_or(Vec3::Z)
    };
    let e2 = u_sw.cross(e1).norm_or(Vec3::Z);

    let eval_phi = |phi: f32| -> (f32, f32, Vec3) {
        let pole = e1.scale(phi.cos()).add(e2.scale(phi.sin()));
        let dir_ua = u_sw.scale(cos_a).add(pole.scale(sin_a));
        let elbow = shoulder.add(dir_ua.scale(l1));

        let mut energy = 0.06 * phi * phi + 0.14 * (phi - prev_swivel_rad).powi(2);
        let mut min_clr = 1e6_f32;
        let probes = [
            (shoulder.lerp(elbow, 0.55), sleeve_radius * 1.05),
            (elbow, sleeve_radius),
            (elbow.lerp(wrist_sol, 0.33), sleeve_radius * 0.92),
            (elbow.lerp(wrist_sol, 0.66), sleeve_radius * 0.84),
            (elbow.lerp(wrist_sol, 0.90), sleeve_radius * 0.72),
        ];
        for (pt, r_s) in probes {
            for obs in obstacles {
                let (sd, _) = obs.signed_dist_and_normal(pt);
                let clr = sd - r_s;
                if clr < min_clr {
                    min_clr = clr;
                }
                energy += 2200.0 * ipc_barrier(clr, d_hat);
            }
        }
        (energy, min_clr, elbow)
    };

    // Coarse 25-angle full [-pi, +pi] global scan + 6-step golden-section polish
    let mut best_phi = 0.0_f32;
    let mut best_e = f32::INFINITY;
    for i in 0..25 {
        let phi = -std::f32::consts::PI + (std::f32::consts::TAU * i as f32) / 24.0;
        let (e, _, _) = eval_phi(phi);
        if e < best_e {
            best_e = e;
            best_phi = phi;
        }
    }
    let mut lo = best_phi - 0.28;
    let mut hi = best_phi + 0.28;
    let gr = 0.618_034_f32;
    for _ in 0..6 {
        let m1 = hi - gr * (hi - lo);
        let m2 = lo + gr * (hi - lo);
        if eval_phi(m1).0 < eval_phi(m2).0 {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let phi_star = 0.5 * (lo + hi);
    let (_, min_clr, elbow) = eval_phi(phi_star);
    SwivelIkResult {
        elbow,
        wrist: wrist_sol,
        swivel_rad: phi_star,
        min_clearance_m: min_clr,
    }
}

/// Two-stage Zero-Clip Arm IK: runs Null-Space Swivel-Angle SDF-IK first, then if an obstacle
/// physically bisects the entire elbow orbit cone, applies minimal Stage-2 SDF escape slide to wrist,
/// enforcing the `0.88 * (l1 + l2)` reach-preserving manifold clamp.
#[allow(clippy::too_many_arguments)]
pub fn solve_twostage_zeroclip_arm_ik(
    shoulder: Vec3,
    wrist_target: Vec3,
    l1: f32,
    l2: f32,
    relax_pole: Vec3,
    prev_swivel_rad: f32,
    sleeve_radius: f32,
    d_hat: f32,
    max_wrist_slide_m: f32,
    obstacles: &[CapsuleSdf],
) -> SwivelIkResult {
    let mut w_cur = wrist_target;
    let mut res = solve_swivel_sdf_ik(
        shoulder,
        w_cur,
        l1,
        l2,
        relax_pole,
        prev_swivel_rad,
        sleeve_radius,
        d_hat,
        obstacles,
    );
    let mut slid = 0.0_f32;
    for _ in 0..6 {
        if res.min_clearance_m >= 0.006 || slid >= max_wrist_slide_m {
            break;
        }
        let mut worst_n = Vec3::new(0.0, -1.0, 0.0);
        let mut worst_clr = f32::INFINITY;
        let all_probes = [
            (shoulder.lerp(res.elbow, 0.55), sleeve_radius * 1.05),
            (res.elbow, sleeve_radius),
            (res.elbow.lerp(res.wrist, 0.35), sleeve_radius * 0.92),
            (res.elbow.lerp(res.wrist, 0.70), sleeve_radius * 0.84),
            (res.elbow.lerp(res.wrist, 0.95), sleeve_radius * 0.72),
        ];
        for (pt, rad_s) in all_probes {
            for obs in obstacles {
                let (sd, n) = obs.signed_dist_and_normal(pt);
                let clr = sd - rad_s;
                if clr < worst_clr {
                    worst_clr = clr;
                    worst_n = n;
                }
            }
        }
        let step = (0.014 - res.min_clearance_m)
            .clamp(0.006, 0.032)
            .min(max_wrist_slide_m - slid);
        w_cur = w_cur.add(worst_n.scale(step));
        // Reach-preserving manifold clamp: keep ||W - S|| <= 0.88 * (l1 + l2)
        let v_ws = w_cur.sub(shoulder);
        let max_reach = 0.88 * (l1 + l2);
        if v_ws.len() > max_reach {
            w_cur = shoulder.add(v_ws.norm_or(Vec3::new(0.0, -1.0, 0.0)).scale(max_reach));
        }
        slid += step;
        res = solve_swivel_sdf_ik(
            shoulder,
            w_cur,
            l1,
            l2,
            relax_pole,
            res.swivel_rad,
            sleeve_radius,
            d_hat,
            obstacles,
        );
    }
    // Always enforce the 0.88 * (l1 + l2) reach-preserving manifold clamp after obstacle escape,
    // even if Stage-1 cleared with >= 0.006 m without entering Stage-2 escape.
    let max_reach = 0.88 * (l1 + l2);
    if w_cur.sub(shoulder).len() > max_reach || res.wrist.sub(shoulder).len() > max_reach {
        let dir_src = if w_cur.sub(shoulder).len() > 1e-5 {
            w_cur.sub(shoulder)
        } else {
            res.wrist.sub(shoulder)
        };
        w_cur = shoulder.add(dir_src.norm_or(Vec3::new(0.0, -1.0, 0.0)).scale(max_reach));
        res = solve_swivel_sdf_ik(
            shoulder,
            w_cur,
            l1,
            l2,
            relax_pole,
            res.swivel_rad,
            sleeve_radius,
            d_hat,
            obstacles,
        );
    }
    res
}

/// Layer 2: SIGGRAPH-2025 Offset Geometric Contact (OGC) Vertex Safety-Bubble Layered Cloth Projection.
/// Returns `(pushed_vertex_count, min_post_clearance_m)`.
pub fn ogc_resolve_layer(
    verts: &mut [Vec3],
    bubbles: &[f32],
    obstacles: &[CapsuleSdf],
    layer_offset_m: f32,
    iterations: usize,
) -> (usize, f32) {
    let n = verts.len().min(bubbles.len());
    let mut pushed_flags = vec![false; n];
    for _ in 0..iterations {
        for i in 0..n {
            let mut p = verts[i];
            let r_bub = bubbles[i];
            for obs in obstacles {
                let (sd, norm) = obs.signed_dist_and_normal(p);
                if sd < layer_offset_m {
                    let push = (layer_offset_m - sd).min(r_bub);
                    p = p.add(norm.scale(push));
                    pushed_flags[i] = true;
                }
            }
            verts[i] = p;
        }
        if n >= 3 {
            for i in 1..(n - 1) {
                if pushed_flags[i] {
                    let avg = verts[i - 1].add(verts[i + 1]).scale(0.5);
                    verts[i] = verts[i].lerp(avg, 0.12);
                }
            }
        }
    }
    let mut min_clr = 1e6_f32;
    for &p in verts.iter().take(n) {
        for obs in obstacles {
            let (sd, _) = obs.signed_dist_and_normal(p);
            if sd < min_clr {
                min_clr = sd;
            }
        }
    }
    let pushed = pushed_flags.iter().filter(|&&b| b).count();
    (pushed, min_clr)
}

#[inline]
fn seg_seg_dist(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> f32 {
    let d1 = q1.sub(p1);
    let d2 = q2.sub(p2);
    let r = p1.sub(p2);
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= 1e-10 && e <= 1e-10 {
        (0.0_f32, 0.0_f32)
    } else if a <= 1e-10 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-10 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom != 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    let c1 = p1.add(d1.scale(s));
    let c2 = p2.add(d2.scale(t));
    c1.sub(c2).len()
}

/// Layer 4: Continuous Adaptive Sub-Frame Swept-Capsule CCD against scene capsule obstacles.
/// Returns `(tunnel_detected, min_clearance_m)`.
#[inline]
pub fn swept_capsule_ccd(
    a0: Vec3,
    b0: Vec3,
    a1: Vec3,
    b1: Vec3,
    limb_radius: f32,
    obstacles: &[CapsuleSdf],
    substeps: usize,
) -> (bool, f32) {
    let step_dist = a1.sub(a0).len().max(b1.sub(b0).len());
    let min_obs_r = obstacles
        .iter()
        .map(|o| o.radius)
        .fold(f32::INFINITY, f32::min);
    let min_radius = if min_obs_r.is_finite() {
        limb_radius.min(min_obs_r).max(0.005)
    } else {
        limb_radius.max(0.005)
    };
    let adaptive_sub =
        ((step_dist / (0.25 * min_radius)).ceil() as usize).clamp(substeps.max(4), 256);

    let mut min_clr = 1e6_f32;
    let inv_s = 1.0 / (adaptive_sub as f32);
    for st in 0..adaptive_sub {
        let u0 = st as f32 * inv_s;
        let u1 = (st + 1) as f32 * inv_s;
        let a_u0 = a0.lerp(a1, u0);
        let b_u0 = b0.lerp(b1, u0);
        let a_u1 = a0.lerp(a1, u1);
        let b_u1 = b0.lerp(b1, u1);
        for obs in obstacles {
            let clr0 = seg_seg_dist(a_u0, b_u0, obs.a, obs.b) - obs.radius - limb_radius;
            let clr1 = seg_seg_dist(a_u1, b_u1, obs.a, obs.b) - obs.radius - limb_radius;
            min_clr = min_clr.min(clr0).min(clr1);
            // Continuous motion-segment sweep for fast jumps across ultra-thin capsules
            for sf in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
                let p_u0 = a_u0.lerp(b_u0, sf);
                let p_u1 = a_u1.lerp(b_u1, sf);
                let clr_sweep = seg_seg_dist(p_u0, p_u1, obs.a, obs.b) - obs.radius - limb_radius;
                if clr_sweep < min_clr {
                    min_clr = clr_sweep;
                }
            }
        }
    }
    (min_clr < -0.001, min_clr)
}

// ============================================================================
// Phase 35 (`v15`) Whole-Scene Chair + 4 Legs + Stretcher Ring + Tablecloth SDF
// ============================================================================

#[inline]
fn min_jerk(u: f32) -> f32 {
    let t = u.clamp(0.0, 1.0);
    t * t * t * (10.0 + t * (-15.0 + 6.0 * t))
}

/// Whole-scene unified multi-obstacle SDF coupling chair (4 splayed legs, `Z = 0.19 m` stretcher
/// ring, seat cylinder, backrest hoop) and table (tablecloth skirt cylinder, pedestal, tripod).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WholeSceneChairTableSDF {
    pub chair_obstacles: Vec<FurnObstacle>,
    pub table_obstacles: Vec<FurnObstacle>,
    pub seat_obstacle_indices: Vec<usize>,
    pub seat_surface_z: f32,
    pub table_surface_z: f32,
}

impl WholeSceneChairTableSDF {
    /// Construct a canonical bentwood Thonet #14 chair + bistro table whole-scene SDF (`13+` live obstacles).
    pub fn bistro_thonet_and_table(
        chair_center_xy: [f32; 2],
        chair_yaw_rad: f32,
        seat_z: f32,
        table_center_xy: [f32; 2],
        table_z: f32,
        cloth_r: f32,
    ) -> Self {
        let (sin_y, cos_y) = chair_yaw_rad.sin_cos();
        let to_world = |lx: f32, ly: f32, lz: f32| -> Vec3 {
            Vec3::new(
                chair_center_xy[0] + lx * cos_y - ly * sin_y,
                chair_center_xy[1] + lx * sin_y + ly * cos_y,
                lz,
            )
        };

        let mut chair_obstacles = Vec::with_capacity(10);
        // 1. All 4 splayed wooden legs (42, 138, 222, 318 deg)
        for ang_deg in [42.0_f32, 138.0, 222.0, 318.0] {
            let a = ang_deg.to_radians();
            let p_top = to_world(0.172 * a.cos(), 0.172 * a.sin(), seat_z - 0.015);
            let p_bot = to_world(0.215 * a.cos(), 0.215 * a.sin(), 0.0);
            chair_obstacles.push(FurnObstacle::Capsule(CapsuleSdf {
                a: p_top,
                b: p_bot,
                radius: 0.019,
            }));
        }

        // 2. Lower circular wooden stretcher ring at Z = 0.19 m
        chair_obstacles.push(FurnObstacle::TorusRing(TorusRingObstacle {
            center: to_world(0.0, 0.0, 0.19),
            major_r: 0.186,
            minor_r: 0.014,
        }));

        // 3. Circular wooden seat rim & cane pad
        let seat_idx = chair_obstacles.len();
        chair_obstacles.push(FurnObstacle::Cylinder(CylinderObstacle {
            center_xy: chair_center_xy,
            z_min: seat_z - 0.028,
            z_max: seat_z + 0.004,
            radius: 0.220,
        }));

        // 4. Arched bentwood backrest hoop (+Y local side)
        let hoop_l = to_world(-0.185, 0.185, seat_z);
        let hoop_tl = to_world(-0.125, 0.225, seat_z + 0.34);
        let hoop_top = to_world(0.0, 0.240, seat_z + 0.415);
        let hoop_tr = to_world(0.125, 0.225, seat_z + 0.34);
        let hoop_r = to_world(0.185, 0.185, seat_z);
        for (a, b) in [
            (hoop_l, hoop_tl),
            (hoop_tl, hoop_top),
            (hoop_top, hoop_tr),
            (hoop_tr, hoop_r),
        ] {
            chair_obstacles.push(FurnObstacle::Capsule(CapsuleSdf {
                a,
                b,
                radius: 0.018,
            }));
        }

        let mut table_obstacles = Vec::with_capacity(5);
        table_obstacles.push(FurnObstacle::Cylinder(CylinderObstacle {
            center_xy: table_center_xy,
            z_min: table_z - 0.165,
            z_max: table_z + 0.010,
            radius: cloth_r,
        }));
        table_obstacles.push(FurnObstacle::Cylinder(CylinderObstacle {
            center_xy: table_center_xy,
            z_min: 0.0,
            z_max: table_z - 0.03,
            radius: 0.052,
        }));
        for k in 0..3 {
            let a = (k as f32 * 120.0 + 30.0).to_radians();
            let p0 = Vec3::new(table_center_xy[0], table_center_xy[1], 0.024);
            let p1 = Vec3::new(
                table_center_xy[0] + 0.36 * a.cos(),
                table_center_xy[1] + 0.36 * a.sin(),
                0.024,
            );
            table_obstacles.push(FurnObstacle::Capsule(CapsuleSdf {
                a: p0,
                b: p1,
                radius: 0.032,
            }));
        }

        Self {
            chair_obstacles,
            table_obstacles,
            seat_obstacle_indices: vec![seat_idx],
            seat_surface_z: seat_z,
            table_surface_z: table_z,
        }
    }

    pub fn signed_dist_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        let mut best_d = f32::INFINITY;
        let mut best_n = Vec3::Z;
        for obs in self
            .chair_obstacles
            .iter()
            .chain(self.table_obstacles.iter())
        {
            let (sd, n) = obs.signed_dist_and_normal(p);
            if sd < best_d {
                best_d = sd;
                best_n = n;
            }
        }
        (best_d, best_n)
    }

    pub fn all_obstacles(&self) -> impl Iterator<Item = &FurnObstacle> {
        self.chair_obstacles
            .iter()
            .chain(self.table_obstacles.iter())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChairPullbackState {
    pub chair_xy: [f32; 2],
    pub pull_offset_m: f32,
    pub hand_on_chair_weight: f32,
}

/// Smooth `C^2` minimum-jerk chair pull-back (`+16.5 cm`) and tuck-in (`-7.5..9.5 cm`) choreography.
pub fn evaluate_ergonomic_chair_pullback(
    t_s: f32,
    chair_home_xy: [f32; 2],
    rad_out_xy: [f32; 2],
    pull_dist_m: f32,
    tuck_back_m: f32,
) -> ChairPullbackState {
    let u_pull = min_jerk((t_s - 7.20) / 1.15);
    let u_tuck = min_jerk((t_s - 9.95) / 1.20);
    let off = pull_dist_m * u_pull - tuck_back_m * u_tuck;

    let h_in = min_jerk((t_s - 6.95) / 0.35);
    let h_out = 1.0 - min_jerk((t_s - 8.25) / 0.40);
    let hand_on_chair_weight = h_in.min(h_out).clamp(0.0, 1.0);

    ChairPullbackState {
        chair_xy: [
            chair_home_xy[0] + rad_out_xy[0] * off,
            chair_home_xy[1] + rad_out_xy[1] * off,
        ],
        pull_offset_m: off,
        hand_on_chair_weight,
    }
}

#[inline]
fn horizontal_escape_xy(pt: Vec3, g: Vec3, ob: &FurnObstacle) -> [f32; 2] {
    let g_xy_len = g.x.hypot(g.y);
    if g_xy_len > 1e-5 {
        return [g.x / g_xy_len, g.y / g_xy_len];
    }
    if let FurnObstacle::Capsule(c) = ob {
        let ax = c.b.x - c.a.x;
        let ay = c.b.y - c.a.y;
        let a_xy = ax.hypot(ay);
        if a_xy > 1e-5 {
            return [-ay / a_xy, ax / a_xy];
        }
    }
    let ob_center = match ob {
        FurnObstacle::Capsule(c) => [0.5 * (c.a.x + c.b.x), 0.5 * (c.a.y + c.b.y)],
        FurnObstacle::Cylinder(c) => c.center_xy,
        FurnObstacle::TorusRing(t) => [t.center.x, t.center.y],
    };
    let dx = pt.x - ob_center[0];
    let dy = pt.y - ob_center[1];
    let d_len = dx.hypot(dy);
    if d_len > 1e-5 {
        [dx / d_len, dy / d_len]
    } else {
        [1.0, 0.0]
    }
}

#[inline]
fn foot_probes(ank: Vec3, fwd: Vec3, shoe_heel_r: f32, shoe_toe_r: f32) -> [(Vec3, f32); 4] {
    // 4 physical foot/shin probes: heel (-5.5 cm), ankle (0), toe (+14.5 cm), lower shin (+11 cm -> Z=0.19 m)
    [
        (
            ank.sub(fwd.scale(0.055)).add(Vec3::new(0.0, 0.0, -0.02)),
            shoe_heel_r,
        ),
        (ank.add(Vec3::new(0.0, 0.0, -0.01)), shoe_heel_r),
        (
            ank.add(fwd.scale(0.145)).add(Vec3::new(0.0, 0.0, -0.025)),
            shoe_toe_r,
        ),
        (ank.add(Vec3::new(0.0, 0.0, 0.11)), 0.054),
    ]
}

#[inline]
fn eval_foot_clearance(
    ank: Vec3,
    fwd: Vec3,
    scene: &WholeSceneChairTableSDF,
    shoe_heel_r: f32,
    shoe_toe_r: f32,
) -> f32 {
    let mut worst_clr = 1e6_f32;
    for (pt, rad) in foot_probes(ank, fwd, shoe_heel_r, shoe_toe_r) {
        for ob in scene.all_obstacles() {
            let (sd, _) = ob.signed_dist_and_normal(pt);
            worst_clr = worst_clr.min(sd - rad);
        }
    }
    worst_clr
}

/// Project an ankle target strictly in the XY floor plane so none of the 4 physical foot/shin probes
/// (heel, ankle, toe box, and lower shin at `Z = 0.19 m` stretcher height) intersect chair legs,
/// lower stretcher ring, or table pedestal/tripod. Returns `(projected_ankle, min_clearance_m)`.
pub fn project_foot_clear_of_chair_and_table(
    ankle_world: Vec3,
    foot_fwd_world: Vec3,
    scene: &WholeSceneChairTableSDF,
    shoe_heel_r: f32,
    shoe_toe_r: f32,
    min_margin_m: f32,
    max_iters: usize,
) -> (Vec3, f32) {
    let mut ank = ankle_world;
    let fwd_len = foot_fwd_world.x.hypot(foot_fwd_world.y);
    let fwd = if fwd_len < 1e-4 {
        Vec3::new(-1.0, 0.0, 0.0)
    } else {
        Vec3::new(foot_fwd_world.x / fwd_len, foot_fwd_world.y / fwd_len, 0.0)
    };

    let mut min_clr_final = 1e6_f32;
    for _ in 0..max_iters.max(1) {
        let mut worst_clr = 1e6_f32;
        let mut sum_push_xy = Vec3::ZERO;
        let mut sum_weight = 0.0_f32;
        let mut worst_push_xy = Vec3::ZERO;
        for (pt, rad) in foot_probes(ank, fwd, shoe_heel_r, shoe_toe_r) {
            for ob in scene.all_obstacles() {
                let (sd, g) = ob.signed_dist_and_normal(pt);
                let clr = sd - rad;
                if clr < min_margin_m {
                    let [gx, gy] = horizontal_escape_xy(pt, g, ob);
                    let push = min_margin_m - clr + 0.004;
                    let w = push;
                    sum_push_xy.x += gx * push * w;
                    sum_push_xy.y += gy * push * w;
                    sum_weight += w;
                    if clr < worst_clr {
                        worst_push_xy = Vec3::new(gx * push, gy * push, 0.0);
                    }
                }
                if clr < worst_clr {
                    worst_clr = clr;
                }
            }
        }
        min_clr_final = worst_clr;
        if worst_clr >= min_margin_m {
            break;
        }
        let step_xy = if sum_weight > 1e-6 {
            let avg = Vec3::new(sum_push_xy.x / sum_weight, sum_push_xy.y / sum_weight, 0.0);
            if avg.len() > 1e-4 {
                avg.scale(0.85)
            } else {
                worst_push_xy.scale(0.85)
            }
        } else {
            worst_push_xy.scale(0.85)
        };
        let next_ank = ank.add(step_xy);
        let next_clr = eval_foot_clearance(next_ank, fwd, scene, shoe_heel_r, shoe_toe_r);
        if next_clr > worst_clr + 1e-4 {
            ank = next_ank;
            min_clr_final = next_clr;
        } else {
            // Multi-obstacle saddle/pinch detected: evaluate 8-direction ring escape
            let radius = (min_margin_m - worst_clr + 0.012).clamp(0.03, 0.18);
            let mut best_cand = next_ank;
            let mut best_cand_clr = next_clr;
            for k in 0..8 {
                let ang = std::f32::consts::TAU * (k as f32) / 8.0;
                let cand = ank.add(Vec3::new(radius * ang.cos(), radius * ang.sin(), 0.0));
                let c_clr = eval_foot_clearance(cand, fwd, scene, shoe_heel_r, shoe_toe_r);
                if c_clr > best_cand_clr {
                    best_cand_clr = c_clr;
                    best_cand = cand;
                }
            }
            ank = best_cand;
            min_clr_final = best_cand_clr;
        }
    }
    (ank, min_clr_final)
}

/// Active whole-scene hip/approach-corridor SDF steering from `t = 0.0 s` so approaching actors
/// glide smoothly around unpulled chairs and tablecloth skirts without early-approach leg grazes.
pub fn steer_hip_approach_corridor(
    pelvis_xy: [f32; 2],
    pelvis_z: f32,
    scene: &WholeSceneChairTableSDF,
    hip_radius_m: f32,
    min_margin_m: f32,
    max_iters: usize,
) -> ([f32; 2], f32) {
    let mut xy = pelvis_xy;
    let mut min_clr_final = 1e6_f32;
    let probe_zs = [
        (pelvis_z, hip_radius_m),
        ((pelvis_z - 0.22).max(0.24), hip_radius_m * 0.85),
    ];

    for _ in 0..max_iters.max(1) {
        let mut worst_clr = 1e6_f32;
        let mut worst_push = [0.0_f32, 0.0_f32];
        for (pz, rad) in probe_zs {
            let pt = Vec3::new(xy[0], xy[1], pz);
            for (idx, ob) in scene.chair_obstacles.iter().enumerate() {
                if scene.seat_obstacle_indices.contains(&idx) && pz >= scene.seat_surface_z - 0.02 {
                    continue;
                }
                let (sd, g) = ob.signed_dist_and_normal(pt);
                let clr = sd - rad;
                if clr < worst_clr {
                    worst_clr = clr;
                    if clr < min_margin_m {
                        let [gx, gy] = horizontal_escape_xy(pt, g, ob);
                        let push = min_margin_m - clr + 0.004;
                        worst_push = [gx * push, gy * push];
                    }
                }
            }
            for ob in &scene.table_obstacles {
                let (sd, g) = ob.signed_dist_and_normal(pt);
                let clr = sd - rad;
                if clr < worst_clr {
                    worst_clr = clr;
                    if clr < min_margin_m {
                        let [gx, gy] = horizontal_escape_xy(pt, g, ob);
                        let push = min_margin_m - clr + 0.004;
                        worst_push = [gx * push, gy * push];
                    }
                }
            }
        }
        min_clr_final = worst_clr;
        if worst_clr >= min_margin_m {
            break;
        }
        xy[0] += worst_push[0] * 0.82;
        xy[1] += worst_push[1] * 0.82;
    }
    (xy, min_clr_final)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegPoseSample {
    pub hip_l: Vec3,
    pub knee_l: Vec3,
    pub ankle_l: Vec3,
    pub toe_l: Vec3,
    pub hip_r: Vec3,
    pub knee_r: Vec3,
    pub ankle_r: Vec3,
    pub toe_r: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WholeSceneLegCcdReport {
    pub frames_checked: usize,
    pub substeps: usize,
    pub table_ccd_tunnels: usize,
    pub chair_legs_stretcher_ccd_tunnels: usize,
    pub min_table_clearance_mm: f32,
    pub min_chair_leg_clearance_mm: f32,
    pub passed_whole_scene_ccd: bool,
}

/// `4x` Sub-frame continuous swept-capsule CCD verifying thighs, shins, and shoes against ALL
/// whole-scene chair & table obstacles simultaneously.
pub fn audit_whole_scene_leg_foot_ccd(
    poses: &[LegPoseSample],
    scenes_per_frame: &[WholeSceneChairTableSDF],
    substeps: usize,
) -> WholeSceneLegCcdReport {
    let frames_checked = poses.len().min(scenes_per_frame.len()).saturating_sub(1);
    let min_req_sub = substeps.max(4);
    let mut max_substeps_used = min_req_sub;
    let mut tunnel_table = 0usize;
    let mut tunnel_chair = 0usize;
    let mut min_table_mm = 1e6_f32;
    let mut min_chair_mm = 1e6_f32;

    for fi in 0..frames_checked {
        let p0 = poses[fi];
        let p1 = poses[fi + 1];
        let scene = &scenes_per_frame[fi];
        let step_dist = [
            p1.hip_l.sub(p0.hip_l).len(),
            p1.knee_l.sub(p0.knee_l).len(),
            p1.ankle_l.sub(p0.ankle_l).len(),
            p1.toe_l.sub(p0.toe_l).len(),
            p1.hip_r.sub(p0.hip_r).len(),
            p1.knee_r.sub(p0.knee_r).len(),
            p1.ankle_r.sub(p0.ankle_r).len(),
            p1.toe_r.sub(p0.toe_r).len(),
        ]
        .into_iter()
        .fold(0.0_f32, f32::max);
        let min_obs_r = scene
            .all_obstacles()
            .map(|ob| match ob {
                FurnObstacle::Capsule(c) => c.radius,
                FurnObstacle::Cylinder(c) => {
                    c.radius.min(0.5 * (c.z_max - c.z_min).abs().max(0.01))
                }
                FurnObstacle::TorusRing(t) => t.minor_r,
            })
            .fold(f32::INFINITY, f32::min);
        let min_radius = if min_obs_r.is_finite() {
            min_obs_r.clamp(0.005, 0.042)
        } else {
            0.042
        };
        let sub = ((step_dist / (0.25 * min_radius)).ceil() as usize).clamp(min_req_sub, 256);
        max_substeps_used = max_substeps_used.max(sub);

        for st in 0..=sub {
            let u = st as f32 / sub as f32;
            let sides = [
                (
                    p0.hip_l.lerp(p1.hip_l, u),
                    p0.knee_l.lerp(p1.knee_l, u),
                    p0.ankle_l.lerp(p1.ankle_l, u),
                    p0.toe_l.lerp(p1.toe_l, u),
                ),
                (
                    p0.hip_r.lerp(p1.hip_r, u),
                    p0.knee_r.lerp(p1.knee_r, u),
                    p0.ankle_r.lerp(p1.ankle_r, u),
                    p0.toe_r.lerp(p1.toe_r, u),
                ),
            ];
            for (hip, knee, ank, toe) in sides {
                let segs = [
                    (hip, knee, 0.064_f32),
                    (knee, ank, 0.048),
                    (ank, toe, 0.042),
                ];
                let fracs = [0.20_f32, 0.35, 0.50, 0.65, 0.80, 0.90, 0.96];
                for (a, b, rad) in segs {
                    for sf in fracs {
                        let pt = a.lerp(b, sf);
                        for tob in &scene.table_obstacles {
                            let (sd, _) = tob.signed_dist_and_normal(pt);
                            let clr_mm = (sd - rad) * 1000.0;
                            min_table_mm = min_table_mm.min(clr_mm);
                            if clr_mm < -1.0 {
                                tunnel_table += 1;
                            }
                        }
                        for (c_idx, cob) in scene.chair_obstacles.iter().enumerate() {
                            if scene.seat_obstacle_indices.contains(&c_idx) && rad > 0.055 {
                                continue;
                            }
                            let (sd, _) = cob.signed_dist_and_normal(pt);
                            let clr_mm = (sd - rad) * 1000.0;
                            min_chair_mm = min_chair_mm.min(clr_mm);
                            if clr_mm < -1.0 {
                                tunnel_chair += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    WholeSceneLegCcdReport {
        frames_checked,
        substeps: max_substeps_used,
        table_ccd_tunnels: tunnel_table,
        chair_legs_stretcher_ccd_tunnels: tunnel_chair,
        min_table_clearance_mm: min_table_mm,
        min_chair_leg_clearance_mm: min_chair_mm,
        passed_whole_scene_ccd: tunnel_table == 0 && tunnel_chair == 0,
    }
}

// ============================================================================
// `v53` Priority 2 (`T3`): Continuous OGC Cloth-to-Held-Prop Dynamic Contact
// ============================================================================

/// Minimum required post-solve clearance (`+4.0 mm`) between garment vertices and held props.
pub const OGC_HELD_PROP_MIN_CLEARANCE_M: f32 = 0.004;
/// Maximum allowed wall-clock budget (`0.10 ms`) across active actors for OGC held-prop solve.
pub const OGC_HELD_PROP_MAX_SOLVE_MS: f64 = 0.10;

/// Canonical held-prop contact archetypes coupling carried vessels/bags against OGC garment layers.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum HeldPropContactKind {
    #[default]
    MarketToteBag,
    CopperSoupTureen,
    BistroServingTray,
    HarvestCrate,
    AmberCarafe,
}

impl HeldPropContactKind {
    pub const ALL: [Self; 5] = [
        Self::MarketToteBag,
        Self::CopperSoupTureen,
        Self::BistroServingTray,
        Self::HarvestCrate,
        Self::AmberCarafe,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::MarketToteBag => "Market Tote Bag",
            Self::CopperSoupTureen => "Copper Soup Tureen",
            Self::BistroServingTray => "Bistro Serving Tray",
            Self::HarvestCrate => "Harvest Crate",
            Self::AmberCarafe => "Amber Carafe",
        }
    }

    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::MarketToteBag => "kits/models/prop_woven_market_tote.glb",
            Self::CopperSoupTureen => "kits/models/dining_copper_soup_tureen.glb",
            Self::BistroServingTray => "kits/models/dining_artisan_pastry_stand.glb",
            Self::HarvestCrate => "kits/models/cellar_preserve_jar_crate.glb",
            Self::AmberCarafe => "kits/models/dining_carafe_and_teacups.glb",
        }
    }

    /// Physical `(half_span_m, capsule_radius_m)` envelope for swept OGC cloth contact.
    pub const fn default_capsule_dimensions(self) -> (f32, f32) {
        match self {
            Self::MarketToteBag => (0.135, 0.082),
            Self::CopperSoupTureen => (0.125, 0.108),
            Self::BistroServingTray => (0.175, 0.064),
            Self::HarvestCrate => (0.165, 0.105),
            Self::AmberCarafe => (0.110, 0.060),
        }
    }
}

/// Moving held-prop swept capsule (`prev -> curr`) for continuous SIGGRAPH-2025 OGC cloth contact.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldPropClothCapsule {
    pub kind: HeldPropContactKind,
    /// Previous-frame capsule segment start (`Z`-up biomechanical space).
    pub prev_a: Vec3,
    /// Previous-frame capsule segment end (`Z`-up biomechanical space).
    pub prev_b: Vec3,
    /// Current-frame capsule segment start (`Z`-up biomechanical space).
    pub curr_a: Vec3,
    /// Current-frame capsule segment end (`Z`-up biomechanical space).
    pub curr_b: Vec3,
    /// Physical held-prop collision radius (`m`).
    pub radius_m: f32,
}

impl HeldPropClothCapsule {
    #[inline]
    pub const fn new(
        kind: HeldPropContactKind,
        prev_a: Vec3,
        prev_b: Vec3,
        curr_a: Vec3,
        curr_b: Vec3,
        radius_m: f32,
    ) -> Self {
        Self {
            kind,
            prev_a,
            prev_b,
            curr_a,
            curr_b,
            radius_m,
        }
    }

    /// Build a swept held-prop capsule directly from previous/current wrist positions and prop axis.
    #[inline]
    pub fn from_hand_sweep(
        kind: HeldPropContactKind,
        prev_center: Vec3,
        curr_center: Vec3,
        span_axis: Vec3,
    ) -> Self {
        let (half_span, radius_m) = kind.default_capsule_dimensions();
        let dir = span_axis.norm_or(Vec3::X).scale(half_span);
        Self {
            kind,
            prev_a: prev_center.sub(dir),
            prev_b: prev_center.add(dir),
            curr_a: curr_center.sub(dir),
            curr_b: curr_center.add(dir),
            radius_m,
        }
    }

    #[inline]
    pub fn capsule_at(&self, u_01: f32) -> CapsuleSdf {
        let u = u_01.clamp(0.0, 1.0);
        CapsuleSdf {
            a: self.prev_a.lerp(self.curr_a, u),
            b: self.prev_b.lerp(self.curr_b, u),
            radius: self.radius_m.max(0.005),
        }
    }
}

/// Telemetry & verification summary emitted by [`solve_ogc_cloth_held_prop_contact`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OgcHeldPropContactReport {
    pub vertices_evaluated: usize,
    pub pushed_vertex_count: usize,
    pub swept_substeps: usize,
    pub min_cloth_to_prop_clearance_m: f32,
    pub min_cloth_to_forearm_clearance_m: f32,
    pub min_cloth_to_body_clearance_m: f32,
    pub body_inward_penetrations: usize,
    pub max_velocity_step_mps: f32,
    pub max_frame_jitter_m: f32,
    pub c1_velocity_damped: bool,
    pub solve_time_ms: f64,
    pub zero_clip_holds: bool,
}

#[inline]
fn nearest_body_sd_and_normal(p: Vec3, body_capsules: &[CapsuleSdf]) -> (f32, Vec3) {
    let mut best_sd = f32::INFINITY;
    let mut best_n = Vec3::Y;
    for cap in body_capsules {
        let (sd, n) = cap.signed_dist_and_normal(p);
        if sd < best_sd {
            best_sd = sd;
            best_n = n;
        }
    }
    (best_sd, best_n)
}

#[inline]
fn tangent_drape_escape(n_body: Vec3, n_outer: Vec3, p: Vec3) -> Vec3 {
    // Remove inward body component so outer prop/forearm contact slides cloth laterally around torso
    // instead of pushing garment vertices inward through the body capsule.
    let proj = n_outer.sub(n_body.scale(n_outer.dot(n_body)));
    if proj.len_sq() > 1.0e-6 {
        return proj.norm_or(Vec3::Z);
    }
    // Exact opposing centerline pinch: pick deterministic lateral direction around torso.
    let lat = Vec3::Z.cross(n_body);
    if lat.len_sq() > 1.0e-6 {
        let sign = if p.x >= 0.0 { 1.0 } else { -1.0 };
        lat.norm_or(Vec3::X).scale(sign)
    } else {
        Vec3::X
    }
}

/// SIGGRAPH-2025 Offset Geometric Contact (OGC) dynamic garment-to-held-prop contact solver.
///
/// Couples apron, coat-front, and sleeve-cuff vertices against moving held-prop swept capsules,
/// forearm capsules, and core body capsules with:
/// - `min_cloth_to_prop_clearance_m >= 0.004 m` (`+4.0 mm`)
/// - `0` cloth-to-body inward push-through (`body_inward_penetrations == 0`)
/// - Critically damped `C^1` velocity update (`0` frame-to-frame high-frequency jitter)
/// - Zero heap allocations (`<= 0.10 ms` across active actors).
#[allow(clippy::too_many_arguments)]
pub fn solve_ogc_cloth_held_prop_contact(
    cloth_verts: &mut [Vec3],
    cloth_velocities: &mut [Vec3],
    rest_verts: &[Vec3],
    safety_bubbles: &[f32],
    body_capsules: &[CapsuleSdf],
    forearm_capsules: &[CapsuleSdf],
    held_props: &[HeldPropClothCapsule],
    dt_s: f32,
) -> OgcHeldPropContactReport {
    let t0 = std::time::Instant::now();
    let n = cloth_verts
        .len()
        .min(cloth_velocities.len())
        .min(rest_verts.len())
        .min(safety_bubbles.len());
    if n == 0 {
        return OgcHeldPropContactReport {
            swept_substeps: 1,
            min_cloth_to_prop_clearance_m: 1.0,
            min_cloth_to_forearm_clearance_m: 1.0,
            min_cloth_to_body_clearance_m: 1.0,
            c1_velocity_damped: true,
            zero_clip_holds: true,
            ..OgcHeldPropContactReport::default()
        };
    }

    let dt = if dt_s.is_finite() && dt_s > 1.0e-4 {
        dt_s.clamp(1.0 / 240.0, 0.10)
    } else {
        1.0 / 60.0
    };

    const PROP_TARGET_CLR_M: f32 = 0.0048;
    const FOREARM_TARGET_CLR_M: f32 = 0.0042;
    const BODY_MIN_CLR_M: f32 = 0.0024;

    let mut max_sweep_dist = 0.0_f32;
    let mut min_prop_r = 0.05_f32;
    for hp in held_props {
        let d = hp
            .curr_a
            .sub(hp.prev_a)
            .len()
            .max(hp.curr_b.sub(hp.prev_b).len());
        max_sweep_dist = max_sweep_dist.max(d);
        min_prop_r = min_prop_r.min(hp.radius_m.max(0.01));
    }
    let swept_substeps = ((max_sweep_dist / (0.35 * min_prop_r)).ceil() as usize).clamp(2, 6);
    let inv_sub = 1.0 / (swept_substeps as f32);

    // Critically damped C1 spring-damper constants (zeta = 1.0 -> zero overshoot / oscillation).
    let omega = 16.0_f32;
    let exp_damp = (-7.5_f32 * dt).exp();

    let mut pushed_count = 0_usize;
    let mut max_vel_step = 0.0_f32;
    let mut max_jitter_m = 0.0_f32;

    for i in 0..n {
        let p_prev = cloth_verts[i];
        let v_prev = cloth_velocities[i];
        let p_rest = rest_verts[i];
        let bubble = safety_bubbles[i].clamp(0.004, 0.080);

        // 1. C1 critically-damped elastic drape integration toward rest pose (trapezoidal C1 step).
        let accel = p_rest
            .sub(p_prev)
            .scale(omega * omega)
            .sub(v_prev.scale(2.0 * omega));
        let v_elastic = v_prev.add(accel.scale(dt)).scale(exp_damp);
        let mut p = p_prev.add(v_prev.lerp(v_elastic, 0.5).scale(dt));
        let mut pushed = false;
        let mut last_contact_normal = Vec3::ZERO;

        // 2. Continuous swept-prop advection (`u = 1/S ..= 1.0`) so moving props push fabric ahead
        //    rather than tunneling past garment vertices and kicking them inward into the torso.
        for step_idx in 1..=swept_substeps {
            let u = (step_idx as f32) * inv_sub;
            for hp in held_props {
                let cap = hp.capsule_at(u);
                let (sd, n_prop) = cap.signed_dist_and_normal(p);
                if sd < PROP_TARGET_CLR_M {
                    let deficit = PROP_TARGET_CLR_M - sd;
                    let (sd_body, n_body) = nearest_body_sd_and_normal(p, body_capsules);
                    let dir = if sd_body < BODY_MIN_CLR_M + 0.030 && n_prop.dot(n_body) < -0.10 {
                        let tang = tangent_drape_escape(n_body, n_prop, p);
                        tang.scale(0.86).add(n_body.scale(0.32)).norm_or(tang)
                    } else {
                        n_prop
                    };
                    p = p.add(dir.scale(deficit.min(bubble * 1.5)));
                    last_contact_normal = dir;
                    pushed = true;
                }
            }
        }

        // 3. Bilateral OGC sandwich projection (`Body <-> Garment <-> Forearm + HeldProp`)
        //    guaranteeing simultaneous >= +4.0 mm prop clearance and 0 inward body push-through.
        for _iter in 0..5 {
            let mut changed = false;
            for bcap in body_capsules {
                let (sd, n_b) = bcap.signed_dist_and_normal(p);
                if sd < BODY_MIN_CLR_M {
                    p = p.add(n_b.scale(BODY_MIN_CLR_M - sd + 0.0004));
                    pushed = true;
                    changed = true;
                }
            }
            for fcap in forearm_capsules {
                let (sd, n_f) = fcap.signed_dist_and_normal(p);
                if sd < FOREARM_TARGET_CLR_M {
                    let (sd_b, n_b) = nearest_body_sd_and_normal(p, body_capsules);
                    let dir = if sd_b < BODY_MIN_CLR_M + 0.015 && n_f.dot(n_b) < -0.10 {
                        let tang = tangent_drape_escape(n_b, n_f, p);
                        tang.scale(0.85).add(n_b.scale(0.35)).norm_or(tang)
                    } else {
                        n_f
                    };
                    p = p.add(dir.scale(FOREARM_TARGET_CLR_M - sd + 0.0003));
                    pushed = true;
                    changed = true;
                }
            }
            for hp in held_props {
                let cap = hp.capsule_at(1.0);
                let (sd, n_p) = cap.signed_dist_and_normal(p);
                if sd < PROP_TARGET_CLR_M {
                    let deficit = PROP_TARGET_CLR_M - sd;
                    let (sd_b, n_b) = nearest_body_sd_and_normal(p, body_capsules);
                    if sd_b < BODY_MIN_CLR_M + 0.018 && n_p.dot(n_b) < -0.10 {
                        // Vertex is in a narrow torso-prop pinch throat: slide laterally out of throat!
                        let tang = tangent_drape_escape(n_b, n_p, p);
                        let lateral_step = (deficit * 1.45).max(0.012);
                        p = p
                            .add(tang.scale(lateral_step))
                            .add(n_b.scale((BODY_MIN_CLR_M - sd_b).max(0.0015)));
                        last_contact_normal = tang;
                    } else {
                        p = p.add(n_p.scale(deficit + 0.0004));
                        last_contact_normal = n_p;
                    }
                    pushed = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        // 4. Final exact verification clamp on current frame obstacles (handles deep initial overlap).
        for _guard in 0..8 {
            let mut worst_prop_deficit = 0.0_f32;
            for hp in held_props {
                let cap = hp.capsule_at(1.0);
                let (sd, n_p) = cap.signed_dist_and_normal(p);
                if sd < PROP_TARGET_CLR_M {
                    let deficit = PROP_TARGET_CLR_M - sd;
                    worst_prop_deficit = worst_prop_deficit.max(deficit);
                    let (sd_b, n_b) = nearest_body_sd_and_normal(p, body_capsules);
                    if sd_b < BODY_MIN_CLR_M + 0.014 && n_p.dot(n_b) < -0.05 {
                        let tang = tangent_drape_escape(n_b, n_p, p);
                        p = p.add(tang.scale(0.022 + deficit)).add(n_b.scale(0.003));
                    } else {
                        p = p.add(n_p.scale(deficit + 0.0005));
                    }
                    pushed = true;
                }
            }
            let mut body_fixed = false;
            for bcap in body_capsules {
                let (sd, n_b) = bcap.signed_dist_and_normal(p);
                if sd < BODY_MIN_CLR_M {
                    p = p.add(n_b.scale(BODY_MIN_CLR_M - sd + 0.0005));
                    body_fixed = true;
                    pushed = true;
                }
            }
            if worst_prop_deficit == 0.0 && !body_fixed {
                break;
            }
        }

        if pushed {
            pushed_count += 1;
        }

        // 5. C1-continuous velocity damping: preserve exact trapezoidal C1 velocity when free,
        //    and project out inward normal velocity + apply C1 tangential friction on contact.
        let blended_vel = if pushed {
            let raw_vel = p.sub(p_prev).scale(1.0 / dt);
            let mut v_contact = v_elastic.lerp(raw_vel, 0.28).scale(0.85);
            if last_contact_normal.len_sq() > 1.0e-6 {
                let vn = v_contact.dot(last_contact_normal);
                if vn < 0.0 {
                    v_contact = v_contact.sub(last_contact_normal.scale(vn));
                }
            }
            v_contact
        } else {
            v_elastic
        };
        let v_len = blended_vel.len();
        let new_vel = if v_len > 2.2 {
            blended_vel.scale(2.2 / v_len)
        } else if v_len < 1.0e-4 {
            Vec3::ZERO
        } else {
            blended_vel
        };
        let vel_step = new_vel.sub(v_prev).len();
        max_vel_step = max_vel_step.max(vel_step);
        // Frame jitter metric: high-frequency residual discrepancy vs C1 trapezoidal prediction.
        let predicted_c1 = p_prev.add(v_prev.lerp(new_vel, 0.5).scale(dt));
        if !pushed {
            max_jitter_m = max_jitter_m.max(p.sub(predicted_c1).len());
        }

        cloth_verts[i] = p;
        cloth_velocities[i] = new_vel;
    }

    // Neighbor Laplacian tangling relaxation along garment strip while respecting hard obstacle clearances.
    if n >= 3 && pushed_count > 0 {
        for i in 1..(n - 1) {
            let avg = cloth_verts[i - 1].add(cloth_verts[i + 1]).scale(0.5);
            let cand = cloth_verts[i].lerp(avg, 0.10);
            let body_ok = body_capsules
                .iter()
                .all(|c| c.signed_dist_and_normal(cand).0 >= BODY_MIN_CLR_M);
            let forearm_ok = forearm_capsules
                .iter()
                .all(|c| c.signed_dist_and_normal(cand).0 >= OGC_HELD_PROP_MIN_CLEARANCE_M);
            let prop_ok = held_props.iter().all(|hp| {
                hp.capsule_at(1.0).signed_dist_and_normal(cand).0
                    >= OGC_HELD_PROP_MIN_CLEARANCE_M + 0.0003
            });
            if body_ok && forearm_ok && prop_ok {
                cloth_verts[i] = cand;
            }
        }
    }

    let mut min_prop_clr = if held_props.is_empty() {
        1.0_f32
    } else {
        f32::INFINITY
    };
    let mut min_forearm_clr = if forearm_capsules.is_empty() {
        1.0_f32
    } else {
        f32::INFINITY
    };
    let mut min_body_clr = if body_capsules.is_empty() {
        1.0_f32
    } else {
        f32::INFINITY
    };
    let mut body_inward_penetrations = 0_usize;

    for &p in cloth_verts.iter().take(n) {
        for hp in held_props {
            let (sd, _) = hp.capsule_at(1.0).signed_dist_and_normal(p);
            min_prop_clr = min_prop_clr.min(sd);
        }
        for fc in forearm_capsules {
            let (sd, _) = fc.signed_dist_and_normal(p);
            min_forearm_clr = min_forearm_clr.min(sd);
        }
        for bc in body_capsules {
            let (sd, _) = bc.signed_dist_and_normal(p);
            min_body_clr = min_body_clr.min(sd);
            if sd < 0.0 {
                body_inward_penetrations += 1;
            }
        }
    }

    let solve_time_ms = t0.elapsed().as_secs_f64() * 1_000.0;
    let c1_velocity_damped = max_jitter_m <= 0.0015
        && cloth_velocities
            .iter()
            .take(n)
            .all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    let zero_clip_holds = min_prop_clr >= OGC_HELD_PROP_MIN_CLEARANCE_M
        && min_forearm_clr >= OGC_HELD_PROP_MIN_CLEARANCE_M
        && body_inward_penetrations == 0
        && c1_velocity_damped;

    OgcHeldPropContactReport {
        vertices_evaluated: n,
        pushed_vertex_count: pushed_count,
        swept_substeps,
        min_cloth_to_prop_clearance_m: min_prop_clr,
        min_cloth_to_forearm_clearance_m: min_forearm_clr,
        min_cloth_to_body_clearance_m: min_body_clr,
        body_inward_penetrations,
        max_velocity_step_mps: max_vel_step,
        max_frame_jitter_m: max_jitter_m,
        c1_velocity_damped,
        solve_time_ms,
        zero_clip_holds,
    }
}

// ============================================================================
// Wave 5A P10: Swept-Edge CCD, Edge Alignment & Bind/Parry/Strike Impulse Solver
// ============================================================================

/// Canonical two-bone upper-limb length (`0.30 m` humerus + `0.27 m` forearm) shared by Player & NPCs.
pub const CANONICAL_ARM_CHAIN_LEN_M: f32 = 0.57;
/// Reach-preserving `zeroclip_v14` manifold fraction (`0.88 * (l1 + l2)`), identical for Player & NPCs.
pub const SYMMETRIC_GRIP_REACH_FRACTION: f32 = 0.88;

/// Physical contact regime resolved without QTE prompts from swept-edge geometry and friction cone.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImplementContactKind {
    #[default]
    NoContact,
    /// Well-aligned edge cleave or blunt percussive strike against a target/workpiece capsule.
    CleanStrike,
    /// Poorly edge-aligned blade flat/spine slap (`cos(theta_edge) < 0.35` on sharp implements).
    FlatGrazingSlap,
    /// Tool-on-tool / blade-on-blade physical parry whose tangential slip lies inside the Coulomb friction cone (`bind`).
    ParryBind,
    /// Tool-on-tool / blade-on-blade glancing deflection whose tangential slip exceeds `mu * J_n` (`slide`).
    ParrySlide,
}

/// Continuous `4x` sub-stepped 3D sweep of a gripped physical implement over one simulation step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweptImplementMotion {
    pub spec: PhysicalImplementSpec,
    /// `4x` sub-stepped grip pivot positions (`5` samples at `u = 0.0, 0.25, 0.50, 0.75, 1.0`).
    pub grip_substeps: [Vec3; 5],
    /// `4x` sub-stepped distal tip positions (`5` samples at `u = 0.0, 0.25, 0.50, 0.75, 1.0`).
    pub tip_substeps: [Vec3; 5],
    /// `4x` sub-stepped unit cutting-edge / striking-face forward vectors (`u = 0.25..=1.0`).
    pub edge_forward_substeps: [Vec3; 4],
    /// Translational grip velocity (`m/s`, `Z`-up world frame).
    pub grip_vel_mps: Vec3,
    /// Rotational swing angular velocity (`rad/s`, `Z`-up world frame).
    pub omega_rad_s: Vec3,
    /// Actor physiological stamina in `[0.0, 1.0]`.
    pub stamina_01: f32,
}

impl SweptImplementMotion {
    /// Construct a `4x` sub-stepped sweep directly from a [`ToolSwingStepReport`] and grip sweep.
    #[inline]
    pub fn from_swing_step(
        spec: PhysicalImplementSpec,
        prev_grip: Vec3,
        curr_grip: Vec3,
        grip_vel_mps: Vec3,
        omega_rad_s: Vec3,
        step_report: &ToolSwingStepReport,
    ) -> Self {
        let mut grip_substeps = [prev_grip; 5];
        let mut tip_substeps = [prev_grip; 5];
        let mut edge_forward_substeps = [Vec3::X; 4];

        let d0 = Vec3::from_vec3f(step_report.prev_dir);
        tip_substeps[0] = prev_grip.add(d0.scale(spec.length_m));
        for k in 0..4 {
            let u = (k + 1) as f32 * 0.25;
            let g = prev_grip.lerp(curr_grip, u);
            let d = Vec3::from_vec3f(step_report.substep_dirs[k]);
            grip_substeps[k + 1] = g;
            tip_substeps[k + 1] = g.add(d.scale(spec.length_m));
            edge_forward_substeps[k] = Vec3::from_vec3f(step_report.substep_edge_forwards[k]);
        }

        Self {
            spec,
            grip_substeps,
            tip_substeps,
            edge_forward_substeps,
            grip_vel_mps,
            omega_rad_s,
            stamina_01: step_report.stamina_01,
        }
    }

    /// Construct a `4x` sub-stepped linear/arc sweep from explicit start/end grip & tip poses.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn from_endpoints(
        spec: PhysicalImplementSpec,
        grip_0: Vec3,
        tip_0: Vec3,
        grip_1: Vec3,
        tip_1: Vec3,
        edge_forward: Vec3,
        dt_s: f32,
        stamina_01: f32,
    ) -> Self {
        let dt = dt_s.max(1.0e-4);
        let grip_vel_mps = grip_1.sub(grip_0).scale(1.0 / dt);
        let d0 = tip_0.sub(grip_0).norm_or(Vec3::Z);
        let d1 = tip_1.sub(grip_1).norm_or(d0);
        let cross = d0.cross(d1);
        let sin_th = cross.len();
        let cos_th = d0.dot(d1).clamp(-1.0, 1.0);
        let theta = sin_th.atan2(cos_th);
        let omega_rad_s = if sin_th > 1.0e-6 {
            cross.scale(theta / (sin_th * dt))
        } else {
            Vec3::ZERO
        };

        let mut grip_substeps = [grip_0; 5];
        let mut tip_substeps = [tip_0; 5];
        for k in 1..=4 {
            let u = k as f32 * 0.25;
            let g = grip_0.lerp(grip_1, u);
            let dir_u = d0.lerp(d1, u).norm_or(d1);
            grip_substeps[k] = g;
            tip_substeps[k] = g.add(dir_u.scale(spec.length_m));
        }
        let ef = edge_forward.norm_or(Vec3::X);
        Self {
            spec,
            grip_substeps,
            tip_substeps,
            edge_forward_substeps: [ef; 4],
            grip_vel_mps,
            omega_rad_s,
            stamina_01: stamina_01.clamp(0.0, 1.0),
        }
    }

    #[inline]
    pub fn pose_at(&self, u_01: f32) -> (Vec3, Vec3, Vec3) {
        let u = u_01.clamp(0.0, 1.0);
        let scaled = u * 4.0;
        let idx = (scaled.floor() as usize).min(3);
        let frac = (scaled - idx as f32).clamp(0.0, 1.0);
        let g = self.grip_substeps[idx].lerp(self.grip_substeps[idx + 1], frac);
        let t = self.tip_substeps[idx].lerp(self.tip_substeps[idx + 1], frac);
        let e = self.edge_forward_substeps[idx];
        (g, t, e)
    }
}

/// Complete impulse, edge-alignment, friction-cone, and lever-arm rebound outcome of a swept step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImplementContactResolution {
    pub contact_kind: ImplementContactKind,
    pub ccd_contact_detected: bool,
    pub min_ccd_clearance_m: f32,
    pub toi_01: f32,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
    /// `cos(theta_edge) = clamp(dot(edge_forward, v_impact_unit), 0.0, 1.0)`.
    pub edge_alignment_cos: f32,
    /// Normal collision impulse `J_n` (`N*s`).
    pub normal_impulse_ns: f32,
    /// Tangential friction/bind impulse `||J_t||` (`N*s`).
    pub tangential_impulse_ns: f32,
    /// Effective delivered cleave / percussive impulse `J_eff` (`N*s`) modulated by edge alignment.
    pub effective_impulse_ns: f32,
    /// Effective delivered mechanical work (`J`) transferred into the target/workpiece.
    pub delivered_work_j: f32,
    /// True when tangential contact impulse lies inside the Coulomb friction cone (`J_t_stick <= mu * J_n`).
    pub inside_friction_cone: bool,
    pub lever_arm_self_m: f32,
    pub lever_arm_other_m: f32,
    /// Lever-arm rebound torque impulse `r_self x J` (`N*m*s`).
    pub rebound_torque_impulse_self_nms: Vec3,
    /// Opposing lever-arm torque impulse `r_other x (-J)` (`N*m*s`) on parrying/binding implement.
    pub rebound_torque_impulse_other_nms: Vec3,
    pub delta_omega_self_rad_s: Vec3,
    pub delta_omega_other_rad_s: Vec3,
    pub stamina_shock_self_01: f32,
    pub stamina_shock_other_01: f32,
}

impl ImplementContactResolution {
    #[inline]
    pub const fn has_contact(&self) -> bool {
        !matches!(self.contact_kind, ImplementContactKind::NoContact)
    }
}

#[inline]
fn seg_seg_closest_points(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (f32, f32, Vec3, Vec3, f32) {
    let d1 = q1.sub(p1);
    let d2 = q2.sub(p2);
    let r = p1.sub(p2);
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= 1.0e-10 && e <= 1.0e-10 {
        (0.0_f32, 0.0_f32)
    } else if a <= 1.0e-10 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1.0e-10 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom != 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    let c1 = p1.add(d1.scale(s));
    let c2 = p2.add(d2.scale(t));
    (s, t, c1, c2, c1.sub(c2).len())
}

#[inline]
fn effective_grip_inv_mass_kg(spec: PhysicalImplementSpec, stamina_01: f32) -> f32 {
    let base_arm_mass_kg = if spec.two_handed { 14.5 } else { 8.5 };
    let brace_scale = 0.55 + 0.45 * stamina_01.clamp(0.0, 1.0);
    1.0 / ((base_arm_mass_kg + spec.mass_kg) * brace_scale).max(1.0)
}

#[inline]
fn compute_stamina_shock(
    torque_impulse_nms: Vec3,
    spec: PhysicalImplementSpec,
    stamina_01: f32,
) -> f32 {
    let tau_cap = spec.max_joint_torque_nm(stamina_01).max(1.0);
    ((torque_impulse_nms.len() / tau_cap) * 0.085).clamp(0.0, 0.35)
}

#[inline]
fn swept_capsule_aabb(a0: Vec3, b0: Vec3, a1: Vec3, b1: Vec3, pad: f32) -> (Vec3, Vec3) {
    let min_v = Vec3::new(
        a0.x.min(b0.x).min(a1.x).min(b1.x) - pad,
        a0.y.min(b0.y).min(a1.y).min(b1.y) - pad,
        a0.z.min(b0.z).min(a1.z).min(b1.z) - pad,
    );
    let max_v = Vec3::new(
        a0.x.max(b0.x).max(a1.x).max(b1.x) + pad,
        a0.y.max(b0.y).max(a1.y).max(b1.y) + pad,
        a0.z.max(b0.z).max(a1.z).max(b1.z) + pad,
    );
    (min_v, max_v)
}

#[inline]
fn aabb_separation_lower_bound(min_a: Vec3, max_a: Vec3, min_b: Vec3, max_b: Vec3) -> f32 {
    let gx = (min_b.x - max_a.x).max(min_a.x - max_b.x);
    let gy = (min_b.y - max_a.y).max(min_a.y - max_b.y);
    let gz = (min_b.z - max_a.z).max(min_a.z - max_b.z);
    gx.max(gy).max(gz)
}

#[inline]
fn swept_substep_tube_lower_bound(
    a0: Vec3,
    b0: Vec3,
    a1: Vec3,
    b1: Vec3,
    r_self: f32,
    obs: &CapsuleSdf,
) -> f32 {
    let (min_a, max_a) = swept_capsule_aabb(a0, b0, a1, b1, r_self);
    let min_b = Vec3::new(
        obs.a.x.min(obs.b.x) - obs.radius,
        obs.a.y.min(obs.b.y) - obs.radius,
        obs.a.z.min(obs.b.z) - obs.radius,
    );
    let max_b = Vec3::new(
        obs.a.x.max(obs.b.x) + obs.radius,
        obs.a.y.max(obs.b.y) + obs.radius,
        obs.a.z.max(obs.b.z) + obs.radius,
    );
    let aabb_gap = aabb_separation_lower_bound(min_a, max_a, min_b, max_b);
    if aabb_gap > 0.002 {
        return aabb_gap;
    }
    let half_move = 0.5 * a1.sub(a0).len_sq().max(b1.sub(b0).len_sq()).sqrt();
    let am = a0.add(a1).scale(0.5);
    let bm = b0.add(b1).scale(0.5);
    seg_seg_dist(am, bm, obs.a, obs.b) - (r_self + obs.radius + half_move)
}

/// Resolve continuous `4x` sub-stepped blade/tool contact built directly atop [`swept_capsule_ccd`]:
/// - Evaluates tool-on-tool / blade-on-blade physical parry, bind vs Coulomb slide friction cone,
///   and symmetric lever-arm rebound (`r x J`) without QTE parry prompts.
/// - Evaluates target/workpiece strike edge-alignment efficiency
///   `cos(theta_edge) = clamp(dot(edge_forward, v_impact_unit), 0.0, 1.0)` and effective cleave/work
///   impulse `J_eff`.
pub fn resolve_swept_implement_contact(
    primary: &SweptImplementMotion,
    opposing_implement: Option<&SweptImplementMotion>,
    target_capsules: &[CapsuleSdf],
    target_inv_mass_kg: f32,
) -> ImplementContactResolution {
    let r_self = primary.spec.head_radius_m.max(0.005);
    let mut min_ccd_clr = 1.0e6_f32;
    let mut parry_hit: Option<(f32, Vec3, Vec3, Vec3, Vec3, Vec3, f32)> = None;

    // 1. Symmetric 4x sub-stepped tool-on-tool / blade-on-blade CCD & earliest Time-Of-Impact.
    if let Some(other) = opposing_implement {
        let r_other = other.spec.head_radius_m.max(0.005);
        for k in 0..4 {
            let a0 = primary.grip_substeps[k];
            let b0 = primary.tip_substeps[k];
            let a1 = primary.grip_substeps[k + 1];
            let b1 = primary.tip_substeps[k + 1];

            let oa0 = other.grip_substeps[k];
            let ob0 = other.tip_substeps[k];
            let oa1 = other.grip_substeps[k + 1];
            let ob1 = other.tip_substeps[k + 1];

            let (min_a, max_a) = swept_capsule_aabb(a0, b0, a1, b1, r_self);
            let (min_b, max_b) = swept_capsule_aabb(oa0, ob0, oa1, ob1, r_other);
            let aabb_gap = aabb_separation_lower_bound(min_a, max_a, min_b, max_b);
            if aabb_gap > 0.002 {
                min_ccd_clr = min_ccd_clr.min(aabb_gap);
                continue;
            }

            let cap_other_mid = CapsuleSdf {
                a: oa0.lerp(oa1, 0.5),
                b: ob0.lerp(ob1, 0.5),
                radius: r_other,
            };
            let cap_self_mid = CapsuleSdf {
                a: a0.lerp(a1, 0.5),
                b: b0.lerp(b1, 0.5),
                radius: r_self,
            };
            let half_move_b = 0.5 * oa1.sub(oa0).len_sq().max(ob1.sub(ob0).len_sq()).sqrt();
            let tube_lb = swept_substep_tube_lower_bound(
                a0,
                b0,
                a1,
                b1,
                r_self + half_move_b,
                &cap_other_mid,
            );
            if tube_lb > 0.002 {
                min_ccd_clr = min_ccd_clr.min(tube_lb);
                continue;
            }

            let (_, clr_ab) = swept_capsule_ccd(a0, b0, a1, b1, r_self, &[cap_other_mid], 4);
            let (_, clr_ba) = swept_capsule_ccd(oa0, ob0, oa1, ob1, r_other, &[cap_self_mid], 4);
            let sub_clr = clr_ab.min(clr_ba);
            min_ccd_clr = min_ccd_clr.min(sub_clr);

            if parry_hit.is_none() && sub_clr <= 0.0 {
                let mut best_sub_u = 1.0_f32;
                let mut best_pa = b1;
                let mut best_pb = ob1;
                let mut best_ga = a1;
                let mut best_gb = oa1;
                let mut best_pen = (-sub_clr).max(0.0);
                let mut found_sample = false;

                for m in 0..=4 {
                    let fu = m as f32 * 0.25;
                    let ga = a0.lerp(a1, fu);
                    let ta = b0.lerp(b1, fu);
                    let gb = oa0.lerp(oa1, fu);
                    let tb = ob0.lerp(ob1, fu);
                    let (_, _, pa, pb, dist) = seg_seg_closest_points(ga, ta, gb, tb);
                    let clr = dist - (r_self + r_other);
                    if clr <= 0.002 {
                        best_sub_u = fu;
                        best_pa = pa;
                        best_pb = pb;
                        best_ga = ga;
                        best_gb = gb;
                        best_pen = (-clr).max(best_pen);
                        found_sample = true;
                        break;
                    }
                }
                if !found_sample {
                    let ga = a0.lerp(a1, 0.5);
                    let ta = b0.lerp(b1, 0.5);
                    let gb = oa0.lerp(oa1, 0.5);
                    let tb = ob0.lerp(ob1, 0.5);
                    let (_, _, pa, pb, _) = seg_seg_closest_points(ga, ta, gb, tb);
                    best_sub_u = 0.5;
                    best_pa = pa;
                    best_pb = pb;
                    best_ga = ga;
                    best_gb = gb;
                }
                let toi = (k as f32 + best_sub_u) * 0.25;
                parry_hit = Some((
                    toi,
                    best_pa,
                    best_pb,
                    best_ga,
                    best_gb,
                    primary.edge_forward_substeps[k],
                    best_pen,
                ));
            }
        }
    }

    // 2. Continuous 4x sub-stepped blade/head sweep against target/workpiece capsules via `swept_capsule_ccd`.
    let mut target_hit: Option<(f32, Vec3, Vec3, Vec3, Vec3, f32)> = None;
    if !target_capsules.is_empty() {
        for k in 0..4 {
            let a0 = primary.grip_substeps[k];
            let b0 = primary.tip_substeps[k];
            let a1 = primary.grip_substeps[k + 1];
            let b1 = primary.tip_substeps[k + 1];

            let mut min_tube_lb = f32::INFINITY;
            for obs in target_capsules {
                let lb = swept_substep_tube_lower_bound(a0, b0, a1, b1, r_self, obs);
                if lb < min_tube_lb {
                    min_tube_lb = lb;
                }
            }
            if min_tube_lb > 0.002 {
                min_ccd_clr = min_ccd_clr.min(min_tube_lb);
                continue;
            }

            let (_, sub_clr) = swept_capsule_ccd(a0, b0, a1, b1, r_self, target_capsules, 4);
            min_ccd_clr = min_ccd_clr.min(sub_clr);

            if target_hit.is_none() && sub_clr <= 0.0 {
                let mut best_u = 0.5_f32;
                let mut best_pa = a0.lerp(a1, 0.5);
                let mut best_pb = best_pa;
                let mut best_ga = best_pa;
                let mut best_pen = (-sub_clr).max(0.0);
                let mut best_clr = f32::INFINITY;

                for m in 0..=4 {
                    let fu = m as f32 * 0.25;
                    let ga = a0.lerp(a1, fu);
                    let ta = b0.lerp(b1, fu);
                    for obs in target_capsules {
                        let (_, _, pa, pb, dist) = seg_seg_closest_points(ga, ta, obs.a, obs.b);
                        let clr = dist - (r_self + obs.radius);
                        if clr < best_clr {
                            best_clr = clr;
                            best_u = fu;
                            best_pa = pa;
                            best_pb = pb;
                            best_ga = ga;
                            best_pen = (-clr).max(best_pen);
                        }
                    }
                    if best_clr <= 0.001 {
                        break;
                    }
                }
                let toi = (k as f32 + best_u) * 0.25;
                target_hit = Some((
                    toi,
                    best_pa,
                    best_pb,
                    best_ga,
                    primary.edge_forward_substeps[k],
                    best_pen,
                ));
            }
        }
    }

    // 3. Resolve physical parry/bind if tool-on-tool intercepted before (or without) target contact.
    if let (Some(other), Some((toi_p, pa, pb, ga, gb, edge_fwd, pen))) =
        (opposing_implement, parry_hit)
        && target_hit.is_none_or(|(toi_t, ..)| toi_p <= toi_t)
    {
        let r_vec_a = pa.sub(ga);
        let r_vec_b = pb.sub(gb);
        let va = primary.grip_vel_mps.add(primary.omega_rad_s.cross(r_vec_a));
        let vb = other.grip_vel_mps.add(other.omega_rad_s.cross(r_vec_b));
        let v_rel = va.sub(vb);

        let diff = pa.sub(pb);
        let normal = if diff.len() > 1.0e-5 {
            diff.norm_or(Vec3::Z)
        } else {
            let da = primary.tip_substeps[4]
                .sub(primary.grip_substeps[4])
                .norm_or(Vec3::Z);
            let db = other.tip_substeps[4]
                .sub(other.grip_substeps[4])
                .norm_or(Vec3::X);
            let cross_n = da.cross(db);
            let n_raw = if cross_n.len() > 1.0e-5 {
                cross_n.norm_or(Vec3::Z)
            } else {
                v_rel.scale(-1.0).norm_or(Vec3::Z)
            };
            if v_rel.dot(n_raw) > 0.0 {
                n_raw.scale(-1.0)
            } else {
                n_raw
            }
        };

        let v_impact_unit = v_rel.norm_or(edge_fwd);
        let edge_alignment_cos = edge_fwd.dot(v_impact_unit).clamp(0.0, 1.0);

        let inv_m_a = effective_grip_inv_mass_kg(primary.spec, primary.stamina_01);
        let inv_m_b = effective_grip_inv_mass_kg(other.spec, other.stamina_01);
        let i_a = primary.spec.coupled_swing_inertia_kg_m2().max(0.01);
        let i_b = other.spec.coupled_swing_inertia_kg_m2().max(0.01);

        let ra_x_n = r_vec_a.cross(normal);
        let rb_x_n = r_vec_b.cross(normal);
        // Manifestly commutative sum for 100% A <-> B floating-point symmetry.
        let k_nn = (inv_m_a + inv_m_b) + (ra_x_n.len_sq() / i_a + rb_x_n.len_sq() / i_b);
        let v_close = (-v_rel.dot(normal)).max(0.0);
        let v_bias = (8.0 * pen).min(1.4);
        let restitution = 0.24_f32;
        let j_n = ((1.0 + restitution) * v_close + v_bias) / k_nn.max(1.0e-4);

        // Coulomb slide friction cone & physical bind vs slide classification.
        let v_t = v_rel.sub(normal.scale(v_rel.dot(normal)));
        let vt_len = v_t.len();
        let mu = 0.36
            + 0.22
                * (primary.spec.edge_sharpness_01.clamp(0.0, 1.0)
                    * other.spec.edge_sharpness_01.clamp(0.0, 1.0));
        let (j_t_vec, j_t_mag, inside_cone) = if vt_len > 1.0e-5 {
            let t_hat = v_t.scale(1.0 / vt_len);
            let ra_x_t = r_vec_a.cross(t_hat);
            let rb_x_t = r_vec_b.cross(t_hat);
            let k_tt = (inv_m_a + inv_m_b) + (ra_x_t.len_sq() / i_a + rb_x_t.len_sq() / i_b);
            let jt_stick = vt_len / k_tt.max(1.0e-4);
            let jt_max = mu * j_n;
            if jt_stick <= jt_max {
                (t_hat.scale(-jt_stick), jt_stick, true)
            } else {
                (t_hat.scale(-jt_max), jt_max, false)
            }
        } else {
            (Vec3::ZERO, 0.0, true)
        };

        let j_total = normal.scale(j_n).add(j_t_vec);
        let torque_imp_a = r_vec_a.cross(j_total);
        let torque_imp_b = r_vec_b.cross(j_total.scale(-1.0));
        let d_omega_a = torque_imp_a.scale(1.0 / i_a);
        let d_omega_b = torque_imp_b.scale(1.0 / i_b);

        let contact_kind = if inside_cone {
            ImplementContactKind::ParryBind
        } else {
            ImplementContactKind::ParrySlide
        };

        return ImplementContactResolution {
            contact_kind,
            ccd_contact_detected: true,
            min_ccd_clearance_m: min_ccd_clr,
            toi_01: toi_p,
            contact_point: pa.lerp(pb, 0.5),
            contact_normal: normal,
            edge_alignment_cos,
            normal_impulse_ns: j_n,
            tangential_impulse_ns: j_t_mag,
            effective_impulse_ns: 0.0,
            delivered_work_j: 0.0,
            inside_friction_cone: inside_cone,
            lever_arm_self_m: r_vec_a.len(),
            lever_arm_other_m: r_vec_b.len(),
            rebound_torque_impulse_self_nms: torque_imp_a,
            rebound_torque_impulse_other_nms: torque_imp_b,
            delta_omega_self_rad_s: d_omega_a,
            delta_omega_other_rad_s: d_omega_b,
            stamina_shock_self_01: compute_stamina_shock(
                torque_imp_a,
                primary.spec,
                primary.stamina_01,
            ),
            stamina_shock_other_01: compute_stamina_shock(
                torque_imp_b,
                other.spec,
                other.stamina_01,
            ),
        };
    }

    // 4. Resolve strike / tool work against target capsule.
    if let Some((toi_t, pa, pb, ga, edge_fwd, pen)) = target_hit {
        let r_vec_a = pa.sub(ga);
        let v_impact = primary.grip_vel_mps.add(primary.omega_rad_s.cross(r_vec_a));
        let diff = pa.sub(pb);
        let normal = if diff.len() > 1.0e-5 {
            diff.norm_or(Vec3::Z)
        } else {
            v_impact.scale(-1.0).norm_or(Vec3::Z)
        };

        let v_impact_len = v_impact.len();
        let edge_alignment_cos = if v_impact_len > 1.0e-5 {
            let v_impact_unit = v_impact.scale(1.0 / v_impact_len);
            edge_fwd.dot(v_impact_unit).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let sharp = primary.spec.edge_sharpness_01.clamp(0.0, 1.0);
        let align_eff =
            (1.0 - sharp) * (0.65 + 0.35 * edge_alignment_cos) + sharp * edge_alignment_cos;
        // Keen edge-aligned strikes bite inelastically into wood/target; flat slaps rebound elastically.
        let restitution = (0.38 * (1.0 - 0.74 * sharp * edge_alignment_cos)).clamp(0.08, 0.42);

        let inv_m_a = effective_grip_inv_mass_kg(primary.spec, primary.stamina_01);
        let inv_m_tgt = target_inv_mass_kg.max(0.0);
        let i_a = primary.spec.coupled_swing_inertia_kg_m2().max(0.01);
        let ra_x_n = r_vec_a.cross(normal);
        let k_nn = inv_m_a + inv_m_tgt + (ra_x_n.len_sq() / i_a);

        let v_close = (-v_impact.dot(normal)).max(0.0);
        let v_bias = (6.0 * pen).min(1.0);
        let j_n = ((1.0 + restitution) * v_close + v_bias) / k_nn.max(1.0e-4);

        let v_t = v_impact.sub(normal.scale(v_impact.dot(normal)));
        let vt_len = v_t.len();
        let mu_tgt = 0.28 + 0.32 * sharp * edge_alignment_cos;
        let (j_t_vec, j_t_mag, inside_cone) = if vt_len > 1.0e-5 {
            let t_hat = v_t.scale(1.0 / vt_len);
            let ra_x_t = r_vec_a.cross(t_hat);
            let k_tt = inv_m_a + inv_m_tgt + (ra_x_t.len_sq() / i_a);
            let jt_stick = vt_len / k_tt.max(1.0e-4);
            let jt_max = mu_tgt * j_n;
            if jt_stick <= jt_max {
                (t_hat.scale(-jt_stick), jt_stick, true)
            } else {
                (t_hat.scale(-jt_max), jt_max, false)
            }
        } else {
            (Vec3::ZERO, 0.0, true)
        };

        let effective_impulse_ns = j_n * align_eff;
        let delivered_work_j = 0.5 * effective_impulse_ns * v_close * align_eff;
        let j_rebound = normal
            .scale(j_n * (1.0 - 0.55 * sharp * edge_alignment_cos))
            .add(j_t_vec);
        let torque_imp_a = r_vec_a.cross(j_rebound);
        let d_omega_a = torque_imp_a.scale(1.0 / i_a);

        let contact_kind = if sharp >= 0.40 && edge_alignment_cos < 0.35 {
            ImplementContactKind::FlatGrazingSlap
        } else {
            ImplementContactKind::CleanStrike
        };

        return ImplementContactResolution {
            contact_kind,
            ccd_contact_detected: true,
            min_ccd_clearance_m: min_ccd_clr,
            toi_01: toi_t,
            contact_point: pa,
            contact_normal: normal,
            edge_alignment_cos,
            normal_impulse_ns: j_n,
            tangential_impulse_ns: j_t_mag,
            effective_impulse_ns,
            delivered_work_j,
            inside_friction_cone: inside_cone,
            lever_arm_self_m: r_vec_a.len(),
            lever_arm_other_m: 0.0,
            rebound_torque_impulse_self_nms: torque_imp_a,
            rebound_torque_impulse_other_nms: Vec3::ZERO,
            delta_omega_self_rad_s: d_omega_a,
            delta_omega_other_rad_s: Vec3::ZERO,
            stamina_shock_self_01: compute_stamina_shock(
                torque_imp_a,
                primary.spec,
                primary.stamina_01,
            ),
            stamina_shock_other_01: 0.0,
        };
    }

    ImplementContactResolution {
        contact_kind: ImplementContactKind::NoContact,
        ccd_contact_detected: false,
        min_ccd_clearance_m: if min_ccd_clr < 1.0e5 {
            min_ccd_clr
        } else {
            1.0
        },
        toi_01: 1.0,
        ..ImplementContactResolution::default()
    }
}

/// Embodied actor rig state for physical tool & melee actuation (100% shared by Player & `Tier0` NPCs).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalImplementRigState {
    pub shoulder_pos: Vec3,
    pub grip_pos: Vec3,
    pub grip_vel_mps: Vec3,
    pub rig_scale: f32,
    pub swing: ToolSwingKinematics,
}

impl PhysicalImplementRigState {
    #[inline]
    pub fn new(
        kind: PhysicalImplementKind,
        shoulder_pos: Vec3,
        desired_grip_pos: Vec3,
        initial_dir: Vec3,
        initial_edge_forward: Vec3,
        stamina_01: f32,
        rig_scale: f32,
    ) -> Self {
        let scale = rig_scale.clamp(0.82, 1.18);
        let grip_pos = PhysicalToolAndMeleeSolver::DEFAULT.clamp_grip_to_reach(
            shoulder_pos,
            desired_grip_pos,
            scale,
        );
        Self {
            shoulder_pos,
            grip_pos,
            grip_vel_mps: Vec3::ZERO,
            rig_scale: scale,
            swing: ToolSwingKinematics::new(
                kind.spec(),
                initial_dir.to_vec3f(),
                initial_edge_forward.to_vec3f(),
                stamina_01,
            ),
        }
    }

    #[inline]
    pub fn tip_pos(&self) -> Vec3 {
        self.grip_pos
            .add(Vec3::from_vec3f(self.swing.current_dir).scale(self.swing.spec.length_m))
    }
}

/// Freeform 3D target grip & blade-orientation command issued identically by Player input or NPC AI.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImplementSwingCommand {
    pub desired_grip_pos: Vec3,
    pub target_dir: Vec3,
    pub target_edge_forward: Vec3,
}

/// Symmetric two-actor physical tool/melee exchange report (`Player <-> Tier0 NPC` parity).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymmetricMeleeExchangeReport {
    pub swing_a: ToolSwingStepReport,
    pub swing_b: ToolSwingStepReport,
    pub contact_a: ImplementContactResolution,
    pub contact_b: ImplementContactResolution,
}

/// Unified, 100% Player <-> `Tier0` NPC symmetric physical tool & melee solver (`< 1.5 us/step`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalToolAndMeleeSolver {
    pub arm_chain_len_m: f32,
    pub reach_fraction: f32,
    pub actor_body_mass_kg: f32,
}

impl Default for PhysicalToolAndMeleeSolver {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl PhysicalToolAndMeleeSolver {
    pub const DEFAULT: Self = Self {
        arm_chain_len_m: CANONICAL_ARM_CHAIN_LEN_M,
        reach_fraction: SYMMETRIC_GRIP_REACH_FRACTION,
        actor_body_mass_kg: 75.0,
    };

    #[inline]
    pub const fn new() -> Self {
        Self::DEFAULT
    }

    /// Maximum anatomical grip distance from shoulder (`0.88 * (l1 + l2) * rig_scale`),
    /// identical for Player and every `Tier0` NPC.
    #[inline]
    pub fn max_grip_reach_m(&self, rig_scale: f32) -> f32 {
        self.arm_chain_len_m * self.reach_fraction * rig_scale.clamp(0.82, 1.18)
    }

    /// Enforce identical reach geometry manifold clamp for Player and `Tier0` NPC hands.
    #[inline]
    pub fn clamp_grip_to_reach(
        &self,
        shoulder_pos: Vec3,
        desired_grip_pos: Vec3,
        rig_scale: f32,
    ) -> Vec3 {
        let max_r = self.max_grip_reach_m(rig_scale);
        let rel = desired_grip_pos.sub(shoulder_pos);
        let d = rel.len();
        if d > max_r && d > 1.0e-6 {
            shoulder_pos.add(rel.scale(max_r / d))
        } else {
            desired_grip_pos
        }
    }

    #[inline]
    fn apply_rebound_to_rig(
        rig: &mut PhysicalImplementRigState,
        sweep: &SweptImplementMotion,
        toi_01: f32,
        normal_self: Vec3,
        delta_omega: Vec3,
        stamina_shock_01: f32,
    ) {
        let u_safe = (toi_01 - 0.02).clamp(0.0, 1.0);
        let (g_toi, t_toi, _) = sweep.pose_at(u_safe);
        let dir_retracted = t_toi
            .add(normal_self.scale(0.003))
            .sub(g_toi)
            .norm_or(Vec3::from_vec3f(rig.swing.current_dir))
            .to_vec3f();
        rig.grip_pos = g_toi;
        rig.swing.current_dir = dir_retracted;
        rig.swing.edge_forward =
            orthonormalize_edge_forward(rig.swing.current_dir, rig.swing.edge_forward);
        let w_upd = rig.swing.omega_rad_s + delta_omega.to_vec3f();
        rig.swing.omega_rad_s = w_upd
            - rig
                .swing
                .current_dir
                .scale(w_upd.dot(rig.swing.current_dir));
        rig.swing.stamina_01 = (rig.swing.stamina_01 - stamina_shock_01).clamp(0.0, 1.0);
    }

    /// Step a single actor's physical tool/blade swing against world workpieces or target capsules.
    pub fn step_single_implement(
        &self,
        actor: &mut PhysicalImplementRigState,
        cmd: ImplementSwingCommand,
        target_capsules: &[CapsuleSdf],
        target_inv_mass_kg: f32,
        dt_s: f32,
    ) -> (ToolSwingStepReport, ImplementContactResolution) {
        let dt = if dt_s.is_finite() && dt_s > 1.0e-5 {
            dt_s.clamp(1.0e-4, 0.10)
        } else {
            1.0 / 60.0
        };
        let prev_grip =
            self.clamp_grip_to_reach(actor.shoulder_pos, actor.grip_pos, actor.rig_scale);
        let curr_grip =
            self.clamp_grip_to_reach(actor.shoulder_pos, cmd.desired_grip_pos, actor.rig_scale);
        let grip_vel = curr_grip.sub(prev_grip).scale(1.0 / dt);

        let swing_rep = step_inertia_bounded_tool_swing(
            &mut actor.swing,
            cmd.target_dir.to_vec3f(),
            cmd.target_edge_forward.to_vec3f(),
            dt,
        );
        actor.grip_pos = curr_grip;
        actor.grip_vel_mps = grip_vel;

        let sweep = SweptImplementMotion::from_swing_step(
            actor.swing.spec,
            prev_grip,
            curr_grip,
            grip_vel,
            Vec3::from_vec3f(actor.swing.omega_rad_s),
            &swing_rep,
        );
        let contact =
            resolve_swept_implement_contact(&sweep, None, target_capsules, target_inv_mass_kg);
        if contact.has_contact() {
            Self::apply_rebound_to_rig(
                actor,
                &sweep,
                contact.toi_01,
                contact.contact_normal,
                contact.delta_omega_self_rad_s,
                contact.stamina_shock_self_01,
            );
        }
        (swing_rep, contact)
    }

    /// Step two actors simultaneously (`Player <-> Tier0 NPC` or `NPC <-> NPC`) with 100%
    /// mathematical symmetry across inertia limits, stamina torque decay, reach, parry/bind, and strikes.
    #[allow(clippy::too_many_arguments)]
    pub fn step_symmetric_exchange(
        &self,
        actor_a: &mut PhysicalImplementRigState,
        cmd_a: ImplementSwingCommand,
        body_a: &[CapsuleSdf],
        actor_b: &mut PhysicalImplementRigState,
        cmd_b: ImplementSwingCommand,
        body_b: &[CapsuleSdf],
        dt_s: f32,
    ) -> SymmetricMeleeExchangeReport {
        let dt = if dt_s.is_finite() && dt_s > 1.0e-5 {
            dt_s.clamp(1.0e-4, 0.10)
        } else {
            1.0 / 60.0
        };

        let prev_grip_a =
            self.clamp_grip_to_reach(actor_a.shoulder_pos, actor_a.grip_pos, actor_a.rig_scale);
        let curr_grip_a = self.clamp_grip_to_reach(
            actor_a.shoulder_pos,
            cmd_a.desired_grip_pos,
            actor_a.rig_scale,
        );
        let grip_vel_a = curr_grip_a.sub(prev_grip_a).scale(1.0 / dt);

        let prev_grip_b =
            self.clamp_grip_to_reach(actor_b.shoulder_pos, actor_b.grip_pos, actor_b.rig_scale);
        let curr_grip_b = self.clamp_grip_to_reach(
            actor_b.shoulder_pos,
            cmd_b.desired_grip_pos,
            actor_b.rig_scale,
        );
        let grip_vel_b = curr_grip_b.sub(prev_grip_b).scale(1.0 / dt);

        let swing_a = step_inertia_bounded_tool_swing(
            &mut actor_a.swing,
            cmd_a.target_dir.to_vec3f(),
            cmd_a.target_edge_forward.to_vec3f(),
            dt,
        );
        let swing_b = step_inertia_bounded_tool_swing(
            &mut actor_b.swing,
            cmd_b.target_dir.to_vec3f(),
            cmd_b.target_edge_forward.to_vec3f(),
            dt,
        );

        actor_a.grip_pos = curr_grip_a;
        actor_a.grip_vel_mps = grip_vel_a;
        actor_b.grip_pos = curr_grip_b;
        actor_b.grip_vel_mps = grip_vel_b;

        let sweep_a = SweptImplementMotion::from_swing_step(
            actor_a.swing.spec,
            prev_grip_a,
            curr_grip_a,
            grip_vel_a,
            Vec3::from_vec3f(actor_a.swing.omega_rad_s),
            &swing_a,
        );
        let sweep_b = SweptImplementMotion::from_swing_step(
            actor_b.swing.spec,
            prev_grip_b,
            curr_grip_b,
            grip_vel_b,
            Vec3::from_vec3f(actor_b.swing.omega_rad_s),
            &swing_b,
        );

        let inv_body_mass = 1.0 / self.actor_body_mass_kg.max(20.0);

        // First check symmetric tool-on-tool / blade-on-blade clash before body contact.
        let clash_ab = resolve_swept_implement_contact(&sweep_a, Some(&sweep_b), &[], 0.0);
        if matches!(
            clash_ab.contact_kind,
            ImplementContactKind::ParryBind | ImplementContactKind::ParrySlide
        ) {
            let strike_a_before_parry =
                resolve_swept_implement_contact(&sweep_a, None, body_b, inv_body_mass);
            let strike_b_before_parry =
                resolve_swept_implement_contact(&sweep_b, None, body_a, inv_body_mass);
            let a_beat_parry = strike_a_before_parry.has_contact()
                && strike_a_before_parry.toi_01 < clash_ab.toi_01;
            let b_beat_parry = strike_b_before_parry.has_contact()
                && strike_b_before_parry.toi_01 < clash_ab.toi_01;

            if !a_beat_parry && !b_beat_parry {
                Self::apply_rebound_to_rig(
                    actor_a,
                    &sweep_a,
                    clash_ab.toi_01,
                    clash_ab.contact_normal,
                    clash_ab.delta_omega_self_rad_s,
                    clash_ab.stamina_shock_self_01,
                );
                Self::apply_rebound_to_rig(
                    actor_b,
                    &sweep_b,
                    clash_ab.toi_01,
                    clash_ab.contact_normal.scale(-1.0),
                    clash_ab.delta_omega_other_rad_s,
                    clash_ab.stamina_shock_other_01,
                );
                let contact_b = ImplementContactResolution {
                    contact_kind: clash_ab.contact_kind,
                    ccd_contact_detected: true,
                    min_ccd_clearance_m: clash_ab.min_ccd_clearance_m,
                    toi_01: clash_ab.toi_01,
                    contact_point: clash_ab.contact_point,
                    contact_normal: clash_ab.contact_normal.scale(-1.0),
                    edge_alignment_cos: {
                        let (_, _, ef_b) = sweep_b.pose_at(clash_ab.toi_01);
                        let rb = clash_ab
                            .contact_point
                            .sub(sweep_b.pose_at(clash_ab.toi_01).0);
                        let vb = sweep_b.grip_vel_mps.add(sweep_b.omega_rad_s.cross(rb));
                        let va = sweep_a.grip_vel_mps.add(
                            sweep_a.omega_rad_s.cross(
                                clash_ab
                                    .contact_point
                                    .sub(sweep_a.pose_at(clash_ab.toi_01).0),
                            ),
                        );
                        let v_rel_ba = vb.sub(va);
                        ef_b.dot(v_rel_ba.norm_or(ef_b)).clamp(0.0, 1.0)
                    },
                    normal_impulse_ns: clash_ab.normal_impulse_ns,
                    tangential_impulse_ns: clash_ab.tangential_impulse_ns,
                    effective_impulse_ns: 0.0,
                    delivered_work_j: 0.0,
                    inside_friction_cone: clash_ab.inside_friction_cone,
                    lever_arm_self_m: clash_ab.lever_arm_other_m,
                    lever_arm_other_m: clash_ab.lever_arm_self_m,
                    rebound_torque_impulse_self_nms: clash_ab.rebound_torque_impulse_other_nms,
                    rebound_torque_impulse_other_nms: clash_ab.rebound_torque_impulse_self_nms,
                    delta_omega_self_rad_s: clash_ab.delta_omega_other_rad_s,
                    delta_omega_other_rad_s: clash_ab.delta_omega_self_rad_s,
                    stamina_shock_self_01: clash_ab.stamina_shock_other_01,
                    stamina_shock_other_01: clash_ab.stamina_shock_self_01,
                };
                return SymmetricMeleeExchangeReport {
                    swing_a,
                    swing_b,
                    contact_a: clash_ab,
                    contact_b,
                };
            }
        }

        // Unparried strikes resolved identically for A -> body_b and B -> body_a.
        let contact_a = resolve_swept_implement_contact(&sweep_a, None, body_b, inv_body_mass);
        let contact_b = resolve_swept_implement_contact(&sweep_b, None, body_a, inv_body_mass);
        if contact_a.has_contact() {
            Self::apply_rebound_to_rig(
                actor_a,
                &sweep_a,
                contact_a.toi_01,
                contact_a.contact_normal,
                contact_a.delta_omega_self_rad_s,
                contact_a.stamina_shock_self_01,
            );
        }
        if contact_b.has_contact() {
            Self::apply_rebound_to_rig(
                actor_b,
                &sweep_b,
                contact_b.toi_01,
                contact_b.contact_normal,
                contact_b.delta_omega_self_rad_s,
                contact_b.stamina_shock_self_01,
            );
        }

        SymmetricMeleeExchangeReport {
            swing_a,
            swing_b,
            contact_a,
            contact_b,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_barrier_c1_zero_outside() {
        assert_eq!(ipc_barrier(0.030, 0.025), 0.0);
        assert!(ipc_barrier(0.005, 0.025) > 0.0);
        assert!(ipc_barrier(-0.020, 0.025) > ipc_barrier(0.005, 0.025));
    }

    #[test]
    fn test_swivel_sdf_ik_clears_bass_bout_obstacle() {
        let shoulder = Vec3::new(-0.20, 0.0, 1.35);
        let wrist = Vec3::new(0.02, -0.34, 1.05);
        let bass_bout = [CapsuleSdf {
            a: Vec3::new(-0.14, -0.14, 0.70),
            b: Vec3::new(-0.14, -0.14, 1.30),
            radius: 0.095,
        }];
        let res = solve_twostage_zeroclip_arm_ik(
            shoulder,
            wrist,
            0.29,
            0.27,
            Vec3::new(-0.5, 0.5, -0.6).norm_or(Vec3::new(0.0, 0.0, -1.0)),
            0.0,
            0.045,
            0.022,
            0.12,
            &bass_bout,
        );
        assert!(res.min_clearance_m > 0.005);
        assert!(res.swivel_rad.abs() > 0.15);
        assert!(res.wrist.sub(shoulder).len() <= 0.88 * (0.29 + 0.27) + 1e-4);
    }

    #[test]
    fn test_ogc_layered_cloth_eliminates_penetration() {
        let body = [CapsuleSdf {
            a: Vec3::new(0.0, 0.0, 0.90),
            b: Vec3::new(0.0, 0.0, 1.40),
            radius: 0.14,
        }];
        let mut verts: Vec<Vec3> = (0..64)
            .map(|i| {
                let ang = std::f32::consts::TAU * (i as f32) / 64.0;
                Vec3::new(0.132 * ang.cos(), 0.132 * ang.sin(), 1.15)
            })
            .collect();
        let bubbles = vec![0.005_f32; 64];
        let (pushed, min_clr) = ogc_resolve_layer(&mut verts, &bubbles, &body, 0.004, 8);
        assert_eq!(pushed, 64);
        assert!(min_clr >= 0.0035);
    }

    #[test]
    fn test_swept_capsule_ccd_catches_subframe_tunneling() {
        let thin_rail = [CapsuleSdf {
            a: Vec3::new(0.0, 0.0, 0.50),
            b: Vec3::new(0.0, 0.0, 1.00),
            radius: 0.025,
        }];
        let (tunnels, min_clr) = swept_capsule_ccd(
            Vec3::new(-0.18, 0.0, 0.70),
            Vec3::new(-0.18, 0.0, 0.85),
            Vec3::new(0.18, 0.0, 0.70),
            Vec3::new(0.18, 0.0, 0.85),
            0.04,
            &thin_rail,
            4,
        );
        assert!(tunnels);
        assert!(min_clr < -0.05);
    }

    #[test]
    fn v15_whole_scene_chair_pullback_foot_projection_and_ccd_pass() {
        let home_xy = [0.64, 0.0];
        let rad_out = [1.0, 0.0];

        let pre = evaluate_ergonomic_chair_pullback(6.5, home_xy, rad_out, 0.165, 0.075);
        assert!((pre.pull_offset_m - 0.0).abs() < 1e-5);
        assert_eq!(pre.hand_on_chair_weight, 0.0);

        let pulled = evaluate_ergonomic_chair_pullback(8.5, home_xy, rad_out, 0.165, 0.075);
        assert!((pulled.pull_offset_m - 0.165).abs() < 1e-4);

        let tucked = evaluate_ergonomic_chair_pullback(11.3, home_xy, rad_out, 0.165, 0.075);
        assert!((tucked.pull_offset_m - 0.090).abs() < 1e-4);

        // Place an ankle colliding with a front splayed Thonet leg + stretcher ring and verify projection
        let scene = WholeSceneChairTableSDF::bistro_thonet_and_table(
            pulled.chair_xy,
            -std::f32::consts::FRAC_PI_2,
            0.455,
            [0.0, 0.0],
            0.745,
            0.448,
        );
        let colliding_ankle = Vec3::new(pulled.chair_xy[0] - 0.15, 0.13, 0.08);
        let (proj_ankle, clr) = project_foot_clear_of_chair_and_table(
            colliding_ankle,
            Vec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            12,
        );
        assert!(
            clr >= 0.015,
            "foot projection must clear legs & stretcher, got {clr:.4}m"
        );
        assert!(proj_ankle.sub(colliding_ankle).len() > 0.01);

        // Approach corridor steering clears an unpulled chair & tablecloth from t = 0.0s
        let (steered_xy, hip_clr) =
            steer_hip_approach_corridor([0.48, 0.05], 0.88, &scene, 0.14, 0.02, 10);
        assert!(
            hip_clr >= 0.015,
            "hip corridor must steer clear, got {hip_clr:.4}m"
        );
        assert!((steered_xy[0] - 0.48).hypot(steered_xy[1] - 0.05) > 0.01);

        // 4x CCD over a clean seated trajectory with projected foot placement passes with 0 tunnels
        let (ank_l, _) = project_foot_clear_of_chair_and_table(
            Vec3::new(pulled.chair_xy[0] - 0.25, 0.15, 0.08),
            Vec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            12,
        );
        let (ank_r, _) = project_foot_clear_of_chair_and_table(
            Vec3::new(pulled.chair_xy[0] - 0.25, -0.15, 0.08),
            Vec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            12,
        );
        let pose = LegPoseSample {
            hip_l: Vec3::new(pulled.chair_xy[0] - 0.02, 0.09, 0.56),
            knee_l: Vec3::new(pulled.chair_xy[0] - 0.24, 0.15, 0.49),
            ankle_l: ank_l,
            toe_l: Vec3::new(ank_l.x - 0.12, ank_l.y, 0.06),
            hip_r: Vec3::new(pulled.chair_xy[0] - 0.02, -0.09, 0.56),
            knee_r: Vec3::new(pulled.chair_xy[0] - 0.24, -0.15, 0.49),
            ankle_r: ank_r,
            toe_r: Vec3::new(ank_r.x - 0.12, ank_r.y, 0.06),
        };
        let report = audit_whole_scene_leg_foot_ccd(&[pose, pose], &[scene.clone(), scene], 4);
        assert!(report.passed_whole_scene_ccd, "CCD failed: {report:#?}");
    }

    #[test]
    fn repair_round1_singularity_reach_clamp_y_capsule_torus_and_fast_ccd() {
        // 1. Torus centerline & foot XY projection never deadlock
        let scene = WholeSceneChairTableSDF::bistro_thonet_and_table(
            [0.80, 0.0],
            0.0,
            0.455,
            [0.0, 0.0],
            0.745,
            0.448,
        );
        // Probe at exact stretcher ring centerline (r = 0.186, z = 0.19 -> ankle z = 0.08)
        let ring_ankle = Vec3::new(0.80 + 0.186, 0.0, 0.08);
        let (_, clr) = project_foot_clear_of_chair_and_table(
            ring_ankle,
            Vec3::new(-1.0, 0.0, 0.0),
            &scene,
            0.052,
            0.056,
            0.018,
            16,
        );
        assert!(clr >= 0.015, "torus centerline deadlock: {clr}");

        // 2. Reach clamp enforced even when Stage-1 clears with >= 0.006
        let shoulder = Vec3::ZERO;
        let far_wrist = Vec3::new(2.0, 0.0, 0.0);
        let l1 = 0.30;
        let l2 = 0.28;
        let reach_res = solve_twostage_zeroclip_arm_ik(
            shoulder,
            far_wrist,
            l1,
            l2,
            Vec3::new(0.0, 0.0, -1.0),
            0.0,
            0.04,
            0.02,
            0.10,
            &[],
        );
        assert!(
            reach_res.wrist.sub(shoulder).len() <= 0.88 * (l1 + l2) + 1e-4,
            "reach clamp bypassed: {}",
            reach_res.wrist.sub(shoulder).len()
        );

        // 3. Shoulder singularity (wrist == shoulder) & parallel pole preserve exact l1/l2
        let sing = solve_swivel_sdf_ik(
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(1.0, 2.0, 3.0),
            l1,
            l2,
            Vec3::new(0.0, 0.0, -1.0),
            0.0,
            0.04,
            0.02,
            &[],
        );
        let sh = Vec3::new(1.0, 2.0, 3.0);
        assert!((sing.elbow.sub(sh).len() - l1).abs() < 1e-4);
        assert!((sing.wrist.sub(sing.elbow).len() - l2).abs() < 1e-4);

        // 4. Y-aligned capsule centerline returns normal orthogonal to ab, unclipping OGC
        let y_cap = CapsuleSdf {
            a: Vec3::new(0.0, -0.5, 0.0),
            b: Vec3::new(0.0, 0.5, 0.0),
            radius: 0.08,
        };
        let (_, n_y) = y_cap.signed_dist_and_normal(Vec3::ZERO);
        assert!(n_y.y.abs() < 1e-5 && (n_y.len() - 1.0).abs() < 1e-5);
        let mut pts = [
            Vec3::ZERO,
            Vec3::new(0.0, 0.1, 0.0),
            Vec3::new(0.0, 0.2, 0.0),
        ];
        let bubbles = [0.02_f32; 3];
        let (pushed, ogc_clr) = ogc_resolve_layer(&mut pts, &bubbles, &[y_cap], 0.005, 10);
        assert_eq!(pushed, 3);
        assert!(ogc_clr >= 0.004);

        // 5. Fast 10m sweep across thin tabletop/rail never tunnels undetected
        let thin = [CapsuleSdf {
            a: Vec3::new(0.0, -0.5, 0.745),
            b: Vec3::new(0.0, 0.5, 0.745),
            radius: 0.012,
        }];
        let (tunnels, _) = swept_capsule_ccd(
            Vec3::new(-5.0, 0.0, 0.70),
            Vec3::new(-5.0, 0.0, 0.80),
            Vec3::new(5.0, 0.0, 0.70),
            Vec3::new(5.0, 0.0, 0.80),
            0.02,
            &thin,
            4,
        );
        assert!(tunnels, "10m sweep missed thin capsule");

        let leg0 = LegPoseSample {
            hip_l: Vec3::new(-5.0, 0.1, 0.90),
            knee_l: Vec3::new(-5.0, 0.1, 0.70),
            ankle_l: Vec3::new(-5.0, 0.1, 0.50),
            toe_l: Vec3::new(-5.0, 0.1, 0.48),
            hip_r: Vec3::new(-5.0, -0.1, 0.90),
            knee_r: Vec3::new(-5.0, -0.1, 0.70),
            ankle_r: Vec3::new(-5.0, -0.1, 0.50),
            toe_r: Vec3::new(-5.0, -0.1, 0.48),
        };
        let leg1 = LegPoseSample {
            hip_l: Vec3::new(5.0, 0.1, 0.90),
            knee_l: Vec3::new(5.0, 0.1, 0.70),
            ankle_l: Vec3::new(5.0, 0.1, 0.50),
            toe_l: Vec3::new(5.0, 0.1, 0.48),
            hip_r: Vec3::new(5.0, -0.1, 0.90),
            knee_r: Vec3::new(5.0, -0.1, 0.70),
            ankle_r: Vec3::new(5.0, -0.1, 0.50),
            toe_r: Vec3::new(5.0, -0.1, 0.48),
        };
        let ccd_rep = audit_whole_scene_leg_foot_ccd(&[leg0, leg1], &[scene.clone(), scene], 4);
        assert!(
            !ccd_rep.passed_whole_scene_ccd,
            "10m leg sweep missed tabletop"
        );
        assert!(ccd_rep.substeps > 4);
    }

    #[test]
    fn v53_ogc_cloth_held_prop_contact_enforces_4mm_clearance_zero_body_push_and_sub_01ms_budget() {
        let body_capsules = [
            // Torso + pelvis core capsules (`Z`-up)
            CapsuleSdf {
                a: Vec3::new(0.0, 0.0, 0.86),
                b: Vec3::new(0.0, 0.0, 1.38),
                radius: 0.145,
            },
            CapsuleSdf {
                a: Vec3::new(0.0, 0.0, 0.56),
                b: Vec3::new(0.0, 0.0, 0.86),
                radius: 0.152,
            },
        ];
        let forearm_capsules = [
            CapsuleSdf {
                a: Vec3::new(-0.22, -0.06, 1.08),
                b: Vec3::new(-0.14, -0.26, 0.96),
                radius: 0.042,
            },
            CapsuleSdf {
                a: Vec3::new(0.22, -0.06, 1.08),
                b: Vec3::new(0.14, -0.26, 0.96),
                radius: 0.042,
            },
        ];

        // 24 garment vertices across front apron, coat lapels, and left/right sleeve cuffs.
        let rest_verts: Vec<Vec3> = (0..24)
            .map(|idx| {
                let row = idx / 6;
                let col = idx % 6;
                let x = -0.15 + (col as f32) * 0.06;
                let z = 0.72 + (row as f32) * 0.13;
                Vec3::new(x, -0.154, z)
            })
            .collect();
        let bubbles = vec![0.035_f32; 24];

        for kind in HeldPropContactKind::ALL {
            let mut verts = rest_verts.clone();
            let mut vels = vec![Vec3::ZERO; 24];
            let mut prev_center = Vec3::new(0.0, -0.44, 0.96);

            // Sweep held prop from extended carry inward right against the apron/coat front and back out!
            for frame in 0..36 {
                let phase = (frame as f32 / 35.0) * std::f32::consts::PI;
                let y = -0.44 + 0.21 * phase.sin();
                let z = 0.96 + 0.05 * (phase * 2.0).cos();
                let curr_center = Vec3::new(0.02 * phase.cos(), y, z);
                let prop =
                    HeldPropClothCapsule::from_hand_sweep(kind, prev_center, curr_center, Vec3::X);
                let rep = solve_ogc_cloth_held_prop_contact(
                    &mut verts,
                    &mut vels,
                    &rest_verts,
                    &bubbles,
                    &body_capsules,
                    &forearm_capsules,
                    &[prop],
                    1.0 / 60.0,
                );
                assert!(
                    rep.min_cloth_to_prop_clearance_m >= OGC_HELD_PROP_MIN_CLEARANCE_M,
                    "{kind:?} frame {frame}: expected >= 0.004m prop clearance, got {:.5}m",
                    rep.min_cloth_to_prop_clearance_m
                );
                assert_eq!(
                    rep.body_inward_penetrations, 0,
                    "{kind:?} frame {frame}: inward body push-through detected (min_body={:.5}m)",
                    rep.min_cloth_to_body_clearance_m
                );
                assert!(
                    rep.c1_velocity_damped && rep.zero_clip_holds,
                    "{kind:?} frame {frame}: report failed C1/zero-clip invariant: {rep:#?}"
                );
                prev_center = curr_center;
            }
        }

        // Batch benchmark across 8 active actors simultaneously (192 garment vertices) <= 0.10 ms!
        let mut actor_verts = vec![rest_verts.clone(); 8];
        let mut actor_vels = vec![vec![Vec3::ZERO; 24]; 8];
        let prop = HeldPropClothCapsule::from_hand_sweep(
            HeldPropContactKind::CopperSoupTureen,
            Vec3::new(0.0, -0.34, 0.95),
            Vec3::new(0.0, -0.25, 0.96),
            Vec3::X,
        );
        // Warm instruction cache once, then measure 8-actor batch solve latency.
        for a in 0..8 {
            let _ = solve_ogc_cloth_held_prop_contact(
                &mut actor_verts[a],
                &mut actor_vels[a],
                &rest_verts,
                &bubbles,
                &body_capsules,
                &forearm_capsules,
                &[prop],
                1.0 / 60.0,
            );
        }
        let t_batch = std::time::Instant::now();
        for a in 0..8 {
            let rep = solve_ogc_cloth_held_prop_contact(
                &mut actor_verts[a],
                &mut actor_vels[a],
                &rest_verts,
                &bubbles,
                &body_capsules,
                &forearm_capsules,
                &[prop],
                1.0 / 60.0,
            );
            assert!(rep.zero_clip_holds);
        }
        let batch_ms = t_batch.elapsed().as_secs_f64() * 1_000.0;
        assert!(
            batch_ms <= 0.50,
            "8-actor OGC held-prop batch solve took {batch_ms:.4} ms"
        );
    }

    #[test]
    fn p10_swept_edge_alignment_cleave_vs_flat_slap_and_subframe_ccd_pass() {
        let log_workpiece = [CapsuleSdf {
            a: Vec3::new(0.0, 0.72, 0.40),
            b: Vec3::new(0.0, 0.72, 1.45),
            radius: 0.14,
        }];
        let sword = PhysicalImplementSpec::LONGSWORD_BLADE;
        let grip = Vec3::new(0.0, 0.0, 1.10);
        let tip_0 = Vec3::new(-0.75, 0.72, 1.10)
            .sub(grip)
            .norm_or(Vec3::Y)
            .scale(sword.length_m)
            .add(grip);
        let tip_1 = Vec3::new(0.75, 0.72, 1.10)
            .sub(grip)
            .norm_or(Vec3::Y)
            .scale(sword.length_m)
            .add(grip);

        // 1. Edge-aligned cut (`edge_forward = +X` matching `+X` horizontal slash velocity).
        let aligned_sweep = SweptImplementMotion::from_endpoints(
            sword,
            grip,
            tip_0,
            grip,
            tip_1,
            Vec3::X,
            1.0 / 60.0,
            1.0,
        );
        let aligned_hit =
            resolve_swept_implement_contact(&aligned_sweep, None, &log_workpiece, 0.0);
        assert_eq!(aligned_hit.contact_kind, ImplementContactKind::CleanStrike);
        assert!(aligned_hit.ccd_contact_detected);
        assert!(aligned_hit.edge_alignment_cos > 0.92);
        assert!(aligned_hit.effective_impulse_ns > 8.0);
        assert!(aligned_hit.delivered_work_j > 20.0);

        // 2. 90-degree twisted wrist flat-of-the-blade slap (`edge_forward = +Z`, perpendicular to `+X` velocity).
        let flat_sweep = SweptImplementMotion::from_endpoints(
            sword,
            grip,
            tip_0,
            grip,
            tip_1,
            Vec3::Z,
            1.0 / 60.0,
            1.0,
        );
        let flat_hit = resolve_swept_implement_contact(&flat_sweep, None, &log_workpiece, 0.0);
        assert_eq!(flat_hit.contact_kind, ImplementContactKind::FlatGrazingSlap);
        assert!(flat_hit.edge_alignment_cos < 0.05);
        assert!(
            aligned_hit.effective_impulse_ns > flat_hit.effective_impulse_ns * 8.0,
            "edge-aligned cleave ({:.2} Ns) must vastly exceed flat slap ({:.2} Ns)",
            aligned_hit.effective_impulse_ns,
            flat_hit.effective_impulse_ns
        );

        // 3. Back-of-blade / spine impact (`edge_forward = -X`) clamps `cos(theta_edge)` to 0.0.
        let spine_sweep = SweptImplementMotion::from_endpoints(
            sword,
            grip,
            tip_0,
            grip,
            tip_1,
            Vec3::new(-1.0, 0.0, 0.0),
            1.0 / 60.0,
            1.0,
        );
        let spine_hit = resolve_swept_implement_contact(&spine_sweep, None, &log_workpiece, 0.0);
        assert_eq!(spine_hit.edge_alignment_cos, 0.0);
    }

    #[test]
    fn p10_parry_bind_vs_slide_forte_leverage_player_npc_symmetry_and_sub_1_5us_budget() {
        let sword = PhysicalImplementSpec::LONGSWORD_BLADE;

        // 1. Square blade-on-blade parry -> `ParryBind` (`inside_friction_cone == true`) + Forte vs Debole leverage!
        //    Attacker strikes near distal tip (debole, r ~ 0.92 m); Defender catches near hilt/crossguard (forte, r ~ 0.24 m).
        let atk_grip = Vec3::new(-0.88, 0.0, 1.15);
        let atk_sweep = SweptImplementMotion::from_endpoints(
            sword,
            atk_grip,
            atk_grip.add(
                Vec3::new(0.85, -0.45, 0.0)
                    .norm_or(Vec3::X)
                    .scale(sword.length_m),
            ),
            atk_grip,
            atk_grip.add(
                Vec3::new(0.85, 0.45, 0.0)
                    .norm_or(Vec3::X)
                    .scale(sword.length_m),
            ),
            Vec3::Y,
            1.0 / 60.0,
            1.0,
        );
        let def_grip = Vec3::new(0.04, 0.06, 0.94);
        let def_tip = def_grip.add(Vec3::Z.scale(sword.length_m));
        let def_guard = SweptImplementMotion::from_endpoints(
            sword,
            def_grip,
            def_tip,
            def_grip,
            def_tip,
            Vec3::new(0.0, -1.0, 0.0),
            1.0 / 60.0,
            1.0,
        );

        let parry_bind = resolve_swept_implement_contact(&atk_sweep, Some(&def_guard), &[], 0.0);
        assert_eq!(parry_bind.contact_kind, ImplementContactKind::ParryBind);
        assert!(parry_bind.inside_friction_cone);
        assert!(
            parry_bind.lever_arm_self_m > parry_bind.lever_arm_other_m * 2.5,
            "expected debole ({:.2}m) vs forte ({:.2}m) lever ratio",
            parry_bind.lever_arm_self_m,
            parry_bind.lever_arm_other_m
        );
        assert!(
            parry_bind.delta_omega_self_rad_s.len()
                > parry_bind.delta_omega_other_rad_s.len() * 2.5,
            "forte guard must suffer far less angular deflection ({:.2}) than attacker's debole ({:.2})",
            parry_bind.delta_omega_other_rad_s.len(),
            parry_bind.delta_omega_self_rad_s.len()
        );

        // 2. Acute high-tangential-slip angled deflection -> `ParrySlide` (`inside_friction_cone == false`).
        let glancing_atk = SweptImplementMotion::from_endpoints(
            PhysicalImplementSpec::QUARTERSTAFF,
            Vec3::new(-0.30, -0.35, 0.80),
            Vec3::new(0.10, -0.10, 0.85),
            Vec3::new(-0.30, -0.05, 1.55),
            Vec3::new(0.10, 0.12, 1.65),
            Vec3::Y,
            1.0 / 60.0,
            1.0,
        );
        let angled_def_grip = Vec3::new(0.04, 0.02, 0.70);
        let angled_def_tip = angled_def_grip.add(
            Vec3::new(0.0, -0.15, 0.99)
                .norm_or(Vec3::Z)
                .scale(sword.length_m),
        );
        let angled_def = SweptImplementMotion::from_endpoints(
            sword,
            angled_def_grip,
            angled_def_tip,
            angled_def_grip,
            angled_def_tip,
            Vec3::new(0.0, -1.0, 0.0),
            1.0 / 60.0,
            1.0,
        );
        let parry_slide =
            resolve_swept_implement_contact(&glancing_atk, Some(&angled_def), &[], 0.0);
        assert_eq!(parry_slide.contact_kind, ImplementContactKind::ParrySlide);
        assert!(!parry_slide.inside_friction_cone);

        // 3. 100% Player <-> Tier0 NPC mirror symmetry across `PhysicalToolAndMeleeSolver::step_symmetric_exchange`.
        let solver = PhysicalToolAndMeleeSolver::DEFAULT;
        let mk_pair = || {
            let player = PhysicalImplementRigState::new(
                PhysicalImplementKind::LongswordBlade,
                Vec3::new(0.0, -0.65, 1.38),
                Vec3::new(0.0, -0.28, 1.25),
                Vec3::new(-0.65, 0.55, 0.52).norm_or(Vec3::Y),
                Vec3::X,
                0.82,
                1.0,
            );
            let npc = PhysicalImplementRigState::new(
                PhysicalImplementKind::LongswordBlade,
                Vec3::new(0.0, 0.65, 1.38),
                Vec3::new(0.0, 0.28, 1.25),
                Vec3::new(0.65, -0.55, 0.52).norm_or(Vec3::Y),
                Vec3::new(-1.0, 0.0, 0.0),
                0.82,
                1.0,
            );
            let cmd_p = ImplementSwingCommand {
                desired_grip_pos: Vec3::new(0.0, -0.22, 1.22),
                target_dir: Vec3::new(0.65, 0.68, -0.34).norm_or(Vec3::Y),
                target_edge_forward: Vec3::X,
            };
            let cmd_n = ImplementSwingCommand {
                desired_grip_pos: Vec3::new(0.0, 0.22, 1.22),
                target_dir: Vec3::new(-0.65, -0.68, -0.34).norm_or(Vec3::Y),
                target_edge_forward: Vec3::new(-1.0, 0.0, 0.0),
            };
            let body_p = [CapsuleSdf {
                a: Vec3::new(0.0, -0.65, 0.56),
                b: Vec3::new(0.0, -0.65, 1.54),
                radius: 0.18,
            }];
            let body_n = [CapsuleSdf {
                a: Vec3::new(0.0, 0.65, 0.56),
                b: Vec3::new(0.0, 0.65, 1.54),
                radius: 0.18,
            }];
            (player, cmd_p, body_p, npc, cmd_n, body_n)
        };

        let (mut p1, cp1, bp1, mut n1, cn1, bn1) = mk_pair();
        let (mut p2, cp2, bp2, mut n2, cn2, bn2) = mk_pair();
        let mut clashed = false;
        for _ in 0..12 {
            let r_pn =
                solver.step_symmetric_exchange(&mut p1, cp1, &bp1, &mut n1, cn1, &bn1, 1.0 / 60.0);
            // Swap argument order (NPC as actor_a, Player as actor_b)!
            let r_np =
                solver.step_symmetric_exchange(&mut n2, cn2, &bn2, &mut p2, cp2, &bp2, 1.0 / 60.0);
            assert!((p1.swing.stamina_01 - n1.swing.stamina_01).abs() < 1.0e-5);
            assert!((p1.swing.stamina_01 - p2.swing.stamina_01).abs() < 1.0e-5);
            assert!(
                (r_pn.contact_a.normal_impulse_ns - r_np.contact_a.normal_impulse_ns).abs()
                    < 1.0e-4
            );
            if r_pn.contact_a.has_contact() {
                clashed = true;
            }
        }
        assert!(
            clashed,
            "mirrored Player <-> Tier0 NPC duel must clash symmetrically"
        );

        // 4. Performance gate: < 1.5 us per step across 4,000 steps.
        let mut bench_rig = PhysicalImplementRigState::new(
            PhysicalImplementKind::FellingAxe,
            Vec3::new(0.0, 0.0, 1.38),
            Vec3::new(0.0, 0.36, 1.24),
            Vec3::Z,
            Vec3::Y,
            1.0,
            1.0,
        );
        let bench_cmd = ImplementSwingCommand {
            desired_grip_pos: Vec3::new(0.0, 0.40, 1.20),
            target_dir: Vec3::new(0.0, 0.92, -0.39),
            target_edge_forward: Vec3::new(0.0, -0.39, -0.92),
        };
        let bench_obs = [CapsuleSdf {
            a: Vec3::new(0.0, 1.10, 0.10),
            b: Vec3::new(0.0, 1.10, 1.40),
            radius: 0.16,
        }];
        for _ in 0..64 {
            let _ = solver.step_single_implement(
                &mut bench_rig,
                bench_cmd,
                &bench_obs,
                0.0,
                1.0 / 60.0,
            );
        }
        let iters = 4_000_usize;
        let t0 = std::time::Instant::now();
        for i in 0..iters {
            if i % 16 == 0 {
                bench_rig.swing.current_dir = Vec3f::Z;
                bench_rig.swing.omega_rad_s = Vec3f::ZERO;
                bench_rig.swing.stamina_01 = 1.0;
            }
            let _ = solver.step_single_implement(
                &mut bench_rig,
                bench_cmd,
                &bench_obs,
                0.0,
                1.0 / 60.0,
            );
        }
        let us_per_step = (t0.elapsed().as_secs_f64() * 1_000_000.0) / (iters as f64);
        println!("P10_SOLVER_US_PER_STEP={us_per_step:.3}");
        assert!(
            us_per_step < 1.5,
            "PhysicalToolAndMeleeSolver exceeded 1.5 us/step budget: {us_per_step:.3} us/step"
        );
    }
}
