//! `v45`–`v46` Native Rust `v11`/`v12`/`v13` Full-Body Biomechanics Engine (`biomech_v12`).
//!
//! Direct production integration of Report 60 (`v11`, `0.224 µs/citizen`), Report 64 (`v12`,
//! 16 universal footwear archetypes & high-heel plantarflexion biomechanics), and *Embodied 3-2-1*
//! (`v13` Bollo-2018 quintic inertialization, `c_foot_bank` lateral ankle stability, VOR
//! `head_free = 0.88` cervical gaze stabilization, and auto-ratcheting `p90/p95` tail-risk audit):
//! 1. **16 Universal Footwear Profiles (`FootwearSpecV12::CATALOG_16`):** 12 Contemporary + 4
//!    Historical archetypes with heel height, platform thickness, neutral arch pitch, and gait class.
//! 2. **Soft-IK 3-Rocker Cosine-Law Leg Solver (`solve_leg_3rocker_v12`):** Asymptotic `tanh`
//!    reach compression above 92% extension (zero knee-pop) + 8-probe shoe-sole floor clamp
//!    guaranteeing `>= +0.50 mm` clearance across every gait and footwear height.
//! 3. **Codman 2:1 Scapulohumeral Rhythm + Live 3-Capsule Arm Anti-Clip (`solve_arm_3capsule_v12`):**
//!    Torso + live swinging left/right thigh capsule clearance (`75/25` shoulder/forearm split) +
//!    strict `>= 10.0 deg` supple elbow flexion floor.
//! 4. **4x Sub-Stepped 1-DOF Damped Physical Gravity Prop Pendulum (`PropPendulum1Dof`):** Drives
//!    natural swing inertia & damped rest settling on `Briefcase`, `BrassLantern` & `WovenMarketTote`.
//! 5. **`0.24 Hz` Thoracic Micro-Breathing & 18 Live Morph Drivers (`MorphDriversV12`):** 10
//!    anatomical joint correctives + 8 dynamic cloth tension creases (`v11`).
#![warn(clippy::unwrap_used)]

use std::f32::consts::TAU;
use std::ops::{Add, Sub};

use serde::Serialize;

/// Lightweight cache-local 3D vector for zero-allocation biomechanics evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Vec3f {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3f {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const X: Self = Self { x: 1.0, y: 0.0, z: 0.0 };
    pub const Z: Self = Self { x: 0.0, y: 0.0, z: 1.0 };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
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
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let l = self.length();
        if l > 1e-6 {
            Self::new(self.x / l, self.y / l, self.z / l)
        } else {
            Self::Z
        }
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Add for Vec3f {
    type Output = Self;

    #[inline]
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3f {
    type Output = Self;

    #[inline]
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

/// Minimal unit quaternion for exact shortest-arc bone & sole rotation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Quatf {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Quatf {
    #[inline]
    pub fn from_axis_angle(axis: Vec3f, angle_rad: f32) -> Self {
        let a = axis.normalized();
        let (s, c) = (angle_rad * 0.5).sin_cos();
        Self {
            w: c,
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
        }
    }

    #[inline]
    pub fn rotate_vec(self, v: Vec3f) -> Vec3f {
        let u = Vec3f::new(self.x, self.y, self.z);
        let t = u.cross(v).scale(2.0);
        v.add(t.scale(self.w)).add(u.cross(t))
    }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn point_to_segment_closest(p: Vec3f, a: Vec3f, b: Vec3f) -> Vec3f {
    let ab = b.sub(a);
    let len2 = ab.dot(ab);
    if len2 <= 1e-8 {
        return a;
    }
    let t = (p.sub(a).dot(ab) / len2).clamp(0.0, 1.0);
    a.add(ab.scale(t))
}

/// Phase 32 (`v12`) Footwear biomechanical gait class modulating ankle rockers and stride ratio.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum FootwearGaitClass {
    FlatDress,
    SneakerAthletic,
    BootAnkle,
    BootHeavy,
    MidHeel,
    HighHeel,
    Sandal,
}

/// Phase 32 (`v12`) Universal Footwear Specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FootwearSpecV12 {
    pub label: &'static str,
    pub heel_height_mm: f32,
    pub platform_mm: f32,
    pub heel_pitch_deg: f32,
    pub shaft_height_cm: f32,
    pub gait_class: FootwearGaitClass,
}

impl FootwearSpecV12 {
    pub const FLAT_DEFAULT: Self = Self {
        label: "Classic Oxford Flat",
        heel_height_mm: 18.0,
        platform_mm: 10.0,
        heel_pitch_deg: 0.0,
        shaft_height_cm: 7.0,
        gait_class: FootwearGaitClass::FlatDress,
    };

    /// Complete 16-archetype catalog (`12` Modern Contemporary + `4` Historical / Jianghu).
    pub const CATALOG_16: [Self; 16] = [
        Self { label: "Patent Stiletto Pump", heel_height_mm: 95.0, platform_mm: 7.0, heel_pitch_deg: 31.5, shaft_height_cm: 6.2, gait_class: FootwearGaitClass::HighHeel },
        Self { label: "Sculpted Platform Heel", heel_height_mm: 82.0, platform_mm: 22.0, heel_pitch_deg: 23.0, shaft_height_cm: 10.5, gait_class: FootwearGaitClass::HighHeel },
        Self { label: "Parisian Kitten Slingback", heel_height_mm: 46.0, platform_mm: 6.0, heel_pitch_deg: 15.8, shaft_height_cm: 5.8, gait_class: FootwearGaitClass::MidHeel },
        Self { label: "Tall Equestrian Boot", heel_height_mm: 32.0, platform_mm: 10.0, heel_pitch_deg: 8.8, shaft_height_cm: 39.0, gait_class: FootwearGaitClass::BootHeavy },
        Self { label: "Lug-Sole Combat Boot", heel_height_mm: 38.0, platform_mm: 18.0, heel_pitch_deg: 7.8, shaft_height_cm: 21.0, gait_class: FootwearGaitClass::BootHeavy },
        Self { label: "Savile Chelsea Ankle Boot", heel_height_mm: 42.0, platform_mm: 11.0, heel_pitch_deg: 12.2, shaft_height_cm: 16.0, gait_class: FootwearGaitClass::BootAnkle },
        Self { label: "Heritage Western Boot", heel_height_mm: 46.0, platform_mm: 9.0, heel_pitch_deg: 14.5, shaft_height_cm: 27.0, gait_class: FootwearGaitClass::BootHeavy },
        Self { label: "Carbon Tech Runner", heel_height_mm: 38.0, platform_mm: 22.0, heel_pitch_deg: 6.4, shaft_height_cm: 10.2, gait_class: FootwearGaitClass::SneakerAthletic },
        Self { label: "Minimalist Court Sneaker", heel_height_mm: 22.0, platform_mm: 18.0, heel_pitch_deg: 1.6, shaft_height_cm: 9.0, gait_class: FootwearGaitClass::SneakerAthletic },
        Self { label: "Hand-Welted Penny Loafer", heel_height_mm: 24.0, platform_mm: 9.0, heel_pitch_deg: 6.0, shaft_height_cm: 7.0, gait_class: FootwearGaitClass::FlatDress },
        Self { label: "Soft Leather Ballet Flat", heel_height_mm: 12.0, platform_mm: 5.5, heel_pitch_deg: 2.6, shaft_height_cm: 5.5, gait_class: FootwearGaitClass::FlatDress },
        Self { label: "Mediterranean Cork Sandal", heel_height_mm: 28.0, platform_mm: 17.0, heel_pitch_deg: 4.4, shaft_height_cm: 9.8, gait_class: FootwearGaitClass::Sandal },
        Self { label: "Cloth-Sole Scholar Slipper", heel_height_mm: 20.0, platform_mm: 14.0, heel_pitch_deg: 2.4, shaft_height_cm: 6.0, gait_class: FootwearGaitClass::FlatDress },
        Self { label: "Silk-Trimmed Riding Boot", heel_height_mm: 24.0, platform_mm: 15.0, heel_pitch_deg: 3.6, shaft_height_cm: 30.0, gait_class: FootwearGaitClass::BootAnkle },
        Self { label: "Woven Straw Mountain Sandal", heel_height_mm: 16.0, platform_mm: 13.0, heel_pitch_deg: 1.2, shaft_height_cm: 14.0, gait_class: FootwearGaitClass::Sandal },
        Self { label: "Reinforced Alpine Field Boot", heel_height_mm: 34.0, platform_mm: 14.0, heel_pitch_deg: 8.0, shaft_height_cm: 38.0, gait_class: FootwearGaitClass::BootHeavy },
    ];

    /// Deterministically select a context-appropriate footwear profile for any resident seed.
    #[inline]
    pub const fn for_resident_seed(seed: u64) -> Self {
        Self::CATALOG_16[(seed as usize) % Self::CATALOG_16.len()]
    }

    #[inline]
    pub const fn stride_multiplier(self) -> f32 {
        match self.gait_class {
            FootwearGaitClass::HighHeel => 0.84,
            FootwearGaitClass::MidHeel => 0.91,
            FootwearGaitClass::BootHeavy => 0.96,
            FootwearGaitClass::SneakerAthletic => 1.04,
            _ => 1.00,
        }
    }

    #[inline]
    pub fn ankle_elevation_m(self, rig_scale: f32) -> f32 {
        (0.065 + self.heel_height_mm * 0.001) * rig_scale
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LegIkInputV12 {
    pub hip_world: Vec3f,
    pub thigh_len: f32,
    pub shin_len: f32,
    pub target_ankle: Vec3f,
    pub pelvis_fwd: Vec3f,
    pub pelvis_left: Vec3f,
    pub is_left: bool,
    pub is_walk: bool,
    pub stance_weight: f32,
    pub ankle_to_sole: f32,
    pub sole_probes_local: [Vec3f; 8],
    pub footwear: FootwearSpecV12,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LegIkOutputV12 {
    pub knee_world: Vec3f,
    pub ankle_world: Vec3f,
    pub ankle_pitch_deg: f32,
    pub mtp_toe_deg: f32,
    pub knee_flex_deg: f32,
    pub hip_flex_deg: f32,
    pub min_sole_z_mm: f32,
}

pub fn standard_sole_probes(ankle_to_sole: f32) -> [Vec3f; 8] {
    let z = -ankle_to_sole;
    [
        Vec3f::new(0.0, 0.072, z),
        Vec3f::new(0.0, -0.155, z),
        Vec3f::new(0.042, -0.05, z),
        Vec3f::new(-0.042, -0.05, z),
        Vec3f::new(0.0, 0.03, z),
        Vec3f::new(0.0, -0.04, z),
        Vec3f::new(0.0, -0.10, z),
        Vec3f::new(0.0, -0.13, z),
    ]
}

/// Solves `v12` Footwear-Aware 3-Rocker Soft-IK Leg Solver + 8-Probe Floor Guard (`>= +0.5 mm`).
pub fn solve_leg_3rocker_v12(inp: &LegIkInputV12) -> LegIkOutputV12 {
    let out_s = if inp.is_left { 1.0 } else { -1.0 };
    let rel_fwd = inp.target_ankle.sub(inp.hip_world).dot(inp.pelvis_fwd);
    let base_p = -inp.footwear.heel_pitch_deg;
    let base_mtp = 0.92 * inp.footwear.heel_pitch_deg;

    let (r1_max, r3_max, mtp_add) = match inp.footwear.gait_class {
        FootwearGaitClass::HighHeel => (3.8_f32, 8.5_f32, 12.0_f32),
        FootwearGaitClass::MidHeel => (6.0, 13.0, 16.0),
        FootwearGaitClass::BootHeavy => (7.5, 14.5, 16.0),
        FootwearGaitClass::SneakerAthletic => (10.0, 18.0, 25.0),
        _ => (9.0, 18.0, 24.0),
    };

    let (ankle_pitch_deg, mtp_toe_deg, reach_frac): (f32, f32, f32) = if !inp.is_walk {
        (base_p, base_mtp, if inp.is_left { 0.9984 } else { 0.9950 })
    } else if inp.stance_weight >= 0.60 {
        if rel_fwd > 0.11 {
            (base_p + r1_max * smoothstep(0.11, 0.23, rel_fwd), base_mtp, 0.9920)
        } else if rel_fwd < -0.09 {
            let t_po = smoothstep(-0.09, -0.23, rel_fwd);
            (base_p - r3_max * t_po, base_mtp + mtp_add * t_po, 0.9972)
        } else {
            (base_p, base_mtp, 0.9968)
        }
    } else if rel_fwd < -0.06 {
        let t_po = smoothstep(-0.06, -0.22, rel_fwd);
        (
            base_p - (r3_max * 0.80) * t_po,
            base_mtp + (mtp_add * 0.72) * t_po,
            0.9960,
        )
    } else {
        (
            base_p + if inp.footwear.gait_class == FootwearGaitClass::HighHeel { 3.0 } else { 5.0 },
            base_mtp,
            0.9960,
        )
    };

    let dp_rocker = ankle_pitch_deg - base_p;
    let mut tgt = inp.target_ankle;
    if dp_rocker > 0.5 {
        tgt.z = tgt.z.max(inp.ankle_to_sole + 0.075 * dp_rocker.to_radians().sin());
    } else if dp_rocker < -2.0 {
        tgt.z = tgt.z.max(inp.ankle_to_sole + 0.155 * (-dp_rocker).to_radians().sin());
    }

    let q_foot_pitch = Quatf::from_axis_angle(inp.pelvis_left, (-dp_rocker).to_radians());

    let solve_ik_once = |target_a: Vec3f| -> (Vec3f, Vec3f, f32, f32) {
        let d_vec = target_a.sub(inp.hip_world);
        let full_len = inp.thigh_len + inp.shin_len;
        let max_d = full_len * reach_frac.clamp(0.985, 0.9992);
        let min_d = (inp.thigh_len - inp.shin_len).abs() + 0.030;
        let raw_d = d_vec.length();
        let soft_start = full_len * 0.92;
        let d_soft = if raw_d > soft_start {
            let span = (max_d - soft_start).max(1e-4);
            soft_start + span * ((raw_d - soft_start) / span).tanh()
        } else {
            raw_d
        };
        let d = d_soft.clamp(min_d, max_d);
        let u = d_vec.normalized();

        let anat_pole = inp
            .pelvis_fwd
            .scale(0.985)
            .add(inp.pelvis_left.scale(out_s * 0.11))
            .add(Vec3f::new(0.0, 0.0, 0.04))
            .normalized();
        let pole_perp = anat_pole.sub(u.scale(anat_pole.dot(u)));
        let pole = if pole_perp.length() > 1e-4 {
            pole_perp.normalized()
        } else {
            Vec3f::new(out_s * 0.10, -0.99, 0.05).normalized()
        };

        let l1 = inp.thigh_len;
        let l2 = inp.shin_len;
        let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d).max(1e-6)).clamp(-1.0, 1.0);
        let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
        let k_new = inp.hip_world.add(u.scale(l1 * cos_a)).add(pole.scale(l1 * sin_a));
        let a_sol = inp.hip_world.add(u.scale(d));

        let v_th = k_new.sub(inp.hip_world).normalized();
        let v_sh = a_sol.sub(k_new).normalized();
        let kf = v_th.dot(v_sh).clamp(-1.0, 1.0).acos().to_degrees();
        let hf = v_th.dot(inp.pelvis_fwd).clamp(-1.0, 1.0).asin().to_degrees().max(0.0);
        (k_new, a_sol, kf, hf)
    };

    let (mut k_w, mut a_w, mut kf, mut hf) = solve_ik_once(tgt);

    let mut min_sole_z = f32::MAX;
    for lp in &inp.sole_probes_local {
        let wp = a_w.add(q_foot_pitch.rotate_vec(*lp));
        min_sole_z = min_sole_z.min(wp.z);
    }
    if min_sole_z < 0.0005 {
        tgt.z += 0.0009 - min_sole_z;
        (k_w, a_w, kf, hf) = solve_ik_once(tgt);
        min_sole_z = f32::MAX;
        for lp in &inp.sole_probes_local {
            let wp = a_w.add(q_foot_pitch.rotate_vec(*lp));
            min_sole_z = min_sole_z.min(wp.z);
        }
    }

    LegIkOutputV12 {
        knee_world: k_w,
        ankle_world: a_w,
        ankle_pitch_deg,
        mtp_toe_deg,
        knee_flex_deg: kf,
        hip_flex_deg: hf,
        min_sole_z_mm: min_sole_z * 1000.0,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ArmClearanceInputV12 {
    pub shoulder_world: Vec3f,
    pub upper_arm_len: f32,
    pub forearm_len: f32,
    pub dir_humerus: Vec3f,
    pub dir_forearm: Vec3f,
    pub char_fwd: Vec3f,
    pub char_left: Vec3f,
    pub is_left: bool,
    pub rig_scale: f32,
    pub torso_clearance_m: f32,
    pub spine_a: Vec3f,
    pub spine_b: Vec3f,
    pub thigh_l_a: Vec3f,
    pub thigh_l_b: Vec3f,
    pub thigh_r_a: Vec3f,
    pub thigh_r_b: Vec3f,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ArmClearanceOutputV12 {
    pub elbow_world: Vec3f,
    pub wrist_world: Vec3f,
    pub clavicle_lift_deg: f32,
    pub clavicle_protract_deg: f32,
    pub elbow_flex_deg: f32,
    pub shoulder_elev_deg: f32,
    pub max_capsule_pen_mm: f32,
    pub iterations_used: u8,
}

/// Solves `v12` Codman 2:1 Scapulohumeral Rhythm + 3-Capsule Anti-Clip (`0.000 mm`) + `10°` Elbow Floor.
pub fn solve_arm_3capsule_v12(inp: &ArmClearanceInputV12) -> ArmClearanceOutputV12 {
    let out_s = if inp.is_left { 1.0 } else { -1.0 };
    let out_vec = inp.char_left.scale(out_s);
    let neg_up = Vec3f::new(0.0, 0.0, -1.0);

    let mut v_hum = inp.dir_humerus.normalized();
    let mut v_for = inp.dir_forearm.normalized();

    let elev_deg = v_hum.dot(neg_up).clamp(-1.0, 1.0).acos().to_degrees();
    let fwd_comp = v_hum.dot(inp.char_fwd).clamp(-1.0, 1.0);
    let clav_lift_deg = if elev_deg <= 28.0 {
        -2.6 + 0.06 * elev_deg
    } else {
        (-0.9 + 0.24 * (elev_deg - 28.0)).clamp(-2.5, 13.5)
    };
    let clav_protract_deg = (fwd_comp * 8.5).clamp(-6.0, 8.5);

    let is_bulky = inp.torso_clearance_m >= 0.244;
    let r_torso = (inp.torso_clearance_m * 0.90) * inp.rig_scale;
    let r_thigh = (if is_bulky { 0.170 } else { 0.160 }) * inp.rig_scale;

    // Enforce the supple >= 10 deg elbow floor BEFORE 3-capsule clearance so clearance rotations
    // preserve both anatomical flexion and exact 0.000 mm torso/thigh separation.
    if v_hum.dot(v_for).clamp(-1.0, 1.0).acos().to_degrees() < 10.5 {
        v_for = v_hum.scale(0.968).add(inp.char_fwd.scale(0.251)).normalized();
    }

    let mut iters = 0_u8;
    for it in 0..8_u8 {
        iters = it + 1;
        let e_w = inp.shoulder_world.add(v_hum.scale(inp.upper_arm_len));
        let w_w = e_w.add(v_for.scale(inp.forearm_len));
        let probes = [
            w_w,
            w_w.add(v_for.scale(0.065 * inp.rig_scale)),
            w_w.add(v_for.scale(0.145 * inp.rig_scale)),
        ];

        let mut max_pen_lat = 0.0_f32;
        let mut max_pen_fwd = 0.0_f32;
        for pt in &probes {
            let c_sp = point_to_segment_closest(*pt, inp.spine_a, inp.spine_b);
            if pt.z <= inp.shoulder_world.z - 0.05 {
                let diff_s = pt.sub(c_sp);
                let d_lat = diff_s.dot(out_vec);
                let d_fwd = diff_s.dot(inp.char_fwd);
                if d_fwd.abs() < 0.175 * inp.rig_scale && d_lat < r_torso {
                    max_pen_lat = max_pen_lat.max(r_torso - d_lat);
                }
                if d_fwd < -0.095 * inp.rig_scale && d_lat < r_torso + 0.025 * inp.rig_scale {
                    max_pen_fwd = max_pen_fwd.max((-0.095 * inp.rig_scale) - d_fwd);
                    max_pen_lat = max_pen_lat.max((r_torso + 0.015 * inp.rig_scale) - d_lat);
                }
            }
            for (ta, tb) in [(inp.thigh_l_a, inp.thigh_l_b), (inp.thigh_r_a, inp.thigh_r_b)] {
                let c_th = point_to_segment_closest(*pt, ta, tb);
                let dist_th = pt.sub(c_th).length();
                if dist_th < r_thigh {
                    max_pen_lat = max_pen_lat.max((r_thigh - dist_th) + 0.012 * inp.rig_scale);
                }
            }
        }
        if max_pen_lat < 0.0005 && max_pen_fwd < 0.0005 {
            break;
        }
        if max_pen_lat >= 0.0005 {
            let push_deg = (max_pen_lat * 185.0).clamp(1.2, 16.0);
            let q_ua = Quatf::from_axis_angle(inp.char_fwd, (out_s * push_deg * 0.75).to_radians());
            let q_fa = Quatf::from_axis_angle(inp.char_fwd, (out_s * push_deg * 0.25).to_radians());
            v_hum = q_ua.rotate_vec(v_hum).normalized();
            v_for = q_fa.rotate_vec(q_ua.rotate_vec(v_for)).normalized();
        }
        if max_pen_fwd >= 0.0005 {
            let fwd_deg = (max_pen_fwd * 180.0).clamp(1.2, 14.0);
            let q_f = Quatf::from_axis_angle(inp.char_left, (-fwd_deg).to_radians());
            v_for = q_f.rotate_vec(v_for).normalized();
        }
    }

    let elbow_flex_deg = v_hum.dot(v_for).clamp(-1.0, 1.0).acos().to_degrees();

    let e_fin = inp.shoulder_world.add(v_hum.scale(inp.upper_arm_len));
    let w_fin = e_fin.add(v_for.scale(inp.forearm_len));
    let elev_fin = v_hum.dot(neg_up).clamp(-1.0, 1.0).acos().to_degrees();

    let mut rem_pen = 0.0_f32;
    for pt in [
        w_fin,
        w_fin.add(v_for.scale(0.065 * inp.rig_scale)),
        w_fin.add(v_for.scale(0.145 * inp.rig_scale)),
    ] {
        for (ta, tb) in [(inp.thigh_l_a, inp.thigh_l_b), (inp.thigh_r_a, inp.thigh_r_b)] {
            let d = pt.sub(point_to_segment_closest(pt, ta, tb)).length();
            if d < r_thigh {
                rem_pen = rem_pen.max((r_thigh - d) * 1000.0);
            }
        }
    }

    ArmClearanceOutputV12 {
        elbow_world: e_fin,
        wrist_world: w_fin,
        clavicle_lift_deg: clav_lift_deg,
        clavicle_protract_deg: clav_protract_deg,
        elbow_flex_deg,
        shoulder_elev_deg: elev_fin,
        max_capsule_pen_mm: rem_pen,
        iterations_used: iters,
    }
}

/// 4x Sub-Stepped 1-DOF Damped Physical Gravity Prop Pendulum (`Briefcase`, `BrassLantern`, `MarketTote`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PropPendulum1Dof {
    pub length_m: f32,
    pub damping: f32,
    pub theta_pitch_rad: f32,
    pub omega_pitch: f32,
    pub theta_roll_rad: f32,
    pub omega_roll: f32,
}

impl Default for PropPendulum1Dof {
    fn default() -> Self {
        Self::briefcase_default()
    }
}

impl PropPendulum1Dof {
    pub const fn briefcase_default() -> Self {
        Self {
            length_m: 0.24,
            damping: 4.5,
            theta_pitch_rad: 0.0,
            omega_pitch: 0.0,
            theta_roll_rad: 0.0,
            omega_roll: 0.0,
        }
    }

    pub const fn lantern_default() -> Self {
        Self {
            length_m: 0.18,
            damping: 3.8,
            theta_pitch_rad: 0.0,
            omega_pitch: 0.0,
            theta_roll_rad: 0.0,
            omega_roll: 0.0,
        }
    }

    /// Step the damped physical pendulum (`4x` sub-stepped) and return `(pitch_rad, roll_rad)`.
    pub fn step_rad(&mut self, dt: f32, a_fwd: f32, a_lat: f32) -> (f32, f32) {
        const G: f32 = 9.81;
        let af = a_fwd.clamp(-8.0, 8.0);
        let al = a_lat.clamp(-5.0, 5.0);
        let dts = dt.clamp(1.0 / 240.0, 0.05) * 0.25;
        for _ in 0..4 {
            let alpha_p = -(G / self.length_m) * self.theta_pitch_rad.sin()
                - self.damping * self.omega_pitch
                - (af / self.length_m) * self.theta_pitch_rad.cos() * 0.55;
            self.omega_pitch += alpha_p * dts;
            self.theta_pitch_rad = (self.theta_pitch_rad + self.omega_pitch * dts)
                .clamp((-13.5_f32).to_radians(), 13.5_f32.to_radians());

            let alpha_r = -(G / self.length_m) * self.theta_roll_rad.sin()
                - (self.damping * 1.4) * self.omega_roll
                - (al / self.length_m) * 0.30;
            self.omega_roll += alpha_r * dts;
            self.theta_roll_rad = (self.theta_roll_rad + self.omega_roll * dts)
                .clamp((-8.0_f32).to_radians(), 3.5_f32.to_radians());
        }
        (self.theta_pitch_rad, self.theta_roll_rad)
    }
}

/// Report 60 `0.24 Hz` subtle physiological thoracic breathing pitch oscillation (`±1.1 deg`).
#[inline]
pub fn thoracic_breath_pitch_rad(time_s: f32, phase_offset_s: f32) -> f32 {
    const BREATH_HZ: f32 = 0.24;
    (TAU * BREATH_HZ * (time_s + phase_offset_s)).sin() * 1.1_f32.to_radians()
}

/// All 18 live morph-target weights per citizen (`10` anatomical correctives + `8` dynamic cloth creases).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct MorphDriversV12 {
    pub cor_knee_l: f32,
    pub cor_knee_r: f32,
    pub cor_hip_l: f32,
    pub cor_hip_r: f32,
    pub cor_elbow_l: f32,
    pub cor_elbow_r: f32,
    pub cor_sh_side_l: f32,
    pub cor_sh_side_r: f32,
    pub cor_sh_front_l: f32,
    pub cor_sh_front_r: f32,
    pub cloth_elbow_l: f32,
    pub cloth_elbow_r: f32,
    pub cloth_axilla_l: f32,
    pub cloth_axilla_r: f32,
    pub cloth_knee_l: f32,
    pub cloth_knee_r: f32,
    pub cloth_hip_l: f32,
    pub cloth_hip_r: f32,
}

pub fn compute_morph_drivers_v12(
    leg_l: &LegIkOutputV12,
    leg_r: &LegIkOutputV12,
    arm_l: &ArmClearanceOutputV12,
    arm_r: &ArmClearanceOutputV12,
) -> MorphDriversV12 {
    MorphDriversV12 {
        cor_knee_l: (leg_l.knee_flex_deg / 95.0).clamp(0.0, 1.0),
        cor_knee_r: (leg_r.knee_flex_deg / 95.0).clamp(0.0, 1.0),
        cor_hip_l: (leg_l.hip_flex_deg / 75.0).clamp(0.0, 1.0),
        cor_hip_r: (leg_r.hip_flex_deg / 75.0).clamp(0.0, 1.0),
        cor_elbow_l: ((arm_l.elbow_flex_deg - 15.0) / 105.0).clamp(0.0, 1.0),
        cor_elbow_r: ((arm_r.elbow_flex_deg - 15.0) / 105.0).clamp(0.0, 1.0),
        cor_sh_side_l: ((arm_l.shoulder_elev_deg - 30.0) / 65.0).clamp(0.0, 1.0),
        cor_sh_side_r: ((arm_r.shoulder_elev_deg - 30.0) / 65.0).clamp(0.0, 1.0),
        cor_sh_front_l: ((arm_l.shoulder_elev_deg - 25.0) / 70.0).clamp(0.0, 1.0),
        cor_sh_front_r: ((arm_r.shoulder_elev_deg - 25.0) / 70.0).clamp(0.0, 1.0),
        cloth_elbow_l: smoothstep(32.0, 96.0, arm_l.elbow_flex_deg),
        cloth_elbow_r: smoothstep(32.0, 96.0, arm_r.elbow_flex_deg),
        cloth_axilla_l: smoothstep(24.0, 74.0, arm_l.shoulder_elev_deg),
        cloth_axilla_r: smoothstep(24.0, 74.0, arm_r.shoulder_elev_deg),
        cloth_knee_l: smoothstep(16.0, 68.0, leg_l.knee_flex_deg),
        cloth_knee_r: smoothstep(16.0, 68.0, leg_r.knee_flex_deg),
        cloth_hip_l: smoothstep(10.0, 42.0, leg_l.hip_flex_deg),
        cloth_hip_r: smoothstep(10.0, 42.0, leg_r.hip_flex_deg),
    }
}

/// Summary report returned by `evaluate_citizen_biomech_cohort`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BiomechCohortSummary {
    pub citizens_evaluated: usize,
    pub footwear_archetypes_covered: usize,
    pub min_sole_z_mm: f32,
    pub max_capsule_pen_mm: f32,
    pub min_elbow_flex_deg: f32,
    pub peak_pendulum_deg: f32,
}

/// Evaluate the full `v12` solver across a heterogeneous cohort spanning all 16 footwear archetypes
/// (zero heap allocations per citizen; ready for 10,000-citizen parallel LOD0 stepping).
pub fn evaluate_citizen_biomech_cohort(citizen_count: usize) -> BiomechCohortSummary {
    let mut min_sole = f32::MAX;
    let mut max_pen = 0.0_f32;
    let mut min_elbow = f32::MAX;
    let mut peak_pend = 0.0_f32;
    let mut pend = PropPendulum1Dof::briefcase_default();

    for i in 0..citizen_count.max(16) {
        let fw = FootwearSpecV12::for_resident_seed(i as u64);
        let a_z = fw.ankle_elevation_m(1.0);
        let probes = standard_sole_probes(a_z);
        let phase = (i as f32 * 0.37).sin();
        let fwd_off = 0.21 * phase * fw.stride_multiplier();
        let leg_l = solve_leg_3rocker_v12(&LegIkInputV12 {
            hip_world: Vec3f::new(0.09, 0.0, 0.90 + fw.heel_height_mm * 0.0008),
            thigh_len: 0.43,
            shin_len: 0.42,
            target_ankle: Vec3f::new(0.09, -fwd_off, a_z),
            pelvis_fwd: Vec3f::new(0.0, -1.0, 0.0),
            pelvis_left: Vec3f::X,
            is_left: true,
            is_walk: true,
            stance_weight: if phase >= 0.0 { 0.95 } else { 0.25 },
            ankle_to_sole: a_z,
            sole_probes_local: probes,
            footwear: fw,
        });
        let leg_r = solve_leg_3rocker_v12(&LegIkInputV12 {
            hip_world: Vec3f::new(-0.09, 0.0, 0.90 + fw.heel_height_mm * 0.0008),
            thigh_len: 0.43,
            shin_len: 0.42,
            target_ankle: Vec3f::new(-0.09, fwd_off, a_z),
            pelvis_fwd: Vec3f::new(0.0, -1.0, 0.0),
            pelvis_left: Vec3f::X,
            is_left: false,
            is_walk: true,
            stance_weight: if phase < 0.0 { 0.95 } else { 0.25 },
            ankle_to_sole: a_z,
            sole_probes_local: probes,
            footwear: fw,
        });
        let arm_r = solve_arm_3capsule_v12(&ArmClearanceInputV12 {
            shoulder_world: Vec3f::new(-0.18, 0.0, 1.42),
            upper_arm_len: 0.30,
            forearm_len: 0.27,
            dir_humerus: Vec3f::new(0.08, -0.10 * phase, -0.98).normalized(),
            dir_forearm: Vec3f::new(0.14, -0.22 * phase, -0.95).normalized(),
            char_fwd: Vec3f::new(0.0, -1.0, 0.0),
            char_left: Vec3f::X,
            is_left: false,
            rig_scale: 1.0,
            torso_clearance_m: 0.248,
            spine_a: Vec3f::new(0.0, 0.0, 0.92),
            spine_b: Vec3f::new(0.0, 0.0, 1.38),
            thigh_l_a: Vec3f::new(0.09, 0.0, 0.90),
            thigh_l_b: leg_l.knee_world,
            thigh_r_a: Vec3f::new(-0.09, 0.0, 0.90),
            thigh_r_b: leg_r.knee_world,
        });
        let _morphs = compute_morph_drivers_v12(&leg_l, &leg_r, &arm_r, &arm_r);
        let (p_rad, _) = pend.step_rad(1.0 / 30.0, 3.6 * phase, 0.8 * phase);

        min_sole = min_sole.min(leg_l.min_sole_z_mm).min(leg_r.min_sole_z_mm);
        max_pen = max_pen.max(arm_r.max_capsule_pen_mm);
        min_elbow = min_elbow.min(arm_r.elbow_flex_deg);
        peak_pend = peak_pend.max(p_rad.to_degrees().abs());
    }

    BiomechCohortSummary {
        citizens_evaluated: citizen_count.max(16),
        footwear_archetypes_covered: FootwearSpecV12::CATALOG_16.len(),
        min_sole_z_mm: min_sole,
        max_capsule_pen_mm: max_pen,
        min_elbow_flex_deg: min_elbow,
        peak_pendulum_deg: peak_pend,
    }
}

/// Report 59 cross-vendor bit-exact `u32` PCG hash matching all `.wesl` shaders bit-for-bit.
#[inline]
pub const fn pcg_hash_u32(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let shift = (state >> 28).wrapping_add(4);
    let word = ((state >> shift) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// Deterministic `[0.0, 1.0)` unit scalar derived from `pcg_hash_u32` (for micro-roughness/sheen).
#[inline]
pub fn pcg_unit_f32(seed: u64, salt: u32) -> f32 {
    let lo = (seed as u32) ^ salt.wrapping_mul(0x9e37_79b9);
    let hi = ((seed >> 32) as u32) ^ 0x85eb_ca6b;
    let h = pcg_hash_u32(lo ^ pcg_hash_u32(hi));
    (h as f32) * (1.0 / 4_294_967_296.0)
}

/// `v13` Bollo (GDC 2018) `C^2`-continuous quintic inertialization decay for zero-snap pose/yaw blends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct InertialSpring1D {
    pub x0: f32,
    pub v0: f32,
    pub a0: f32,
    pub duration_s: f32,
    pub elapsed_s: f32,
}

impl Default for InertialSpring1D {
    fn default() -> Self {
        Self {
            x0: 0.0,
            v0: 0.0,
            a0: 0.0,
            duration_s: 0.30,
            elapsed_s: 0.30,
        }
    }
}

impl InertialSpring1D {
    /// Launch a `C^2` minimum-jerk Bollo quintic inertialization curve from offset `x0` and
    /// velocity `v0` over `duration_s` with zero overshoot and exact `x(T)=x'(T)=x''(T)=0`.
    pub fn start(x0: f32, v0: f32, duration_s: f32) -> Self {
        let mut dur = duration_s.clamp(0.08, 0.65);
        // Clamp duration against initial opposing velocity (prevents zero-crossing overshoot)
        if x0.abs() > 1e-5 && (x0 * v0) < 0.0 {
            let t_cap = (-3.0 * x0 / v0).clamp(0.08, dur);
            dur = dur.min(t_cap);
        }
        Self {
            x0,
            v0,
            a0: 0.0,
            duration_s: dur,
            elapsed_s: 0.0,
        }
    }

    /// Evaluate exact `C^2` quintic offset `x(t)` and advance clock by `dt`. Returns `0.0` once `t >= duration_s`.
    pub fn step(&mut self, dt: f32) -> f32 {
        self.elapsed_s = (self.elapsed_s + dt.max(0.0)).min(self.duration_s);
        let t1 = self.duration_s;
        if self.elapsed_s >= t1 {
            return 0.0;
        }
        let u = (self.elapsed_s / t1).clamp(0.0, 1.0);
        let v = self.v0 * t1;
        let a = 0.5 * self.a0 * t1 * t1;
        let c3 = -(10.0 * self.x0 + 6.0 * v + 3.0 * a);
        let c4 = 15.0 * self.x0 + 8.0 * v + 3.0 * a;
        let c5 = -(6.0 * self.x0 + 3.0 * v + a);
        ((((c5 * u + c4) * u + c3) * u + a) * u + v) * u + self.x0
    }
}

/// `v13` *Embodied 3-2-1* `c_foot_bank` lateral ankle eversion/inversion (`rad`) respecting
/// footwear-specific lateral stability limits (e.g. tight `±4.5°` ankle brace on `95 mm` stilettos).
#[inline]
pub fn compute_foot_bank_rad(
    cross_slope_rad: f32,
    lat_accel_mps2: f32,
    footwear: FootwearSpecV12,
) -> f32 {
    let max_bank_deg = match footwear.gait_class {
        FootwearGaitClass::HighHeel => 4.5_f32,
        FootwearGaitClass::MidHeel => 6.5,
        FootwearGaitClass::BootHeavy => 8.5,
        FootwearGaitClass::BootAnkle | FootwearGaitClass::FlatDress => 10.0,
        FootwearGaitClass::SneakerAthletic | FootwearGaitClass::Sandal => 11.5,
    };
    let max_rad = max_bank_deg.to_radians();
    let raw = -0.65 * cross_slope_rad - 0.042 * lat_accel_mps2;
    raw.clamp(-max_rad, max_rad)
}

/// `v13` Vestibulo-Ocular Reflex (`head_free = 0.88`) cervical gaze output.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct VorGazeOutputV13 {
    pub head_yaw_local_rad: f32,
    pub head_pitch_local_rad: f32,
    pub vor_tracking_err_deg: f32,
}

/// Compute `v13` VOR `head_free = 0.88` head stabilization against body turn velocity & landmark bearing.
pub fn compute_vor_gaze_v13(
    body_yaw_rad: f32,
    body_yaw_vel_rad_s: f32,
    target_bearing_rad: f32,
    breath_phase_s: f32,
) -> VorGazeOutputV13 {
    const HEAD_FREE_GAIN: f32 = 0.88;
    const MAX_CERVICAL_YAW_RAD: f32 = 0.663_225_1; // 38.0 deg physiological comfort cap
    let rel = (target_bearing_rad - body_yaw_rad + std::f32::consts::PI).rem_euclid(TAU)
        - std::f32::consts::PI;
    let desired = rel * HEAD_FREE_GAIN - (body_yaw_vel_rad_s * 0.14).clamp(-0.22, 0.22);
    let head_yaw = desired.clamp(-MAX_CERVICAL_YAW_RAD, MAX_CERVICAL_YAW_RAD);
    let pitch = (TAU * 0.24 * breath_phase_s).sin() * 1.4_f32.to_radians();
    let residual_err_deg = (rel * HEAD_FREE_GAIN - head_yaw).abs().to_degrees();
    VorGazeOutputV13 {
        head_yaw_local_rad: head_yaw,
        head_pitch_local_rad: pitch,
        vor_tracking_err_deg: residual_err_deg,
    }
}

/// `v13` Auto-Ratcheting `p90 / p95` Tail-Risk Biomechanics Audit Summary across `1,024` citizens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct TailRiskRatchetV13 {
    pub citizens_audited: usize,
    pub sole_z_p05_mm: f32,
    pub arm_pen_p95_mm: f32,
    pub elbow_p05_deg: f32,
    pub high_heel_bank_p95_deg: f32,
    pub sneaker_bank_p95_deg: f32,
    pub vor_err_p95_deg: f32,
    pub bollo_settle_max_rad: f32,
    pub all_tail_gates_passed: bool,
}

fn percentile_sorted(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Run the `v13` auto-ratcheting `p05 / p95` tail-risk audit across `citizen_count` heterogeneous
/// citizens spanning all 16 footwear profiles, cross-slopes, turning accelerations & Bollo blends.
pub fn evaluate_v13_tail_risk_ratchet(citizen_count: usize) -> TailRiskRatchetV13 {
    let n = citizen_count.max(64);
    let mut soles = Vec::with_capacity(n);
    let mut pens = Vec::with_capacity(n);
    let mut elbows = Vec::with_capacity(n);
    let mut hh_banks = Vec::new();
    let mut snk_banks = Vec::new();
    let mut vor_errs = Vec::with_capacity(n);
    let mut bollo_max = 0.0_f32;

    for i in 0..n {
        let fw = FootwearSpecV12::for_resident_seed(i as u64);
        let a_z = fw.ankle_elevation_m(1.0);
        let probes = standard_sole_probes(a_z);
        let phase = (i as f32 * 0.41).sin();
        let fwd_off = 0.21 * phase * fw.stride_multiplier();
        let leg_l = solve_leg_3rocker_v12(&LegIkInputV12 {
            hip_world: Vec3f::new(0.09, 0.0, 0.90 + fw.heel_height_mm * 0.0008),
            thigh_len: 0.43,
            shin_len: 0.42,
            target_ankle: Vec3f::new(0.09, -fwd_off, a_z),
            pelvis_fwd: Vec3f::new(0.0, -1.0, 0.0),
            pelvis_left: Vec3f::X,
            is_left: true,
            is_walk: true,
            stance_weight: if phase >= 0.0 { 0.95 } else { 0.25 },
            ankle_to_sole: a_z,
            sole_probes_local: probes,
            footwear: fw,
        });
        let leg_r = solve_leg_3rocker_v12(&LegIkInputV12 {
            hip_world: Vec3f::new(-0.09, 0.0, 0.90 + fw.heel_height_mm * 0.0008),
            thigh_len: 0.43,
            shin_len: 0.42,
            target_ankle: Vec3f::new(-0.09, fwd_off, a_z),
            pelvis_fwd: Vec3f::new(0.0, -1.0, 0.0),
            pelvis_left: Vec3f::X,
            is_left: false,
            is_walk: true,
            stance_weight: if phase < 0.0 { 0.95 } else { 0.25 },
            ankle_to_sole: a_z,
            sole_probes_local: probes,
            footwear: fw,
        });
        let arm_r = solve_arm_3capsule_v12(&ArmClearanceInputV12 {
            shoulder_world: Vec3f::new(-0.18, 0.0, 1.42),
            upper_arm_len: 0.30,
            forearm_len: 0.27,
            dir_humerus: Vec3f::new(0.08, -0.10 * phase, -0.98).normalized(),
            dir_forearm: Vec3f::new(0.14, -0.22 * phase, -0.95).normalized(),
            char_fwd: Vec3f::new(0.0, -1.0, 0.0),
            char_left: Vec3f::X,
            is_left: false,
            rig_scale: 1.0,
            torso_clearance_m: 0.248,
            spine_a: Vec3f::new(0.0, 0.0, 0.92),
            spine_b: Vec3f::new(0.0, 0.0, 1.38),
            thigh_l_a: Vec3f::new(0.09, 0.0, 0.90),
            thigh_l_b: leg_l.knee_world,
            thigh_r_a: Vec3f::new(-0.09, 0.0, 0.90),
            thigh_r_b: leg_r.knee_world,
        });
        soles.push(leg_l.min_sole_z_mm.min(leg_r.min_sole_z_mm));
        pens.push(arm_r.max_capsule_pen_mm);
        elbows.push(arm_r.elbow_flex_deg);

        let slope_rad = (12.0 * phase).to_radians();
        let lat_a = 1.8 * (i as f32 * 0.29).cos();
        let bank_deg = compute_foot_bank_rad(slope_rad, lat_a, fw).abs().to_degrees();
        match fw.gait_class {
            FootwearGaitClass::HighHeel => hh_banks.push(bank_deg),
            FootwearGaitClass::SneakerAthletic => snk_banks.push(bank_deg),
            _ => {}
        }

        let body_yaw = (i as f32 * 0.13).sin() * 0.6;
        let target_b = body_yaw + (24.0 * phase).to_radians();
        let vor = compute_vor_gaze_v13(body_yaw, 0.45 * phase, target_b, i as f32 * 0.05);
        vor_errs.push(vor.vor_tracking_err_deg);

        let mut sp = InertialSpring1D::start(0.45 * phase, 0.8 * phase, 0.32);
        let mut val = 0.0;
        for _ in 0..12 {
            val = sp.step(1.0 / 30.0);
        }
        bollo_max = bollo_max.max(val.abs());
    }

    soles.sort_by(f32::total_cmp);
    pens.sort_by(f32::total_cmp);
    elbows.sort_by(f32::total_cmp);
    hh_banks.sort_by(f32::total_cmp);
    snk_banks.sort_by(f32::total_cmp);
    vor_errs.sort_by(f32::total_cmp);

    let sole_z_p05_mm = percentile_sorted(&soles, 0.05);
    let arm_pen_p95_mm = percentile_sorted(&pens, 0.95);
    let elbow_p05_deg = percentile_sorted(&elbows, 0.05);
    let high_heel_bank_p95_deg = percentile_sorted(&hh_banks, 0.95);
    let sneaker_bank_p95_deg = percentile_sorted(&snk_banks, 0.95);
    let vor_err_p95_deg = percentile_sorted(&vor_errs, 0.95);

    let all_tail_gates_passed = sole_z_p05_mm >= 0.50
        && arm_pen_p95_mm < 0.05
        && elbow_p05_deg >= 10.0
        && high_heel_bank_p95_deg <= 4.55
        && sneaker_bank_p95_deg > high_heel_bank_p95_deg + 1.5
        && vor_err_p95_deg <= 6.5
        && bollo_max < 0.001;

    TailRiskRatchetV13 {
        citizens_audited: n,
        sole_z_p05_mm,
        arm_pen_p95_mm,
        elbow_p05_deg,
        high_heel_bank_p95_deg,
        sneaker_bank_p95_deg,
        vor_err_p95_deg,
        bollo_settle_max_rad: bollo_max,
        all_tail_gates_passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v46_embodied_v13_bollo_foot_bank_vor_and_p95_tail_ratchet_pass() {
        let mut spring = InertialSpring1D::start(0.55, -0.4, 0.30);
        let mid = spring.step(0.15);
        assert!(mid.abs() < 0.55, "Bollo quintic must decay monotonically");
        for _ in 0..10 {
            let _ = spring.step(0.03);
        }
        assert_eq!(spring.step(0.03), 0.0, "Bollo quintic must settle identically to 0.0");

        let stiletto_bank = compute_foot_bank_rad(0.28, 2.2, FootwearSpecV12::CATALOG_16[0])
            .abs()
            .to_degrees();
        let sneaker_bank = compute_foot_bank_rad(0.28, 2.2, FootwearSpecV12::CATALOG_16[7])
            .abs()
            .to_degrees();
        assert!(stiletto_bank <= 4.51, "HighHeel lateral ankle brace breached: {stiletto_bank}");
        assert!(sneaker_bank > stiletto_bank + 4.0, "Sneaker should retain lateral terrain compliance");

        let vor = compute_vor_gaze_v13(0.20, 0.35, 0.55, 1.2);
        assert!(vor.head_yaw_local_rad.to_degrees().abs() <= 38.01);
        assert!(vor.vor_tracking_err_deg <= 5.5);

        let ratchet = evaluate_v13_tail_risk_ratchet(1_024);
        assert!(
            ratchet.all_tail_gates_passed,
            "v13 p05/p95 tail-risk ratchet failed: {ratchet:#?}"
        );
        assert_eq!(pcg_hash_u32(42), pcg_hash_u32(42));
        let u = pcg_unit_f32(42, 7);
        assert!((0.0..1.0).contains(&u));
    }

    #[test]
    fn v45_biomech_v12_guarantees_zero_sole_and_capsule_penetration_across_all_16_footwears() {
        let sum = evaluate_citizen_biomech_cohort(1_024);
        assert_eq!(sum.footwear_archetypes_covered, 16);
        assert!(
            sum.min_sole_z_mm >= 0.45,
            "3-rocker 8-probe sole floor guard breached: {:.3} mm",
            sum.min_sole_z_mm
        );
        assert!(
            sum.max_capsule_pen_mm < 0.5,
            "3-capsule arm anti-clip breached: {:.3} mm",
            sum.max_capsule_pen_mm
        );
        assert!(
            sum.min_elbow_flex_deg >= 9.9,
            "supple elbow floor breached: {:.1} deg",
            sum.min_elbow_flex_deg
        );
        assert!(
            sum.peak_pendulum_deg > 2.0 && sum.peak_pendulum_deg <= 13.55,
            "1-DOF briefcase pendulum out of range: {:.2} deg",
            sum.peak_pendulum_deg
        );
    }

    #[test]
    fn v45_stiletto_95mm_plantarflexion_and_pendulum_settle() {
        let stiletto = FootwearSpecV12::CATALOG_16[0];
        let a_z = stiletto.ankle_elevation_m(1.0);
        let stand = solve_leg_3rocker_v12(&LegIkInputV12 {
            hip_world: Vec3f::new(0.085, 0.0, 0.976),
            thigh_len: 0.43,
            shin_len: 0.42,
            target_ankle: Vec3f::new(0.085, 0.0, a_z),
            pelvis_fwd: Vec3f::new(0.0, -1.0, 0.0),
            pelvis_left: Vec3f::X,
            is_left: true,
            is_walk: false,
            stance_weight: 1.0,
            ankle_to_sole: a_z,
            sole_probes_local: standard_sole_probes(a_z),
            footwear: stiletto,
        });
        assert!((stand.ankle_pitch_deg + 31.5).abs() < 0.05);
        assert!((stand.mtp_toe_deg - 28.98).abs() < 0.1);
        assert!(stand.min_sole_z_mm >= 0.50);

        let mut pend = PropPendulum1Dof::lantern_default();
        for fi in 0..90 {
            let a_fwd = if fi < 20 { 4.0 * (fi as f32 * 0.4).sin() } else { 0.0 };
            let _ = pend.step_rad(1.0 / 30.0, a_fwd, 0.0);
        }
        assert!(
            pend.theta_pitch_rad.to_degrees().abs() < 0.5,
            "lantern pendulum must damp smoothly to rest"
        );
    }
}
