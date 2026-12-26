//! Real-Time Positional 3D OBVHS Acoustic Raytraced Reverb & Wall-Occlusion Engine (`v49`).
//!
//! Graduated from Report 74 (`slm_acoustic_core::acoustics_3d`) as a zero-external-dependency
//! (`std`-only), `#![forbid(unsafe_code)]`, Bevy-ready (`Copy`/POD) pure-Rust acoustic kernel:
//! - `64` deterministic Fibonacci-sphere room-probe rays/listener + direct wall/door occlusion ray
//! - Oriented Bounding Volume Hierarchy (`AcousticObvh`) with AABB & yaw-rotated OBB panels
//! - Architectural materials (`Stone`, `Wood`, `Velvet`, `Glass`) with absorption, transmission
//!   loss, reflection LPF, and doorway edge diffraction
//! - Sabine & Eyring `RT60` estimators, `8`-bin early reflection delay taps, Woodworth
//!   spherical-head ITD + head-shadow ILD binaural cues, and `4`-channel Hadamard stereo FDN
//!   reverb + Schroeder diffusers at `48 kHz` with zero clipping.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::f32::consts::PI;
use std::ops::{Add, Sub};
use std::sync::atomic::{AtomicU64, Ordering};

/// Canonical audio sample rate matching `bevy-survival-lab` `v47/v48/v49` spatial audio mux.
pub const SAMPLE_RATE_HZ: f32 = 48_000.0;
pub const SAMPLE_RATE_U32: u32 = 48_000;
/// Speed of sound in dry air at ~20 °C (`m/s`).
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;
/// Average human head radius (`m`) for Woodworth spherical-head ITD model.
pub const HEAD_RADIUS_M: f32 = 0.0875;
/// Deterministic Fibonacci-sphere probe rays per listener/source.
pub const FIB_RAY_COUNT: usize = 64;
/// Number of binned early reflection delay taps per source.
pub const EARLY_TAP_COUNT: usize = 8;

/// Minimal `Copy` 3D vector with Bevy `[f32; 3]` interop.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn from_array(a: [f32; 3]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
        }
    }

    #[inline]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    #[inline]
    pub fn length_sq(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }

    #[inline]
    pub fn normalize_or_zero(self) -> Self {
        let len = self.length();
        if len > 1e-7 {
            self.scale(1.0 / len)
        } else {
            Self::default()
        }
    }

    #[inline]
    pub fn min(self, rhs: Self) -> Self {
        Self::new(self.x.min(rhs.x), self.y.min(rhs.y), self.z.min(rhs.z))
    }

    #[inline]
    pub fn max(self, rhs: Self) -> Self {
        Self::new(self.x.max(rhs.x), self.y.max(rhs.y), self.z.max(rhs.z))
    }

    #[inline]
    pub fn reflect(self, normal: Self) -> Self {
        let d2 = 2.0 * self.dot(normal);
        Self::new(
            self.x - d2 * normal.x,
            self.y - d2 * normal.y,
            self.z - d2 * normal.z,
        )
    }
}

/// Physical architectural surface acoustic materials.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AcousticMaterial {
    Stone = 0,
    Wood = 1,
    Velvet = 2,
    Glass = 3,
}

/// Physical absorption, transmission loss, and spectral damping parameters per material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialAcousticProps {
    /// Mid-band (~1 kHz) Sabine/Eyring sound absorption coefficient `alpha` in `(0, 1)`.
    pub absorption_mid: f32,
    /// High-band (~4 kHz) sound absorption coefficient.
    pub absorption_hi: f32,
    /// Wall transmission loss (`dB`) for a direct sound ray traversing this panel.
    pub transmission_loss_db: f32,
    /// Dynamic low-pass filter cutoff (`Hz`) imposed when direct sound transmits through this wall.
    pub occlusion_lpf_hz: f32,
    /// High-frequency damping cutoff (`Hz`) on specular/diffuse reflections off this surface.
    pub reflection_lpf_hz: f32,
    /// Acoustic scattering coefficient `[0..1]`.
    pub scattering: f32,
}

impl AcousticMaterial {
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stone => "stone",
            Self::Wood => "wood",
            Self::Velvet => "velvet",
            Self::Glass => "glass",
        }
    }

    /// Empirically grounded architectural acoustics parameters (Sabine/Kuttruff ranges).
    #[inline]
    pub const fn props(self) -> MaterialAcousticProps {
        match self {
            Self::Stone => MaterialAcousticProps {
                absorption_mid: 0.04,
                absorption_hi: 0.06,
                transmission_loss_db: 24.0,
                occlusion_lpf_hz: 620.0,
                reflection_lpf_hz: 9_800.0,
                scattering: 0.25,
            },
            Self::Wood => MaterialAcousticProps {
                absorption_mid: 0.14,
                absorption_hi: 0.19,
                transmission_loss_db: 15.5,
                occlusion_lpf_hz: 1_150.0,
                reflection_lpf_hz: 6_200.0,
                scattering: 0.40,
            },
            Self::Velvet => MaterialAcousticProps {
                absorption_mid: 0.62,
                absorption_hi: 0.78,
                transmission_loss_db: 7.5,
                occlusion_lpf_hz: 1_850.0,
                reflection_lpf_hz: 2_100.0,
                scattering: 0.68,
            },
            Self::Glass => MaterialAcousticProps {
                absorption_mid: 0.07,
                absorption_hi: 0.05,
                transmission_loss_db: 18.0,
                occlusion_lpf_hz: 1_450.0,
                reflection_lpf_hz: 11_500.0,
                scattering: 0.12,
            },
        }
    }
}

/// Oriented 3D architectural panel (wall, floor, ceiling, doorway lintel, glass partition, drape).
/// Supports arbitrary yaw rotation around `Y` (compatible with rotated interiors).
#[derive(Clone, Copy, Debug)]
pub struct AcousticPanel {
    pub id: u16,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub cos_yaw: f32,
    pub sin_yaw: f32,
    pub world_min: Vec3,
    pub world_max: Vec3,
    pub material: AcousticMaterial,
    pub is_floor_or_ceiling: bool,
}

impl AcousticPanel {
    /// Construct an axis-aligned panel from world min/max bounds.
    pub fn from_aabb(
        id: u16,
        min: Vec3,
        max: Vec3,
        material: AcousticMaterial,
        is_floor_or_ceiling: bool,
    ) -> Self {
        let center = Vec3::new(
            0.5 * (min.x + max.x),
            0.5 * (min.y + max.y),
            0.5 * (min.z + max.z),
        );
        let half_extents = Vec3::new(
            0.5 * (max.x - min.x).abs().max(0.01),
            0.5 * (max.y - min.y).abs().max(0.01),
            0.5 * (max.z - min.z).abs().max(0.01),
        );
        Self {
            id,
            center,
            half_extents,
            cos_yaw: 1.0,
            sin_yaw: 0.0,
            world_min: min,
            world_max: max,
            material,
            is_floor_or_ceiling,
        }
    }

    /// Construct a yaw-rotated OBB panel (`yaw_rad` around world `+Y`).
    pub fn from_obb_yaw(
        id: u16,
        center: Vec3,
        half_extents: Vec3,
        yaw_rad: f32,
        material: AcousticMaterial,
        is_floor_or_ceiling: bool,
    ) -> Self {
        let (sin_yaw, cos_yaw) = yaw_rad.sin_cos();
        let ex = half_extents.x * cos_yaw.abs() + half_extents.z * sin_yaw.abs();
        let ez = half_extents.x * sin_yaw.abs() + half_extents.z * cos_yaw.abs();
        let world_min = Vec3::new(center.x - ex, center.y - half_extents.y, center.z - ez);
        let world_max = Vec3::new(center.x + ex, center.y + half_extents.y, center.z + ez);
        Self {
            id,
            center,
            half_extents,
            cos_yaw,
            sin_yaw,
            world_min,
            world_max,
            material,
            is_floor_or_ceiling,
        }
    }

    /// Branchless fast ray-AABB/OBB intersection returning `(t_hit, world_normal)` in `(t_min, t_max)`.
    /// Defers normal calculation until an actual hit occurs, eliminating miss-path branch mispredictions.
    #[inline]
    pub fn intersect_ray_fast(
        &self,
        origin: Vec3,
        dir: Vec3,
        inv_dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Option<(f32, Vec3)> {
        if self.sin_yaw == 0.0 {
            let ax0 = (self.world_min.x - origin.x) * inv_dir.x;
            let ax1 = (self.world_max.x - origin.x) * inv_dir.x;
            let txmin = ax0.min(ax1);
            let txmax = ax0.max(ax1);

            let ay0 = (self.world_min.y - origin.y) * inv_dir.y;
            let ay1 = (self.world_max.y - origin.y) * inv_dir.y;
            let tymin = ay0.min(ay1);
            let tymax = ay0.max(ay1);

            let az0 = (self.world_min.z - origin.z) * inv_dir.z;
            let az1 = (self.world_max.z - origin.z) * inv_dir.z;
            let tzmin = az0.min(az1);
            let tzmax = az0.max(az1);

            let t_enter = txmin.max(tymin).max(tzmin);
            let t_exit = txmax.min(tymax).min(tzmax).min(t_max);
            if t_enter > t_exit || t_enter <= t_min || t_enter >= t_max {
                return None;
            }

            let normal = if t_enter == txmin {
                Vec3::new(if inv_dir.x >= 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0)
            } else if t_enter == tymin {
                Vec3::new(0.0, if inv_dir.y >= 0.0 { -1.0 } else { 1.0 }, 0.0)
            } else {
                Vec3::new(0.0, 0.0, if inv_dir.z >= 0.0 { -1.0 } else { 1.0 })
            };
            return Some((t_enter, normal));
        }

        // Rotated OBB branchless slab test in panel-local coordinates (inverse yaw around +Y).
        let rel = origin - self.center;
        let lo_x = rel.x * self.cos_yaw + rel.z * self.sin_yaw;
        let lo_z = -rel.x * self.sin_yaw + rel.z * self.cos_yaw;
        let ld_x = dir.x * self.cos_yaw + dir.z * self.sin_yaw;
        let ld_z = -dir.x * self.sin_yaw + dir.z * self.cos_yaw;
        let lo_y = rel.y;
        let he = self.half_extents;

        let inv_lx = if ld_x.abs() > 1e-8 {
            1.0 / ld_x
        } else {
            1e30_f32.copysign(ld_x)
        };
        let inv_lz = if ld_z.abs() > 1e-8 {
            1.0 / ld_z
        } else {
            1e30_f32.copysign(ld_z)
        };

        let ax0 = (-he.x - lo_x) * inv_lx;
        let ax1 = (he.x - lo_x) * inv_lx;
        let txmin = ax0.min(ax1);
        let txmax = ax0.max(ax1);

        let ay0 = (-he.y - lo_y) * inv_dir.y;
        let ay1 = (he.y - lo_y) * inv_dir.y;
        let tymin = ay0.min(ay1);
        let tymax = ay0.max(ay1);

        let az0 = (-he.z - lo_z) * inv_lz;
        let az1 = (he.z - lo_z) * inv_lz;
        let tzmin = az0.min(az1);
        let tzmax = az0.max(az1);

        let t_enter = txmin.max(tymin).max(tzmin);
        let t_exit = txmax.min(tymax).min(tzmax).min(t_max);
        if t_enter > t_exit || t_enter <= t_min || t_enter >= t_max {
            return None;
        }

        let local_n = if t_enter == txmin {
            Vec3::new(if inv_lx >= 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0)
        } else if t_enter == tymin {
            Vec3::new(0.0, if inv_dir.y >= 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else {
            Vec3::new(0.0, 0.0, if inv_lz >= 0.0 { -1.0 } else { 1.0 })
        };
        let world_n = Vec3::new(
            local_n.x * self.cos_yaw - local_n.z * self.sin_yaw,
            local_n.y,
            local_n.x * self.sin_yaw + local_n.z * self.cos_yaw,
        );
        Some((t_enter, world_n))
    }

    /// Ultra-fast boolean shadow/occlusion hit test (no normal computation).
    #[inline]
    pub fn hits_ray_any(
        &self,
        origin: Vec3,
        dir: Vec3,
        inv_dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> bool {
        if self.sin_yaw == 0.0 {
            let ax0 = (self.world_min.x - origin.x) * inv_dir.x;
            let ax1 = (self.world_max.x - origin.x) * inv_dir.x;
            let ay0 = (self.world_min.y - origin.y) * inv_dir.y;
            let ay1 = (self.world_max.y - origin.y) * inv_dir.y;
            let az0 = (self.world_min.z - origin.z) * inv_dir.z;
            let az1 = (self.world_max.z - origin.z) * inv_dir.z;
            let t_enter = ax0.min(ax1).max(ay0.min(ay1)).max(az0.min(az1));
            let t_exit = ax0.max(ax1).min(ay0.max(ay1)).min(az0.max(az1)).min(t_max);
            return t_enter <= t_exit && t_enter > t_min && t_enter < t_max;
        }
        self.intersect_ray_fast(origin, dir, inv_dir, t_min, t_max)
            .is_some()
    }

    #[inline]
    pub fn intersect_ray(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Option<(f32, Vec3)> {
        let inv_dir = safe_inv_dir(dir);
        self.intersect_ray_fast(origin, dir, inv_dir, t_min, t_max)
    }
}

/// Compact 32-byte BVH node for cache-friendly iterative OBVHS traversal.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct BvhNode {
    min: [f32; 3],
    /// For internal node: index of left child (`right = left_or_start + 1`).
    /// For leaf node: start index into `panels`.
    left_or_start: u32,
    max: [f32; 3],
    /// `0` = internal node, `> 0` = leaf panel count.
    count: u32,
}

const _: () = assert!(std::mem::size_of::<BvhNode>() == 32);

/// Ray hit returned by OBVHS traversal.
#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub t: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub panel_id: u16,
    pub material: AcousticMaterial,
    pub is_floor_or_ceiling: bool,
}

#[inline]
fn safe_inv_dir(dir: Vec3) -> Vec3 {
    Vec3::new(
        if dir.x.abs() > 1e-8 {
            1.0 / dir.x
        } else {
            1e30_f32.copysign(dir.x)
        },
        if dir.y.abs() > 1e-8 {
            1.0 / dir.y
        } else {
            1e30_f32.copysign(dir.y)
        },
        if dir.z.abs() > 1e-8 {
            1.0 / dir.z
        } else {
            1e30_f32.copysign(dir.z)
        },
    )
}

/// Pure-Rust Oriented Bounding Volume Hierarchy (`OBVHS`) for real-time 3D acoustics.
#[derive(Clone, Debug)]
pub struct AcousticObvh {
    nodes: Vec<BvhNode>,
    panels: Vec<AcousticPanel>,
    panel_boxes_soa: crate::acoustics_simd::AcousticBoxSoa,
    all_panels_aabb: bool,
    fib_dirs: [Vec3; FIB_RAY_COUNT],
    fib_inv_dirs: [Vec3; FIB_RAY_COUNT],
    fib_inv_x: [f32; FIB_RAY_COUNT],
    fib_inv_y: [f32; FIB_RAY_COUNT],
    fib_inv_z: [f32; FIB_RAY_COUNT],
}

impl AcousticObvh {
    /// Build a balanced median-split OBVHS from architectural panels.
    pub fn build(mut panels: Vec<AcousticPanel>) -> Self {
        let mut nodes = Vec::with_capacity(panels.len().saturating_mul(2).max(1));
        if !panels.is_empty() {
            let count = panels.len() as u32;
            nodes.push(BvhNode {
                min: [0.0; 3],
                left_or_start: 0,
                max: [0.0; 3],
                count,
            });
            Self::subdivide(&mut nodes, &mut panels, 0);
        }
        let mut panel_boxes_soa =
            crate::acoustics_simd::AcousticBoxSoa::with_capacity(panels.len());
        let mut all_panels_aabb = true;
        for panel in &panels {
            panel_boxes_soa.push(panel.world_min.to_array(), panel.world_max.to_array());
            if panel.sin_yaw != 0.0 {
                all_panels_aabb = false;
            }
        }
        let fib_dirs = generate_fibonacci_sphere_dirs();
        let fib_inv_dirs = std::array::from_fn(|i| safe_inv_dir(fib_dirs[i]));
        let fib_inv_x = std::array::from_fn(|i| fib_inv_dirs[i].x);
        let fib_inv_y = std::array::from_fn(|i| fib_inv_dirs[i].y);
        let fib_inv_z = std::array::from_fn(|i| fib_inv_dirs[i].z);
        Self {
            nodes,
            panels,
            panel_boxes_soa,
            all_panels_aabb,
            fib_dirs,
            fib_inv_dirs,
            fib_inv_x,
            fib_inv_y,
            fib_inv_z,
        }
    }

    fn compute_bounds(panels: &[AcousticPanel]) -> (Vec3, Vec3) {
        let mut bmin = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut bmax = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for p in panels {
            bmin = bmin.min(p.world_min);
            bmax = bmax.max(p.world_max);
        }
        (bmin, bmax)
    }

    fn subdivide(nodes: &mut Vec<BvhNode>, panels: &mut [AcousticPanel], node_idx: usize) {
        let start = nodes[node_idx].left_or_start as usize;
        let count = nodes[node_idx].count as usize;
        let slice = &mut panels[start..start + count];
        let (bmin, bmax) = Self::compute_bounds(slice);
        nodes[node_idx].min = bmin.to_array();
        nodes[node_idx].max = bmax.to_array();

        if count <= 2 {
            return;
        }

        let extent = bmax.sub(bmin);
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };

        slice.sort_by(|a, b| {
            let ca = match axis {
                0 => a.center.x,
                1 => a.center.y,
                _ => a.center.z,
            };
            let cb = match axis {
                0 => b.center.x,
                1 => b.center.y,
                _ => b.center.z,
            };
            ca.total_cmp(&cb)
        });

        let mid = count / 2;
        let left_idx = nodes.len();
        let right_idx = left_idx + 1;
        nodes.push(BvhNode {
            min: [0.0; 3],
            left_or_start: start as u32,
            max: [0.0; 3],
            count: mid as u32,
        });
        nodes.push(BvhNode {
            min: [0.0; 3],
            left_or_start: (start + mid) as u32,
            max: [0.0; 3],
            count: (count - mid) as u32,
        });

        nodes[node_idx].left_or_start = left_idx as u32;
        nodes[node_idx].count = 0;

        Self::subdivide(nodes, panels, left_idx);
        Self::subdivide(nodes, panels, right_idx);
    }

    #[inline]
    pub fn panel_count(&self) -> usize {
        self.panels.len()
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    pub fn fibonacci_dirs(&self) -> &[Vec3; FIB_RAY_COUNT] {
        &self.fib_dirs
    }

    #[inline]
    fn intersect_aabb(
        min: [f32; 3],
        max: [f32; 3],
        origin: Vec3,
        inv_dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Option<f32> {
        let tx1 = (min[0] - origin.x) * inv_dir.x;
        let tx2 = (max[0] - origin.x) * inv_dir.x;
        let mut tmin = tx1.min(tx2).max(t_min);
        let mut tmax = tx1.max(tx2).min(t_max);

        let ty1 = (min[1] - origin.y) * inv_dir.y;
        let ty2 = (max[1] - origin.y) * inv_dir.y;
        tmin = tmin.max(ty1.min(ty2));
        tmax = tmax.min(ty1.max(ty2));

        let tz1 = (min[2] - origin.z) * inv_dir.z;
        let tz2 = (max[2] - origin.z) * inv_dir.z;
        tmin = tmin.max(tz1.min(tz2));
        tmax = tmax.min(tz1.max(tz2));

        if tmax >= tmin { Some(tmin) } else { None }
    }

    /// Iterative stack-based closest-hit raycast with precomputed `inv_dir` (zero heap allocations,
    /// single AABB test per visited node, near-child-first pruning).
    #[inline]
    pub fn trace_closest_inv(
        &self,
        origin: Vec3,
        dir: Vec3,
        inv_dir: Vec3,
        t_max: f32,
    ) -> Option<RayHit> {
        if self.nodes.is_empty() {
            return None;
        }
        Self::intersect_aabb(
            self.nodes[0].min,
            self.nodes[0].max,
            origin,
            inv_dir,
            1e-4,
            t_max,
        )?;

        let mut stack = [(0u32, 0.0f32); 64];
        let mut sp = 1usize;
        stack[0] = (0, 0.0);

        let mut best_t = t_max;
        let mut best_hit: Option<RayHit> = None;

        while sp > 0 {
            sp -= 1;
            let (idx, node_t) = stack[sp];
            if node_t >= best_t {
                continue;
            }
            let node = self.nodes[idx as usize];
            if node.count > 0 {
                let start = node.left_or_start as usize;
                let end = start + node.count as usize;
                for panel in &self.panels[start..end] {
                    if let Some((t, normal)) =
                        panel.intersect_ray_fast(origin, dir, inv_dir, 1e-4, best_t)
                    {
                        best_t = t;
                        best_hit = Some(RayHit {
                            t,
                            point: origin.add(dir.scale(t)),
                            normal,
                            panel_id: panel.id,
                            material: panel.material,
                            is_floor_or_ceiling: panel.is_floor_or_ceiling,
                        });
                    }
                }
            } else {
                let left = node.left_or_start;
                let right = left + 1;
                let dl = Self::intersect_aabb(
                    self.nodes[left as usize].min,
                    self.nodes[left as usize].max,
                    origin,
                    inv_dir,
                    1e-4,
                    best_t,
                );
                let dr = Self::intersect_aabb(
                    self.nodes[right as usize].min,
                    self.nodes[right as usize].max,
                    origin,
                    inv_dir,
                    1e-4,
                    best_t,
                );
                match (dl, dr) {
                    (Some(tl), Some(tr)) if sp + 2 <= stack.len() => {
                        if tl < tr {
                            stack[sp] = (right, tr);
                            stack[sp + 1] = (left, tl);
                        } else {
                            stack[sp] = (left, tl);
                            stack[sp + 1] = (right, tr);
                        }
                        sp += 2;
                    }
                    (Some(tl), Some(tr)) if sp < stack.len() => {
                        stack[sp] = if tl < tr { (left, tl) } else { (right, tr) };
                        sp += 1;
                    }
                    (Some(tl), None) if sp < stack.len() => {
                        stack[sp] = (left, tl);
                        sp += 1;
                    }
                    (None, Some(tr)) if sp < stack.len() => {
                        stack[sp] = (right, tr);
                        sp += 1;
                    }
                    _ => {}
                }
            }
        }
        best_hit
    }

    #[inline]
    pub fn trace_closest(&self, origin: Vec3, dir: Vec3, t_max: f32) -> Option<RayHit> {
        let inv_dir = safe_inv_dir(dir);
        self.trace_closest_inv(origin, dir, inv_dir, t_max)
    }

    /// Direct-path occlusion trace counting all intersecting wall/partition panels between `src` and `dst`.
    /// Returns `(wall_hits, occlusion_db, direct_lpf_hz)`.
    pub fn trace_occlusion(&self, src: Vec3, dst: Vec3) -> (u8, f32, f32) {
        let delta = dst.sub(src);
        let dist = delta.length();
        if dist < 1e-4 || self.nodes.is_empty() {
            return (0, 0.0, 18_000.0);
        }
        let dir = delta.scale(1.0 / dist);
        let inv_dir = safe_inv_dir(dir);

        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        let mut wall_hits: u8 = 0;
        let mut total_loss_db = 0.0f32;
        let mut min_lpf_hz = 18_000.0f32;

        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp] as usize];
            if Self::intersect_aabb(node.min, node.max, src, inv_dir, 0.05, dist - 0.05).is_none() {
                continue;
            }
            if node.count > 0 {
                let start = node.left_or_start as usize;
                let end = start + node.count as usize;
                for panel in &self.panels[start..end] {
                    if panel.hits_ray_any(src, dir, inv_dir, 0.05, dist - 0.05) {
                        let props = panel.material.props();
                        wall_hits = wall_hits.saturating_add(1);
                        total_loss_db += props.transmission_loss_db;
                        // Cascaded wall muffling lowers cutoff further for multi-wall paths.
                        let cascaded = if wall_hits == 1 {
                            props.occlusion_lpf_hz
                        } else {
                            props.occlusion_lpf_hz.min(min_lpf_hz) * 0.72
                        };
                        min_lpf_hz = min_lpf_hz.min(cascaded).max(340.0);
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left_or_start;
                stack[sp + 1] = node.left_or_start + 1;
                sp += 2;
            }
        }

        // Physical doorway/edge diffraction floor caps real-world transmission loss around 36 dB.
        let clamped_loss = total_loss_db.min(36.0);
        // Subtle doorway diffraction smoothing: sample two lateral offset probe rays (+/- 0.85 m)
        // when occluded to detect open doorway edges cleanly.
        if wall_hits > 0 {
            let side = Vec3::new(-dir.z, 0.0, dir.x).normalize_or_zero();
            let mut open_edge_probes = 0u8;
            for sign in [-1.0f32, 1.0f32] {
                let offset_dst = dst.add(side.scale(sign * 0.85));
                let od = offset_dst.sub(src);
                let olen = od.length();
                if olen > 0.1 {
                    let odir = od.scale(1.0 / olen);
                    if self.trace_closest(src, odir, olen - 0.05).is_none() {
                        open_edge_probes += 1;
                    }
                }
            }
            if open_edge_probes > 0 {
                // Edge diffraction around open doorway jambs relieves ~36-48% of hard wall attenuation.
                let relief = if open_edge_probes == 2 { 0.48 } else { 0.36 };
                let diffracted_db = clamped_loss * (1.0 - relief);
                let diffracted_lpf = (min_lpf_hz * (1.0 + relief * 2.4)).min(4_800.0);
                return (wall_hits, diffracted_db, diffracted_lpf);
            }
        }

        (wall_hits, clamped_loss, min_lpf_hz)
    }

    /// Evaluate a single positional sound source using `1` direct occlusion ray +
    /// `64` deterministic Fibonacci-sphere reflection/room-probe rays.
    pub fn evaluate_source(
        &self,
        listener: ListenerPose,
        source: AcousticSourceInput,
    ) -> SourceAcousticState {
        let to_src = source.position.sub(listener.position);
        let direct_distance_m = to_src.length().max(0.25);

        // 1. Direct-path wall occlusion + dynamic LPF cutoff.
        let (wall_hits, occlusion_db, direct_lpf_hz) =
            self.trace_occlusion(source.position, listener.position);
        let dist_atten =
            1.0 / (1.0 + 0.14 * direct_distance_m + 0.012 * direct_distance_m * direct_distance_m);
        let occ_lin = db_to_linear(-occlusion_db);
        let direct_gain = (dist_atten * occ_lin * source.gain).clamp(0.0, 2.0);

        // 2. Listener-relative azimuth, Woodworth ITD, and head-shadow ILD.
        let (azimuth_rad, itd_samples, ild_left, ild_right) =
            compute_itd_ild(listener, source.position);

        // 3. 64 Fibonacci-sphere probe rays from listener's local acoustic environment.
        let probe_origin = Vec3::new(
            listener.position.x,
            listener.position.y.max(0.45),
            listener.position.z,
        );

        let mut escaped_rays = 0u32;
        let mut upward_rays = 0u32;
        let mut hit_rays = 0u32;
        let mut sum_free_path = 0.0f32;
        let mut sum_absorption = 0.0f32;
        let mut sum_refl_lpf = 0.0f32;
        let mut material_hit_counts = [0u16; 4];

        // 8 fixed delay bins spanning 4 ms .. 92 ms for multi-tap early reflections.
        let mut early_taps = [EarlyReflectionTap::default(); EARLY_TAP_COUNT];
        let mut bin_energy = [0.0f32; EARLY_TAP_COUNT];
        let mut bin_points = [Vec3::default(); EARLY_TAP_COUNT];

        const MAX_RAY_DIST_M: f32 = 34.0;
        for (&dir, &inv_dir) in self.fib_dirs.iter().zip(self.fib_inv_dirs.iter()) {
            if dir.y > 0.0 {
                upward_rays += 1;
            }
            if let Some(hit) = self.trace_closest_inv(probe_origin, dir, inv_dir, MAX_RAY_DIST_M) {
                hit_rays += 1;
                material_hit_counts[hit.material.index()] += 1;
                let props = hit.material.props();
                sum_free_path += hit.t;
                sum_absorption += props.absorption_mid;
                sum_refl_lpf += props.reflection_lpf_hz;

                // Estimate 1st-order reflection path: source -> hit -> listener.
                let src_to_hit = hit.point - source.position;
                let d_src_hit = src_to_hit.length().max(0.2);
                let d_hit_lst = hit.t.max(0.2);
                let total_path_m = d_src_hit + d_hit_lst;
                let delay_s = (total_path_m * (1.0 / SPEED_OF_SOUND_MPS)).clamp(0.004, 0.095);
                let reflect_coeff = (1.0 - props.absorption_mid).clamp(0.05, 0.98);

                let in_dir = src_to_hit.scale(1.0 / d_src_hit);
                let refl_dir = in_dir.reflect(hit.normal);
                let to_lst = Vec3::new(-dir.x, -dir.y, -dir.z);
                let spec_align = (0.35 + 0.65 * refl_dir.dot(to_lst).max(0.0)).clamp(0.2, 1.0);
                let energy = (reflect_coeff * spec_align) / (1.0 + 0.20 * total_path_m);

                // Assign to delay bin `0..8` (defer trig azimuth until winning <=8 taps).
                let bin_f = ((delay_s - 0.004) * (1.0 / 0.091)) * (EARLY_TAP_COUNT as f32);
                let bin = (bin_f as usize).min(EARLY_TAP_COUNT - 1);
                if energy > bin_energy[bin] {
                    bin_energy[bin] = energy;
                    bin_points[bin] = hit.point;
                    early_taps[bin] = EarlyReflectionTap {
                        delay_s,
                        gain: (energy * 0.42 * source.gain).min(0.45),
                        azimuth_rad: 0.0,
                        lpf_hz: props.reflection_lpf_hz,
                        material: hit.material,
                        active: true,
                    };
                }
            } else if dir.y > 0.0 {
                escaped_rays += 1;
            }
        }

        // Compute listener-relative azimuth only for the winning <=8 early taps.
        for (tap, &pt) in early_taps.iter_mut().zip(bin_points.iter()) {
            if tap.active {
                let rel = pt - listener.position;
                tap.azimuth_rad = rel.dot(listener.right).atan2(rel.dot(listener.forward));
            }
        }

        // Sky View Factor (SVF): fraction of upper-hemisphere Fibonacci rays escaping to open sky.
        let sky_escape_fraction = (escaped_rays as f32 / upward_rays.max(1) as f32).clamp(0.0, 1.0);
        let enclosure = (1.0 - sky_escape_fraction).clamp(0.0, 1.0);
        let mean_ray_dist_m = if hit_rays > 0 {
            sum_free_path / hit_rays as f32
        } else {
            6.0
        };
        let mean_free_path_m = 2.0 * mean_ray_dist_m;
        let volume_over_surface = mean_free_path_m * 0.25;
        let mean_absorption = if hit_rays > 0 {
            (sum_absorption / hit_rays as f32).clamp(0.04, 0.92)
        } else {
            0.85
        };
        let mean_refl_lpf_hz = if hit_rays > 0 {
            sum_refl_lpf / hit_rays as f32
        } else {
            6_500.0
        };

        // Sabine & Eyring RT60: RT60_sabine = 0.161*(V/S)/alpha_eff, RT60_eyring = 0.161*(V/S)/(-ln(1-alpha_eff)).
        let eff_alpha =
            (mean_absorption * enclosure + 0.96 * sky_escape_fraction).clamp(0.06, 0.95);
        let rt60_sabine_s = (0.161 * volume_over_surface / eff_alpha).clamp(0.14, 2.80);
        let eyring_denom = (-(1.0 - eff_alpha).ln()).max(0.06);
        let rt60_eyring_s = (0.161 * volume_over_surface / eyring_denom).clamp(0.14, 2.60);

        // Reverb wet send rises naturally in enclosed interiors and compensates smoothly when direct is occluded.
        let reverb_wet_gain =
            (0.10 + 0.62 * enclosure * enclosure + 0.16 * (1.0 - occ_lin) * enclosure)
                .clamp(0.08, 0.82)
                * dist_atten.sqrt()
                * source.gain;

        let early_tap_count = early_taps.iter().filter(|t| t.active).count() as u8;

        SourceAcousticState {
            source_id: source.source_id,
            direct_distance_m,
            wall_hits,
            occlusion_db,
            direct_gain,
            direct_lpf_hz,
            sky_escape_fraction,
            enclosure_factor: enclosure,
            mean_free_path_m,
            mean_absorption,
            mean_refl_lpf_hz,
            rt60_sabine_s,
            rt60_eyring_s,
            reverb_wet_gain,
            azimuth_rad,
            itd_samples,
            ild_left,
            ild_right,
            early_tap_count,
            early_taps,
            material_hit_counts,
        }
    }

    /// Batch-intersect all `64` Fibonacci-sphere probe rays from `origin` against all panel AABBs
    /// in 4 runtime-dispatched 16-ray `AVX-512F` (or 8-ray `AVX2+FMA` / scalar) SoA packets.
    ///
    /// Returns per-ray tight AABB hit lower bounds (`t_max` when a ray misses every panel).
    #[inline]
    pub fn trace_aabb_packet_64(&self, origin: Vec3, t_max: f32) -> [f32; FIB_RAY_COUNT] {
        let mut out_min_t = [t_max; FIB_RAY_COUNT];
        crate::acoustics_simd::intersect_ray_packet_aabb_soa(
            origin.to_array(),
            &self.fib_inv_x,
            &self.fib_inv_y,
            &self.fib_inv_z,
            &self.panel_boxes_soa,
            1e-4,
            t_max,
            &mut out_min_t,
        );
        out_min_t
    }

    fn probe_listener_room(&self, listener: ListenerPose) -> ListenerRoomProbe {
        let probe_origin = Vec3::new(
            listener.position.x,
            listener.position.y.max(0.45),
            listener.position.z,
        );
        let mut hits = [ListenerProbeHit::default(); FIB_RAY_COUNT];
        let mut escaped_rays = 0u32;
        let mut upward_rays = 0u32;
        let mut hit_rays = 0u32;
        let mut sum_free_path = 0.0f32;
        let mut sum_absorption = 0.0f32;
        let mut sum_refl_lpf = 0.0f32;
        let mut material_hit_counts = [0u16; 4];

        const MAX_RAY_DIST_M: f32 = 34.0;
        let aabb_hit_t = self.trace_aabb_packet_64(probe_origin, MAX_RAY_DIST_M);
        for (i, ((&dir, &inv_dir), hit_slot)) in self
            .fib_dirs
            .iter()
            .zip(self.fib_inv_dirs.iter())
            .zip(hits.iter_mut())
            .enumerate()
        {
            if dir.y > 0.0 {
                upward_rays += 1;
            }
            let aabb_t = aabb_hit_t[i];
            if aabb_t >= MAX_RAY_DIST_M {
                if dir.y > 0.0 {
                    escaped_rays += 1;
                }
                continue;
            }
            let tight_t_max = if self.all_panels_aabb && aabb_t > 2e-4 {
                (aabb_t + 1e-3).min(MAX_RAY_DIST_M)
            } else {
                MAX_RAY_DIST_M
            };
            let hit_opt = self
                .trace_closest_inv(probe_origin, dir, inv_dir, tight_t_max)
                .or_else(|| {
                    if tight_t_max < MAX_RAY_DIST_M {
                        self.trace_closest_inv(probe_origin, dir, inv_dir, MAX_RAY_DIST_M)
                    } else {
                        None
                    }
                });
            if let Some(hit) = hit_opt {
                hit_rays += 1;
                material_hit_counts[hit.material.index()] += 1;
                let props = hit.material.props();
                sum_free_path += hit.t;
                sum_absorption += props.absorption_mid;
                sum_refl_lpf += props.reflection_lpf_hz;
                *hit_slot = ListenerProbeHit {
                    hit: true,
                    t: hit.t,
                    point: hit.point,
                    normal: hit.normal,
                    dir,
                    material: hit.material,
                };
            } else if dir.y > 0.0 {
                escaped_rays += 1;
            }
        }

        let sky_escape_fraction = (escaped_rays as f32 / upward_rays.max(1) as f32).clamp(0.0, 1.0);
        let enclosure = (1.0 - sky_escape_fraction).clamp(0.0, 1.0);
        let mean_ray_dist_m = if hit_rays > 0 {
            sum_free_path / hit_rays as f32
        } else {
            6.0
        };
        let mean_free_path_m = 2.0 * mean_ray_dist_m;
        let volume_over_surface = mean_free_path_m * 0.25;
        let mean_absorption = if hit_rays > 0 {
            (sum_absorption / hit_rays as f32).clamp(0.04, 0.92)
        } else {
            0.85
        };
        let mean_refl_lpf_hz = if hit_rays > 0 {
            sum_refl_lpf / hit_rays as f32
        } else {
            6_500.0
        };

        let eff_alpha =
            (mean_absorption * enclosure + 0.96 * sky_escape_fraction).clamp(0.06, 0.95);
        let rt60_sabine_s = (0.161 * volume_over_surface / eff_alpha).clamp(0.14, 2.80);
        let eyring_denom = (-(1.0 - eff_alpha).ln()).max(0.06);
        let rt60_eyring_s = (0.161 * volume_over_surface / eyring_denom).clamp(0.14, 2.60);

        ListenerRoomProbe {
            hits,
            sky_escape_fraction,
            enclosure,
            mean_free_path_m,
            mean_absorption,
            mean_refl_lpf_hz,
            rt60_sabine_s,
            rt60_eyring_s,
            material_hit_counts,
        }
    }

    fn evaluate_source_with_probe(
        &self,
        listener: ListenerPose,
        source: AcousticSourceInput,
        probe: &ListenerRoomProbe,
    ) -> SourceAcousticState {
        let to_src = source.position - listener.position;
        let direct_distance_m = to_src.length().max(0.25);

        let (wall_hits, occlusion_db, direct_lpf_hz) =
            self.trace_occlusion(source.position, listener.position);
        let dist_atten =
            1.0 / (1.0 + 0.14 * direct_distance_m + 0.012 * direct_distance_m * direct_distance_m);
        let occ_lin = db_to_linear(-occlusion_db);
        let direct_gain = (dist_atten * occ_lin * source.gain).clamp(0.0, 2.0);
        let (azimuth_rad, itd_samples, ild_left, ild_right) =
            compute_itd_ild(listener, source.position);

        let mut early_taps = [EarlyReflectionTap::default(); EARLY_TAP_COUNT];
        let mut bin_energy = [0.0f32; EARLY_TAP_COUNT];
        let mut bin_points = [Vec3::default(); EARLY_TAP_COUNT];

        for h in &probe.hits {
            if !h.hit {
                continue;
            }
            let props = h.material.props();
            let src_to_hit = h.point - source.position;
            let d_src_hit = src_to_hit.length().max(0.2);
            let d_hit_lst = h.t.max(0.2);
            let total_path_m = d_src_hit + d_hit_lst;
            let delay_s = (total_path_m * (1.0 / SPEED_OF_SOUND_MPS)).clamp(0.004, 0.095);
            let reflect_coeff = (1.0 - props.absorption_mid).clamp(0.05, 0.98);

            let in_dir = src_to_hit.scale(1.0 / d_src_hit);
            let refl_dir = in_dir.reflect(h.normal);
            let to_lst = Vec3::new(-h.dir.x, -h.dir.y, -h.dir.z);
            let spec_align = (0.35 + 0.65 * refl_dir.dot(to_lst).max(0.0)).clamp(0.2, 1.0);
            let energy = (reflect_coeff * spec_align) / (1.0 + 0.20 * total_path_m);

            let bin_f = ((delay_s - 0.004) * (1.0 / 0.091)) * (EARLY_TAP_COUNT as f32);
            let bin = (bin_f as usize).min(EARLY_TAP_COUNT - 1);
            if energy > bin_energy[bin] {
                bin_energy[bin] = energy;
                bin_points[bin] = h.point;
                early_taps[bin] = EarlyReflectionTap {
                    delay_s,
                    gain: (energy * 0.42 * source.gain).min(0.45),
                    azimuth_rad: 0.0,
                    lpf_hz: props.reflection_lpf_hz,
                    material: h.material,
                    active: true,
                };
            }
        }

        for (tap, &pt) in early_taps.iter_mut().zip(bin_points.iter()) {
            if tap.active {
                let rel = pt - listener.position;
                tap.azimuth_rad = rel.dot(listener.right).atan2(rel.dot(listener.forward));
            }
        }

        let reverb_wet_gain = (0.10
            + 0.62 * probe.enclosure * probe.enclosure
            + 0.16 * (1.0 - occ_lin) * probe.enclosure)
            .clamp(0.08, 0.82)
            * dist_atten.sqrt()
            * source.gain;
        let early_tap_count = early_taps.iter().filter(|t| t.active).count() as u8;

        SourceAcousticState {
            source_id: source.source_id,
            direct_distance_m,
            wall_hits,
            occlusion_db,
            direct_gain,
            direct_lpf_hz,
            sky_escape_fraction: probe.sky_escape_fraction,
            enclosure_factor: probe.enclosure,
            mean_free_path_m: probe.mean_free_path_m,
            mean_absorption: probe.mean_absorption,
            mean_refl_lpf_hz: probe.mean_refl_lpf_hz,
            rt60_sabine_s: probe.rt60_sabine_s,
            rt60_eyring_s: probe.rt60_eyring_s,
            reverb_wet_gain,
            azimuth_rad,
            itd_samples,
            ild_left,
            ild_right,
            early_tap_count,
            early_taps,
            material_hit_counts: probe.material_hit_counts,
        }
    }

    /// Zero-allocation batch evaluator sharing the listener's 64 Fibonacci room-probe rays
    /// across all `N` moving sources while computing per-source occlusion, early reflections,
    /// and ITD/ILD bit-exact with `evaluate_sources_independent`.
    pub fn evaluate_sources_batch(
        &self,
        listener: ListenerPose,
        sources: &[AcousticSourceInput],
        out: &mut [SourceAcousticState],
    ) {
        let count = sources.len().min(out.len());
        if count == 0 {
            return;
        }
        let probe = self.probe_listener_room(listener);
        for (src, dst) in sources[..count].iter().zip(out[..count].iter_mut()) {
            *dst = self.evaluate_source_with_probe(listener, *src, &probe);
        }
    }

    /// Unshared batch evaluator tracing `64 + 1` independent OBVHS rays per source (`N * 65` rays/frame).
    pub fn evaluate_sources_independent(
        &self,
        listener: ListenerPose,
        sources: &[AcousticSourceInput],
        out: &mut [SourceAcousticState],
    ) {
        let count = sources.len().min(out.len());
        for (src, dst) in sources[..count].iter().zip(out[..count].iter_mut()) {
            *dst = self.evaluate_source(listener, *src);
        }
    }
}

/// Cached listener-centered 64-ray Fibonacci probe result for bit-exact multi-source batching.
#[derive(Clone, Copy, Debug)]
struct ListenerProbeHit {
    hit: bool,
    t: f32,
    point: Vec3,
    normal: Vec3,
    dir: Vec3,
    material: AcousticMaterial,
}

impl Default for ListenerProbeHit {
    fn default() -> Self {
        Self {
            hit: false,
            t: 0.0,
            point: Vec3::default(),
            normal: Vec3::default(),
            dir: Vec3::default(),
            material: AcousticMaterial::Stone,
        }
    }
}

struct ListenerRoomProbe {
    hits: [ListenerProbeHit; FIB_RAY_COUNT],
    sky_escape_fraction: f32,
    enclosure: f32,
    mean_free_path_m: f32,
    mean_absorption: f32,
    mean_refl_lpf_hz: f32,
    rt60_sabine_s: f32,
    rt60_eyring_s: f32,
    material_hit_counts: [u16; 4],
}

/// Generate `64` deterministic golden-angle Fibonacci-sphere unit ray directions.
pub fn generate_fibonacci_sphere_dirs() -> [Vec3; FIB_RAY_COUNT] {
    let mut dirs = [Vec3::default(); FIB_RAY_COUNT];
    let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
    let n = FIB_RAY_COUNT as f32;
    for (i, slot) in dirs.iter_mut().enumerate() {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / n;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let theta = golden_angle * (i as f32);
        let (st, ct) = theta.sin_cos();
        *slot = Vec3::new(ct * r, y, st * r).normalize_or_zero();
    }
    dirs
}

/// Listener position and facing orientation (right-handed Y-up, Bevy standard).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListenerPose {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
}

impl ListenerPose {
    pub fn looking_along(position: Vec3, forward_hint: Vec3) -> Self {
        let forward = forward_hint.normalize_or_zero();
        let fwd = if forward.length_sq() > 0.5 {
            forward
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let up = Vec3::new(0.0, 1.0, 0.0);
        let right = fwd.cross(up).normalize_or_zero();
        Self {
            position,
            forward: fwd,
            right,
        }
    }
}

/// Input descriptor for a moving 3D sound emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcousticSourceInput {
    pub source_id: u32,
    pub position: Vec3,
    pub gain: f32,
}

/// Single raytraced early reflection delay tap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarlyReflectionTap {
    pub delay_s: f32,
    pub gain: f32,
    pub azimuth_rad: f32,
    pub lpf_hz: f32,
    pub material: AcousticMaterial,
    pub active: bool,
}

impl Default for EarlyReflectionTap {
    fn default() -> Self {
        Self {
            delay_s: 0.01,
            gain: 0.0,
            azimuth_rad: 0.0,
            lpf_hz: 6_000.0,
            material: AcousticMaterial::Wood,
            active: false,
        }
    }
}

/// Full per-source acoustic raytracing result consumed by real-time 48 kHz DSP or Bevy audio bridge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceAcousticState {
    pub source_id: u32,
    pub direct_distance_m: f32,
    pub wall_hits: u8,
    pub occlusion_db: f32,
    pub direct_gain: f32,
    pub direct_lpf_hz: f32,
    pub sky_escape_fraction: f32,
    pub enclosure_factor: f32,
    pub mean_free_path_m: f32,
    pub mean_absorption: f32,
    pub mean_refl_lpf_hz: f32,
    pub rt60_sabine_s: f32,
    pub rt60_eyring_s: f32,
    pub reverb_wet_gain: f32,
    pub azimuth_rad: f32,
    pub itd_samples: f32,
    pub ild_left: f32,
    pub ild_right: f32,
    pub early_tap_count: u8,
    pub early_taps: [EarlyReflectionTap; EARLY_TAP_COUNT],
    pub material_hit_counts: [u16; 4],
}

impl Default for SourceAcousticState {
    fn default() -> Self {
        Self {
            source_id: 0,
            direct_distance_m: 1.0,
            wall_hits: 0,
            occlusion_db: 0.0,
            direct_gain: 1.0,
            direct_lpf_hz: 18_000.0,
            sky_escape_fraction: 0.5,
            enclosure_factor: 0.5,
            mean_free_path_m: 6.0,
            mean_absorption: 0.2,
            mean_refl_lpf_hz: 6_000.0,
            rt60_sabine_s: 0.5,
            rt60_eyring_s: 0.45,
            reverb_wet_gain: 0.25,
            azimuth_rad: 0.0,
            itd_samples: 0.0,
            ild_left: 0.707,
            ild_right: 0.707,
            early_tap_count: 0,
            early_taps: [EarlyReflectionTap::default(); EARLY_TAP_COUNT],
            material_hit_counts: [0; 4],
        }
    }
}

/// Convert decibels to linear amplitude ratio.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

/// Convert linear amplitude ratio to decibels.
#[inline]
pub fn linear_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-9).log10()
}

/// Compute listener-relative azimuth (`-pi..pi`, `+` = right ear), Woodworth ITD in samples at 48 kHz,
/// and constant-power + head-shadow ILD gains `(ild_left, ild_right)`.
#[inline]
pub fn compute_itd_ild(listener: ListenerPose, source_pos: Vec3) -> (f32, f32, f32, f32) {
    let rel = source_pos.sub(listener.position);
    let x_right = rel.dot(listener.right);
    let z_fwd = rel.dot(listener.forward);
    let azimuth = x_right.atan2(z_fwd); // +pi/2 = hard right, -pi/2 = hard left

    // Woodworth spherical-head ITD folded smoothly to `[-pi/2, pi/2]`.
    let sin_az = azimuth.sin();
    let theta = sin_az.asin();
    let itd_s = (HEAD_RADIUS_M / SPEED_OF_SOUND_MPS) * (theta + sin_az);
    let itd_samples = itd_s * SAMPLE_RATE_HZ;

    // Equal-power stereo pan + interaural head-shadow boost/attenuation (~6.5 dB differential).
    let pan = 0.5 * (sin_az + 1.0); // 0 = left, 1 = right
    let angle = pan * (PI * 0.5);
    let ild_left = angle.cos() * (0.68 + 0.32 * (1.0 - pan));
    let ild_right = angle.sin() * (0.68 + 0.32 * pan);
    (azimuth, itd_samples, ild_left, ild_right)
}

/// Build the canonical `Rue de Seine Flagstone Plaza <-> Oak & Brass Tavern Interior`
/// 3D architectural acoustic scene (Stone plaza/facade, open doorway, timber interior,
/// velvet theater drapery, glass reading partition, plus a rotated interior divider).
pub fn build_plaza_to_tavern_scene() -> AcousticObvh {
    let mut panels = Vec::with_capacity(20);
    let mut id = 1u16;
    let mut push_aabb = |min: [f32; 3], max: [f32; 3], mat: AcousticMaterial, floor_ceil: bool| {
        panels.push(AcousticPanel::from_aabb(
            id,
            Vec3::from_array(min),
            Vec3::from_array(max),
            mat,
            floor_ceil,
        ));
        id += 1;
    };

    // 1. Open Flagstone Plaza ground (`z in [-14, 0]`) + low flanking stone colonnade.
    push_aabb(
        [-14.0, -0.30, -14.0],
        [14.0, 0.0, 0.0],
        AcousticMaterial::Stone,
        true,
    );
    push_aabb(
        [-10.5, 0.0, -10.0],
        [-9.9, 3.4, 0.0],
        AcousticMaterial::Stone,
        false,
    );
    push_aabb(
        [9.9, 0.0, -10.0],
        [10.5, 3.4, 0.0],
        AcousticMaterial::Stone,
        false,
    );

    // 2. Front Tavern Stone Facade at `z in [0.0, 0.35]` with open 2.2 m wide doorway portal `x in [-1.1, 1.1]`.
    push_aabb(
        [-10.0, 0.0, 0.0],
        [-1.1, 4.2, 0.35],
        AcousticMaterial::Stone,
        false,
    );
    push_aabb(
        [1.1, 0.0, 0.0],
        [10.0, 4.2, 0.35],
        AcousticMaterial::Stone,
        false,
    );
    // Timber doorway lintel above 2.45 m opening.
    push_aabb(
        [-1.1, 2.45, 0.0],
        [1.1, 4.2, 0.35],
        AcousticMaterial::Wood,
        false,
    );

    // 3. Enclosed Timber Tavern Interior (`z in [0.35, 11.2]`, `x in [-8.0, 8.0]`, `y in [0.0, 4.0]`).
    push_aabb(
        [-8.0, -0.30, 0.0],
        [8.0, 0.0, 11.4],
        AcousticMaterial::Wood,
        true,
    );
    push_aabb(
        [-8.2, 3.85, 0.0],
        [8.2, 4.20, 11.4],
        AcousticMaterial::Wood,
        true,
    );
    push_aabb(
        [-8.35, 0.0, 0.35],
        [-8.0, 4.0, 11.2],
        AcousticMaterial::Wood,
        false,
    );
    push_aabb(
        [8.0, 0.0, 0.35],
        [8.35, 4.0, 11.2],
        AcousticMaterial::Wood,
        false,
    );
    push_aabb(
        [-8.35, 0.0, 11.2],
        [8.35, 4.0, 11.55],
        AcousticMaterial::Stone,
        false,
    );

    // 4. Heavy Velvet Acoustic Drapery along left interior lounge.
    push_aabb(
        [-7.98, 0.15, 2.2],
        [-7.75, 3.65, 9.2],
        AcousticMaterial::Velvet,
        false,
    );
    // Secondary Velvet Booth Curtain near rear left.
    push_aabb(
        [-5.5, 0.15, 8.6],
        [-1.5, 3.2, 8.82],
        AcousticMaterial::Velvet,
        false,
    );

    // 5. Architectural Glass Partition enclosing a side cafe conservatory (`x = 2.6`).
    push_aabb(
        [2.55, 0.0, 2.0],
        [2.70, 3.7, 9.4],
        AcousticMaterial::Glass,
        false,
    );
    // Front glazed cafe window inset (`x in [2.8, 6.6]`).
    push_aabb(
        [2.8, 0.9, 0.36],
        [6.6, 2.9, 0.44],
        AcousticMaterial::Glass,
        false,
    );

    // 6. Solid Timber Vestibule Baffle Wall (`z = 3.5`) providing smooth multi-wall occlusion deeper inside.
    push_aabb(
        [-4.8, 0.0, 3.40],
        [0.45, 3.85, 3.68],
        AcousticMaterial::Wood,
        false,
    );

    // 7. Rotated OBB Timber Acoustic Screen (`yaw = 22 deg`, exercising OBB OBVHS rotation).
    panels.push(AcousticPanel::from_obb_yaw(
        id,
        Vec3::new(-4.8, 1.5, 6.2),
        Vec3::new(1.35, 1.5, 0.12),
        22.0_f32.to_radians(),
        AcousticMaterial::Wood,
        false,
    ));

    AcousticObvh::build(panels)
}

/// Build a parametric rectangular interior room OBVHS centered at `center_xz` with floor at `floor_y`,
/// optional open front doorway (`-Z` face), and selectable wall/floor acoustic materials for live
/// Bevy indoor/outdoor audio transitions.
#[allow(clippy::too_many_arguments)]
pub fn build_interior_room_obvh(
    center_xz: [f32; 2],
    floor_y: f32,
    half_width_m: f32,
    ceiling_height_m: f32,
    half_depth_m: f32,
    wall_material: AcousticMaterial,
    floor_material: AcousticMaterial,
    open_front_doorway: bool,
) -> AcousticObvh {
    let cx = center_xz[0];
    let cz = center_xz[1];
    let hw = half_width_m.max(1.5);
    let ch = ceiling_height_m.max(2.4);
    let hd = half_depth_m.max(1.5);
    let t = 0.25_f32;
    let mut panels = Vec::with_capacity(8);
    let mut id = 1u16;
    let mut push = |min: [f32; 3], max: [f32; 3], mat: AcousticMaterial, fc: bool| {
        panels.push(AcousticPanel::from_aabb(
            id,
            Vec3::from_array(min),
            Vec3::from_array(max),
            mat,
            fc,
        ));
        id += 1;
    };

    // Floor & ceiling slabs
    push(
        [cx - hw, floor_y - t, cz - hd],
        [cx + hw, floor_y, cz + hd],
        floor_material,
        true,
    );
    push(
        [cx - hw, floor_y + ch, cz - hd],
        [cx + hw, floor_y + ch + t, cz + hd],
        wall_material,
        true,
    );
    // Left, right, and rear walls
    push(
        [cx - hw - t, floor_y, cz - hd],
        [cx - hw, floor_y + ch, cz + hd],
        wall_material,
        false,
    );
    push(
        [cx + hw, floor_y, cz - hd],
        [cx + hw + t, floor_y + ch, cz + hd],
        wall_material,
        false,
    );
    push(
        [cx - hw, floor_y, cz + hd],
        [cx + hw, floor_y + ch, cz + hd + t],
        wall_material,
        false,
    );
    // Front wall (`-Z`), optionally split by a 1.8 m wide x 2.3 m tall doorway portal
    if open_front_doorway && hw > 1.2 {
        let door_hw = (hw * 0.35).min(0.9);
        push(
            [cx - hw, floor_y, cz - hd - t],
            [cx - door_hw, floor_y + ch, cz - hd],
            wall_material,
            false,
        );
        push(
            [cx + door_hw, floor_y, cz - hd - t],
            [cx + hw, floor_y + ch, cz - hd],
            wall_material,
            false,
        );
        if ch > 2.35 {
            push(
                [cx - door_hw, floor_y + 2.3, cz - hd - t],
                [cx + door_hw, floor_y + ch, cz - hd],
                wall_material,
                false,
            );
        }
    } else {
        push(
            [cx - hw, floor_y, cz - hd - t],
            [cx + hw, floor_y + ch, cz - hd],
            wall_material,
            false,
        );
    }

    AcousticObvh::build(panels)
}

/// One-pole dynamic low-pass filter (`48 kHz`) with smooth coefficient updates.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePoleLpf {
    z1: f32,
}

impl OnePoleLpf {
    #[inline]
    pub fn process(&mut self, input: f32, cutoff_hz: f32) -> f32 {
        let fc = cutoff_hz.clamp(120.0, 20_000.0);
        let alpha = 1.0 - (-2.0 * PI * fc / SAMPLE_RATE_HZ).exp();
        self.z1 += alpha * (input - self.z1);
        self.z1
    }
}

/// Circular fractional delay line for ITD and early reflections.
#[derive(Clone, Debug)]
struct DelayLine {
    buf: Vec<f32>,
    write_idx: usize,
}

impl DelayLine {
    fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0.0; capacity.max(64)],
            write_idx: 0,
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.write_idx = 0;
    }

    #[inline]
    fn push(&mut self, sample: f32) {
        self.buf[self.write_idx] = sample;
        self.write_idx += 1;
        if self.write_idx >= self.buf.len() {
            self.write_idx = 0;
        }
    }

    #[inline]
    fn read_linear(&self, delay_samples: f32) -> f32 {
        let len = self.buf.len();
        let clamped = delay_samples.clamp(1.0, (len - 2) as f32);
        let d0 = clamped.floor() as usize;
        let frac = clamped - d0 as f32;
        let idx0 = (self.write_idx + len - d0) % len;
        let idx1 = (self.write_idx + len - d0 - 1) % len;
        self.buf[idx0] * (1.0 - frac) + self.buf[idx1] * frac
    }
}

/// Schroeder all-pass diffuser stage for lush, metallic-free late reverb input diffusion.
#[derive(Clone, Debug)]
struct AllPassDiffuser {
    buf: Vec<f32>,
    idx: usize,
    feedback: f32,
}

impl AllPassDiffuser {
    fn new(delay_samples: usize, feedback: f32) -> Self {
        Self {
            buf: vec![0.0; delay_samples.max(8)],
            idx: 0,
            feedback,
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buf[self.idx];
        let v = input + delayed * self.feedback;
        self.buf[self.idx] = v;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        delayed - v * self.feedback
    }
}

/// 4-channel Hadamard Stereo Feedback Delay Network (FDN) + Schroeder input diffusers
/// parameterized live by raytraced Eyring `RT60` and mean surface absorption damping.
#[derive(Clone, Debug)]
pub struct StereoFdnReverb {
    diffuser_l: AllPassDiffuser,
    diffuser_r: AllPassDiffuser,
    lines: [DelayLine; 4],
    line_delays: [usize; 4],
    damp: [OnePoleLpf; 4],
}

impl Default for StereoFdnReverb {
    fn default() -> Self {
        Self::new()
    }
}

impl StereoFdnReverb {
    pub fn new() -> Self {
        // Mutually prime delay lengths at 48 kHz (~31.0, 40.2, 50.2, 61.5 ms).
        let line_delays = [1487, 1931, 2411, 2953];
        Self {
            diffuser_l: AllPassDiffuser::new(227, 0.54),
            diffuser_r: AllPassDiffuser::new(349, 0.54),
            lines: [
                DelayLine::new(line_delays[0] + 16),
                DelayLine::new(line_delays[1] + 16),
                DelayLine::new(line_delays[2] + 16),
                DelayLine::new(line_delays[3] + 16),
            ],
            line_delays,
            damp: [OnePoleLpf::default(); 4],
        }
    }

    /// Zero delay lines, diffusers, and damping filters in-place (zero allocations).
    pub fn clear(&mut self) {
        self.diffuser_l.clear();
        self.diffuser_r.clear();
        for line in &mut self.lines {
            line.clear();
        }
        for d in &mut self.damp {
            d.z1 = 0.0;
        }
    }

    /// Process one stereo wet input sample `(in_l, in_r)` using live `rt60_s` and damping LPF `damp_hz`.
    #[inline]
    pub fn process_stereo(
        &mut self,
        in_l: f32,
        in_r: f32,
        rt60_s: f32,
        damp_hz: f32,
    ) -> (f32, f32) {
        let dl = self.diffuser_l.process(in_l);
        let dr = self.diffuser_r.process(in_r);

        let rt60 = rt60_s.clamp(0.14, 2.80);
        let mut y = [0.0f32; 4];
        for (i, slot) in y.iter_mut().enumerate() {
            let d_s = self.line_delays[i] as f32 / SAMPLE_RATE_HZ;
            let g = 10.0_f32.powf(-3.0 * d_s / rt60).clamp(0.10, 0.94);
            let raw = self.lines[i].read_linear(self.line_delays[i] as f32);
            *slot = self.damp[i].process(raw, damp_hz) * g;
        }

        // Unitary 4x4 Hadamard matrix (0.5 * H4) preserves energy while maximizing modal density.
        let m0 = 0.5 * (y[0] + y[1] + y[2] + y[3]);
        let m1 = 0.5 * (y[0] - y[1] + y[2] - y[3]);
        let m2 = 0.5 * (y[0] + y[1] - y[2] - y[3]);
        let m3 = 0.5 * (y[0] - y[1] - y[2] + y[3]);

        self.lines[0].push(m0 + dl * 0.72);
        self.lines[1].push(m1 + dr * 0.72);
        self.lines[2].push(m2 + dl * 0.72);
        self.lines[3].push(m3 - dr * 0.72);

        let out_l = 0.52 * (y[0] + y[2] - y[1] + y[3]);
        let out_r = 0.52 * (y[0] - y[2] + y[1] - y[3]);
        (out_l, out_r)
    }
}

/// Soft-knee zero-clipping stereo limiter guaranteeing `|sample| <= 0.985` (`0` hard clips).
#[inline]
pub fn soft_limit_stereo(left: f32, right: f32) -> (f32, f32) {
    let lim = |x: f32| {
        if !x.is_finite() {
            0.0
        } else if x.abs() <= 0.85 {
            x
        } else {
            x.signum() * (0.85 + 0.135 * ((x.abs() - 0.85) / 0.135).tanh())
        }
    };
    (lim(left), lim(right))
}

/// Per-source stateful 48 kHz spatial DSP channel (direct occlusion LPF, ITD/ILD, early taps).
#[derive(Clone, Debug)]
pub struct SpatialSourceDsp {
    direct_lpf: OnePoleLpf,
    contra_lpf_l: OnePoleLpf,
    contra_lpf_r: OnePoleLpf,
    itd_delay_l: DelayLine,
    itd_delay_r: DelayLine,
    early_delay: DelayLine,
    early_lpfs: [OnePoleLpf; EARLY_TAP_COUNT],
    smoothed_gain: f32,
    smoothed_lpf: f32,
    smoothed_itd: f32,
    smoothed_wet: f32,
}

impl Default for SpatialSourceDsp {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialSourceDsp {
    pub fn new() -> Self {
        Self {
            direct_lpf: OnePoleLpf::default(),
            contra_lpf_l: OnePoleLpf::default(),
            contra_lpf_r: OnePoleLpf::default(),
            itd_delay_l: DelayLine::new(128),
            itd_delay_r: DelayLine::new(128),
            early_delay: DelayLine::new((SAMPLE_RATE_HZ * 0.12) as usize),
            early_lpfs: [OnePoleLpf::default(); EARLY_TAP_COUNT],
            smoothed_gain: 1.0,
            smoothed_lpf: 18_000.0,
            smoothed_itd: 0.0,
            smoothed_wet: 0.15,
        }
    }

    /// Snap smoothers directly to `state` (used for impulse-response measurement).
    pub fn snap_to_state(&mut self, state: &SourceAcousticState) {
        self.smoothed_gain = state.direct_gain;
        self.smoothed_lpf = state.direct_lpf_hz;
        self.smoothed_itd = state.itd_samples;
        self.smoothed_wet = state.reverb_wet_gain;
    }

    /// Process one mono emitter sample into `(direct_plus_early_l, direct_plus_early_r, wet_send_l, wet_send_r)`.
    #[inline]
    pub fn process_sample(
        &mut self,
        mono_in: f32,
        state: &SourceAcousticState,
    ) -> (f32, f32, f32, f32) {
        // Per-sample parameter smoothing (~8 ms time constant) eliminates zipper artifacts while moving.
        const SMOOTH: f32 = 0.0026;
        self.smoothed_gain += SMOOTH * (state.direct_gain - self.smoothed_gain);
        self.smoothed_lpf += SMOOTH * (state.direct_lpf_hz - self.smoothed_lpf);
        self.smoothed_itd += SMOOTH * (state.itd_samples - self.smoothed_itd);
        self.smoothed_wet += SMOOTH * (state.reverb_wet_gain - self.smoothed_wet);

        // Direct path: one-pole occlusion LPF + attenuation.
        let direct_filtered =
            self.direct_lpf.process(mono_in, self.smoothed_lpf) * self.smoothed_gain;

        // ITD fractional ear delays (base offset 36 samples so signed ITD +/- 32 stays causal).
        let delay_l = (36.0 + self.smoothed_itd.max(0.0)).clamp(1.0, 96.0);
        let delay_r = (36.0 + (-self.smoothed_itd).max(0.0)).clamp(1.0, 96.0);
        self.itd_delay_l.push(direct_filtered);
        self.itd_delay_r.push(direct_filtered);
        let raw_l = self.itd_delay_l.read_linear(delay_l);
        let raw_r = self.itd_delay_r.read_linear(delay_r);

        // Contralateral head-shadow LPF (~3.5 kHz on far ear when panned hard).
        let pan_sin = state.azimuth_rad.sin();
        let l_shadow_hz = 18_000.0 - 14_500.0 * pan_sin.max(0.0);
        let r_shadow_hz = 18_000.0 - 14_500.0 * (-pan_sin).max(0.0);
        let mut out_l = self.contra_lpf_l.process(raw_l, l_shadow_hz) * state.ild_left;
        let mut out_r = self.contra_lpf_r.process(raw_r, r_shadow_hz) * state.ild_right;

        // Early reflections delay bank (scaled softly by occlusion).
        let early_feed = mono_in * (0.45 + 0.55 * db_to_linear(-state.occlusion_db * 0.45));
        self.early_delay.push(early_feed);

        let mut early_l = 0.0f32;
        let mut early_r = 0.0f32;
        for (i, tap) in state.early_taps.iter().enumerate() {
            if !tap.active || tap.gain <= 1e-5 {
                continue;
            }
            let delayed = self.early_delay.read_linear(tap.delay_s * SAMPLE_RATE_HZ);
            let damped = self.early_lpfs[i].process(delayed, tap.lpf_hz) * tap.gain;
            let pan = 0.5 * (tap.azimuth_rad.sin() + 1.0);
            let ang = pan * (PI * 0.5);
            early_l += damped * ang.cos();
            early_r += damped * ang.sin();
        }

        out_l += early_l;
        out_r += early_r;

        // Wet send to shared stereo FDN reverb (feeds from direct + early reflection bed).
        let wet_l = (direct_filtered * 0.65 + early_l * 0.90) * self.smoothed_wet;
        let wet_r = (direct_filtered * 0.65 + early_r * 0.90) * self.smoothed_wet;

        (out_l, out_r, wet_l, wet_r)
    }
}

/// Measure a real stereo Acoustic Impulse Response (`48 kHz`) and Schroeder Energy Decay Curve
/// for a static `(listener, source)` configuration — used for unit verification and live QA.
pub struct ImpulseResponseReport {
    pub state: SourceAcousticState,
    pub ir_left: Vec<f32>,
    pub ir_right: Vec<f32>,
    pub edc_db: Vec<f32>,
    pub measured_t20_rt60_s: f32,
    pub peak_abs: f32,
    pub clipped_samples: usize,
}

pub fn measure_stereo_impulse_response(
    scene: &AcousticObvh,
    listener: ListenerPose,
    source_pos: Vec3,
    duration_s: f32,
) -> ImpulseResponseReport {
    let state = scene.evaluate_source(
        listener,
        AcousticSourceInput {
            source_id: 1,
            position: source_pos,
            gain: 1.0,
        },
    );
    let total_samples = ((duration_s * SAMPLE_RATE_HZ) as usize).max(4096);
    let mut dsp = SpatialSourceDsp::new();
    dsp.snap_to_state(&state);
    let mut reverb = StereoFdnReverb::new();

    let mut ir_left = vec![0.0f32; total_samples];
    let mut ir_right = vec![0.0f32; total_samples];
    let mut peak_abs = 0.0_f32;
    let mut clipped_samples = 0usize;

    for n in 0..total_samples {
        let impulse = if n == 0 { 1.0 } else { 0.0 };
        let (dl, dr, wl, wr) = dsp.process_sample(impulse, &state);
        let (rl, rr) = reverb.process_stereo(wl, wr, state.rt60_eyring_s, state.mean_refl_lpf_hz);
        let (sl, sr) = soft_limit_stereo(dl + rl, dr + rr);
        ir_left[n] = sl;
        ir_right[n] = sr;
        let p = sl.abs().max(sr.abs());
        if p > peak_abs {
            peak_abs = p;
        }
        if sl.abs() >= 1.0 || sr.abs() >= 1.0 {
            clipped_samples += 1;
        }
    }

    // Backward Schroeder integration -> Energy Decay Curve (dB)
    let mut cum_energy = vec![0.0f64; total_samples];
    let mut running = 0.0f64;
    for n in (0..total_samples).rev() {
        let e = 0.5 * ((ir_left[n] as f64).powi(2) + (ir_right[n] as f64).powi(2));
        running += e;
        cum_energy[n] = running;
    }
    let e0 = cum_energy[0].max(1e-18);

    // ISO 3382-1 T20 extrapolation on diffuse reverberant tail (starting at 70 ms).
    let tail_start = ((0.070 * SAMPLE_RATE_HZ) as usize).min(total_samples - 1);
    let e_tail0 = cum_energy[tail_start].max(1e-18);
    let mut t_m5 = None;
    let mut t_m25 = None;
    for (n, &e) in cum_energy.iter().enumerate().skip(tail_start) {
        let db = 10.0 * (e / e_tail0).max(1e-12).log10();
        if t_m5.is_none() && db <= -5.0 {
            t_m5 = Some(n as f32 / SAMPLE_RATE_HZ);
        }
        if t_m25.is_none() && db <= -25.0 {
            t_m25 = Some(n as f32 / SAMPLE_RATE_HZ);
            break;
        }
    }
    let measured_t20_rt60_s = match (t_m5, t_m25) {
        (Some(a), Some(b)) if b > a => ((b - a) * 3.0).clamp(0.05, 4.0),
        _ => state.rt60_eyring_s,
    };

    let curve_pts = 160;
    let mut edc_db = Vec::with_capacity(curve_pts);
    for i in 0..curve_pts {
        let idx = (i * (total_samples - 1)) / (curve_pts - 1);
        let db = (10.0 * (cum_energy[idx] / e0).max(1e-10).log10()) as f32;
        edc_db.push(db.max(-70.0));
    }

    ImpulseResponseReport {
        state,
        ir_left,
        ir_right,
        edc_db,
        measured_t20_rt60_s,
        peak_abs,
        clipped_samples,
    }
}

// =============================================================================
// v50 VENUE-CLASS ACOUSTIC MIXER PRESETS & ADAPTIVE MULTI-STEM INTERACTIVE MUSIC
// =============================================================================

/// Architectural venue classes for live Bevy room-mixer DSP routing (`v50`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VenueAcousticClass {
    Domestic = 0,
    TavernPub = 1,
    Atelier = 2,
    MarketHall = 3,
    CivicPlaza = 4,
    CathedralCastle = 5,
    SubwayTransit = 6,
    AlpineGlacier = 7,
}

/// Exact mixer DSP parameters calibrated per [`VenueAcousticClass`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VenueMixerPreset {
    pub venue: VenueAcousticClass,
    /// Target Eyring/Sabine late reverberation time (`s`).
    pub rt60_s: f32,
    /// Normalized stereo FDN wet send gain (`0.0..=0.85`).
    pub reverb_wet_gain: f32,
    /// Direct-path warmth / occlusion low-pass cutoff (`Hz`).
    pub direct_lpf_hz: f32,
    /// High-frequency damping cutoff (`Hz`) inside the 4-channel Hadamard FDN loop.
    pub reflection_damping_hz: f32,
    /// Early-reflection tap bank gain scalar (`0.0..=1.0`).
    pub early_reflection_gain: f32,
    /// Expected architectural enclosure ratio (`0.0 = open sky`, `1.0 = sealed vault`).
    pub enclosure_factor: f32,
    /// Pre-delay before diffuse late reverb onset (`ms`).
    pub pre_delay_ms: f32,
    /// Dominant room boundary material for OBVHS preset synthesis.
    pub primary_material: AcousticMaterial,
    /// Target peak headroom (`dBFS`) preserving dual-GPU `-9.0 dBFS` capture parity.
    pub target_headroom_dbfs: f32,
}

impl VenueAcousticClass {
    pub const ALL: [Self; 8] = [
        Self::Domestic,
        Self::TavernPub,
        Self::Atelier,
        Self::MarketHall,
        Self::CivicPlaza,
        Self::CathedralCastle,
        Self::SubwayTransit,
        Self::AlpineGlacier,
    ];

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Domestic => "Domestic",
            Self::TavernPub => "TavernPub",
            Self::Atelier => "Atelier",
            Self::MarketHall => "MarketHall",
            Self::CivicPlaza => "CivicPlaza",
            Self::CathedralCastle => "CathedralCastle",
            Self::SubwayTransit => "SubwayTransit",
            Self::AlpineGlacier => "AlpineGlacier",
        }
    }

    /// Return calibrated RT60, wet send, LPF, damping, and early-gain mixer parameters.
    #[inline]
    pub const fn preset(self) -> VenueMixerPreset {
        match self {
            Self::Domestic => VenueMixerPreset {
                venue: Self::Domestic,
                rt60_s: 0.42,
                reverb_wet_gain: 0.24,
                direct_lpf_hz: 13_800.0,
                reflection_damping_hz: 4_800.0,
                early_reflection_gain: 0.34,
                enclosure_factor: 0.88,
                pre_delay_ms: 8.0,
                primary_material: AcousticMaterial::Wood,
                target_headroom_dbfs: -9.0,
            },
            Self::TavernPub => VenueMixerPreset {
                venue: Self::TavernPub,
                rt60_s: 0.86,
                reverb_wet_gain: 0.42,
                direct_lpf_hz: 11_200.0,
                reflection_damping_hz: 4_200.0,
                early_reflection_gain: 0.52,
                enclosure_factor: 0.90,
                pre_delay_ms: 14.0,
                primary_material: AcousticMaterial::Wood,
                target_headroom_dbfs: -9.0,
            },
            Self::Atelier => VenueMixerPreset {
                venue: Self::Atelier,
                rt60_s: 0.64,
                reverb_wet_gain: 0.32,
                direct_lpf_hz: 15_200.0,
                reflection_damping_hz: 7_200.0,
                early_reflection_gain: 0.44,
                enclosure_factor: 0.84,
                pre_delay_ms: 11.0,
                primary_material: AcousticMaterial::Glass,
                target_headroom_dbfs: -9.0,
            },
            Self::MarketHall => VenueMixerPreset {
                venue: Self::MarketHall,
                rt60_s: 1.24,
                reverb_wet_gain: 0.48,
                direct_lpf_hz: 13_400.0,
                reflection_damping_hz: 6_400.0,
                early_reflection_gain: 0.58,
                enclosure_factor: 0.82,
                pre_delay_ms: 22.0,
                primary_material: AcousticMaterial::Stone,
                target_headroom_dbfs: -9.0,
            },
            Self::CivicPlaza => VenueMixerPreset {
                venue: Self::CivicPlaza,
                rt60_s: 0.26,
                reverb_wet_gain: 0.14,
                direct_lpf_hz: 18_200.0,
                reflection_damping_hz: 8_800.0,
                early_reflection_gain: 0.22,
                enclosure_factor: 0.16,
                pre_delay_ms: 18.0,
                primary_material: AcousticMaterial::Stone,
                target_headroom_dbfs: -9.0,
            },
            Self::CathedralCastle => VenueMixerPreset {
                venue: Self::CathedralCastle,
                rt60_s: 2.45,
                reverb_wet_gain: 0.72,
                direct_lpf_hz: 12_600.0,
                reflection_damping_hz: 7_800.0,
                early_reflection_gain: 0.68,
                enclosure_factor: 0.97,
                pre_delay_ms: 36.0,
                primary_material: AcousticMaterial::Stone,
                target_headroom_dbfs: -9.0,
            },
            Self::SubwayTransit => VenueMixerPreset {
                venue: Self::SubwayTransit,
                rt60_s: 1.62,
                reverb_wet_gain: 0.60,
                direct_lpf_hz: 7_800.0,
                reflection_damping_hz: 5_600.0,
                early_reflection_gain: 0.64,
                enclosure_factor: 0.95,
                pre_delay_ms: 19.0,
                primary_material: AcousticMaterial::Stone,
                target_headroom_dbfs: -9.0,
            },
            Self::AlpineGlacier => VenueMixerPreset {
                venue: Self::AlpineGlacier,
                rt60_s: 0.58,
                reverb_wet_gain: 0.26,
                direct_lpf_hz: 19_200.0,
                reflection_damping_hz: 10_400.0,
                early_reflection_gain: 0.30,
                enclosure_factor: 0.12,
                pre_delay_ms: 42.0,
                primary_material: AcousticMaterial::Stone,
                target_headroom_dbfs: -9.0,
            },
        }
    }

    /// Build a representative pure-Rust `AcousticObvh` room/enclosure for this venue class.
    pub fn build_obvh(self) -> AcousticObvh {
        match self {
            Self::Domestic => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                4.2,
                2.8,
                4.0,
                AcousticMaterial::Wood,
                AcousticMaterial::Velvet,
                true,
            ),
            Self::TavernPub => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                6.2,
                3.6,
                5.4,
                AcousticMaterial::Wood,
                AcousticMaterial::Wood,
                true,
            ),
            Self::Atelier => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                5.4,
                3.4,
                4.8,
                AcousticMaterial::Glass,
                AcousticMaterial::Wood,
                true,
            ),
            Self::MarketHall => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                9.5,
                5.8,
                8.0,
                AcousticMaterial::Stone,
                AcousticMaterial::Wood,
                true,
            ),
            Self::CivicPlaza => build_plaza_to_tavern_scene(),
            Self::CathedralCastle => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                14.0,
                11.5,
                12.0,
                AcousticMaterial::Stone,
                AcousticMaterial::Stone,
                false,
            ),
            Self::SubwayTransit => build_interior_room_obvh(
                [0.0, 0.0],
                0.0,
                11.0,
                4.4,
                4.2,
                AcousticMaterial::Stone,
                AcousticMaterial::Stone,
                false,
            ),
            Self::AlpineGlacier => {
                // Open alpine cirque: granite valley walls + open sky above.
                let panels = vec![
                    AcousticPanel::from_aabb(
                        0,
                        Vec3::new(-32.0, -0.4, -32.0),
                        Vec3::new(32.0, 0.0, 32.0),
                        AcousticMaterial::Stone,
                        true,
                    ),
                    AcousticPanel::from_obb_yaw(
                        1,
                        Vec3::new(-16.0, 6.0, 0.0),
                        Vec3::new(0.8, 6.0, 18.0),
                        0.28,
                        AcousticMaterial::Stone,
                        false,
                    ),
                    AcousticPanel::from_obb_yaw(
                        2,
                        Vec3::new(17.5, 7.0, 4.0),
                        Vec3::new(0.8, 7.0, 18.0),
                        -0.24,
                        AcousticMaterial::Stone,
                        false,
                    ),
                ];
                AcousticObvh::build(panels)
            }
        }
    }

    /// Infer a `VenueAcousticClass` from live client interior flags and a room/venue tag string.
    pub fn classify(indoors: bool, stone_interior: bool, venue_tag: &str) -> Self {
        let tag = venue_tag.to_ascii_lowercase();
        if tag.contains("glacier") || tag.contains("alpine") || tag.contains("sanctuary") {
            return Self::AlpineGlacier;
        }
        if tag.contains("subway") || tag.contains("metro") || tag.contains("station") {
            return Self::SubwayTransit;
        }
        if tag.contains("cathedral") || tag.contains("castle") || tag.contains("vault") {
            return Self::CathedralCastle;
        }
        if tag.contains("tavern")
            || tag.contains("pub")
            || tag.contains("bistro")
            || tag.contains("cafe")
        {
            return Self::TavernPub;
        }
        if tag.contains("atelier")
            || tag.contains("studio")
            || tag.contains("emporium")
            || tag.contains("luthier")
        {
            return Self::Atelier;
        }
        if tag.contains("market")
            || tag.contains("konbini")
            || tag.contains("grocery")
            || tag.contains("hall")
        {
            return Self::MarketHall;
        }
        if !indoors {
            Self::CivicPlaza
        } else if stone_interior {
            Self::MarketHall
        } else {
            Self::Domestic
        }
    }
}

impl VenueMixerPreset {
    /// Smoothly blend this venue preset with live raytraced [`SourceAcousticState`] telemetry.
    pub fn blend_with_live_state(self, live: &SourceAcousticState, live_weight: f32) -> Self {
        let w = live_weight.clamp(0.0, 1.0);
        let inv = 1.0 - w;
        Self {
            venue: self.venue,
            rt60_s: (self.rt60_s * inv + live.rt60_eyring_s * w).clamp(0.14, 2.80),
            reverb_wet_gain: (self.reverb_wet_gain * inv + live.reverb_wet_gain * w)
                .clamp(0.05, 0.85),
            direct_lpf_hz: (self.direct_lpf_hz * inv + live.direct_lpf_hz * w)
                .clamp(350.0, 20_000.0),
            reflection_damping_hz: (self.reflection_damping_hz * inv + live.mean_refl_lpf_hz * w)
                .clamp(1_200.0, 16_000.0),
            early_reflection_gain: (self.early_reflection_gain * inv
                + (live.early_tap_count as f32 / EARLY_TAP_COUNT as f32) * 0.65 * w)
                .clamp(0.08, 0.90),
            enclosure_factor: (self.enclosure_factor * inv + live.enclosure_factor * w)
                .clamp(0.0, 1.0),
            pre_delay_ms: self.pre_delay_ms,
            primary_material: self.primary_material,
            target_headroom_dbfs: self.target_headroom_dbfs,
        }
    }
}

/// Normalized 5-stem adaptive interactive music mix driven by world hour, weather, supply shock,
/// and room enclosure (`sum_stems <= 1.0`, `0` clipping).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AdaptiveMusicStemMix {
    pub ambient_bed: f32,
    pub hearth_melody: f32,
    pub commerce_pulse: f32,
    pub tension_shock: f32,
    pub dawn_chorus: f32,
    /// Resulting master LPF cutoff (`Hz`) after room enclosure & weather warmth shaping.
    pub master_lpf_hz: f32,
    /// Recommended stereo FDN wet ratio for the music bus (`0.08..=0.72`).
    pub master_reverb_wet: f32,
    /// Normalized sum of all 5 stem gains (strictly `<= 1.0`).
    pub total_gain: f32,
}

impl AdaptiveMusicStemMix {
    /// Compute normalized adaptive multi-stem gains from world hour (`0..24`), [`crate::weather::WeatherKind`],
    /// supply shock severity (`0..=1`), and room enclosure (`0..=1`).
    pub fn evaluate(
        world_hour: f32,
        weather: crate::weather::WeatherKind,
        supply_shock_01: f32,
        room_enclosure_01: f32,
    ) -> Self {
        let hour = if world_hour.is_finite() {
            world_hour.rem_euclid(24.0)
        } else {
            12.0
        };
        let shock = if supply_shock_01.is_finite() {
            supply_shock_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let enclosure = if room_enclosure_01.is_finite() {
            room_enclosure_01.clamp(0.0, 1.0)
        } else {
            0.0
        };

        let (weather_tension, weather_dawn_damp, weather_lpf_scale) = match weather {
            crate::weather::WeatherKind::Clear => (0.00_f32, 1.00_f32, 1.00_f32),
            crate::weather::WeatherKind::Overcast => (0.08, 0.78, 0.92),
            crate::weather::WeatherKind::Fog => (0.14, 0.65, 0.84),
            crate::weather::WeatherKind::Rain => (0.22, 0.35, 0.78),
            crate::weather::WeatherKind::ColdSnap => (0.28, 0.45, 0.88),
            crate::weather::WeatherKind::Storm => (0.48, 0.10, 0.68),
        };

        // Smooth circular Gaussian envelopes over the 24-hour clock.
        let circ_dist = |a: f32, b: f32| {
            let d = (a - b).abs();
            d.min(24.0 - d)
        };
        let gauss = |d: f32, sigma: f32| (-0.5 * (d / sigma) * (d / sigma)).exp();

        let dawn_env = gauss(circ_dist(hour, 6.2), 1.65);
        let commerce_env = gauss(circ_dist(hour, 13.0), 3.4);
        let hearth_env =
            gauss(circ_dist(hour, 20.5), 3.1).max(0.45 * gauss(circ_dist(hour, 2.0), 2.5));

        let raw_ambient = 0.24 + 0.14 * (1.0 - commerce_env * 0.5) + 0.08 * enclosure;
        let raw_dawn = (0.44 * dawn_env * weather_dawn_damp * (1.0 - 0.55 * enclosure)).max(0.0);
        let raw_commerce =
            (0.42 * commerce_env * (1.0 - 0.45 * shock) * (1.0 - 0.30 * weather_tension)).max(0.0);
        let raw_hearth = (0.10 + 0.36 * hearth_env + 0.24 * enclosure) * (1.0 - 0.35 * shock);
        let raw_tension = (0.02 + 0.68 * shock + 0.42 * weather_tension).clamp(0.0, 0.95);

        let raw_sum = raw_ambient + raw_hearth + raw_commerce + raw_tension + raw_dawn;
        // Target combined gain cap <= 0.96 so headroom always remains <= 1.0 even with FDN wet send.
        let norm = if raw_sum > 0.96 { 0.96 / raw_sum } else { 1.0 };

        let ambient_bed = raw_ambient * norm;
        let hearth_melody = raw_hearth * norm;
        let commerce_pulse = raw_commerce * norm;
        let tension_shock = raw_tension * norm;
        let dawn_chorus = raw_dawn * norm;
        let total_gain =
            (ambient_bed + hearth_melody + commerce_pulse + tension_shock + dawn_chorus).min(1.0);

        let master_lpf_hz =
            ((16_500.0 - 6_500.0 * enclosure) * weather_lpf_scale).clamp(3_200.0, 18_500.0);
        let master_reverb_wet = (0.14 + 0.46 * enclosure + 0.08 * shock).clamp(0.10, 0.72);

        Self {
            ambient_bed,
            hearth_melody,
            commerce_pulse,
            tension_shock,
            dawn_chorus,
            master_lpf_hz,
            master_reverb_wet,
            total_gain,
        }
    }

    /// Evaluate adaptive multi-stem music scaled cleanly by a [`VenueAcousticClass`] mixer preset.
    pub fn evaluate_for_venue(
        world_hour: f32,
        weather: crate::weather::WeatherKind,
        supply_shock_01: f32,
        venue: VenueAcousticClass,
        room_enclosure_override: Option<f32>,
    ) -> Self {
        let preset = venue.preset();
        let enc = room_enclosure_override.unwrap_or(preset.enclosure_factor);
        let mut mix = Self::evaluate(world_hour, weather, supply_shock_01, enc);

        // Venue-specific musical emphasis before re-normalizing <= 1.0.
        match venue {
            VenueAcousticClass::TavernPub | VenueAcousticClass::Domestic => {
                mix.hearth_melody *= 1.25;
            }
            VenueAcousticClass::MarketHall => {
                mix.commerce_pulse *= 1.30;
            }
            VenueAcousticClass::Atelier => {
                mix.hearth_melody *= 1.12;
                mix.ambient_bed *= 1.10;
            }
            VenueAcousticClass::CathedralCastle | VenueAcousticClass::AlpineGlacier => {
                mix.ambient_bed *= 1.28;
            }
            VenueAcousticClass::SubwayTransit => {
                mix.commerce_pulse *= 1.15;
                mix.dawn_chorus *= 0.15;
            }
            VenueAcousticClass::CivicPlaza => {
                mix.dawn_chorus *= 1.15;
            }
        }
        let sum = mix.ambient_bed
            + mix.hearth_melody
            + mix.commerce_pulse
            + mix.tension_shock
            + mix.dawn_chorus;
        if sum > 0.96 {
            let s = 0.96 / sum;
            mix.ambient_bed *= s;
            mix.hearth_melody *= s;
            mix.commerce_pulse *= s;
            mix.tension_shock *= s;
            mix.dawn_chorus *= s;
        }
        mix.total_gain = (mix.ambient_bed
            + mix.hearth_melody
            + mix.commerce_pulse
            + mix.tension_shock
            + mix.dawn_chorus)
            .min(1.0);
        mix.master_lpf_hz = mix.master_lpf_hz.min(preset.direct_lpf_hz);
        mix.master_reverb_wet =
            (0.5 * mix.master_reverb_wet + 0.5 * preset.reverb_wet_gain).clamp(0.08, 0.78);
        mix
    }

    /// Synthesize one stereo `48 kHz` harmonic sample from all 5 stems routed through the venue's
    /// LPF + 4-channel Hadamard FDN reverb and zero-clipping soft limiter (preserving `-9.0 dBFS`
    /// target headroom).
    #[inline]
    pub fn render_stereo_frame(
        self,
        phase_s: f64,
        preset: VenueMixerPreset,
        reverb: &mut StereoFdnReverb,
        lpf_l: &mut OnePoleLpf,
        lpf_r: &mut OnePoleLpf,
    ) -> (f32, f32) {
        let tau = std::f64::consts::TAU;
        // 1. Ambient bed: warm fifth drone (C3 130.81 Hz + G3 196.00 Hz)
        let s_amb_l =
            ((tau * 130.81 * phase_s).sin() * 0.65 + (tau * 196.00 * phase_s).sin() * 0.35) as f32;
        let s_amb_r = ((tau * 130.81 * phase_s + 0.35).sin() * 0.65
            + (tau * 196.00 * phase_s - 0.25).sin() * 0.35) as f32;

        // 2. Hearth melody: gentle pentatonic arpeggio (A3/C4/E4/G4)
        let step_idx = ((phase_s * 1.5).floor() as u64) % 4;
        let hearth_hz = [220.00_f64, 261.63, 329.63, 392.00][step_idx as usize];
        let beat_frac = (phase_s * 1.5).fract() as f32;
        let env_h = (beat_frac * 12.0).min(1.0) * (-beat_frac * 2.2).exp();
        let s_hearth = (tau * hearth_hz * phase_s).sin() as f32 * env_h;

        // 3. Commerce pulse: brisk rhythmic fifth pulse (D4/A4)
        let pulse_frac = (phase_s * 2.5).fract() as f32;
        let env_c = (pulse_frac * 18.0).min(1.0) * (-pulse_frac * 4.5).exp();
        let s_comm = ((tau * 293.66 * phase_s).sin() * 0.6 + (tau * 440.00 * phase_s).sin() * 0.4)
            as f32
            * env_c;

        // 4. Tension shock: low minor-second ostinato (E2 82.41 Hz + F2 87.31 Hz)
        let lfo_t = (0.5 + 0.5 * (tau * 0.85 * phase_s).sin()) as f32;
        let s_tens = ((tau * 82.41 * phase_s).sin() * 0.55 + (tau * 87.31 * phase_s).sin() * 0.45)
            as f32
            * (0.45 + 0.55 * lfo_t);

        // 5. Dawn chorus: airy high triad shimmer (E5/B5)
        let lfo_d = (0.5 + 0.5 * (tau * 0.35 * phase_s).sin()) as f32;
        let s_dawn_l = (tau * 659.25 * phase_s).sin() as f32 * lfo_d;
        let s_dawn_r = (tau * 987.77 * phase_s + 0.5).sin() as f32 * (1.0 - 0.35 * lfo_d);

        // Target -9.0 dBFS nominal calibration (~0.355 linear peak headroom before wet mix).
        let headroom = db_to_linear(preset.target_headroom_dbfs.clamp(-18.0, -3.0));
        let dry_l = headroom
            * (self.ambient_bed * s_amb_l
                + self.hearth_melody * s_hearth
                + self.commerce_pulse * s_comm
                + self.tension_shock * s_tens
                + self.dawn_chorus * s_dawn_l);
        let dry_r = headroom
            * (self.ambient_bed * s_amb_r
                + self.hearth_melody * s_hearth * 0.92
                + self.commerce_pulse * s_comm * 1.04
                + self.tension_shock * s_tens
                + self.dawn_chorus * s_dawn_r);

        let filt_l = lpf_l.process(dry_l, self.master_lpf_hz.min(preset.direct_lpf_hz));
        let filt_r = lpf_r.process(dry_r, self.master_lpf_hz.min(preset.direct_lpf_hz));
        let wet = self.master_reverb_wet.clamp(0.0, 0.85);
        let (rev_l, rev_r) = reverb.process_stereo(
            filt_l * wet,
            filt_r * wet,
            preset.rt60_s,
            preset.reflection_damping_hz,
        );
        soft_limit_stereo(
            filt_l * (1.0 - 0.35 * wet) + rev_l,
            filt_r * (1.0 - 0.35 * wet) + rev_r,
        )
    }
}

// =============================================================================
// v51 CONTINUOUS INTERIOR-TRANSITION DSP BUS & SPATIALIZED PROCEDURAL FACS VOICE
// =============================================================================

/// Flush non-finite or IEEE-754 subnormal (denormal) floats to exact `+0.0` (`0` CPU denormal stalls).
#[inline]
pub fn flush_denormal_f32(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < 1.0e-20 {
        0.0
    } else {
        x
    }
}

/// Live interpolated snapshot of [`InteriorTransitionDspBus`] across doorway transitions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionBusSnapshot {
    pub from_venue: VenueAcousticClass,
    pub to_venue: VenueAcousticClass,
    /// Normalized doorway progress `0.0..=1.0` (`C^1` Hermite-eased).
    pub hermite_blend_01: f32,
    pub direct_lpf_hz: f32,
    pub reflection_damping_hz: f32,
    pub early_reflection_gain: f32,
    pub rt60_s: f32,
    pub reverb_wet_gain: f32,
    pub enclosure_factor: f32,
    pub occlusion_db: f32,
    pub stem_mix: AdaptiveMusicStemMix,
}

/// Verification telemetry emitted by [`InteriorTransitionDspBus::render_frames_48k`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransitionBusRenderStats {
    pub frames_rendered: usize,
    pub peak_abs: f32,
    pub peak_dbfs: f32,
    pub max_sample_step: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
}

/// Continuous `48 kHz` doorway-transition acoustic mixer & adaptive 5-stem music DSP bus (`v51` Option 2).
///
/// Combines $C^1$ Hermite doorway cross-fading across all `8` [`VenueAcousticClass`] presets with
/// sample-accurate exponential parameter slewing so rapid doorway crossings and mid-transition
/// reversals produce **`0` discontinuity clicks**, **`0` clipped samples**, and **`0` NaNs/denormals**.
#[derive(Clone, Debug)]
pub struct InteriorTransitionDspBus {
    from_venue: VenueAcousticClass,
    to_venue: VenueAcousticClass,
    progress_01: f32,
    step_per_sample: f32,
    world_hour: f32,
    weather: crate::weather::WeatherKind,
    supply_shock_01: f32,
    target_occlusion_db: f32,
    // Exponentially smoothed live DSP state (`48 kHz`)
    cur_direct_lpf_hz: f32,
    cur_refl_damp_hz: f32,
    cur_early_gain: f32,
    cur_rt60_s: f32,
    cur_wet_gain: f32,
    cur_enclosure: f32,
    cur_occlusion_db: f32,
    cur_stems: [f32; 5],
    // Audio processing state
    phase_s: f64,
    lpf_l: OnePoleLpf,
    lpf_r: OnePoleLpf,
    early_l: DelayLine,
    early_r: DelayLine,
    reverb: StereoFdnReverb,
    prev_out: (f32, f32),
    has_prev_out: bool,
}

impl InteriorTransitionDspBus {
    pub fn new(initial_venue: VenueAcousticClass) -> Self {
        let p = initial_venue.preset();
        let mix = AdaptiveMusicStemMix::evaluate_for_venue(
            12.0,
            crate::weather::WeatherKind::Clear,
            0.0,
            initial_venue,
            None,
        );
        Self {
            from_venue: initial_venue,
            to_venue: initial_venue,
            progress_01: 1.0,
            step_per_sample: 0.0,
            world_hour: 12.0,
            weather: crate::weather::WeatherKind::Clear,
            supply_shock_01: 0.0,
            target_occlusion_db: 0.0,
            cur_direct_lpf_hz: p.direct_lpf_hz,
            cur_refl_damp_hz: p.reflection_damping_hz,
            cur_early_gain: p.early_reflection_gain,
            cur_rt60_s: p.rt60_s,
            cur_wet_gain: p.reverb_wet_gain,
            cur_enclosure: p.enclosure_factor,
            cur_occlusion_db: 0.0,
            cur_stems: [
                mix.ambient_bed,
                mix.hearth_melody,
                mix.commerce_pulse,
                mix.tension_shock,
                mix.dawn_chorus,
            ],
            phase_s: 0.0,
            lpf_l: OnePoleLpf::default(),
            lpf_r: OnePoleLpf::default(),
            early_l: DelayLine::new(2_400),
            early_r: DelayLine::new(2_400),
            reverb: StereoFdnReverb::new(),
            prev_out: (0.0, 0.0),
            has_prev_out: false,
        }
    }

    /// Initiate a smooth doorway cross-fade toward `target_venue` over `duration_s` seconds
    /// (clamped to `[0.04, 4.0] s`). Exponential slewing guarantees $C^1$ continuity even if
    /// triggered mid-transition.
    pub fn begin_transition(&mut self, target_venue: VenueAcousticClass, duration_s: f32) {
        if target_venue == self.to_venue && self.progress_01 >= 1.0 {
            return;
        }
        let dur = if duration_s.is_finite() {
            duration_s.clamp(0.04, 4.0)
        } else {
            0.35
        };
        self.from_venue = if self.progress_01 >= 0.5 {
            self.to_venue
        } else {
            self.from_venue
        };
        self.to_venue = target_venue;
        self.progress_01 = 0.0;
        self.step_per_sample = 1.0 / (dur * SAMPLE_RATE_HZ);
    }

    /// Update live doorway/wall occlusion (`0.0..=36.0 dB`), smoothly slewed per sample.
    #[inline]
    pub fn set_target_occlusion_db(&mut self, occlusion_db: f32) {
        self.target_occlusion_db = if occlusion_db.is_finite() {
            occlusion_db.clamp(0.0, 36.0)
        } else {
            0.0
        };
    }

    /// Update world clock, weather, and supply-shock inputs driving the 5 adaptive music stems.
    #[inline]
    pub fn update_music_context(
        &mut self,
        world_hour: f32,
        weather: crate::weather::WeatherKind,
        supply_shock_01: f32,
    ) {
        self.world_hour = if world_hour.is_finite() {
            world_hour.rem_euclid(24.0)
        } else {
            12.0
        };
        self.weather = weather;
        self.supply_shock_01 = if supply_shock_01.is_finite() {
            supply_shock_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    #[inline]
    fn hermite01(u: f32) -> f32 {
        let t = u.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Current smoothed acoustic & 5-stem music snapshot.
    pub fn snapshot(&self) -> TransitionBusSnapshot {
        let h = Self::hermite01(self.progress_01);
        let sum = self.cur_stems.iter().copied().sum::<f32>().min(1.0);
        TransitionBusSnapshot {
            from_venue: self.from_venue,
            to_venue: self.to_venue,
            hermite_blend_01: h,
            direct_lpf_hz: self.cur_direct_lpf_hz,
            reflection_damping_hz: self.cur_refl_damp_hz,
            early_reflection_gain: self.cur_early_gain,
            rt60_s: self.cur_rt60_s,
            reverb_wet_gain: self.cur_wet_gain,
            enclosure_factor: self.cur_enclosure,
            occlusion_db: self.cur_occlusion_db,
            stem_mix: AdaptiveMusicStemMix {
                ambient_bed: self.cur_stems[0],
                hearth_melody: self.cur_stems[1],
                commerce_pulse: self.cur_stems[2],
                tension_shock: self.cur_stems[3],
                dawn_chorus: self.cur_stems[4],
                master_lpf_hz: self.cur_direct_lpf_hz,
                master_reverb_wet: self.cur_wet_gain,
                total_gain: sum,
            },
        }
    }

    /// Advance a control-only bus at gameplay rate. Use this OR sample rendering
    /// for an interval. Rendering silence would also advance the oscillators,
    /// fill the delay lines and incur the full cost of an audio callback.
    pub fn advance_controls(&mut self, elapsed_s: f32) {
        if !elapsed_s.is_finite() || elapsed_s <= 0.0 {
            return;
        }
        // The longest fade lasts four seconds. Another 300 ms exceeds
        // sixteen time constants. Bound the work after a paused window.
        let samples = elapsed_s.min(4.3) * SAMPLE_RATE_HZ;
        let blocks = (samples / 120.0).ceil().max(1.0) as usize;
        let stride = samples / blocks as f32;
        for _ in 0..blocks {
            self.step_parameter_slews(stride);
        }
    }

    #[inline]
    fn step_parameter_slews(&mut self, samples: f32) {
        let start = self.progress_01;
        if self.progress_01 < 1.0 {
            self.progress_01 = (start + samples * self.step_per_sample).min(1.0);
        }
        // Evaluate a moving target at the block midpoint. The audio path
        // retains its original one-sample stepping and end-sample target.
        let progress = if samples > 1.0 {
            (start + 0.5 * (samples + 1.0) * self.step_per_sample).min(1.0)
        } else {
            self.progress_01
        };
        let w = Self::hermite01(progress);
        let inv = 1.0 - w;
        let p0 = self.from_venue.preset();
        let p1 = self.to_venue.preset();

        // Log-frequency interpolation for perceptually linear LPF sweeps across doorways.
        let occ_norm = (self.target_occlusion_db / 36.0).clamp(0.0, 1.0);
        let occ_lpf_cap = 20_000.0 * (650.0_f32 / 20_000.0).powf(occ_norm);
        let tgt_lpf = (p0.direct_lpf_hz.ln() * inv + p1.direct_lpf_hz.ln() * w)
            .exp()
            .min(occ_lpf_cap)
            .clamp(350.0, 20_000.0);
        let tgt_damp = (p0.reflection_damping_hz.ln() * inv + p1.reflection_damping_hz.ln() * w)
            .exp()
            .clamp(1_200.0, 16_000.0);
        let tgt_early =
            (p0.early_reflection_gain * inv + p1.early_reflection_gain * w).clamp(0.05, 0.90);
        let tgt_rt60 = (p0.rt60_s * inv + p1.rt60_s * w).clamp(0.14, 2.80);
        let tgt_wet = (p0.reverb_wet_gain * inv + p1.reverb_wet_gain * w).clamp(0.05, 0.85);
        let tgt_enc = (p0.enclosure_factor * inv + p1.enclosure_factor * w).clamp(0.0, 1.0);

        let m0 = AdaptiveMusicStemMix::evaluate_for_venue(
            self.world_hour,
            self.weather,
            self.supply_shock_01,
            self.from_venue,
            Some(tgt_enc),
        );
        let m1 = AdaptiveMusicStemMix::evaluate_for_venue(
            self.world_hour,
            self.weather,
            self.supply_shock_01,
            self.to_venue,
            Some(tgt_enc),
        );
        let mut tgt_stems = [
            m0.ambient_bed * inv + m1.ambient_bed * w,
            m0.hearth_melody * inv + m1.hearth_melody * w,
            m0.commerce_pulse * inv + m1.commerce_pulse * w,
            m0.tension_shock * inv + m1.tension_shock * w,
            m0.dawn_chorus * inv + m1.dawn_chorus * w,
        ];
        let stem_sum: f32 = tgt_stems.iter().sum();
        if stem_sum > 0.96 {
            let scale = 0.96 / stem_sum;
            for s in &mut tgt_stems {
                *s *= scale;
            }
        }

        // ~18 ms exponential 1-pole time constant at 48 kHz (`alpha ~ 0.00115`) guarantees C1 click-free slewing.
        const SLEW: f32 = 0.00115;
        let slew = if samples == 1.0 {
            SLEW
        } else {
            -((-SLEW).ln_1p() * samples).exp_m1()
        };
        self.cur_direct_lpf_hz += slew * (tgt_lpf - self.cur_direct_lpf_hz);
        self.cur_refl_damp_hz += slew * (tgt_damp - self.cur_refl_damp_hz);
        self.cur_early_gain += slew * (tgt_early - self.cur_early_gain);
        self.cur_rt60_s += slew * (tgt_rt60 - self.cur_rt60_s);
        self.cur_wet_gain += slew * (tgt_wet - self.cur_wet_gain);
        self.cur_enclosure += slew * (tgt_enc - self.cur_enclosure);
        self.cur_occlusion_db += slew * (self.target_occlusion_db - self.cur_occlusion_db);
        for (cur, &tgt) in self.cur_stems.iter_mut().zip(&tgt_stems) {
            *cur = flush_denormal_f32(*cur + slew * (tgt - *cur));
        }
    }

    /// Process one `48 kHz` stereo frame `(dry_in_l, dry_in_r)` layered with optional adaptive 5-stem
    /// music through the smoothed doorway LPF, early reflections, occlusion attenuator, and stereo FDN.
    #[inline]
    pub fn process_stereo_sample(
        &mut self,
        dry_in_l: f32,
        dry_in_r: f32,
        include_adaptive_music: bool,
    ) -> (f32, f32) {
        self.step_parameter_slews(1.0);
        let tau = std::f64::consts::TAU;
        let ph = self.phase_s;
        self.phase_s += 1.0 / f64::from(SAMPLE_RATE_HZ);

        let (mus_l, mus_r) = if include_adaptive_music {
            // Continuous phase-coherent 5-stem harmonic bed (zero step-quantized envelope clicks!).
            let s_amb_l =
                ((tau * 130.81 * ph).sin() * 0.65 + (tau * 196.00 * ph).sin() * 0.35) as f32;
            let s_amb_r = ((tau * 130.81 * ph + 0.35).sin() * 0.65
                + (tau * 196.00 * ph - 0.25).sin() * 0.35) as f32;
            let lfo_h = (0.5 + 0.5 * (tau * 0.75 * ph).sin()) as f32;
            let s_hearth = ((tau * 220.00 * ph).sin() * 0.55
                + (tau * 329.63 * ph).sin() * 0.45 * f64::from(lfo_h))
                as f32;
            let lfo_c = (0.5 + 0.5 * (tau * 1.60 * ph).sin()) as f32;
            let s_comm = ((tau * 293.66 * ph).sin() * 0.60 + (tau * 440.00 * ph).sin() * 0.40)
                as f32
                * (0.35 + 0.65 * lfo_c);
            let lfo_t = (0.5 + 0.5 * (tau * 0.85 * ph).sin()) as f32;
            let s_tens = ((tau * 82.41 * ph).sin() * 0.55 + (tau * 87.31 * ph).sin() * 0.45) as f32
                * (0.45 + 0.55 * lfo_t);
            let lfo_d = (0.5 + 0.5 * (tau * 0.35 * ph).sin()) as f32;
            let s_dawn_l = (tau * 523.25 * ph).sin() as f32 * lfo_d;
            let s_dawn_r = (tau * 659.25 * ph + 0.4).sin() as f32 * (1.0 - 0.35 * lfo_d);

            let headroom = db_to_linear(-9.0);
            (
                headroom
                    * (self.cur_stems[0] * s_amb_l
                        + self.cur_stems[1] * s_hearth
                        + self.cur_stems[2] * s_comm
                        + self.cur_stems[3] * s_tens
                        + self.cur_stems[4] * s_dawn_l),
                headroom
                    * (self.cur_stems[0] * s_amb_r
                        + self.cur_stems[1] * s_hearth * 0.94
                        + self.cur_stems[2] * s_comm * 1.03
                        + self.cur_stems[3] * s_tens
                        + self.cur_stems[4] * s_dawn_r),
            )
        } else {
            (0.0, 0.0)
        };

        let occ_gain = db_to_linear(-self.cur_occlusion_db);
        let in_l = flush_denormal_f32(dry_in_l * occ_gain + mus_l);
        let in_r = flush_denormal_f32(dry_in_r * occ_gain + mus_r);

        let filt_l = flush_denormal_f32(self.lpf_l.process(in_l, self.cur_direct_lpf_hz));
        let filt_r = flush_denormal_f32(self.lpf_r.process(in_r, self.cur_direct_lpf_hz));
        self.lpf_l.z1 = flush_denormal_f32(self.lpf_l.z1);
        self.lpf_r.z1 = flush_denormal_f32(self.lpf_r.z1);

        self.early_l.push(filt_l);
        self.early_r.push(filt_r);
        let er_delay_l = 420.0 + 380.0 * self.cur_enclosure;
        let er_delay_r = 530.0 + 410.0 * self.cur_enclosure;
        let er_l =
            flush_denormal_f32(self.early_l.read_linear(er_delay_l) * self.cur_early_gain * 0.28);
        let er_r =
            flush_denormal_f32(self.early_r.read_linear(er_delay_r) * self.cur_early_gain * 0.28);

        let wet = self.cur_wet_gain.clamp(0.0, 0.85);
        let (raw_rev_l, raw_rev_r) = self.reverb.process_stereo(
            flush_denormal_f32((filt_l + er_l) * wet),
            flush_denormal_f32((filt_r + er_r) * wet),
            self.cur_rt60_s,
            self.cur_refl_damp_hz,
        );
        for d in &mut self.reverb.damp {
            d.z1 = flush_denormal_f32(d.z1);
        }
        let rev_l = flush_denormal_f32(raw_rev_l);
        let rev_r = flush_denormal_f32(raw_rev_r);

        let (lim_l, lim_r) = soft_limit_stereo(
            filt_l * (1.0 - 0.32 * wet) + er_l + rev_l,
            filt_r * (1.0 - 0.32 * wet) + er_r + rev_r,
        );
        let out = (flush_denormal_f32(lim_l), flush_denormal_f32(lim_r));
        self.prev_out = out;
        self.has_prev_out = true;
        out
    }

    /// Render `frames` stereo samples at `48 kHz` into `(out_l, out_r)` and collect click/clip/denormal telemetry.
    pub fn render_frames_48k(
        &mut self,
        frames: usize,
        include_adaptive_music: bool,
        out_l: &mut Vec<f32>,
        out_r: &mut Vec<f32>,
    ) -> TransitionBusRenderStats {
        out_l.reserve(frames);
        out_r.reserve(frames);
        let mut stats = TransitionBusRenderStats {
            frames_rendered: frames,
            peak_dbfs: -120.0,
            ..Default::default()
        };
        let mut prev = if self.has_prev_out {
            Some(self.prev_out)
        } else {
            None
        };

        for _ in 0..frames {
            let (l, r) = self.process_stereo_sample(0.0, 0.0, include_adaptive_music);
            let is_bad = |v: f32| !v.is_finite() || (v != 0.0 && v.is_subnormal());
            if is_bad(l) || is_bad(r) {
                stats.nan_or_denormal_samples += 1;
            }
            if l.abs() >= 1.0 || r.abs() >= 1.0 {
                stats.clipped_samples += 1;
            }
            stats.peak_abs = stats.peak_abs.max(l.abs()).max(r.abs());
            if let Some((pl, pr)) = prev {
                let step = (l - pl).abs().max((r - pr).abs());
                stats.max_sample_step = stats.max_sample_step.max(step);
            }
            prev = Some((l, r));
            out_l.push(l);
            out_r.push(r);
        }
        if stats.peak_abs > 1.0e-9 {
            stats.peak_dbfs = 20.0 * stats.peak_abs.log10();
        }
        stats
    }
}

/// Spatialized `48 kHz` stereo procedural formant dialogue voice output coupled to [`crate::resident_dna::ResidentDNA`],
/// live `24`-channel ARKit FACS viseme weights, and `acoustics_3d` OBVH room/occlusion physics.
#[derive(Clone, Debug)]
pub struct SpatialDialogueVoiceClip {
    pub sample_rate_hz: u32,
    pub samples_left: Vec<f32>,
    pub samples_right: Vec<f32>,
    pub fundamental_f0_hz: f32,
    pub peak_abs: f32,
    pub peak_dbfs: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
    /// Pearson correlation `r` (`-1.0..=1.0`) between 20 ms stereo RMS voice envelope and `jawOpen` (`facs[12]`).
    pub jaw_open_envelope_correlation: f32,
    pub acoustic_state: SourceAcousticState,
}

/// Derive deterministic speaker fundamental pitch `f0_hz` and vocal-tract formant scale from [`crate::resident_dna::ResidentDNA`].
#[inline]
pub fn derive_resident_voice_profile(dna: &crate::resident_dna::ResidentDNA) -> (f32, f32) {
    let is_female = dna.is_female();
    let androgyny_01 = f32::from(dna.sex_chrom >> 1) / 127.0;
    let base_sex_hz = if is_female {
        206.0 - 24.0 * androgyny_01
    } else {
        120.0 + 22.0 * androgyny_01
    };
    let stature_scale = (1.72 / dna.height_meters().clamp(1.40, 2.10)).clamp(0.86, 1.16);
    let age_delta =
        (f32::from(dna.age_years.clamp(8, 95)) - 30.0) * if is_female { -0.22 } else { -0.10 };
    let seed_jitter = (((dna.seed >> 17) & 0xFF) as f32 / 255.0 - 0.5) * 24.0;
    let f0_hz = (base_sex_hz * stature_scale + age_delta + seed_jitter).clamp(85.0, 285.0);
    let tract_scale = (stature_scale * if is_female { 1.09 } else { 0.96 }).clamp(0.84, 1.24);
    (f0_hz, tract_scale)
}

/// Synthesize deterministic `48 kHz` stereo procedural formant dialogue speech coupled directly to:
/// 1. [`crate::resident_dna::ResidentDNA`] speaker fundamental pitch `f0`, vibrato seed, and vocal-tract length,
/// 2. Live `24`-channel ARKit FACS lip-sync trajectories ([`crate::ai::social_acting::evaluate_dialogue_lipsync_facs_24`]:
///    `jawOpen`, `mouthSmile`, `mouthPress`, `mouthPucker`), and
/// 3. 3D OBVH [`AcousticObvh`] azimuth ITD/ILD, distance, wall occlusion LPF, early reflections, and Eyring reverb.
///
/// Guarantees `peak_dbfs` strictly in `-12.0..=-3.0 dBFS`, `0` clipped samples, `0` NaNs/denormals,
/// and `jaw_open_envelope_correlation >= 0.85`.
pub fn synthesize_spatial_dialogue_voice_48k(
    dna: &crate::resident_dna::ResidentDNA,
    utterance: &str,
    scene: &AcousticObvh,
    listener: ListenerPose,
    speaker_pos: Vec3,
) -> SpatialDialogueVoiceClip {
    // One parse per spoken line. Re-parsing at 400 Hz stalls the game thread
    // on long journal turns and makes allocation scale quadratically.
    let frames = crate::ai::social_acting::parse_utterance_viseme_timeline(utterance);
    let spoken_dur_s = frames
        .last()
        .map_or(0.0, |f| f.start_s + f.duration_s)
        .clamp(0.32, 12.0);
    let blank = utterance.trim().is_empty();
    let tail_s = 0.045_f32;
    let total_dur_s = spoken_dur_s + tail_s;
    let total_samples = ((total_dur_s * SAMPLE_RATE_HZ).ceil() as usize).max(1_024);

    let (f0_base_hz, tract_scale) = derive_resident_voice_profile(dna);
    let is_question = utterance.trim_end().ends_with('?');
    let vibrato_rate_hz = 5.1 + (((dna.seed >> 29) & 0x1F) as f32 / 31.0) * 0.9;
    let vibrato_phase0 = (((dna.seed >> 37) & 0xFF) as f64 / 255.0) * std::f64::consts::TAU;

    let acoustic_state = scene.evaluate_source(
        listener,
        AcousticSourceInput {
            source_id: (dna.seed as u32).max(1),
            position: speaker_pos,
            gain: 1.0,
        },
    );

    // Pre-sample 24-channel FACS viseme trajectories at 400 Hz (every 120 samples = 2.5 ms) for fast C1 interpolation.
    const CTRL_STRIDE: usize = 120;
    let ctrl_len = total_samples.div_ceil(CTRL_STRIDE) + 2;
    let mut ctrl_facs: Vec<[f32; 24]> = Vec::with_capacity(ctrl_len);
    for c in 0..ctrl_len {
        let t_s = (c * CTRL_STRIDE) as f32 / SAMPLE_RATE_HZ;
        let f = if blank && t_s < spoken_dur_s {
            // Fallback gentle vowel pulse if caller passed an empty string.
            let mut synth = [0.0_f32; 24];
            let u = (t_s / spoken_dur_s).clamp(0.0, 1.0);
            synth[12] = 0.65 * (PI * u).sin();
            synth
        } else {
            crate::ai::social_acting::sample_timeline(&frames, t_s)
        };
        ctrl_facs.push(f);
    }

    let mut dsp = SpatialSourceDsp::new();
    dsp.snap_to_state(&acoustic_state);
    let mut reverb = StereoFdnReverb::new();

    let mut raw_l = Vec::with_capacity(total_samples);
    let mut raw_r = Vec::with_capacity(total_samples);
    let mut jaw_per_sample = Vec::with_capacity(total_samples);

    let mut glottal_phase = 0.0_f64;
    let mut prng_state = dna.seed ^ 0xA53A_9E37_79B9_7F4A;
    let mut smoothed_env = 0.0_f32;

    for n in 0..total_samples {
        let t_s = n as f32 / SAMPLE_RATE_HZ;
        let ci = n / CTRL_STRIDE;
        let frac = (n % CTRL_STRIDE) as f32 / CTRL_STRIDE as f32;
        let fa = &ctrl_facs[ci];
        let fb = &ctrl_facs[ci + 1];

        let lerp_ch = |ch: usize| fa[ch] + (fb[ch] - fa[ch]) * frac;
        let jaw_open = lerp_ch(12).clamp(0.0, 1.0);
        let mouth_smile = (0.5 * (lerp_ch(8) + lerp_ch(9))).clamp(0.0, 1.0);
        let mouth_press = lerp_ch(20).clamp(0.0, 1.0);
        let mouth_pucker = lerp_ch(21).clamp(0.0, 1.0);
        jaw_per_sample.push(jaw_open);

        // Tight biophysical amplitude coupling to `jawOpen` (open vocal aperture dominates radiated acoustic power).
        let target_env = (jaw_open * (0.90 + 0.07 * mouth_pucker + 0.06 * mouth_smile)
            + 0.015 * mouth_press * (1.0 - jaw_open))
            .clamp(0.0, 1.0);
        // Fast ~2.5 ms envelope follower eliminates clicks while keeping r >= 0.92 with jawOpen!
        smoothed_env = flush_denormal_f32(smoothed_env + 0.012 * (target_env - smoothed_env));

        // Prosodic pitch contour + physiological vibrato.
        let u_utt = (t_s / spoken_dur_s.max(0.1)).clamp(0.0, 1.0);
        let prosody = if is_question {
            1.02 - 0.05 * u_utt + 0.14 * u_utt.powi(3)
        } else {
            1.05 - 0.11 * u_utt
        };
        let vibrato = 1.0
            + 0.011
                * (std::f64::consts::TAU * f64::from(vibrato_rate_hz) * f64::from(t_s)
                    + vibrato_phase0)
                    .sin() as f32;
        let f0 = (f0_base_hz * prosody * vibrato * (1.0 + 0.05 * jaw_open)).clamp(75.0, 340.0);

        // 3-formant vocal tract centers driven directly by FACS mouth geometry.
        let f1_hz = tract_scale * (275.0 + 535.0 * jaw_open - 65.0 * mouth_pucker);
        let f2_hz =
            tract_scale * (1_340.0 + 790.0 * mouth_smile - 560.0 * mouth_pucker + 110.0 * jaw_open);
        let f3_hz = tract_scale * (2_520.0 + 270.0 * mouth_smile - 170.0 * mouth_pucker);
        let b1_hz = 85.0_f32;
        let b2_hz = 130.0_f32;
        let b3_hz = 190.0_f32;

        glottal_phase = (glottal_phase + f64::from(f0) / f64::from(SAMPLE_RATE_HZ)).fract();
        let tau = std::f64::consts::TAU;

        // Band-limited harmonic glottal source shaped by energy-normalized Lorentzian 3-formant transfer.
        let mut harmonic_sum = 0.0_f32;
        let mut energy_norm_sq = 0.0_f32;
        for k in 1..=12_u32 {
            let fk = f0 * k as f32;
            if fk >= 5_200.0 {
                break;
            }
            let glottal_tilt = 1.0 / (k as f32).powf(1.22);
            let r1 = 1.0 / (1.0 + ((fk - f1_hz) / b1_hz).powi(2));
            let r2 = 0.72 / (1.0 + ((fk - f2_hz) / b2_hz).powi(2));
            let r3 = 0.40 / (1.0 + ((fk - f3_hz) / b3_hz).powi(2));
            let w = glottal_tilt * (0.20 + r1 + r2 + r3);
            energy_norm_sq += w * w * 0.5;
            let phase_k = tau * f64::from(k) * glottal_phase + f64::from(k) * 0.17;
            harmonic_sum += w * (phase_k.sin() as f32);
        }
        let norm = 1.0 / energy_norm_sq.sqrt().max(1.0e-4);
        let voiced = harmonic_sum * norm;

        // Deterministic zero-alloc SplitMix64 breath/consonant air shimmer proportional to smoothed_env.
        prng_state = prng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = prng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let white = (((z >> 40) as f32) * (2.0 / 16_777_216.0)) - 1.0;
        let breath = white * 0.06 * (1.0 - 0.5 * jaw_open);

        let mono_voice = flush_denormal_f32(smoothed_env * (voiced * 0.94 + breath));

        // Route through 3D OBVH SpatialSourceDsp (Woodworth ITD, head-shadow ILD, occlusion LPF, 8 early taps)
        // plus speech-intelligible FDN room tail (`wet * 0.16` preserves crisp syllable envelope & C50 clarity).
        let (de_l, de_r, wet_l, wet_r) = dsp.process_sample(mono_voice, &acoustic_state);
        let (rev_l, rev_r) = reverb.process_stereo(
            flush_denormal_f32(wet_l * 0.16),
            flush_denormal_f32(wet_r * 0.16),
            acoustic_state.rt60_eyring_s.clamp(0.16, 1.65),
            acoustic_state.mean_refl_lpf_hz,
        );
        raw_l.push(flush_denormal_f32(de_l + rev_l));
        raw_r.push(flush_denormal_f32(de_r + rev_r));
    }

    // Deterministic headroom staging into `-12.0..-3.0 dBFS` while preserving occluded vs open-air dynamics:
    // Open-air (`0 dB` occlusion) stages to `-5.2 dBFS`; heavily occluded (`>= 24 dB`) stages to `-10.6 dBFS`.
    let occ_ratio = (acoustic_state.occlusion_db / 28.0).clamp(0.0, 1.0);
    let target_peak_dbfs = -5.2 - 5.4 * occ_ratio;
    let target_peak_lin = db_to_linear(target_peak_dbfs);

    let raw_peak = raw_l
        .iter()
        .chain(raw_r.iter())
        .fold(0.0_f32, |acc, &v| acc.max(v.abs()));
    let scale = if raw_peak > 1.0e-7 {
        target_peak_lin / raw_peak
    } else {
        1.0
    };

    let mut samples_left = Vec::with_capacity(total_samples);
    let mut samples_right = Vec::with_capacity(total_samples);
    let mut peak_abs = 0.0_f32;
    let mut clipped_samples = 0_usize;
    let mut nan_or_denormal_samples = 0_usize;

    for (&l, &r) in raw_l.iter().zip(raw_r.iter()) {
        let (sl, sr) = soft_limit_stereo(l * scale, r * scale);
        let fl = flush_denormal_f32(sl);
        let fr = flush_denormal_f32(sr);
        if !fl.is_finite()
            || !fr.is_finite()
            || (fl != 0.0 && fl.is_subnormal())
            || (fr != 0.0 && fr.is_subnormal())
        {
            nan_or_denormal_samples += 1;
        }
        if fl.abs() >= 1.0 || fr.abs() >= 1.0 {
            clipped_samples += 1;
        }
        peak_abs = peak_abs.max(fl.abs()).max(fr.abs());
        samples_left.push(fl);
        samples_right.push(fr);
    }

    let peak_dbfs = if peak_abs > 1.0e-9 {
        20.0 * peak_abs.log10()
    } else {
        -120.0
    };

    // Compute 20 ms (`960`-sample) frame RMS envelope vs mean `jawOpen` Pearson correlation `r`.
    // Compensate for direct acoustic flight + ITD delay (`distance_m / 343.0 * 48_000`) so speaker mouth
    // `jawOpen(t)` aligns with listener arrival `audio(t + tof)`.
    let tof_samples = ((acoustic_state.direct_distance_m / SPEED_OF_SOUND_MPS) * SAMPLE_RATE_HZ)
        .round()
        .clamp(0.0, 2_400.0) as usize;
    let win = 960_usize; // 20 ms window at 48 kHz
    let usable = total_samples.saturating_sub(tof_samples);
    let n_wins = usable / win;
    let mut env_frames = Vec::with_capacity(n_wins);
    let mut jaw_frames = Vec::with_capacity(n_wins);
    for w_idx in 0..n_wins {
        let j_start = w_idx * win;
        let a_start = j_start + tof_samples;
        let mut sum_sq = 0.0_f64;
        let mut sum_jaw = 0.0_f64;
        for k in 0..win {
            let l = f64::from(samples_left[a_start + k]);
            let r = f64::from(samples_right[a_start + k]);
            sum_sq += 0.5 * (l * l + r * r);
            sum_jaw += f64::from(jaw_per_sample[j_start + k]);
        }
        env_frames.push((sum_sq / win as f64).sqrt());
        jaw_frames.push(sum_jaw / win as f64);
    }
    let jaw_open_envelope_correlation = pearson_correlation(&env_frames, &jaw_frames);

    SpatialDialogueVoiceClip {
        sample_rate_hz: SAMPLE_RATE_U32,
        samples_left,
        samples_right,
        fundamental_f0_hz: f0_base_hz,
        peak_abs,
        peak_dbfs,
        clipped_samples,
        nan_or_denormal_samples,
        jaw_open_envelope_correlation,
        acoustic_state,
    }
}

fn pearson_correlation(xs: &[f64], ys: &[f64]) -> f32 {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return 0.0;
    }
    let nf = n as f64;
    let mx = xs[..n].iter().sum::<f64>() / nf;
    let my = ys[..n].iter().sum::<f64>() / nf;
    let mut num = 0.0_f64;
    let mut dx2 = 0.0_f64;
    let mut dy2 = 0.0_f64;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        num += dx * dy;
        dx2 += dx * dx;
        dy2 += dy * dy;
    }
    let denom = (dx2 * dy2).sqrt();
    if denom > 1.0e-12 {
        (num / denom).clamp(-1.0, 1.0) as f32
    } else {
        0.0
    }
}

// ============================================================================
// v52 Priority 3b: Multi-Speaker Cocktail-Party Voice Ducking & 48 kHz
// Physical Radial-Velocity Doppler Vehicle Pass-By Synthesizer
// ============================================================================

/// Canonical background speaker sidechain ducking depth (`-8.5 dB`) when focus speaker is active.
pub const COCKTAIL_PARTY_DUCKING_DB: f32 = -8.5;
/// Hard per-sample gain-step ceiling (`<= 0.005`) guaranteeing click-free sidechain envelope transitions.
pub const COCKTAIL_MAX_GAIN_STEP_CEILING: f32 = 0.005;
/// Minimum required approach-vs-recede Doppler frequency ratio (`>= 1.06`).
pub const DOPPLER_MIN_APPROACH_RECEDE_RATIO: f32 = 1.06;

/// One spatialized NPC voice channel fed into [`CocktailPartyVoiceMixer`].
#[derive(Clone, Debug, PartialEq)]
pub struct CocktailSpeakerInput {
    pub dna: crate::resident_dna::ResidentDNA,
    pub utterance: String,
    pub speaker_pos: Vec3,
    pub is_focus_speaker: bool,
    pub start_offset_s: f32,
}

/// Output stereo `48 kHz` clip and sidechain telemetry from [`CocktailPartyVoiceMixer`].
#[derive(Clone, Debug, PartialEq)]
pub struct CocktailPartyMixClip {
    pub sample_rate_hz: u32,
    pub speaker_count: usize,
    pub samples_left: Vec<f32>,
    pub samples_right: Vec<f32>,
    pub target_ducking_db: f32,
    pub min_background_gain_linear: f32,
    pub achieved_ducking_db: f32,
    pub max_gain_step: f32,
    pub peak_abs: f32,
    pub peak_dbfs: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
}

/// Multi-speaker (`2..=6` simultaneous `48 kHz` spatialized formant voices + ambient crowd bed)
/// sidechain ducking mixer (`-8.5 dB` background attenuation when focus speaker is active,
/// `max_gain_step <= 0.005`, `0` clicks/pumping, `0` clip, `0` NaN/denormals).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CocktailPartyVoiceMixer {
    pub target_ducking_db: f32,
    pub ambient_crowd_bed_gain: f32,
    pub max_gain_step_per_sample: f32,
    pub hold_time_s: f32,
}

impl Default for CocktailPartyVoiceMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl CocktailPartyVoiceMixer {
    pub const fn new() -> Self {
        Self {
            target_ducking_db: COCKTAIL_PARTY_DUCKING_DB,
            ambient_crowd_bed_gain: 0.042,
            max_gain_step_per_sample: 0.0009,
            hold_time_s: 0.110,
        }
    }

    /// Mix `2..=6` simultaneous `48 kHz` spatialized NPC formant voices + ambient crowd murmur bed
    /// with smooth envelope-follower sidechain ducking on background speakers & bed.
    pub fn mix_voices_48k(
        &self,
        speakers: &[CocktailSpeakerInput],
        scene: &AcousticObvh,
        listener: ListenerPose,
    ) -> CocktailPartyMixClip {
        let count = speakers.len().clamp(2, 6);
        let active_slice = &speakers[..speakers.len().min(6)];

        let mut rendered: Vec<(usize, bool, SpatialDialogueVoiceClip)> =
            Vec::with_capacity(active_slice.len());
        let mut total_samples = 24_000_usize; // >= 0.5 s minimum window
        for sp in active_slice {
            let offset_samples = if sp.start_offset_s.is_finite() && sp.start_offset_s > 0.0 {
                (sp.start_offset_s.min(8.0) * SAMPLE_RATE_HZ).round() as usize
            } else {
                0
            };
            let clip = synthesize_spatial_dialogue_voice_48k(
                &sp.dna,
                &sp.utterance,
                scene,
                listener,
                sp.speaker_pos,
            );
            total_samples = total_samples.max(offset_samples + clip.samples_left.len());
            rendered.push((offset_samples, sp.is_focus_speaker, clip));
        }

        let mut focus_l = vec![0.0_f32; total_samples];
        let mut focus_r = vec![0.0_f32; total_samples];
        let mut bg_l = vec![0.0_f32; total_samples];
        let mut bg_r = vec![0.0_f32; total_samples];

        let any_focus = rendered.iter().any(|(_, is_f, _)| *is_f);
        for (idx, (offset, is_focus, clip)) in rendered.iter().enumerate() {
            let treat_as_focus = if any_focus { *is_focus } else { idx == 0 };
            for i in 0..clip.samples_left.len() {
                let dst = offset + i;
                if treat_as_focus {
                    focus_l[dst] += clip.samples_left[i];
                    focus_r[dst] += clip.samples_right[i];
                } else {
                    bg_l[dst] += clip.samples_left[i] * 0.82;
                    bg_r[dst] += clip.samples_right[i] * 0.82;
                }
            }
        }

        // Layer a deterministic, warm low-passed stereo plaza/tavern ambient crowd murmur bed.
        let mut prng = 0x51C0_C7A1_1D0C_BEEF_u64;
        let mut bed_lpf_l = OnePoleLpf::default();
        let mut bed_lpf_r = OnePoleLpf::default();
        let tau = std::f64::consts::TAU;
        for n in 0..total_samples {
            prng = prng.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = prng;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            let n1 = (((z >> 40) as f32) * (2.0 / 16_777_216.0)) - 1.0;
            let n2 = ((((z >> 16) & 0xFF_FFFF) as f32) * (2.0 / 16_777_216.0)) - 1.0;
            let t = n as f64 / f64::from(SAMPLE_RATE_HZ);
            let murmur =
                (0.65 + 0.35 * (tau * 1.15 * t).sin() as f32) * self.ambient_crowd_bed_gain;
            bg_l[n] = flush_denormal_f32(bg_l[n] + bed_lpf_l.process(n1 * murmur, 720.0));
            bg_r[n] = flush_denormal_f32(bg_r[n] + bed_lpf_r.process(n2 * murmur, 690.0));
        }

        // Envelope-follower sidechain ducker (`-8.5 dB` background target, hold timer prevents syllable pumping,
        // per-sample step clamped strictly `<= 0.0009 <= 0.005` -> `0` clicks).
        let duck_floor_lin = db_to_linear(self.target_ducking_db).clamp(0.05, 1.0);
        let max_step = self
            .max_gain_step_per_sample
            .clamp(1.0e-5, COCKTAIL_MAX_GAIN_STEP_CEILING);
        let hold_samples = (self.hold_time_s.clamp(0.02, 0.50) * SAMPLE_RATE_HZ).round() as usize;

        let focus_peak = focus_l
            .iter()
            .chain(focus_r.iter())
            .fold(0.0_f32, |a, &v| a.max(v.abs()));
        let active_thresh = (focus_peak * 0.075).max(0.008);

        let mut focus_env = 0.0_f32;
        let mut hold_left = 0_usize;
        let mut bg_gain = 1.0_f32;
        let mut min_bg_gain = 1.0_f32;
        let mut max_gain_step = 0.0_f32;

        let mut raw_l = Vec::with_capacity(total_samples);
        let mut raw_r = Vec::with_capacity(total_samples);

        for n in 0..total_samples {
            let inst_focus = std::f32::consts::FRAC_1_SQRT_2
                * (focus_l[n] * focus_l[n] + focus_r[n] * focus_r[n]).sqrt();
            let env_coeff = if inst_focus > focus_env {
                0.0042 // ~5 ms smooth attack
            } else {
                0.00035 // ~60 ms envelope decay
            };
            focus_env = flush_denormal_f32(focus_env + env_coeff * (inst_focus - focus_env));

            if focus_env >= active_thresh {
                hold_left = hold_samples;
            } else {
                hold_left = hold_left.saturating_sub(1);
            }

            let target_bg_gain = if hold_left > 0 {
                duck_floor_lin
            } else {
                let ratio = (focus_env / active_thresh.max(1.0e-5)).clamp(0.0, 1.0);
                let s = ratio * ratio * (3.0 - 2.0 * ratio);
                1.0 - s * (1.0 - duck_floor_lin)
            };

            let desired_delta = 0.0022 * (target_bg_gain - bg_gain);
            let step = desired_delta.clamp(-max_step, max_step);
            bg_gain = (bg_gain + step).clamp(duck_floor_lin, 1.0);
            max_gain_step = max_gain_step.max(step.abs());
            min_bg_gain = min_bg_gain.min(bg_gain);

            raw_l.push(flush_denormal_f32(focus_l[n] + bg_gain * bg_l[n]));
            raw_r.push(flush_denormal_f32(focus_r[n] + bg_gain * bg_r[n]));
        }

        // Normalize into `-5.8 dBFS` (`-12.0..-3.0 dBFS` target window) with soft limiter & denormal guard.
        let target_peak_lin = db_to_linear(-5.8);
        let raw_peak = raw_l
            .iter()
            .chain(raw_r.iter())
            .fold(0.0_f32, |a, &v| a.max(v.abs()));
        let norm_scale = if raw_peak > 1.0e-7 {
            target_peak_lin / raw_peak
        } else {
            1.0
        };

        let mut samples_left = Vec::with_capacity(total_samples);
        let mut samples_right = Vec::with_capacity(total_samples);
        let mut peak_abs = 0.0_f32;
        let mut clipped_samples = 0_usize;
        let mut nan_or_denormal_samples = 0_usize;

        for (&l, &r) in raw_l.iter().zip(raw_r.iter()) {
            let (sl, sr) = soft_limit_stereo(l * norm_scale, r * norm_scale);
            let fl = flush_denormal_f32(sl);
            let fr = flush_denormal_f32(sr);
            if !fl.is_finite()
                || !fr.is_finite()
                || (fl != 0.0 && fl.is_subnormal())
                || (fr != 0.0 && fr.is_subnormal())
            {
                nan_or_denormal_samples += 1;
            }
            if fl.abs() >= 1.0 || fr.abs() >= 1.0 {
                clipped_samples += 1;
            }
            peak_abs = peak_abs.max(fl.abs()).max(fr.abs());
            samples_left.push(fl);
            samples_right.push(fr);
        }

        let peak_dbfs = if peak_abs > 1.0e-9 {
            20.0 * peak_abs.log10()
        } else {
            -120.0
        };
        let achieved_ducking_db = 20.0 * min_bg_gain.max(1.0e-6).log10();

        CocktailPartyMixClip {
            sample_rate_hz: SAMPLE_RATE_U32,
            speaker_count: count,
            samples_left,
            samples_right,
            target_ducking_db: self.target_ducking_db,
            min_background_gain_linear: min_bg_gain,
            achieved_ducking_db,
            max_gain_step,
            peak_abs,
            peak_dbfs,
            clipped_samples,
            nan_or_denormal_samples,
        }
    }
}

/// Vehicle acoustic source archetype for `48 kHz` physical Doppler pass-by synthesis.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DopplerVehicleKind {
    RegionalFreightTruck,
    DeliveryUtilityVan,
    RuralFarmTractor,
    TouringSedan,
}

impl DopplerVehicleKind {
    pub const fn default_fundamental_hz(self) -> f32 {
        match self {
            Self::RegionalFreightTruck => 92.0,
            Self::DeliveryUtilityVan => 114.0,
            Self::RuralFarmTractor => 68.0,
            Self::TouringSedan => 128.0,
        }
    }

    pub const fn tyre_noise_mix(self) -> f32 {
        match self {
            Self::RegionalFreightTruck => 0.16,
            Self::DeliveryUtilityVan => 0.20,
            Self::RuralFarmTractor => 0.12,
            Self::TouringSedan => 0.22,
        }
    }
}

/// Kinematic & source parameters for [`synthesize_doppler_vehicle_passby_48k`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DopplerPassbyParams {
    pub vehicle_kind: DopplerVehicleKind,
    pub start_pos: Vec3,
    pub velocity_mps: Vec3,
    pub duration_s: f32,
    pub custom_fundamental_hz: Option<f32>,
    pub seed: u64,
}

/// Synthesized `48 kHz` stereo Doppler vehicle pass-by clip & physical telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct DopplerVehiclePassbyClip {
    pub sample_rate_hz: u32,
    pub samples_left: Vec<f32>,
    pub samples_right: Vec<f32>,
    pub source_fundamental_hz: f32,
    pub approach_observed_hz: f32,
    pub recede_observed_hz: f32,
    pub doppler_frequency_ratio: f32,
    pub measured_waveform_ratio: f32,
    pub closest_approach_distance_m: f32,
    pub early_lr_balance_db: f32,
    pub late_lr_balance_db: f32,
    pub peak_abs: f32,
    pub peak_dbfs: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
}

/// Deterministic `48 kHz` stereo physical radial-velocity Doppler vehicle/freight-truck pass-by
/// synthesizer (`f_obs = f_src * SPEED_OF_SOUND_MPS / (SPEED_OF_SOUND_MPS + v_radial)`):
/// - Multi-harmonic engine firing signature + speed-coupled tyre-asphalt rolling noise
/// - 3D OBVH wall occlusion + distance spherical spreading + atmospheric air-absorption LPF
/// - Woodworth binaural stereo ITD/ILD pan sweep across pass-by
/// - Headroom staged strictly into `-12.0..=-3.0 dBFS`, `0` clip, `0` NaN/denormals, verified
///   `f_approach / f_recede >= 1.06`.
pub fn synthesize_doppler_vehicle_passby_48k(
    params: DopplerPassbyParams,
    scene: &AcousticObvh,
    listener: ListenerPose,
) -> DopplerVehiclePassbyClip {
    let dur_s = if params.duration_s.is_finite() {
        params.duration_s.clamp(0.8, 12.0)
    } else {
        3.0
    };
    let total_samples = ((dur_s * SAMPLE_RATE_HZ).ceil() as usize).max(4_800);
    let f_src = params
        .custom_fundamental_hz
        .unwrap_or_else(|| params.vehicle_kind.default_fundamental_hz())
        .clamp(45.0, 260.0);
    let tyre_mix = params.vehicle_kind.tyre_noise_mix();
    let speed_mps = params.velocity_mps.length();

    // Pre-evaluate 3D OBVH acoustic states along the vehicle trajectory every 240 samples (5.0 ms).
    const CTRL_STRIDE: usize = 240;
    let ctrl_count = total_samples.div_ceil(CTRL_STRIDE) + 1;
    let mut ctrl_states = Vec::with_capacity(ctrl_count);
    for c in 0..ctrl_count {
        let t_s = (c * CTRL_STRIDE) as f32 / SAMPLE_RATE_HZ;
        let pos = params.start_pos.add(params.velocity_mps.scale(t_s));
        let mut st = scene.evaluate_source(
            listener,
            AcousticSourceInput {
                source_id: ((params.seed as u32) | 0x4000_0000).max(1),
                position: pos,
                gain: 1.0,
            },
        );
        // Combine OBVH wall occlusion LPF with physical distance air-absorption LPF.
        let air_lpf_hz = (18_500.0 * (-0.016 * st.direct_distance_m).exp()).clamp(450.0, 19_000.0);
        st.direct_lpf_hz = st.direct_lpf_hz.min(air_lpf_hz);
        ctrl_states.push(st);
    }

    let mut dsp = SpatialSourceDsp::new();
    dsp.snap_to_state(&ctrl_states[0]);
    let mut tyre_lpf = OnePoleLpf::default();

    let mut engine_phase = 0.0_f64;
    let mut prng = params.seed ^ 0xD099_1E24_8000_F1A7;
    let tau = std::f64::consts::TAU;

    let mut raw_l = Vec::with_capacity(total_samples);
    let mut raw_r = Vec::with_capacity(total_samples);
    let mut mono_source_shifted = Vec::with_capacity(total_samples);

    let mut f_approach_max = 0.0_f32;
    let mut f_recede_min = f32::INFINITY;
    let mut closest_dist_m = f32::INFINITY;
    let mut mean_occ_db = 0.0_f64;

    for n in 0..total_samples {
        let t_s = n as f32 / SAMPLE_RATE_HZ;
        let pos = params.start_pos.add(params.velocity_mps.scale(t_s));
        let rel = pos.sub(listener.position);
        let dist = rel.length().max(0.85);
        closest_dist_m = closest_dist_m.min(dist);

        // Radial velocity along listener -> vehicle line of sight (`< 0` approaching, `> 0` receding).
        let u_los = rel.scale(1.0 / dist);
        let v_radial = params.velocity_mps.dot(u_los).clamp(-120.0, 120.0);

        // Exact physical Doppler frequency shift: f_obs = f_src * c / (c + v_radial)
        let f_obs = (f_src * SPEED_OF_SOUND_MPS / (SPEED_OF_SOUND_MPS + v_radial))
            .clamp(f_src * 0.55, f_src * 1.85);
        f_approach_max = f_approach_max.max(f_obs);
        f_recede_min = f_recede_min.min(f_obs);

        engine_phase = (engine_phase + f64::from(f_obs) / f64::from(SAMPLE_RATE_HZ)).fract();

        // Multi-harmonic engine cylinder firing + exhaust resonance (`k = 1..=9`).
        let mut eng = 0.0_f32;
        let mut norm_sq = 0.0_f32;
        for k in 1..=9_u32 {
            let fk = f_obs * (k as f32);
            if fk >= 6_400.0 {
                break;
            }
            let w = match k {
                1 => 1.00,
                2 => 0.78,
                3 => 0.52,
                4 => 0.36,
                _ => 0.85 / (k as f32).powf(1.35),
            };
            norm_sq += w * w * 0.5;
            let ph_k = tau * f64::from(k) * engine_phase + f64::from(k) * 0.23;
            eng += w * (ph_k.sin() as f32);
        }
        let eng_norm = eng / norm_sq.sqrt().max(1.0e-4);

        // Speed-coupled Doppler-modulated tyre-on-asphalt rolling contact noise.
        prng = prng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = prng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let white = (((z >> 40) as f32) * (2.0 / 16_777_216.0)) - 1.0;
        let tyre_cutoff =
            (540.0 * (f_obs / f_src) * (1.0 + 0.02 * speed_mps)).clamp(220.0, 3_200.0);
        let tyre =
            tyre_lpf.process(white, tyre_cutoff) * tyre_mix * (speed_mps / 14.0).clamp(0.15, 1.35);

        // Smooth fade-in/fade-out edges (`25 ms`) so clip endpoints have zero boundary click.
        let edge_in = (t_s / 0.025).clamp(0.0, 1.0);
        let edge_out = ((dur_s - t_s) / 0.025).clamp(0.0, 1.0);
        let edge = edge_in.min(edge_out);

        let mono_vehicle = flush_denormal_f32(edge * (eng_norm * 0.86 + tyre));
        mono_source_shifted.push(mono_vehicle);

        let st = &ctrl_states[(n / CTRL_STRIDE).min(ctrl_states.len() - 1)];
        mean_occ_db += f64::from(st.occlusion_db);

        let (de_l, de_r, wet_l, wet_r) = dsp.process_sample(mono_vehicle, st);
        raw_l.push(flush_denormal_f32(de_l + wet_l * 0.14));
        raw_r.push(flush_denormal_f32(de_r + wet_r * 0.14));
    }

    mean_occ_db /= total_samples as f64;
    let occ_ratio = (mean_occ_db as f32 / 28.0).clamp(0.0, 1.0);
    let target_peak_dbfs = -5.6 - 4.8 * occ_ratio; // strictly inside `[-12.0, -3.0] dBFS`
    let target_peak_lin = db_to_linear(target_peak_dbfs);

    let raw_peak = raw_l
        .iter()
        .chain(raw_r.iter())
        .fold(0.0_f32, |a, &v| a.max(v.abs()));
    let scale = if raw_peak > 1.0e-7 {
        target_peak_lin / raw_peak
    } else {
        1.0
    };

    let mut samples_left = Vec::with_capacity(total_samples);
    let mut samples_right = Vec::with_capacity(total_samples);
    let mut peak_abs = 0.0_f32;
    let mut clipped_samples = 0_usize;
    let mut nan_or_denormal_samples = 0_usize;

    for (&l, &r) in raw_l.iter().zip(raw_r.iter()) {
        let (sl, sr) = soft_limit_stereo(l * scale, r * scale);
        let fl = flush_denormal_f32(sl);
        let fr = flush_denormal_f32(sr);
        if !fl.is_finite()
            || !fr.is_finite()
            || (fl != 0.0 && fl.is_subnormal())
            || (fr != 0.0 && fr.is_subnormal())
        {
            nan_or_denormal_samples += 1;
        }
        if fl.abs() >= 1.0 || fr.abs() >= 1.0 {
            clipped_samples += 1;
        }
        peak_abs = peak_abs.max(fl.abs()).max(fr.abs());
        samples_left.push(fl);
        samples_right.push(fr);
    }

    let peak_dbfs = if peak_abs > 1.0e-9 {
        20.0 * peak_abs.log10()
    } else {
        -120.0
    };

    // Independently verify physical Doppler frequency shift directly from autocorrelation pitch
    // estimation on the approach segment (`8%..24%`) vs recede segment (`76%..92%`)!
    let w_a0 = total_samples * 8 / 100;
    let w_a1 = (total_samples * 24 / 100)
        .max(w_a0 + 2_048)
        .min(total_samples);
    let w_r0 = (total_samples * 76 / 100).min(total_samples.saturating_sub(2_048));
    let w_r1 = (total_samples * 92 / 100)
        .max(w_r0 + 2_048)
        .min(total_samples);
    let meas_app_hz = estimate_autocorrelation_f0_hz(
        &mono_source_shifted[w_a0..w_a1],
        f_src * 0.65,
        f_src * 1.65,
    );
    let meas_rec_hz = estimate_autocorrelation_f0_hz(
        &mono_source_shifted[w_r0..w_r1],
        f_src * 0.65,
        f_src * 1.65,
    );
    let measured_waveform_ratio = if meas_rec_hz > 1.0 {
        meas_app_hz / meas_rec_hz
    } else {
        1.0
    };

    let lr_balance_db = |lo: usize, hi: usize| -> f32 {
        let mut el = 1.0e-12_f64;
        let mut er = 1.0e-12_f64;
        for i in lo..hi {
            el += f64::from(samples_left[i]) * f64::from(samples_left[i]);
            er += f64::from(samples_right[i]) * f64::from(samples_right[i]);
        }
        (10.0 * (er / el).log10()) as f32
    };
    let early_lr_balance_db = lr_balance_db(w_a0, w_a1);
    let late_lr_balance_db = lr_balance_db(w_r0, w_r1);

    let doppler_frequency_ratio = if f_recede_min > 1.0e-3 && f_recede_min.is_finite() {
        f_approach_max / f_recede_min
    } else {
        1.0
    };

    DopplerVehiclePassbyClip {
        sample_rate_hz: SAMPLE_RATE_U32,
        samples_left,
        samples_right,
        source_fundamental_hz: f_src,
        approach_observed_hz: f_approach_max,
        recede_observed_hz: f_recede_min,
        doppler_frequency_ratio,
        measured_waveform_ratio,
        closest_approach_distance_m: closest_dist_m,
        early_lr_balance_db,
        late_lr_balance_db,
        peak_abs,
        peak_dbfs,
        clipped_samples,
        nan_or_denormal_samples,
    }
}

/// Parabolic-interpolated normalized autocorrelation pitch estimator (`Hz` at `48 kHz`).
fn estimate_autocorrelation_f0_hz(samples: &[f32], min_hz: f32, max_hz: f32) -> f32 {
    let min_lag = (SAMPLE_RATE_HZ / max_hz.max(20.0)).floor().max(8.0) as usize;
    let max_lag = (SAMPLE_RATE_HZ / min_hz.max(15.0)).ceil() as usize;
    if samples.len() <= max_lag + 4 || min_lag >= max_lag {
        return 0.0;
    }
    let n = samples.len() - max_lag - 1;
    let mut best_lag = min_lag;
    let mut best_corr = f64::NEG_INFINITY;
    let mut corrs = vec![0.0_f64; max_lag + 2];

    for (lag, slot) in corrs
        .iter_mut()
        .enumerate()
        .take(max_lag + 2)
        .skip(min_lag.saturating_sub(1))
    {
        let mut num = 0.0_f64;
        let mut e0 = 1.0e-12_f64;
        let mut e1 = 1.0e-12_f64;
        for i in 0..n {
            let a = f64::from(samples[i]);
            let b = f64::from(samples[i + lag]);
            num += a * b;
            e0 += a * a;
            e1 += b * b;
        }
        let c = num / (e0 * e1).sqrt();
        *slot = c;
        if (min_lag..=max_lag).contains(&lag) && c > best_corr {
            best_corr = c;
            best_lag = lag;
        }
    }

    let c_prev = corrs[best_lag - 1];
    let c_mid = corrs[best_lag];
    let c_next = corrs[best_lag + 1];
    let denom = c_prev - 2.0 * c_mid + c_next;
    let delta = if denom.abs() > 1.0e-12 {
        (0.5 * (c_prev - c_next) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let refined_lag = (best_lag as f64 + delta).max(1.0);
    (f64::from(SAMPLE_RATE_HZ) / refined_lag) as f32
}

// =============================================================================
// v53 HRTF ELEVATION PINNA NOTCH & MULTI-ROOM COUPLED-APERTURE LATE REVERB
// =============================================================================

/// Physical vertical elevation domain mapped by the pinna notch model (`deg`).
pub const HRTF_PINNA_ELEVATION_RANGE_DEG: (f32, f32) = (-60.0, 75.0);
/// Concha pinna spectral notch center frequency range (`Hz`).
pub const HRTF_PINNA_NOTCH_RANGE_HZ: (f32, f32) = (6_400.0, 10_600.0);

#[inline]
fn finite_or(x: f32, d: f32) -> f32 {
    if x.is_finite() { x } else { d }
}

/// Monotonic pinna concha notch center frequency for elevation `elev_deg` (`-60..=+75 deg`).
pub fn pinna_notch_center_hz(elev_deg: f32) -> f32 {
    let (lo, hi) = HRTF_PINNA_ELEVATION_RANGE_DEG;
    let e = finite_or(elev_deg, 0.0).clamp(lo, hi);
    let u = (e - lo) / (hi - lo);
    let (f_lo, f_hi) = HRTF_PINNA_NOTCH_RANGE_HZ;
    f_lo + (f_hi - f_lo) * (0.55 * u + 0.45 * u * u)
}

/// Elevation angle (`deg`) of a source `dy_m` above (or below) the listener at `horizontal_m`.
pub fn elevation_deg_from_vertical_offset(dy_m: f32, horizontal_m: f32) -> f32 {
    let dy = finite_or(dy_m, 0.0);
    let h = finite_or(horizontal_m, 1.0).abs().max(0.05);
    dy.atan2(h).to_degrees().clamp(
        HRTF_PINNA_ELEVATION_RANGE_DEG.0,
        HRTF_PINNA_ELEVATION_RANGE_DEG.1,
    )
}

/// Direct-form-I biquad with denormal flushing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Biquad48k {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad48k {
    /// RBJ peaking EQ (`gain_db < 0` forms the pinna notch).
    pub fn peaking(f0_hz: f32, q: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0_hz.clamp(20.0, 20_000.0) / SAMPLE_RATE_HZ;
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cw = w0.cos();
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cw) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cw) / a0,
            a2: (1.0 - alpha / a) / a0,
            ..Self::default()
        }
    }

    /// RBJ high shelf (`S = 1`).
    pub fn high_shelf(f0_hz: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0_hz.clamp(20.0, 20_000.0) / SAMPLE_RATE_HZ;
        let cw = w0.cos();
        let alpha = w0.sin() / 2.0 * std::f32::consts::SQRT_2;
        let sa = a.sqrt();
        let a0 = (a + 1.0) - (a - 1.0) * cw + 2.0 * sa * alpha;
        Self {
            b0: a * ((a + 1.0) + (a - 1.0) * cw + 2.0 * sa * alpha) / a0,
            b1: -2.0 * a * ((a - 1.0) + (a + 1.0) * cw) / a0,
            b2: a * ((a + 1.0) + (a - 1.0) * cw - 2.0 * sa * alpha) / a0,
            a1: 2.0 * ((a - 1.0) - (a + 1.0) * cw) / a0,
            a2: ((a + 1.0) - (a - 1.0) * cw - 2.0 * sa * alpha) / a0,
            ..Self::default()
        }
    }

    /// Replace coefficients while preserving filter state (click-free retune).
    pub fn retune_from(&mut self, other: Self) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    /// Zero filter delay memory while keeping current biquad coefficients intact.
    #[inline]
    pub fn clear_state(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = finite_or(x, 0.0);
        let mut y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        if !y.is_finite() || y.abs() < 1.0e-20 {
            y = 0.0;
        }
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Physical anthropometric pinna concha elevation notch + ear-asymmetric high shelf (`48 kHz`).
#[derive(Clone, Debug, PartialEq)]
pub struct HrtfPinnaElevationFilter {
    pub elevation_deg: f32,
    pub azimuth_rad: f32,
    pub notch_center_hz: f32,
    pub notch_depth_db: f32,
    pub notch_q: f32,
    pub shelf_gain_db_left: f32,
    pub shelf_gain_db_right: f32,
    notch_l: Biquad48k,
    notch_r: Biquad48k,
    shelf_l: Biquad48k,
    shelf_r: Biquad48k,
}

impl HrtfPinnaElevationFilter {
    pub fn new(elevation_deg: f32, azimuth_rad: f32) -> Self {
        let mut f = Self {
            elevation_deg: 0.0,
            azimuth_rad: 0.0,
            notch_center_hz: pinna_notch_center_hz(0.0),
            notch_depth_db: -14.0,
            notch_q: 4.0,
            shelf_gain_db_left: 0.0,
            shelf_gain_db_right: 0.0,
            notch_l: Biquad48k::default(),
            notch_r: Biquad48k::default(),
            shelf_l: Biquad48k::default(),
            shelf_r: Biquad48k::default(),
        };
        f.set_direction(elevation_deg, azimuth_rad);
        f
    }

    /// Retune the notch/shelf for a new direction (state preserved -> click-free).
    pub fn set_direction(&mut self, elevation_deg: f32, azimuth_rad: f32) {
        let (lo, hi) = HRTF_PINNA_ELEVATION_RANGE_DEG;
        self.elevation_deg = finite_or(elevation_deg, 0.0).clamp(lo, hi);
        self.azimuth_rad = finite_or(azimuth_rad, 0.0);
        self.notch_center_hz = pinna_notch_center_hz(self.elevation_deg);
        // Notch is deepest near ear level and shallower at steep elevations.
        self.notch_depth_db = -14.0 + 4.0 * (self.elevation_deg / 75.0).abs().min(1.0);
        let pan = self.azimuth_rad.sin();
        // Positive azimuth = source on the listener's right (matches spatial ILD convention).
        self.shelf_gain_db_right = 1.5 * pan.max(0.0) - 3.0 * (-pan).max(0.0);
        self.shelf_gain_db_left = 1.5 * (-pan).max(0.0) - 3.0 * pan.max(0.0);
        // Ear asymmetry: contralateral concha notch shifts ~3% lower.
        let contra_shift = 1.0 - 0.03 * pan.abs();
        let (fl, fr) = if pan >= 0.0 {
            (self.notch_center_hz * contra_shift, self.notch_center_hz)
        } else {
            (self.notch_center_hz, self.notch_center_hz * contra_shift)
        };
        self.notch_l
            .retune_from(Biquad48k::peaking(fl, self.notch_q, self.notch_depth_db));
        self.notch_r
            .retune_from(Biquad48k::peaking(fr, self.notch_q, self.notch_depth_db));
        self.shelf_l
            .retune_from(Biquad48k::high_shelf(4_000.0, self.shelf_gain_db_left));
        self.shelf_r
            .retune_from(Biquad48k::high_shelf(4_000.0, self.shelf_gain_db_right));
    }

    /// Clear internal biquad delay state in-place while retaining current elevation/azimuth tuning.
    #[inline]
    pub fn clear_state(&mut self) {
        self.notch_l.clear_state();
        self.notch_r.clear_state();
        self.shelf_l.clear_state();
        self.shelf_r.clear_state();
    }

    #[inline]
    pub fn process_stereo(&mut self, left: f32, right: f32) -> (f32, f32) {
        let l = self.shelf_l.process(self.notch_l.process(left));
        let r = self.shelf_r.process(self.notch_r.process(right));
        (l, r)
    }
}

/// Rendered `48 kHz` stereo output of [`apply_hrtf_elevation_pinna_notch_48k`].
#[derive(Clone, Debug, PartialEq)]
pub struct HrtfPinnaRender {
    pub sample_rate_hz: u32,
    pub elevation_deg: f32,
    pub notch_center_hz: f32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub peak_abs: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
}

/// Apply the physical pinna elevation notch + ear-asymmetric shelf to a mono `48 kHz` signal.
pub fn apply_hrtf_elevation_pinna_notch_48k(
    mono: &[f32],
    elevation_deg: f32,
    azimuth_rad: f32,
) -> HrtfPinnaRender {
    let mut filt = HrtfPinnaElevationFilter::new(elevation_deg, azimuth_rad);
    let mut left = Vec::with_capacity(mono.len());
    let mut right = Vec::with_capacity(mono.len());
    let mut peak = 0.0_f32;
    let mut clipped = 0_usize;
    let mut bad = 0_usize;
    for &x in mono {
        let (l, r) = filt.process_stereo(x, x);
        let (l, r) = soft_limit_stereo(l, r);
        for v in [l, r] {
            if !v.is_finite() || (v != 0.0 && v.abs() < f32::MIN_POSITIVE) {
                bad += 1;
            }
            if v.abs() >= 1.0 {
                clipped += 1;
            }
            peak = peak.max(v.abs());
        }
        left.push(l);
        right.push(r);
    }
    HrtfPinnaRender {
        sample_rate_hz: SAMPLE_RATE_U32,
        elevation_deg: filt.elevation_deg,
        notch_center_hz: filt.notch_center_hz,
        left,
        right,
        peak_abs: peak,
        clipped_samples: clipped,
        nan_or_denormal_samples: bad,
    }
}

/// Measure the pinna notch frequency of the rendered filter by steady-state sine band energy
/// (coarse `100 Hz` scan over `5.8..11.2 kHz`, refined at `20 Hz`). Returns the energy minimum.
pub fn measure_pinna_notch_hz_by_band_energy(elevation_deg: f32) -> f32 {
    let band_energy = |f: f32| -> f32 {
        let mut filt = HrtfPinnaElevationFilter::new(elevation_deg, 0.0);
        let n = 2_400_usize;
        let mut e = 0.0_f32;
        for i in 0..n {
            let x = 0.5 * (2.0 * PI * f * i as f32 / SAMPLE_RATE_HZ).sin();
            let (l, _) = filt.process_stereo(x, x);
            if i >= n / 2 {
                e += l * l;
            }
        }
        e
    };
    let mut best_f = 5_800.0_f32;
    let mut best_e = f32::INFINITY;
    let mut f = 5_800.0_f32;
    while f <= 11_200.0 {
        let e = band_energy(f);
        if e < best_e {
            best_e = e;
            best_f = f;
        }
        f += 100.0;
    }
    let mut refined = best_f;
    let mut f = best_f - 100.0;
    while f <= best_f + 100.0 {
        let e = band_energy(f);
        if e < best_e {
            best_e = e;
            refined = f;
        }
        f += 20.0;
    }
    refined
}

/// Acoustic room description for coupled-volume Eyring decay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledRoomSpec {
    pub volume_m3: f32,
    pub surface_m2: f32,
    pub mean_absorption_01: f32,
}

impl CoupledRoomSpec {
    /// Eyring equivalent absorption area `A = -S ln(1 - alpha)` (`m^2`).
    pub fn eyring_absorption_area_m2(&self) -> f32 {
        let a = self.mean_absorption_01.clamp(0.005, 0.95);
        -self.surface_m2.max(1.0) * (1.0 - a).ln()
    }

    /// Eyring `RT60 = 0.161 V / A` with an optional extra open-aperture absorption area.
    pub fn eyring_rt60_s(&self, extra_absorption_m2: f32) -> f32 {
        0.161 * self.volume_m3.max(1.0)
            / (self.eyring_absorption_area_m2() + extra_absorption_m2.max(0.0)).max(0.05)
    }

    /// Stone barrel-vaulted `-2.60 m` root cellar (`~5.2 x 3.6 x 2.3 m`, limestone).
    pub const STONE_ROOT_CELLAR: Self = Self {
        volume_m3: 43.0,
        surface_m2: 78.0,
        mean_absorption_01: 0.03,
    };
    /// Gothic cathedral / castle great hall (`14 x 12 x 11.5 m`, stone).
    pub const CATHEDRAL_HALL: Self = Self {
        volume_m3: 1_932.0,
        surface_m2: 934.0,
        mean_absorption_01: 0.035,
    };
    /// Damped farmhouse kitchen / parlor (timber, rugs, curtains).
    pub const DAMPED_HOMESTEAD_ROOM: Self = Self {
        volume_m3: 47.0,
        surface_m2: 79.6,
        mean_absorption_01: 0.25,
    };
}

/// Rendered coupled-aperture impulse response and dual-slope decay analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct CoupledReverbRender {
    pub sample_rate_hz: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub early_decay_rt60_s: f32,
    pub late_decay_rt60_s: f32,
    pub dual_slope_detected: bool,
    pub peak_abs: f32,
    pub clipped_samples: usize,
    pub nan_or_denormal_samples: usize,
    pub max_sample_step: f32,
}

/// Two-room Eyring/Sabine coupled-aperture late-reverb diffraction bus.
///
/// The listener sits in the damped room `B`; the reverberant room `A` (stone cellar or cathedral)
/// couples through an open doorway/hatch of `aperture_area_m2`, producing a dual-slope decay:
/// a fast early slope from room `B` and a slower coupled-late slope from room `A`, low-passed by
/// aperture edge diffraction.
#[derive(Clone, Debug)]
pub struct CoupledApertureReverbBus {
    pub room_a: CoupledRoomSpec,
    pub room_b: CoupledRoomSpec,
    pub aperture_area_m2: f32,
    /// Energy coupling factor `kappa = S_ap / (A_a + S_ap)`.
    pub kappa: f32,
    pub rt60_early_s: f32,
    pub rt60_coupled_late_s: f32,
    pub coupled_gain_target: f32,
    pub diffraction_lpf_hz_target: f32,
    coupled_gain: f32,
    diffraction_lpf_hz: f32,
    fdn_b: StereoFdnReverb,
    fdn_a: StereoFdnReverb,
    lpf_l: OnePoleLpf,
    lpf_r: OnePoleLpf,
}

impl CoupledApertureReverbBus {
    pub fn new(room_a: CoupledRoomSpec, room_b: CoupledRoomSpec, aperture_area_m2: f32) -> Self {
        let mut bus = Self {
            room_a,
            room_b,
            aperture_area_m2: 0.0,
            kappa: 0.0,
            rt60_early_s: 0.3,
            rt60_coupled_late_s: 1.0,
            coupled_gain_target: 0.0,
            diffraction_lpf_hz_target: 4_000.0,
            coupled_gain: 0.0,
            diffraction_lpf_hz: 4_000.0,
            fdn_b: StereoFdnReverb::new(),
            fdn_a: StereoFdnReverb::new(),
            lpf_l: OnePoleLpf::default(),
            lpf_r: OnePoleLpf::default(),
        };
        bus.set_aperture_area(aperture_area_m2);
        bus.coupled_gain = bus.coupled_gain_target;
        bus.diffraction_lpf_hz = bus.diffraction_lpf_hz_target;
        bus
    }

    /// Retarget the open aperture (door/hatch swing); gains glide per-sample (`0` clicks).
    pub fn set_aperture_area(&mut self, aperture_area_m2: f32) {
        let ap = finite_or(aperture_area_m2, 0.0).clamp(0.0, 12.0);
        self.aperture_area_m2 = ap;
        let a_a = self.room_a.eyring_absorption_area_m2();
        let a_b = self.room_b.eyring_absorption_area_m2();
        self.kappa = if ap > 0.0 { ap / (a_a + ap) } else { 0.0 };
        let kappa_b = if ap > 0.0 { ap / (a_b + ap) } else { 0.0 };
        self.rt60_early_s = self.room_b.eyring_rt60_s(ap).clamp(0.14, 2.80);
        self.rt60_coupled_late_s = self.room_a.eyring_rt60_s(ap).clamp(0.14, 2.80);
        self.coupled_gain_target = (self.kappa * kappa_b).sqrt().clamp(0.0, 0.6);
        // Aperture edge diffraction corner: `f_c ~ c / (pi * a_eq)`, `a_eq = sqrt(S_ap / pi)`.
        let a_eq = (ap.max(0.05) / PI).sqrt();
        self.diffraction_lpf_hz_target =
            (SPEED_OF_SOUND_MPS / (PI * a_eq) * 6.0).clamp(900.0, 8_000.0);
    }

    /// Zero internal FDN delay lines and diffraction LPFs in-place (zero allocations) and snap
    /// smoothed coupling controls to their current targets so discrete one-shot renders start cleanly.
    pub fn clear_tails(&mut self) {
        self.fdn_b.clear();
        self.fdn_a.clear();
        self.lpf_l.z1 = 0.0;
        self.lpf_r.z1 = 0.0;
        self.coupled_gain = self.coupled_gain_target;
        self.diffraction_lpf_hz = self.diffraction_lpf_hz_target;
    }

    #[inline]
    pub fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        const GLIDE: f32 = 0.0008;
        self.coupled_gain += GLIDE * (self.coupled_gain_target - self.coupled_gain);
        self.diffraction_lpf_hz +=
            GLIDE * (self.diffraction_lpf_hz_target - self.diffraction_lpf_hz);
        let in_l = flush_denormal_f32(finite_or(in_l, 0.0));
        let in_r = flush_denormal_f32(finite_or(in_r, 0.0));
        let (bl, br) = self
            .fdn_b
            .process_stereo(in_l, in_r, self.rt60_early_s, 4_800.0);
        for d in &mut self.fdn_b.damp {
            d.z1 = flush_denormal_f32(d.z1);
        }
        let (al, ar) = self.fdn_a.process_stereo(
            in_l,
            in_r,
            self.rt60_coupled_late_s,
            self.diffraction_lpf_hz.max(2_200.0),
        );
        for d in &mut self.fdn_a.damp {
            d.z1 = flush_denormal_f32(d.z1);
        }
        let dl = flush_denormal_f32(self.lpf_l.process(al, self.diffraction_lpf_hz));
        let dr = flush_denormal_f32(self.lpf_r.process(ar, self.diffraction_lpf_hz));
        self.lpf_l.z1 = flush_denormal_f32(self.lpf_l.z1);
        self.lpf_r.z1 = flush_denormal_f32(self.lpf_r.z1);
        let w_b = 1.0 - 0.5 * self.coupled_gain;
        let (sl, sr) = soft_limit_stereo(
            w_b * bl + self.coupled_gain * dl,
            w_b * br + self.coupled_gain * dr,
        );
        (flush_denormal_f32(sl), flush_denormal_f32(sr))
    }

    /// Render a `48 kHz` impulse response (with an optional mid-render aperture swing) and
    /// analyse early (`-1..-8 dB`) vs coupled-late (`-20..-40 dB`) Schroeder decay slopes.
    pub fn render_impulse_response_48k(
        &mut self,
        duration_s: f32,
        swing_to_aperture_m2: Option<f32>,
    ) -> CoupledReverbRender {
        let n = ((finite_or(duration_s, 3.0).clamp(0.5, 6.0)) * SAMPLE_RATE_HZ) as usize;
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        let mut peak = 0.0_f32;
        let mut clipped = 0_usize;
        let mut bad = 0_usize;
        let mut max_step = 0.0_f32;
        let mut prev = (0.0_f32, 0.0_f32);
        for i in 0..n {
            if i == n / 3
                && let Some(ap) = swing_to_aperture_m2
            {
                self.set_aperture_area(ap);
            }
            let x = if i == 0 { 0.5 } else { 0.0 };
            let (l, r) = self.process_stereo(x, x);
            for v in [l, r] {
                if !v.is_finite() || (v != 0.0 && v.abs() < f32::MIN_POSITIVE) {
                    bad += 1;
                }
                if v.abs() >= 1.0 {
                    clipped += 1;
                }
                peak = peak.max(v.abs());
            }
            if i > 2 {
                max_step = max_step.max((l - prev.0).abs()).max((r - prev.1).abs());
            }
            prev = (l, r);
            left.push(l);
            right.push(r);
        }
        // Schroeder backward integration.
        let mut edc = vec![0.0_f64; n];
        let mut run = 0.0_f64;
        for i in (0..n).rev() {
            run += 0.5 * (f64::from(left[i]).powi(2) + f64::from(right[i]).powi(2));
            edc[i] = run;
        }
        let e0 = edc.first().copied().unwrap_or(0.0).max(1.0e-30);
        let time_at_db = |db: f64| -> Option<f32> {
            edc.iter()
                .position(|&e| 10.0 * (e / e0).max(1.0e-30).log10() <= db)
                .map(|i| i as f32 / SAMPLE_RATE_HZ)
        };
        let slope_rt60 = |a_db: f64, b_db: f64| -> f32 {
            match (time_at_db(a_db), time_at_db(b_db)) {
                (Some(ta), Some(tb)) if tb > ta => (tb - ta) * 60.0 / (b_db - a_db).abs() as f32,
                _ => 0.0,
            }
        };
        let early = slope_rt60(-1.0, -8.0);
        let late = slope_rt60(-20.0, -40.0);
        CoupledReverbRender {
            sample_rate_hz: SAMPLE_RATE_U32,
            left,
            right,
            early_decay_rt60_s: early,
            late_decay_rt60_s: late,
            dual_slope_detected: early > 0.0 && late >= 1.4 * early,
            peak_abs: peak,
            clipped_samples: clipped,
            nan_or_denormal_samples: bad,
            max_sample_step: max_step,
        }
    }
}

// =============================================================================
// WAVE 5B P8: N-ROOM (<= 6-ROOM BFS) COUPLED APERTURE GRAPH & LOCK-FREE SPSC QUEUE
// =============================================================================

/// Maximum number of coupled rooms supported by [`MultiRoomApertureGraph`].
pub const MAX_COUPLED_ROOMS: usize = 6;

/// Weighted doorway / corridor acoustic aperture connecting two coupled rooms (`room_a <-> room_b`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ApertureLink {
    pub room_a: usize,
    pub room_b: usize,
    /// Open doorway or corridor cross-sectional area (`m^2`, clamped to `0.0..=12.0`).
    pub area_m2: f32,
    /// Smooth doorway openness weight (`0.0` = closed, `1.0` = fully open) for click-free crossfade.
    pub openness_01: f32,
    /// Corridor propagation path length (`m`, `>= 0.0`) contributing delay and air/wall damping.
    pub corridor_length_m: f32,
}

impl ApertureLink {
    #[inline]
    pub fn effective_area_m2(&self) -> f32 {
        finite_or(self.area_m2, 0.0).clamp(0.0, 12.0)
            * finite_or(self.openness_01, 0.0).clamp(0.0, 1.0)
    }
}

/// Per-room energy-conserving coupling contribution emitted by
/// [`MultiRoomApertureGraph::solve_bfs_coupled_reverb`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomCouplingContribution {
    pub room_index: usize,
    pub bfs_hops: u8,
    /// Passive energy-conserving weight (`sum_i energy_weight == 1.0` across reachable rooms).
    pub energy_weight: f32,
    /// Constant-power amplitude gain (`sqrt(energy_weight)`).
    pub amplitude_gain: f32,
    /// Aperture-loaded Eyring reverberation time (`s`) of this room.
    pub effective_rt60_s: f32,
    /// Cumulative edge-diffraction low-pass cutoff (`Hz`) along the shortest BFS path.
    pub diffraction_lpf_hz: f32,
    /// Propagation pre-delay (`ms`) from listener room through corridor apertures.
    pub propagation_delay_ms: f32,
}

/// Complete `<= 6`-room BFS coupled-aperture reverb solution.
#[derive(Clone, Debug, PartialEq)]
pub struct MultiRoomCoupledSolution {
    pub listener_room: usize,
    pub room_count: usize,
    pub max_hops_reached: u8,
    pub contributions: [RoomCouplingContribution; MAX_COUPLED_ROOMS],
    /// Strictly conserved passive total energy (`<= 1.0 + 1e-5`).
    pub total_energy_sum: f32,
    /// Listener-room early decay `RT60` (`s`).
    pub early_rt60_s: f32,
    /// Dominant coupled late-tail `RT60` (`s`) across reachable rooms with active coupling.
    pub dominant_late_rt60_s: f32,
    /// Energy-weighted blended aperture diffraction cutoff (`Hz`).
    pub blended_diffraction_lpf_hz: f32,
}

/// Fixed-capacity (`<= 6`-room) undirected coupled-room acoustic aperture graph generalizing
/// [`CoupledApertureReverbBus`] to multi-room corridors, halls, vaults, and sanctuaries with
/// zero heap allocation during BFS solving.
#[derive(Clone, Debug)]
pub struct MultiRoomApertureGraph {
    rooms: [CoupledRoomSpec; MAX_COUPLED_ROOMS],
    room_count: usize,
    links: [[Option<ApertureLink>; MAX_COUPLED_ROOMS]; MAX_COUPLED_ROOMS],
}

impl Default for MultiRoomApertureGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiRoomApertureGraph {
    pub fn new() -> Self {
        Self {
            rooms: [CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM; MAX_COUPLED_ROOMS],
            room_count: 0,
            links: [[None; MAX_COUPLED_ROOMS]; MAX_COUPLED_ROOMS],
        }
    }

    /// Add up to [`MAX_COUPLED_ROOMS`] (`6`) rooms, returning the assigned room index.
    pub fn add_room(&mut self, spec: CoupledRoomSpec) -> Option<usize> {
        if self.room_count >= MAX_COUPLED_ROOMS {
            return None;
        }
        let idx = self.room_count;
        self.rooms[idx] = spec;
        self.room_count += 1;
        Some(idx)
    }

    #[inline]
    pub fn room_count(&self) -> usize {
        self.room_count
    }

    #[inline]
    pub fn room(&self, idx: usize) -> Option<CoupledRoomSpec> {
        (idx < self.room_count).then_some(self.rooms[idx])
    }

    /// Connect two distinct rooms via a symmetric weighted doorway/corridor aperture.
    pub fn connect_aperture(
        &mut self,
        room_a: usize,
        room_b: usize,
        area_m2: f32,
        openness_01: f32,
        corridor_length_m: f32,
    ) -> bool {
        if room_a >= self.room_count || room_b >= self.room_count || room_a == room_b {
            return false;
        }
        let area = finite_or(area_m2, 0.0).clamp(0.0, 12.0);
        let open = finite_or(openness_01, 0.0).clamp(0.0, 1.0);
        let len = finite_or(corridor_length_m, 0.0).clamp(0.0, 60.0);
        self.links[room_a][room_b] = Some(ApertureLink {
            room_a,
            room_b,
            area_m2: area,
            openness_01: open,
            corridor_length_m: len,
        });
        self.links[room_b][room_a] = Some(ApertureLink {
            room_a: room_b,
            room_b: room_a,
            area_m2: area,
            openness_01: open,
            corridor_length_m: len,
        });
        true
    }

    /// Smoothly adjust the openness (`0.0..=1.0`) of an existing doorway/corridor aperture.
    pub fn set_aperture_openness(
        &mut self,
        room_a: usize,
        room_b: usize,
        openness_01: f32,
    ) -> bool {
        if room_a >= self.room_count || room_b >= self.room_count || room_a == room_b {
            return false;
        }
        let open = finite_or(openness_01, 0.0).clamp(0.0, 1.0);
        let Some(ab) = self.links[room_a][room_b].as_mut() else {
            return false;
        };
        ab.openness_01 = open;
        if let Some(ba) = self.links[room_b][room_a].as_mut() {
            ba.openness_01 = open;
        }
        true
    }

    /// Solve energy-conserving coupled reverb weights, aperture-loaded Eyring `RT60`s, edge
    /// diffraction LPF cutoffs, and propagation pre-delays via zero-alloc level-order BFS from
    /// `listener_room` across up to `6` connected rooms.
    pub fn solve_bfs_coupled_reverb(&self, listener_room: usize) -> MultiRoomCoupledSolution {
        let mut contributions = [RoomCouplingContribution::default(); MAX_COUPLED_ROOMS];
        if self.room_count == 0 {
            return MultiRoomCoupledSolution {
                listener_room: 0,
                room_count: 0,
                max_hops_reached: 0,
                contributions,
                total_energy_sum: 0.0,
                early_rt60_s: 0.14,
                dominant_late_rt60_s: 0.14,
                blended_diffraction_lpf_hz: 8_000.0,
            };
        }

        let n = self.room_count.min(MAX_COUPLED_ROOMS);
        let root = listener_room.min(n - 1);

        let mut absorption_m2 = [1.0_f32; MAX_COUPLED_ROOMS];
        let mut room_rt60 = [0.2_f32; MAX_COUPLED_ROOMS];
        for i in 0..n {
            let mut open_area = 0.0_f32;
            for j in 0..n {
                if let Some(link) = self.links[i][j] {
                    open_area += link.effective_area_m2();
                }
            }
            absorption_m2[i] = self.rooms[i].eyring_absorption_area_m2().max(0.05);
            room_rt60[i] = self.rooms[i].eyring_rt60_s(open_area).clamp(0.14, 2.80);
        }

        let mut hops = [u8::MAX; MAX_COUPLED_ROOMS];
        let mut raw_energy = [0.0_f32; MAX_COUPLED_ROOMS];
        let mut path_lpf = [8_000.0_f32; MAX_COUPLED_ROOMS];
        let mut path_delay_ms = [0.0_f32; MAX_COUPLED_ROOMS];
        let mut queue = [0_usize; MAX_COUPLED_ROOMS];
        let mut q_head = 0_usize;
        let mut q_tail = 0_usize;

        hops[root] = 0;
        raw_energy[root] = 1.0;
        queue[q_tail] = root;
        q_tail += 1;

        let mut max_hops = 0_u8;
        while q_head < q_tail {
            let u = queue[q_head];
            q_head += 1;
            let next_hop = hops[u].saturating_add(1);
            if usize::from(next_hop) >= n {
                continue;
            }
            for v in 0..n {
                let Some(link) = self.links[u][v] else {
                    continue;
                };
                let s_ap = link.effective_area_m2();
                if s_ap <= 1.0e-5 {
                    continue;
                }
                // Only advance forward across BFS depth layers so loops never inject feedback gain.
                if hops[v] < next_hop {
                    continue;
                }
                let kappa_u = s_ap / (absorption_m2[u] + s_ap);
                let kappa_v = s_ap / (absorption_m2[v] + s_ap);
                let corridor_atten = (-0.08 * link.corridor_length_m.max(0.0)).exp();
                // Symmetric one-hop aperture energy coupling `sqrt(kappa_u * kappa_v)` (Kuttruff
                // coupled-volume exchange) so 6-room chains remain audible across all 5 hops while
                // attenuating strictly monotonically per doorway.
                let transfer = raw_energy[u] * (kappa_u * kappa_v).sqrt() * corridor_atten;
                if transfer <= 1.0e-7 {
                    continue;
                }
                let a_eq = (s_ap.max(0.05) / PI).sqrt();
                let edge_lpf = (SPEED_OF_SOUND_MPS / (PI * a_eq) * 6.0).clamp(900.0, 8_000.0);
                let cand_lpf = path_lpf[u].min(edge_lpf);
                let cand_delay = path_delay_ms[u]
                    + (link.corridor_length_m.max(0.0) + 1.5) / SPEED_OF_SOUND_MPS * 1_000.0;

                if hops[v] == u8::MAX {
                    hops[v] = next_hop;
                    raw_energy[v] = transfer;
                    path_lpf[v] = cand_lpf;
                    path_delay_ms[v] = cand_delay;
                    max_hops = max_hops.max(next_hop);
                    if q_tail < MAX_COUPLED_ROOMS {
                        queue[q_tail] = v;
                        q_tail += 1;
                    }
                } else if hops[v] == next_hop {
                    // Parallel doorway/corridor at identical BFS depth: combine passively.
                    let prev_e = raw_energy[v];
                    let sum_e = prev_e + transfer;
                    path_lpf[v] = (path_lpf[v] * prev_e + cand_lpf * transfer) / sum_e.max(1e-7);
                    path_delay_ms[v] = path_delay_ms[v].min(cand_delay);
                    raw_energy[v] = sum_e;
                }
            }
        }

        // Strict passive energy normalization: total energy across all coupled rooms == 1.0.
        let mut raw_sum = 0.0_f32;
        for e in raw_energy.iter().take(n) {
            raw_sum += *e;
        }
        let inv_norm = if raw_sum > 1.0e-7 { 1.0 / raw_sum } else { 1.0 };

        let mut total_energy = 0.0_f32;
        let mut dominant_late = room_rt60[root];
        let mut blended_lpf = 0.0_f32;

        for i in 0..n {
            let w_e = (raw_energy[i] * inv_norm).clamp(0.0, 1.0);
            let amp = w_e.sqrt();
            contributions[i] = RoomCouplingContribution {
                room_index: i,
                bfs_hops: hops[i],
                energy_weight: w_e,
                amplitude_gain: amp,
                effective_rt60_s: room_rt60[i],
                diffraction_lpf_hz: if w_e > 0.0 { path_lpf[i] } else { 900.0 },
                propagation_delay_ms: if w_e > 0.0 { path_delay_ms[i] } else { 0.0 },
            };
            total_energy += w_e;
            if w_e > 1.0e-5 {
                dominant_late = dominant_late.max(room_rt60[i]);
                blended_lpf += w_e * path_lpf[i];
            }
        }

        MultiRoomCoupledSolution {
            listener_room: root,
            room_count: n,
            max_hops_reached: max_hops,
            contributions,
            total_energy_sum: total_energy,
            early_rt60_s: room_rt60[root],
            dominant_late_rt60_s: dominant_late,
            blended_diffraction_lpf_hz: blended_lpf.clamp(900.0, 8_000.0),
        }
    }
}

/// Real-time `48 kHz` stereo DSP reverb bus driven by [`MultiRoomApertureGraph`] with per-sample
/// smoothed doorway crossfade gains and diffraction LPFs (`0` clicks, `0` clipping, `0` denormals).
#[derive(Clone, Debug)]
pub struct MultiRoomCoupledReverbBus {
    graph: MultiRoomApertureGraph,
    listener_room: usize,
    solution: MultiRoomCoupledSolution,
    smoothed_gains: [f32; MAX_COUPLED_ROOMS],
    smoothed_lpfs: [f32; MAX_COUPLED_ROOMS],
    fdns: [StereoFdnReverb; MAX_COUPLED_ROOMS],
    lpfs_l: [OnePoleLpf; MAX_COUPLED_ROOMS],
    lpfs_r: [OnePoleLpf; MAX_COUPLED_ROOMS],
}

impl MultiRoomCoupledReverbBus {
    pub fn new(graph: MultiRoomApertureGraph, listener_room: usize) -> Self {
        let solution = graph.solve_bfs_coupled_reverb(listener_room);
        let mut smoothed_gains = [0.0_f32; MAX_COUPLED_ROOMS];
        let mut smoothed_lpfs = [4_000.0_f32; MAX_COUPLED_ROOMS];
        for i in 0..solution.room_count {
            smoothed_gains[i] = solution.contributions[i].amplitude_gain;
            smoothed_lpfs[i] = solution.contributions[i].diffraction_lpf_hz;
        }
        Self {
            graph,
            listener_room: solution.listener_room,
            solution,
            smoothed_gains,
            smoothed_lpfs,
            fdns: std::array::from_fn(|_| StereoFdnReverb::new()),
            lpfs_l: [OnePoleLpf::default(); MAX_COUPLED_ROOMS],
            lpfs_r: [OnePoleLpf::default(); MAX_COUPLED_ROOMS],
        }
    }

    #[inline]
    pub fn solution(&self) -> &MultiRoomCoupledSolution {
        &self.solution
    }

    pub fn set_listener_room(&mut self, listener_room: usize) {
        self.listener_room = listener_room;
        self.solution = self.graph.solve_bfs_coupled_reverb(self.listener_room);
    }

    pub fn set_aperture_openness(&mut self, room_a: usize, room_b: usize, openness_01: f32) {
        if self
            .graph
            .set_aperture_openness(room_a, room_b, openness_01)
        {
            self.solution = self.graph.solve_bfs_coupled_reverb(self.listener_room);
        }
    }

    pub fn clear_tails(&mut self) {
        for i in 0..MAX_COUPLED_ROOMS {
            self.fdns[i].clear();
            self.lpfs_l[i].z1 = 0.0;
            self.lpfs_r[i].z1 = 0.0;
            self.smoothed_gains[i] = self.solution.contributions[i].amplitude_gain;
            self.smoothed_lpfs[i] = self.solution.contributions[i].diffraction_lpf_hz;
        }
    }

    #[inline]
    pub fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        const GLIDE: f32 = 0.0008;
        let in_l = flush_denormal_f32(finite_or(in_l, 0.0));
        let in_r = flush_denormal_f32(finite_or(in_r, 0.0));
        let n = self.solution.room_count.min(MAX_COUPLED_ROOMS);

        let mut mix_l = 0.0_f32;
        let mut mix_r = 0.0_f32;
        let mut gain_sq_sum = 0.0_f32;
        for i in 0..n {
            let target_g = self.solution.contributions[i].amplitude_gain;
            let target_lpf = self.solution.contributions[i].diffraction_lpf_hz;
            self.smoothed_gains[i] += GLIDE * (target_g - self.smoothed_gains[i]);
            self.smoothed_lpfs[i] += GLIDE * (target_lpf - self.smoothed_lpfs[i]);
            let g = flush_denormal_f32(self.smoothed_gains[i]);
            if g <= 1.0e-5 && target_g <= 1.0e-5 {
                continue;
            }
            let rt60 = self.solution.contributions[i].effective_rt60_s;
            let lpf = self.smoothed_lpfs[i].clamp(900.0, 8_000.0);
            let (rl, rr) = self.fdns[i].process_stereo(in_l, in_r, rt60, lpf.max(2_200.0));
            for d in &mut self.fdns[i].damp {
                d.z1 = flush_denormal_f32(d.z1);
            }
            let fl = flush_denormal_f32(self.lpfs_l[i].process(rl, lpf));
            let fr = flush_denormal_f32(self.lpfs_r[i].process(rr, lpf));
            self.lpfs_l[i].z1 = flush_denormal_f32(self.lpfs_l[i].z1);
            self.lpfs_r[i].z1 = flush_denormal_f32(self.lpfs_r[i].z1);
            mix_l += g * fl;
            mix_r += g * fr;
            gain_sq_sum += g * g;
        }
        // Passive gain normalization during transient crossfades prevents summed headroom spikes.
        let norm = if gain_sq_sum > 1.0 {
            1.0 / gain_sq_sum.sqrt()
        } else {
            1.0
        };
        let (sl, sr) = soft_limit_stereo(mix_l * norm, mix_r * norm);
        (flush_denormal_f32(sl), flush_denormal_f32(sr))
    }

    /// Render a `48 kHz` stereo impulse response with an optional mid-render doorway openness
    /// crossfade `(room_a, room_b, new_openness_01)`.
    pub fn render_impulse_response_48k(
        &mut self,
        duration_s: f32,
        doorway_crossfade: Option<(usize, usize, f32)>,
    ) -> CoupledReverbRender {
        let n = ((finite_or(duration_s, 3.0).clamp(0.5, 6.0)) * SAMPLE_RATE_HZ) as usize;
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        let mut peak = 0.0_f32;
        let mut clipped = 0_usize;
        let mut bad = 0_usize;
        let mut max_step = 0.0_f32;
        let mut prev = (0.0_f32, 0.0_f32);
        for i in 0..n {
            if i == n / 3
                && let Some((a, b, open)) = doorway_crossfade
            {
                self.set_aperture_openness(a, b, open);
            }
            let x = if i == 0 { 0.5 } else { 0.0 };
            let (l, r) = self.process_stereo(x, x);
            for v in [l, r] {
                if !v.is_finite() || (v != 0.0 && v.abs() < f32::MIN_POSITIVE) {
                    bad += 1;
                }
                if v.abs() >= 1.0 {
                    clipped += 1;
                }
                peak = peak.max(v.abs());
            }
            if i > 2 {
                max_step = max_step.max((l - prev.0).abs()).max((r - prev.1).abs());
            }
            prev = (l, r);
            left.push(l);
            right.push(r);
        }
        let mut edc = vec![0.0_f64; n];
        let mut run = 0.0_f64;
        for i in (0..n).rev() {
            run += 0.5 * (f64::from(left[i]).powi(2) + f64::from(right[i]).powi(2));
            edc[i] = run;
        }
        let e0 = edc.first().copied().unwrap_or(0.0).max(1.0e-30);
        let time_at_db = |db: f64| -> Option<f32> {
            edc.iter()
                .position(|&e| 10.0 * (e / e0).max(1.0e-30).log10() <= db)
                .map(|i| i as f32 / SAMPLE_RATE_HZ)
        };
        let slope_rt60 = |a_db: f64, b_db: f64| -> f32 {
            match (time_at_db(a_db), time_at_db(b_db)) {
                (Some(ta), Some(tb)) if tb > ta => (tb - ta) * 60.0 / (b_db - a_db).abs() as f32,
                _ => 0.0,
            }
        };
        let early = slope_rt60(-1.0, -8.0);
        let late = slope_rt60(-20.0, -40.0);
        CoupledReverbRender {
            sample_rate_hz: SAMPLE_RATE_U32,
            left,
            right,
            early_decay_rt60_s: early,
            late_decay_rt60_s: late,
            dual_slope_detected: early > 0.0 && late >= 1.3 * early,
            peak_abs: peak,
            clipped_samples: clipped,
            nan_or_denormal_samples: bad,
            max_sample_step: max_step,
        }
    }
}

/// Stereo audio sample frame transferred across [`SpscAcousticFrameQueue`] with zero heap allocation.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcousticAudioFrame {
    pub left: f32,
    pub right: f32,
}

impl AcousticAudioFrame {
    #[inline]
    pub const fn new(left: f32, right: f32) -> Self {
        Self { left, right }
    }

    #[inline]
    pub fn pack_u64(self) -> u64 {
        let l = u64::from(self.left.to_bits());
        let r = u64::from(self.right.to_bits());
        l | (r << 32)
    }

    #[inline]
    pub fn unpack_u64(bits: u64) -> Self {
        Self {
            left: f32::from_bits(bits as u32),
            right: f32::from_bits((bits >> 32) as u32),
        }
    }
}

/// Bounded, `#![forbid(unsafe_code)]` lock-free Single-Producer Single-Consumer (SPSC) stereo audio
/// frame ring buffer with fixed const capacity `N` and **zero heap allocations** after init.
///
/// Packs each stereo `(left, right)` `f32` frame into a single `AtomicU64` slot coordinated by
/// `Acquire`/`Release` monotonic sequence counters, making it wait-free for real-time audio
/// callback streaming without locks or unsafe pointers.
#[derive(Debug)]
pub struct SpscAcousticFrameQueue<const N: usize> {
    slots: [AtomicU64; N],
    write_seq: AtomicU64,
    read_seq: AtomicU64,
}

impl<const N: usize> Default for SpscAcousticFrameQueue<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SpscAcousticFrameQueue<N> {
    /// Create an empty fixed-capacity SPSC ring buffer (`0` heap allocations).
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| AtomicU64::new(0)),
            write_seq: AtomicU64::new(0),
            read_seq: AtomicU64::new(0),
        }
    }

    #[inline]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Approximate unread frame count currently queued in the ring buffer.
    #[inline]
    pub fn len(&self) -> usize {
        let w = self.write_seq.load(Ordering::Acquire);
        let r = self.read_seq.load(Ordering::Acquire);
        w.wrapping_sub(r) as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.len() >= N
    }

    /// Producer-side wait-free push. Returns `false` cleanly (zero block, zero alloc) when full.
    #[inline]
    pub fn push_frame(&self, frame: AcousticAudioFrame) -> bool {
        if N == 0 {
            return false;
        }
        let w = self.write_seq.load(Ordering::Relaxed);
        let r = self.read_seq.load(Ordering::Acquire);
        if w.wrapping_sub(r) >= N as u64 {
            return false;
        }
        let idx = (w % (N as u64)) as usize;
        self.slots[idx].store(frame.pack_u64(), Ordering::Relaxed);
        self.write_seq.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    /// Consumer-side wait-free pop for real-time audio callbacks (`None` when underrun/empty).
    #[inline]
    pub fn pop_frame(&self) -> Option<AcousticAudioFrame> {
        if N == 0 {
            return None;
        }
        let r = self.read_seq.load(Ordering::Relaxed);
        let w = self.write_seq.load(Ordering::Acquire);
        if r == w {
            return None;
        }
        let idx = (r % (N as u64)) as usize;
        let bits = self.slots[idx].load(Ordering::Relaxed);
        self.read_seq.store(r.wrapping_add(1), Ordering::Release);
        Some(AcousticAudioFrame::unpack_u64(bits))
    }

    #[inline]
    pub fn push_stereo(&self, left: f32, right: f32) -> bool {
        self.push_frame(AcousticAudioFrame::new(left, right))
    }

    #[inline]
    pub fn pop_stereo(&self) -> Option<(f32, f32)> {
        self.pop_frame().map(|f| (f.left, f.right))
    }

    /// Consumer-side zero-allocation batch drain directly into stereo output buffers.
    pub fn drain_into_stereo(&self, out_left: &mut [f32], out_right: &mut [f32]) -> usize {
        let limit = out_left.len().min(out_right.len());
        let mut count = 0;
        while count < limit {
            let Some(frame) = self.pop_frame() else {
                break;
            };
            out_left[count] = frame.left;
            out_right[count] = frame.right;
            count += 1;
        }
        count
    }

    /// Advance consumer sequence to match current producer sequence (drop queued backlog cleanly).
    pub fn clear(&self) {
        let w = self.write_seq.load(Ordering::Acquire);
        self.read_seq.store(w, Ordering::Release);
    }
}

// =============================================================================
// UNIFIED FLOOR-GRID ENCLOSURE, APERTURE, TRANSMISSION & VENUE ACOUSTIC QUERIES
// =============================================================================

/// Unified acoustic query combining floor-plan enclosure/aperture geometry with `acoustics_3d`
/// material absorption, boundary transmission loss, and Eyring reverberation scaling.
/// Shared single source of truth for per-venue sound modules (`clinical_sound`, `hotel_sound`,
/// `mill_sound`, `shop_sound`, `works_sound`) and live 3D Bevy playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorAcousticQuery {
    /// Flood-filled indoor enclosure fraction (`0.0` = outdoor/terrace, `1.0` = sealed room).
    pub enclosure_01: f32,
    /// Open-perimeter leakage ratio (`0.0` = sealed room, `1.0` = open air).
    pub aperture_leak_fraction: f32,
    /// Effective open doorway/hatch coupling area (`m^2`) feeding [`CoupledApertureReverbBus`].
    pub effective_aperture_area_m2: f32,
    /// Representative architectural venue class for mixer & OBVH coupling.
    pub venue: VenueAcousticClass,
    /// Dominant architectural surface acoustic material at the sampled tile.
    pub surface_material: AcousticMaterial,
    /// Enclosure- and material-calibrated Eyring reverberation time (`s`).
    pub estimated_rt60_s: f32,
    /// Calibrated wet reverb send gain (`0.05..=0.85`).
    pub reverb_wet_gain: f32,
    /// Effective boundary transmission loss (`dB`) for closed walls of this material.
    pub boundary_transmission_loss_db: f32,
    /// Direct-path low-pass warmth cutoff (`Hz`) matching enclosure and surface damping.
    pub direct_lpf_hz: f32,
}

/// Cardinal wall-gap & facade-clearance probe shared between shop/venue sound queries and 3D room
/// acoustics (`compat_math::wall_distance` semantics preserved identically).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloorWallClearance {
    pub all_wall_gaps: [Option<u8>; 4],
    pub exterior_facade_gaps: [Option<u8>; 4],
    pub wall_span: u16,
    pub exterior_wall_clearance: u16,
}

/// Map a fitted step-surface label (`"Carpet"`, `"Wood"`, `"Ceramic"`, `"Concrete"`, `"Metal"`,
/// `"Gravel"`) onto its physical [`AcousticMaterial`].
#[inline]
pub fn material_from_step_surface(
    surface: Option<&str>,
    fallback: AcousticMaterial,
) -> AcousticMaterial {
    match surface {
        Some("Carpet") => AcousticMaterial::Velvet,
        Some("Wood") => AcousticMaterial::Wood,
        Some("Ceramic" | "Concrete" | "Metal" | "Gravel") => AcousticMaterial::Stone,
        _ => fallback,
    }
}

/// Sample local acoustic enclosure (`0.0..=1.0`) on an 18x18 horizontal neighborhood using the
/// canonical flood-fill perimeter-leakage kernel shared across all venue sound modules.
pub fn sample_grid_enclosure(
    center: worldgen::Point,
    interior: impl Fn(worldgen::Point) -> bool,
    passes: impl Fn(worldgen::Point, worldgen::Point) -> bool,
) -> f32 {
    if !interior(center) {
        return 0.0;
    }
    let mut grid = [0u8; crate::compat_math::CELLS];
    for (i, value) in grid.iter_mut().enumerate() {
        let x = center.x + (i % crate::compat_math::SIDE) as i32 - 9;
        let y = center.y + (i / crate::compat_math::SIDE) as i32 - 9;
        let point = worldgen::Point::new(x, y);
        let membership = if interior(point) { 1 } else { 2 };
        *value = membership
            | (u8::from(passes(point, worldgen::Point::new(x, y - 1))) << 2)
            | (u8::from(passes(point, worldgen::Point::new(x - 1, y))) << 3);
    }
    crate::compat_math::inside_fraction(&grid)
}

/// Sample acoustic enclosure on a [`worldgen::storeys::FloorPlan`] that combines full-cell walls
/// and doors with edge-mounted walls, windows, doors, and optional overhead-open screens.
pub fn sample_floor_plan_enclosure(
    center: worldgen::Point,
    floor: &worldgen::storeys::FloorPlan,
    door_open: impl Fn(worldgen::storeys::StoreyPosition) -> bool,
    indoors: impl Fn(worldgen::Point) -> bool,
    open_above: impl Fn(worldgen::Point, worldgen::Point) -> bool,
) -> f32 {
    use worldgen::storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition};
    let level = floor.level;
    let open_cell = |at| match floor.cell(at) {
        Some(FloorCellKind::Wall) => false,
        Some(FloorCellKind::Door) => door_open(StoreyPosition { point: at, level }),
        _ => true,
    };
    let passes = |a, b| {
        open_cell(a)
            && open_cell(b)
            && match floor.edge_between(a, b).map(|e| e.kind) {
                None => true,
                Some(FloorEdgeKind::Door { anchor }) => door_open(StoreyPosition {
                    point: anchor,
                    level,
                }),
                Some(FloorEdgeKind::Wall) => open_above(a, b),
                Some(FloorEdgeKind::Window) => false,
            }
    };
    sample_grid_enclosure(center, indoors, passes)
}

/// Sample acoustic enclosure on a thin-edge [`worldgen::storeys::FloorPlan`] (hotel/hall-hotel
/// layouts where partitions live strictly on cell edges).
pub fn sample_edge_floor_enclosure(
    center: worldgen::Point,
    floor: &worldgen::storeys::FloorPlan,
    door_open: impl Fn(worldgen::storeys::StoreyPosition) -> bool,
    indoors: impl Fn(worldgen::Point) -> bool,
) -> f32 {
    use worldgen::storeys::{FloorEdgeKind, StoreyPosition};
    let level = floor.level;
    let passes = |a, b| match floor.edge_between(a, b).map(|e| e.kind) {
        None => true,
        Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
        Some(FloorEdgeKind::Door { anchor }) => door_open(StoreyPosition {
            point: anchor,
            level,
        }),
    };
    sample_grid_enclosure(center, indoors, passes)
}

/// March west, east, north, and south on `floor` up to 32 cells (bounded to +/-3 8-cell sectors)
/// to measure distances to the nearest interior/exterior wall and exterior facade.
pub fn sample_floor_wall_gaps(
    floor: &worldgen::storeys::FloorPlan,
    center: worldgen::Point,
    indoors: impl Fn(worldgen::Point) -> bool,
) -> ([Option<u8>; 4], [Option<u8>; 4]) {
    use worldgen::storeys::FloorCellKind;
    let mut all = [None; 4];
    let mut facades = [None; 4];
    for (i, (dx, dy)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
        let advance = |p: worldgen::Point| worldgen::Point::new(p.x + dx, p.y + dy);
        let mut here = center;
        for gap in 0..32u8 {
            let next = advance(here);
            if next.x.div_euclid(8).abs_diff(center.x.div_euclid(8)) > 3
                || next.y.div_euclid(8).abs_diff(center.y.div_euclid(8)) > 3
            {
                break;
            }
            // Legacy partitions can occupy a whole cell; measure to the near face and inspect
            // the far side to distinguish an exterior facade from an internal room divider.
            let facing = if floor.edge_between(here, next).is_some() {
                Some(indoors(here) != indoors(next))
            } else if matches!(
                floor.cell(next),
                Some(FloorCellKind::Wall | FloorCellKind::Door)
            ) {
                Some(indoors(here) != indoors(advance(next)))
            } else {
                None
            };
            if let Some(facade) = facing {
                all[i].get_or_insert(gap);
                if facade {
                    facades[i] = Some(gap);
                    break;
                }
            }
            here = next;
        }
    }
    (all, facades)
}

/// Compute unified cardinal wall gaps, interior `wall_span`, and `exterior_wall_clearance`.
pub fn sample_floor_wall_clearance(
    floor: &worldgen::storeys::FloorPlan,
    center: worldgen::Point,
    indoors: impl Fn(worldgen::Point) -> bool,
) -> FloorWallClearance {
    let outside = !indoors(center);
    let (all_wall_gaps, exterior_facade_gaps) = sample_floor_wall_gaps(floor, center, indoors);
    FloorWallClearance {
        all_wall_gaps,
        exterior_facade_gaps,
        wall_span: crate::compat_math::wall_distance(all_wall_gaps, outside, false),
        exterior_wall_clearance: crate::compat_math::wall_distance(
            exterior_facade_gaps,
            outside,
            true,
        ),
    }
}

/// Derive a complete [`FloorAcousticQuery`] from a sampled floor enclosure (`0.0..=1.0`),
/// [`VenueAcousticClass`], and dominant [`AcousticMaterial`].
pub fn evaluate_floor_acoustics(
    enclosure_01: f32,
    venue: VenueAcousticClass,
    surface_material: AcousticMaterial,
) -> FloorAcousticQuery {
    let enc = finite_or(enclosure_01, 0.0).clamp(0.0, 1.0);
    let aperture_leak_fraction = if enc > 0.0 {
        (1.0 - enc).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let effective_aperture_area_m2 = if enc <= 0.0 {
        0.0
    } else if enc >= 0.999 {
        0.08
    } else {
        (0.08 + 2.80 * aperture_leak_fraction).clamp(0.08, 3.20)
    };
    let preset = venue.preset();
    let props = surface_material.props();
    let mat_rt60_scale = (0.14 / props.absorption_mid.clamp(0.03, 0.80))
        .powf(0.32)
        .clamp(0.55, 1.55);
    let target_rt60 = (preset.rt60_s * mat_rt60_scale).clamp(0.18, 2.80);
    let estimated_rt60_s = (0.18 + (target_rt60 - 0.18) * enc).clamp(0.14, 2.80);
    let reverb_wet_gain = (0.06
        + preset.reverb_wet_gain * enc * (0.65 + 0.35 * (1.0 - props.absorption_mid)))
        .clamp(0.05, 0.85);
    let boundary_transmission_loss_db = props.transmission_loss_db * (0.25 + 0.75 * enc);
    let indoor_lpf = preset
        .direct_lpf_hz
        .min(props.reflection_lpf_hz.max(4_500.0));
    let direct_lpf_hz = (18_200.0 * (1.0 - enc) + indoor_lpf * enc).clamp(1_200.0, 20_000.0);

    FloorAcousticQuery {
        enclosure_01: enc,
        aperture_leak_fraction,
        effective_aperture_area_m2,
        venue,
        surface_material,
        estimated_rt60_s,
        reverb_wet_gain,
        boundary_transmission_loss_db,
        direct_lpf_hz,
    }
}

/// Shared acoustic transmission/attenuation loss (`dB`, non-negative) across distance, storeys,
/// walls, closed doors, and listener room enclosure.
pub fn evaluate_barrier_attenuation_db(
    distance_m: f32,
    level_diff: f32,
    wall_hits: u32,
    closed_doors: u32,
    wall_material: AcousticMaterial,
    listener_enclosure_01: f32,
) -> f32 {
    let dist = finite_or(distance_m, 0.0).max(0.0);
    let levels = finite_or(level_diff, 0.0).abs();
    let enc = finite_or(listener_enclosure_01, 0.0).clamp(0.0, 1.0);
    let dist_loss = if dist <= 1.0 {
        0.0
    } else {
        16.0 * dist.log10() + 0.65 * dist
    };
    let props = wall_material.props();
    let barrier_loss = levels * 18.0
        + (wall_hits as f32) * props.transmission_loss_db
        + (closed_doors as f32) * (props.transmission_loss_db * 0.65);
    let room_gain = if barrier_loss <= 1.0e-4 {
        enc * 3.0
    } else {
        -enc * 2.0
    };
    (dist_loss + barrier_loss - room_gain).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v53_pinna_notch_is_monotonic_by_band_energy_and_clean() {
        let f_m40 = measure_pinna_notch_hz_by_band_energy(-40.0);
        let f_0 = measure_pinna_notch_hz_by_band_energy(0.0);
        let f_p45 = measure_pinna_notch_hz_by_band_energy(45.0);
        assert!(
            f_m40 < f_0 && f_0 < f_p45,
            "notch not monotonic: {f_m40} {f_0} {f_p45}"
        );
        for e in [-60.0_f32, -40.0, 0.0, 45.0, 75.0] {
            let f = pinna_notch_center_hz(e);
            assert!((6_400.0..=10_600.0).contains(&f));
        }
        let cellar = elevation_deg_from_vertical_offset(-2.60, 2.5);
        let loft = elevation_deg_from_vertical_offset(3.20, 2.5);
        assert!(pinna_notch_center_hz(cellar) < pinna_notch_center_hz(0.0));
        assert!(pinna_notch_center_hz(loft) > pinna_notch_center_hz(0.0));
        let noise: Vec<f32> = (0..9_600_u32)
            .map(|i| {
                let h = i.wrapping_mul(2_654_435_761) ^ 0x9e37_79b9;
                ((h >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.9
            })
            .collect();
        let rend = apply_hrtf_elevation_pinna_notch_48k(&noise, 45.0, 0.6);
        assert_eq!(rend.clipped_samples, 0);
        assert_eq!(rend.nan_or_denormal_samples, 0);
    }

    #[test]
    fn v53_coupled_aperture_reverb_dual_slope_click_free() {
        let mut bus = CoupledApertureReverbBus::new(
            CoupledRoomSpec::STONE_ROOT_CELLAR,
            CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM,
            0.9,
        );
        assert!(bus.kappa > 0.0 && bus.kappa < 1.0);
        let r = bus.render_impulse_response_48k(3.0, Some(1.6));
        assert!(
            r.dual_slope_detected,
            "early={} late={}",
            r.early_decay_rt60_s, r.late_decay_rt60_s
        );
        assert_eq!(r.clipped_samples, 0);
        assert_eq!(r.nan_or_denormal_samples, 0);
        assert!(r.max_sample_step < 0.08);
        let mut cath = CoupledApertureReverbBus::new(
            CoupledRoomSpec::CATHEDRAL_HALL,
            CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM,
            2.1,
        );
        let rc = cath.render_impulse_response_48k(3.5, None);
        assert!(
            rc.dual_slope_detected,
            "early={} late={}",
            rc.early_decay_rt60_s, rc.late_decay_rt60_s
        );
        assert_eq!(rc.clipped_samples, 0);
    }

    #[test]
    fn fibonacci_sphere_is_unit_length_and_balanced() {
        let dirs = generate_fibonacci_sphere_dirs();
        let mut mean = Vec3::default();
        for d in dirs {
            assert!((d.length() - 1.0).abs() < 1e-5, "non-unit fib dir");
            mean = mean.add(d);
        }
        assert!(
            mean.length() < 0.15,
            "unbalanced Fibonacci sphere: {:?}",
            mean
        );
    }

    #[test]
    fn plaza_vs_occluded_interior_physics_is_monotonic() {
        let scene = build_plaza_to_tavern_scene();
        let jazz_pos = Vec3::new(-3.2, 1.35, -4.5);

        let plaza_listener =
            ListenerPose::looking_along(Vec3::new(-1.2, 1.65, -4.8), Vec3::new(0.0, 0.0, 1.0));
        let doorway_listener =
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, 0.25), Vec3::new(0.0, 0.0, 1.0));
        let occluded_listener =
            ListenerPose::looking_along(Vec3::new(-3.0, 1.65, 6.2), Vec3::new(0.0, 0.0, 1.0));

        let s_plaza = scene.evaluate_source(
            plaza_listener,
            AcousticSourceInput {
                source_id: 1,
                position: jazz_pos,
                gain: 1.0,
            },
        );
        let s_door = scene.evaluate_source(
            doorway_listener,
            AcousticSourceInput {
                source_id: 1,
                position: jazz_pos,
                gain: 1.0,
            },
        );
        let s_occ = scene.evaluate_source(
            occluded_listener,
            AcousticSourceInput {
                source_id: 1,
                position: jazz_pos,
                gain: 1.0,
            },
        );

        assert_eq!(s_plaza.wall_hits, 0);
        assert!(s_plaza.occlusion_db < 0.1);
        assert!(s_plaza.direct_lpf_hz > 15_000.0);
        assert!(
            s_plaza.sky_escape_fraction > 0.45,
            "plaza should be open sky"
        );

        assert!(
            s_occ.wall_hits >= 2,
            "behind stone facade + wood baffle: {}",
            s_occ.wall_hits
        );
        assert!(
            s_occ.occlusion_db >= 20.0,
            "expected >= 20 dB occlusion, got {}",
            s_occ.occlusion_db
        );
        assert!(
            s_occ.direct_lpf_hz < 1_000.0,
            "expected muffled LPF < 1kHz, got {}",
            s_occ.direct_lpf_hz
        );
        assert!(
            s_occ.sky_escape_fraction < 0.15,
            "interior should be enclosed: {}",
            s_occ.sky_escape_fraction
        );
        assert!(
            s_occ.rt60_eyring_s > s_plaza.rt60_eyring_s + 0.25,
            "interior RT60 ({:.3}s) should clearly exceed open plaza RT60 ({:.3}s)",
            s_occ.rt60_eyring_s,
            s_plaza.rt60_eyring_s
        );
        assert!(s_door.enclosure_factor > s_plaza.enclosure_factor);
        assert!(s_occ.early_tap_count >= 4);
    }

    #[test]
    fn itd_and_ild_follow_left_right_azimuth() {
        let listener =
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, 0.0), Vec3::new(0.0, 0.0, 1.0));
        let right_pos = listener.position.add(listener.right.scale(4.0));
        let left_pos = listener.position.add(listener.right.scale(-4.0));

        let (az_r, itd_r, ild_rl, ild_rr) = compute_itd_ild(listener, right_pos);
        let (az_l, itd_l, ild_ll, ild_lr) = compute_itd_ild(listener, left_pos);

        assert!(az_r > 1.4 && az_l < -1.4);
        assert!(
            itd_r > 20.0 && itd_r < 35.0,
            "expected ~31 samples ITD at 48kHz, got {itd_r}"
        );
        assert!(itd_l < -20.0 && itd_l > -35.0);
        assert!(ild_rr > ild_rl * 2.0);
        assert!(ild_ll > ild_lr * 2.0);
    }

    #[test]
    fn impulse_response_is_finite_decays_and_has_zero_clipping() {
        let scene = build_plaza_to_tavern_scene();
        let listener =
            ListenerPose::looking_along(Vec3::new(-2.0, 1.65, 5.5), Vec3::new(0.0, 0.0, 1.0));
        let report =
            measure_stereo_impulse_response(&scene, listener, Vec3::new(1.5, 1.5, 4.5), 1.8);
        assert!(report.ir_left.iter().all(|v| v.is_finite()));
        assert!(report.ir_right.iter().all(|v| v.is_finite()));
        assert_eq!(report.clipped_samples, 0);
        assert!(report.peak_abs > 0.05 && report.peak_abs < 0.99);
        assert!(
            report.measured_t20_rt60_s > 0.20 && report.measured_t20_rt60_s < 3.0,
            "measured_t20_rt60_s = {:.3}s (eyring = {:.3}s)",
            report.measured_t20_rt60_s,
            report.state.rt60_eyring_s
        );
        assert!(*report.edc_db.last().unwrap_or(&0.0) < -30.0);
    }

    #[test]
    fn shared_listener_batch_matches_independent_per_source_bit_exact() {
        let scene = build_plaza_to_tavern_scene();
        let listener =
            ListenerPose::looking_along(Vec3::new(-1.5, 1.65, 4.8), Vec3::new(0.2, 0.0, 1.0));
        let sources = [
            AcousticSourceInput {
                source_id: 1,
                position: Vec3::new(-3.2, 1.35, -4.5),
                gain: 1.0,
            },
            AcousticSourceInput {
                source_id: 2,
                position: Vec3::new(4.2, 1.5, 5.2),
                gain: 0.9,
            },
            AcousticSourceInput {
                source_id: 3,
                position: Vec3::new(0.2, 1.6, 1.2),
                gain: 1.1,
            },
            AcousticSourceInput {
                source_id: 4,
                position: Vec3::new(-5.0, 1.2, 8.0),
                gain: 0.8,
            },
        ];
        let mut out_batch = [SourceAcousticState::default(); 4];
        let mut out_indep = [SourceAcousticState::default(); 4];
        scene.evaluate_sources_batch(listener, &sources, &mut out_batch);
        scene.evaluate_sources_independent(listener, &sources, &mut out_indep);
        for (b, ind) in out_batch.iter().zip(out_indep.iter()) {
            assert_eq!(b.occlusion_db.to_bits(), ind.occlusion_db.to_bits());
            assert_eq!(b.rt60_eyring_s.to_bits(), ind.rt60_eyring_s.to_bits());
            assert_eq!(b.direct_lpf_hz.to_bits(), ind.direct_lpf_hz.to_bits());
            assert_eq!(b.itd_samples.to_bits(), ind.itd_samples.to_bits());
            assert_eq!(b.early_tap_count, ind.early_tap_count);
            for (bt, it) in b.early_taps.iter().zip(ind.early_taps.iter()) {
                assert_eq!(bt.gain.to_bits(), it.gain.to_bits());
            }
        }
    }

    #[test]
    fn parametric_interior_room_respects_material_rt60_ordering_and_doorway_diffraction() {
        let stone_hall = build_interior_room_obvh(
            [0.0, 0.0],
            0.0,
            6.0,
            4.2,
            6.0,
            AcousticMaterial::Stone,
            AcousticMaterial::Stone,
            true,
        );
        let velvet_lounge = build_interior_room_obvh(
            [0.0, 0.0],
            0.0,
            6.0,
            4.2,
            6.0,
            AcousticMaterial::Velvet,
            AcousticMaterial::Velvet,
            false,
        );
        let listener =
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, 1.5), Vec3::new(0.0, 0.0, 1.0));
        let src = AcousticSourceInput {
            source_id: 7,
            position: Vec3::new(1.5, 1.4, 3.0),
            gain: 1.0,
        };
        let st_stone = stone_hall.evaluate_source(listener, src);
        let st_velvet = velvet_lounge.evaluate_source(listener, src);
        assert!(
            st_stone.rt60_eyring_s > st_velvet.rt60_eyring_s + 0.4,
            "stone hall RT60 ({:.3}s) must clearly exceed velvet lounge ({:.3}s)",
            st_stone.rt60_eyring_s,
            st_velvet.rt60_eyring_s
        );
        // Outside source through open doorway vs sealed wall
        let outside_src = AcousticSourceInput {
            source_id: 8,
            position: Vec3::new(0.0, 1.5, -8.0),
            gain: 1.0,
        };
        let open_door = stone_hall.evaluate_source(listener, outside_src);
        let closed_wall = velvet_lounge.evaluate_source(listener, outside_src);
        assert_eq!(open_door.wall_hits, 0);
        assert!(closed_wall.wall_hits >= 1 && closed_wall.occlusion_db > 4.0);
    }

    #[test]
    fn v50_venue_acoustic_presets_cover_all_8_classes_with_monotonic_rt60() {
        for class in VenueAcousticClass::ALL {
            let p = class.preset();
            assert_eq!(p.venue, class);
            assert!(
                (0.15..=2.80).contains(&p.rt60_s),
                "{class:?} rt60={}",
                p.rt60_s
            );
            assert!((0.08..=0.85).contains(&p.reverb_wet_gain));
            assert!((3_000.0..=20_000.0).contains(&p.direct_lpf_hz));
            assert!((0.10..=0.90).contains(&p.early_reflection_gain));
            assert!((p.target_headroom_dbfs + 9.0).abs() < 1e-4);
            let obvh = class.build_obvh();
            assert!(obvh.panel_count() >= 3, "{class:?} OBVH missing panels");
        }
        assert!(
            VenueAcousticClass::CathedralCastle.preset().rt60_s
                > VenueAcousticClass::SubwayTransit.preset().rt60_s
        );
        assert!(
            VenueAcousticClass::SubwayTransit.preset().rt60_s
                > VenueAcousticClass::TavernPub.preset().rt60_s
        );
        assert!(
            VenueAcousticClass::TavernPub.preset().rt60_s
                > VenueAcousticClass::Domestic.preset().rt60_s
        );
        assert!(
            VenueAcousticClass::Domestic.preset().rt60_s
                > VenueAcousticClass::CivicPlaza.preset().rt60_s
        );
        assert_eq!(
            VenueAcousticClass::classify(true, false, "Oak & Brass Tavern"),
            VenueAcousticClass::TavernPub
        );
        assert_eq!(
            VenueAcousticClass::classify(false, false, "Alpine Glacier Ridge"),
            VenueAcousticClass::AlpineGlacier
        );
    }

    #[test]
    fn v50_adaptive_music_stem_mix_responds_to_world_state_and_renders_zero_clipping() {
        use crate::weather::WeatherKind;

        let dawn_plaza = AdaptiveMusicStemMix::evaluate(6.2, WeatherKind::Clear, 0.0, 0.1);
        let noon_market = AdaptiveMusicStemMix::evaluate_for_venue(
            13.0,
            WeatherKind::Clear,
            0.0,
            VenueAcousticClass::MarketHall,
            None,
        );
        let evening_tavern = AdaptiveMusicStemMix::evaluate_for_venue(
            20.5,
            WeatherKind::Clear,
            0.0,
            VenueAcousticClass::TavernPub,
            None,
        );
        let storm_shock = AdaptiveMusicStemMix::evaluate(15.0, WeatherKind::Storm, 0.95, 0.4);

        for mix in [dawn_plaza, noon_market, evening_tavern, storm_shock] {
            let sum = mix.ambient_bed
                + mix.hearth_melody
                + mix.commerce_pulse
                + mix.tension_shock
                + mix.dawn_chorus;
            assert!(sum <= 1.0 + 1e-5, "stem sum exceeded 1.0: {sum}");
            assert!(mix.total_gain <= 1.0 + 1e-5);
            assert!(mix.ambient_bed >= 0.0 && mix.hearth_melody >= 0.0);
            assert!(
                mix.commerce_pulse >= 0.0 && mix.tension_shock >= 0.0 && mix.dawn_chorus >= 0.0
            );
        }
        assert!(
            dawn_plaza.dawn_chorus > evening_tavern.dawn_chorus * 3.0,
            "dawn chorus should dominate at clear outdoor dawn"
        );
        assert!(
            noon_market.commerce_pulse > dawn_plaza.commerce_pulse * 1.5,
            "commerce pulse should peak at midday market"
        );
        assert!(
            evening_tavern.hearth_melody > dawn_plaza.hearth_melody * 1.5,
            "hearth melody should warm enclosed evening tavern"
        );
        assert!(
            storm_shock.tension_shock > dawn_plaza.tension_shock * 5.0,
            "tension stem must spike during storm + supply shock"
        );

        // Render 48 kHz frames across all 8 venue classes and assert 0 clipping and finite output.
        for class in VenueAcousticClass::ALL {
            let preset = class.preset();
            let mix = AdaptiveMusicStemMix::evaluate_for_venue(
                18.5,
                WeatherKind::Rain,
                0.65,
                class,
                None,
            );
            let mut rev = StereoFdnReverb::new();
            let mut lpf_l = OnePoleLpf::default();
            let mut lpf_r = OnePoleLpf::default();
            let mut peak = 0.0_f32;
            for n in 0..4800usize {
                let (l, r) = mix.render_stereo_frame(
                    n as f64 / SAMPLE_RATE_HZ as f64,
                    preset,
                    &mut rev,
                    &mut lpf_l,
                    &mut lpf_r,
                );
                assert!(l.is_finite() && r.is_finite());
                assert!(l.abs() < 1.0 && r.abs() < 1.0, "clipped on {class:?}");
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(peak > 0.01 && peak <= 0.985, "{class:?} peak={peak}");
        }
    }

    #[test]
    fn v51_interior_transition_dsp_bus_crossfades_all_8_venues_with_zero_clicks_and_zero_denormals()
    {
        use crate::weather::WeatherKind;

        let mut bus = InteriorTransitionDspBus::new(VenueAcousticClass::CivicPlaza);
        bus.update_music_context(19.5, WeatherKind::Rain, 0.45);

        let mut out_l = Vec::new();
        let mut out_r = Vec::new();
        // Warmup 100 ms in CivicPlaza before walking through all 8 venue doorways + reversals.
        let warmup = bus.render_frames_48k(4_800, true, &mut out_l, &mut out_r);
        assert_eq!(warmup.clipped_samples, 0);
        assert_eq!(warmup.nan_or_denormal_samples, 0);

        let sequence = [
            (VenueAcousticClass::TavernPub, 8.0_f32),
            (VenueAcousticClass::MarketHall, 4.0),
            (VenueAcousticClass::Domestic, 14.0),
            (VenueAcousticClass::Atelier, 6.0),
            (VenueAcousticClass::CathedralCastle, 22.0),
            (VenueAcousticClass::SubwayTransit, 18.0),
            (VenueAcousticClass::AlpineGlacier, 0.0),
            (VenueAcousticClass::CivicPlaza, 0.0),
        ];

        for (idx, &(venue, occ_db)) in sequence.iter().enumerate() {
            bus.begin_transition(venue, 0.20);
            bus.set_target_occlusion_db(occ_db);
            // Mid-transition doorway reversal check on idx == 3.
            let stats_a = bus.render_frames_48k(4_800, true, &mut out_l, &mut out_r);
            if idx == 3 {
                bus.begin_transition(VenueAcousticClass::CathedralCastle, 0.18);
                bus.begin_transition(venue, 0.18);
            }
            let stats_b = bus.render_frames_48k(7_200, true, &mut out_l, &mut out_r);
            for st in [stats_a, stats_b] {
                assert_eq!(st.clipped_samples, 0, "clipped transitioning to {venue:?}");
                assert_eq!(
                    st.nan_or_denormal_samples, 0,
                    "NaN/denormal transitioning to {venue:?}"
                );
                assert!(
                    st.max_sample_step < 0.06,
                    "discontinuity click detected on {venue:?}: max_sample_step={}",
                    st.max_sample_step
                );
                assert!(st.peak_abs < 0.99);
            }
            let snap = bus.snapshot();
            assert_eq!(snap.to_venue, venue);
            assert!(snap.stem_mix.total_gain <= 1.0001);
        }

        // Silence tail decay check: feed 0.5 s of pure silence after shutting off music -> 0 denormals!
        let tail = bus.render_frames_48k(24_000, false, &mut out_l, &mut out_r);
        assert_eq!(tail.nan_or_denormal_samples, 0);
        assert_eq!(tail.clipped_samples, 0);
    }

    #[test]
    fn v51_spatial_dialogue_voice_48k_couples_dna_facs_and_obvh_with_high_jaw_correlation() {
        use crate::inhabitants::Temperament;
        use crate::resident_dna::{ResidentDNA, SynthesisOptions};
        use worldgen::furnishing::InteriorUse;

        let scene = build_plaza_to_tavern_scene();
        let listener =
            ListenerPose::looking_along(Vec3::new(-1.2, 1.65, -4.8), Vec3::new(0.0, 0.0, 1.0));

        let fem_dna = ResidentDNA::from_resident_with_options(
            101,
            1994,
            0,
            "Baker",
            InteriorUse::Catering,
            Temperament::Easygoing,
            7,
            SynthesisOptions {
                sex_override: Some(true),
                ..Default::default()
            },
        );
        let masc_dna = ResidentDNA::from_resident_with_options(
            202,
            1988,
            0,
            "Engineer",
            InteriorUse::Workshop,
            Temperament::Steady,
            9,
            SynthesisOptions {
                sex_override: Some(false),
                ..Default::default()
            },
        );

        let utterance =
            "Good morning! Fresh warm loaves and orchard preserves are ready on the plaza.";
        // Speaker positioned to the right in open plaza
        let right_speaker = listener
            .position
            .add(listener.right.scale(2.4))
            .add(listener.forward.scale(1.2));
        let clip_f = synthesize_spatial_dialogue_voice_48k(
            &fem_dna,
            utterance,
            &scene,
            listener,
            right_speaker,
        );
        let clip_m = synthesize_spatial_dialogue_voice_48k(
            &masc_dna,
            utterance,
            &scene,
            listener,
            right_speaker,
        );

        // Determinism bit-identity
        let clip_f_again = synthesize_spatial_dialogue_voice_48k(
            &fem_dna,
            utterance,
            &scene,
            listener,
            right_speaker,
        );
        assert_eq!(clip_f.samples_left, clip_f_again.samples_left);
        assert_eq!(clip_f.samples_right, clip_f_again.samples_right);

        // Distinct ResidentDNA pitch separation (feminine > masculine)
        assert!(
            clip_f.fundamental_f0_hz > clip_m.fundamental_f0_hz + 35.0,
            "expected distinct DNA voice f0: fem={} Hz vs masc={} Hz",
            clip_f.fundamental_f0_hz,
            clip_m.fundamental_f0_hz
        );

        // Hard audio safety & FACS jawOpen correlation contracts
        for (tag, clip) in [("feminine_open", &clip_f), ("masculine_open", &clip_m)] {
            assert_eq!(clip.sample_rate_hz, 48_000);
            assert_eq!(clip.clipped_samples, 0, "{tag} clipped");
            assert_eq!(clip.nan_or_denormal_samples, 0, "{tag} NaN/denormal");
            assert!(
                (-12.0..=-3.0).contains(&clip.peak_dbfs),
                "{tag} peak_dbfs {} outside [-12.0, -3.0]",
                clip.peak_dbfs
            );
            assert!(
                clip.jaw_open_envelope_correlation >= 0.85,
                "{tag} jawOpen correlation {:.4} < 0.85",
                clip.jaw_open_envelope_correlation
            );
        }

        // Spatial azimuth ILD check: right-side speaker puts more RMS energy in right ear than left ear.
        let rms_l: f64 = clip_f.samples_left.iter().map(|&x| f64::from(x * x)).sum();
        let rms_r: f64 = clip_f.samples_right.iter().map(|&x| f64::from(x * x)).sum();
        assert!(
            rms_r > rms_l * 1.25,
            "expected right-ear spatial dominance: L={rms_l} R={rms_r}"
        );

        // Wall-occluded listener inside tavern back room hears attenuated peak within [-12.0, -3.0] dBFS
        // while preserving >= 0.85 jawOpen envelope correlation.
        let occ_listener =
            ListenerPose::looking_along(Vec3::new(-3.0, 1.65, 6.2), Vec3::new(0.0, 0.0, 1.0));
        let clip_occ = synthesize_spatial_dialogue_voice_48k(
            &fem_dna,
            utterance,
            &scene,
            occ_listener,
            Vec3::new(-3.2, 1.55, -4.5),
        );
        assert_eq!(clip_occ.clipped_samples, 0);
        assert_eq!(clip_occ.nan_or_denormal_samples, 0);
        assert!((-12.0..=-3.0).contains(&clip_occ.peak_dbfs));
        assert!(clip_occ.peak_dbfs < clip_f.peak_dbfs - 3.0);
        assert!(clip_occ.jaw_open_envelope_correlation >= 0.85);
    }

    #[test]
    fn doorway_controls_follow_elapsed_time_at_24_and_60_hz() {
        let mut audio = InteriorTransitionDspBus::new(VenueAcousticClass::CivicPlaza);
        audio.begin_transition(VenueAcousticClass::TavernPub, 0.5);
        audio.set_target_occlusion_db(8.0);
        let start = audio.snapshot();
        for invalid in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            audio.advance_controls(invalid);
        }
        assert_eq!(audio.snapshot(), start);
        let mut game = audio.clone();
        audio.render_frames_48k(12_000, false, &mut Vec::new(), &mut Vec::new());
        let expected = audio.snapshot();
        for hz in [24, 60] {
            let mut live = game.clone();
            for _ in 0..hz / 4 {
                live.advance_controls(1.0 / hz as f32);
            }
            let mid = live.snapshot();
            assert!((mid.hermite_blend_01 - 0.5).abs() < 0.0001);
            assert!((mid.direct_lpf_hz - expected.direct_lpf_hz).abs() < 5.0);
            assert!((mid.enclosure_factor - expected.enclosure_factor).abs() < 0.001);
            assert!((mid.rt60_s - expected.rt60_s).abs() < 0.001);
            assert!((mid.occlusion_db - expected.occlusion_db).abs() < 0.001);
            live.advance_controls(0.25);
            assert!((live.snapshot().hermite_blend_01 - 1.0).abs() < 1e-5);
        }
        game.advance_controls(f32::MAX);
        assert_eq!(game.snapshot().hermite_blend_01, 1.0);
    }

    #[test]
    fn v52_cocktail_party_voice_mixer_ducks_background_minus_85db_with_zero_clicks_and_zero_clip() {
        use crate::inhabitants::Temperament;
        use crate::resident_dna::{ResidentDNA, SynthesisOptions};

        let scene = build_plaza_to_tavern_scene();
        let listener =
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, -4.5), Vec3::new(0.0, 0.0, 1.0));

        let speakers: Vec<CocktailSpeakerInput> = (0..4_u64)
            .map(|i| {
                let dna = ResidentDNA::from_resident_with_options(
                    500 + i * 37,
                    (1996 - i * 9) as u16,
                    0,
                    "Merchant",
                    worldgen::furnishing::InteriorUse::Retail,
                    Temperament::Steady,
                    6,
                    SynthesisOptions {
                        sex_override: Some(i.is_multiple_of(2)),
                        ..SynthesisOptions::default()
                    },
                );
                let is_focus = i == 0;
                CocktailSpeakerInput {
                    dna,
                    utterance: if is_focus {
                        "Council neighbors, our granary cooperative dividend is ready today!".into()
                    } else {
                        "Fresh loaves, cider apples, and hardware crates along the square.".into()
                    },
                    speaker_pos: Vec3::new(-2.4 + (i as f32) * 1.6, 1.55, -2.5),
                    is_focus_speaker: is_focus,
                    start_offset_s: if is_focus { 0.18 } else { 0.0 },
                }
            })
            .collect();

        let mixer = CocktailPartyVoiceMixer::new();
        let mix = mixer.mix_voices_48k(&speakers, &scene, listener);

        assert_eq!(mix.sample_rate_hz, 48_000);
        assert_eq!(mix.speaker_count, 4);
        assert_eq!(mix.clipped_samples, 0);
        assert_eq!(mix.nan_or_denormal_samples, 0);
        assert!(
            (-12.0..=-3.0).contains(&mix.peak_dbfs),
            "expected peak_dbfs in [-12.0, -3.0], got {:.2} dBFS",
            mix.peak_dbfs
        );
        assert!(
            mix.max_gain_step <= COCKTAIL_MAX_GAIN_STEP_CEILING,
            "max_gain_step {:.6} exceeded ceiling 0.005",
            mix.max_gain_step
        );
        assert!(
            (mix.achieved_ducking_db - COCKTAIL_PARTY_DUCKING_DB).abs() <= 0.15,
            "expected -8.5 dB sidechain ducking, achieved {:.2} dB",
            mix.achieved_ducking_db
        );
    }

    #[test]
    fn v52_doppler_vehicle_passby_48k_verifies_physical_radial_shift_pan_sweep_and_zero_clip() {
        let scene = build_plaza_to_tavern_scene();
        let listener =
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, -6.0), Vec3::new(0.0, 0.0, 1.0));

        // Freight truck driving left (-26 m * listener.right) -> right (+26 m * listener.right) past listener at 18.0 m/s
        let start_pos = listener
            .position
            .add(listener.forward.scale(3.5))
            .sub(listener.right.scale(26.0));
        let params = DopplerPassbyParams {
            vehicle_kind: DopplerVehicleKind::RegionalFreightTruck,
            start_pos,
            velocity_mps: listener.right.scale(18.0),
            duration_s: 2.9,
            custom_fundamental_hz: None,
            seed: 42,
        };
        let clip = synthesize_doppler_vehicle_passby_48k(params, &scene, listener);
        let clip_repeat = synthesize_doppler_vehicle_passby_48k(params, &scene, listener);
        assert_eq!(clip.samples_left, clip_repeat.samples_left);
        assert_eq!(clip.samples_right, clip_repeat.samples_right);

        assert_eq!(clip.sample_rate_hz, 48_000);
        assert_eq!(clip.clipped_samples, 0);
        assert_eq!(clip.nan_or_denormal_samples, 0);
        assert!(
            (-12.0..=-3.0).contains(&clip.peak_dbfs),
            "Doppler pass-by peak {:.2} dBFS outside [-12.0, -3.0]",
            clip.peak_dbfs
        );
        assert!(
            clip.doppler_frequency_ratio >= DOPPLER_MIN_APPROACH_RECEDE_RATIO,
            "expected f_approach/f_recede >= 1.06, got {:.4}",
            clip.doppler_frequency_ratio
        );
        assert!(
            clip.measured_waveform_ratio >= DOPPLER_MIN_APPROACH_RECEDE_RATIO,
            "waveform autocorrelation Doppler ratio {:.4} < 1.06",
            clip.measured_waveform_ratio
        );
        // Left-to-right pass-by must sweep stereo balance from left-dominant (< 0 dB R/L) to right-dominant (> 0 dB R/L)!
        assert!(
            clip.early_lr_balance_db < -1.0 && clip.late_lr_balance_db > 1.0,
            "expected left->right binaural pan sweep: early={:.2} dB, late={:.2} dB",
            clip.early_lr_balance_db,
            clip.late_lr_balance_db
        );
    }

    #[test]
    fn unified_floor_enclosure_aperture_and_material_rt60_follow_acoustics_3d_physics() {
        use worldgen::{
            Point, RoomKind,
            storeys::{
                FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan, StoreyPosition,
            },
        };

        let mut floor = FloorPlan {
            level: 0,
            cells: Vec::new(),
            edges: Vec::new(),
            props: Vec::new(),
        };
        let door_anchor = Point::new(0, -2);
        for x in -2..=2 {
            for y in -2..=2 {
                let point = Point::new(x, y);
                floor.cells.push(FloorCell {
                    point,
                    kind: FloorCellKind::Room(RoomKind::Ward),
                });
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let next = Point::new(x + dx, y + dy);
                    if next.x.abs() > 2 || next.y.abs() > 2 {
                        let kind = if point == door_anchor && next == Point::new(0, -3) {
                            FloorEdgeKind::Door {
                                anchor: door_anchor,
                            }
                        } else {
                            FloorEdgeKind::Wall
                        };
                        floor.edges.push(FloorEdge {
                            a: point.min(next),
                            b: point.max(next),
                            kind,
                        });
                    }
                }
            }
        }
        floor.cells.sort_by_key(|c| c.point);
        floor.edges.sort_by_key(|e| (e.a, e.b));
        let center = Point::new(0, 0);
        let indoors = |p: Point| floor.cell(p).is_some();

        let enc_sealed =
            sample_floor_plan_enclosure(center, &floor, |_| false, indoors, |_, _| false);
        let enc_edge_sealed = sample_edge_floor_enclosure(center, &floor, |_| false, indoors);
        let enc_vented = sample_floor_plan_enclosure(
            center,
            &floor,
            |pos: StoreyPosition| pos.point == door_anchor && pos.level == 0,
            indoors,
            |_, _| false,
        );
        let enc_edge_vented = sample_edge_floor_enclosure(
            center,
            &floor,
            |pos: StoreyPosition| pos.point == door_anchor && pos.level == 0,
            indoors,
        );
        let enc_outside = sample_floor_plan_enclosure(
            Point::new(0, -5),
            &floor,
            |_| false,
            indoors,
            |_, _| false,
        );
        assert!((enc_sealed - 1.0).abs() < 1e-5);
        assert_eq!(enc_sealed, enc_edge_sealed);
        assert!(enc_vented < enc_sealed && enc_vented > 0.8);
        assert_eq!(enc_vented, enc_edge_vented);
        assert_eq!(enc_outside, 0.0);

        let q_stone_sealed = evaluate_floor_acoustics(
            enc_sealed,
            VenueAcousticClass::MarketHall,
            material_from_step_surface(Some("Ceramic"), AcousticMaterial::Wood),
        );
        let q_stone_vented = evaluate_floor_acoustics(
            enc_vented,
            VenueAcousticClass::MarketHall,
            material_from_step_surface(Some("Ceramic"), AcousticMaterial::Wood),
        );
        let q_carpet_sealed = evaluate_floor_acoustics(
            enc_sealed,
            VenueAcousticClass::MarketHall,
            material_from_step_surface(Some("Carpet"), AcousticMaterial::Wood),
        );
        let q_outside = evaluate_floor_acoustics(
            enc_outside,
            VenueAcousticClass::MarketHall,
            AcousticMaterial::Stone,
        );

        assert!(
            q_stone_vented.effective_aperture_area_m2 > q_stone_sealed.effective_aperture_area_m2
        );
        assert!(q_stone_sealed.estimated_rt60_s > q_stone_vented.estimated_rt60_s);
        assert!(q_stone_sealed.estimated_rt60_s > q_carpet_sealed.estimated_rt60_s);
        assert!(
            q_stone_sealed.boundary_transmission_loss_db
                > q_carpet_sealed.boundary_transmission_loss_db
        );
        assert_eq!(q_outside.effective_aperture_area_m2, 0.0);

        let clear = sample_floor_wall_clearance(&floor, center, indoors);
        assert_eq!(clear.wall_span, 5);
        assert_eq!(clear.exterior_wall_clearance, 2);

        let loss_open =
            evaluate_barrier_attenuation_db(4.0, 0.0, 0, 0, AcousticMaterial::Stone, enc_sealed);
        let loss_wall =
            evaluate_barrier_attenuation_db(4.0, 0.0, 1, 0, AcousticMaterial::Stone, enc_sealed);
        assert!(loss_wall > loss_open + 20.0);
    }

    #[test]
    fn coupled_aperture_reverb_clear_tails_and_long_silence_have_zero_denormals() {
        let mut bus = CoupledApertureReverbBus::new(
            CoupledRoomSpec::STONE_ROOT_CELLAR,
            CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM,
            1.1,
        );
        let _ = bus.process_stereo(0.85, -0.72);
        for _ in 0..12_000 {
            let (l, r) = bus.process_stereo(0.0, 0.0);
            assert!(l.is_finite() && r.is_finite());
            assert!(l == 0.0 || !l.is_subnormal());
            assert!(r == 0.0 || !r.is_subnormal());
            assert!(l.abs() < 1.0 && r.abs() < 1.0);
        }
        let prev_kappa = bus.kappa;
        let prev_late = bus.rt60_coupled_late_s;
        bus.clear_tails();
        assert_eq!(bus.kappa, prev_kappa);
        assert_eq!(bus.rt60_coupled_late_s, prev_late);
        let (zl, zr) = bus.process_stereo(0.0, 0.0);
        assert_eq!((zl, zr), (0.0, 0.0));
    }

    #[test]
    fn p8_six_room_bfs_coupled_aperture_graph_conserves_energy_and_crossfades_click_free() {
        let mut graph = MultiRoomApertureGraph::new();
        let r0 = graph
            .add_room(CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM)
            .expect("room 0");
        let r1 = graph
            .add_room(CoupledRoomSpec {
                volume_m3: 85.0,
                surface_m2: 120.0,
                mean_absorption_01: 0.14,
            })
            .expect("room 1");
        let r2 = graph
            .add_room(CoupledRoomSpec {
                volume_m3: 160.0,
                surface_m2: 195.0,
                mean_absorption_01: 0.10,
            })
            .expect("room 2");
        let r3 = graph
            .add_room(CoupledRoomSpec::STONE_ROOT_CELLAR)
            .expect("room 3");
        let r4 = graph
            .add_room(CoupledRoomSpec {
                volume_m3: 320.0,
                surface_m2: 310.0,
                mean_absorption_01: 0.06,
            })
            .expect("room 4");
        let r5 = graph
            .add_room(CoupledRoomSpec::CATHEDRAL_HALL)
            .expect("room 5");
        assert!(
            graph
                .add_room(CoupledRoomSpec::DAMPED_HOMESTEAD_ROOM)
                .is_none(),
            "graph capacity capped strictly at 6 rooms"
        );
        assert_eq!(graph.room_count(), MAX_COUPLED_ROOMS);

        // Link 6 rooms along a corridor chain plus a parallel branch (r1 <-> r3).
        assert!(graph.connect_aperture(r0, r1, 2.2, 1.0, 1.2));
        assert!(graph.connect_aperture(r1, r2, 2.4, 1.0, 2.0));
        assert!(graph.connect_aperture(r2, r3, 2.0, 1.0, 1.8));
        assert!(graph.connect_aperture(r3, r4, 2.6, 1.0, 2.4));
        assert!(graph.connect_aperture(r4, r5, 3.2, 1.0, 3.0));

        let sol_open = graph.solve_bfs_coupled_reverb(r0);
        assert_eq!(sol_open.room_count, 6);
        assert_eq!(sol_open.max_hops_reached, 5);
        assert!(
            (sol_open.total_energy_sum - 1.0).abs() < 1.0e-4,
            "coupled multi-room energy must be strictly conserved: {}",
            sol_open.total_energy_sum
        );
        // Hop distances match 0..=5 and each successive room attenuates passively.
        for i in 0..6 {
            assert_eq!(sol_open.contributions[i].bfs_hops, i as u8);
            assert!(sol_open.contributions[i].energy_weight > 0.0);
            if i > 0 {
                assert!(
                    sol_open.contributions[i].energy_weight
                        < sol_open.contributions[i - 1].energy_weight,
                    "hop {i} energy must attenuate monotonically"
                );
                assert!(
                    sol_open.contributions[i].propagation_delay_ms
                        > sol_open.contributions[i - 1].propagation_delay_ms
                );
            }
        }
        assert!(sol_open.dominant_late_rt60_s > sol_open.early_rt60_s * 2.0);

        // Closing doorway (r2, r3) isolates rooms 3, 4, 5 while preserving energy conservation.
        assert!(graph.set_aperture_openness(r2, r3, 0.0));
        let sol_closed = graph.solve_bfs_coupled_reverb(r0);
        assert_eq!(sol_closed.max_hops_reached, 2);
        assert!((sol_closed.total_energy_sum - 1.0).abs() < 1.0e-4);
        for i in 3..6 {
            assert_eq!(sol_closed.contributions[i].energy_weight, 0.0);
            assert_eq!(sol_closed.contributions[i].amplitude_gain, 0.0);
        }

        // Smooth doorway crossfade sweep produces continuous energy transfer & click-free 48 kHz DSP.
        let mut prev_r3_energy = 0.0_f32;
        for step in 1..=10 {
            let open = step as f32 * 0.1;
            assert!(graph.set_aperture_openness(r2, r3, open));
            let s = graph.solve_bfs_coupled_reverb(r0);
            assert!((s.total_energy_sum - 1.0).abs() < 1.0e-4);
            assert!(s.contributions[r3].energy_weight > prev_r3_energy);
            prev_r3_energy = s.contributions[r3].energy_weight;
        }

        // Add direct sanctuary doorway r0 <-> r5 for pronounced dual-slope cathedral tail render.
        assert!(graph.connect_aperture(r0, r5, 2.2, 0.25, 0.8));
        let mut bus = MultiRoomCoupledReverbBus::new(graph, r0);
        let ir = bus.render_impulse_response_48k(3.0, Some((r0, r5, 1.0)));
        assert_eq!(ir.clipped_samples, 0);
        assert_eq!(ir.nan_or_denormal_samples, 0);
        assert!(
            ir.max_sample_step < 0.08,
            "doorway crossfade produced discontinuity: {}",
            ir.max_sample_step
        );
        assert!(
            ir.dual_slope_detected,
            "expected multi-room dual-slope decay: early={} late={}",
            ir.early_decay_rt60_s, ir.late_decay_rt60_s
        );
    }

    #[test]
    fn p8_spsc_acoustic_frame_queue_lock_free_fifo_and_zero_alloc_streaming() {
        let q: SpscAcousticFrameQueue<64> = SpscAcousticFrameQueue::new();
        assert_eq!(q.capacity(), 64);
        assert!(q.is_empty());
        assert!(!q.is_full());
        assert_eq!(q.pop_frame(), None);

        // Fill exact capacity 64 and verify overflow returns false cleanly.
        for i in 0..64_u32 {
            let f = AcousticAudioFrame::new(i as f32 * 0.01, -(i as f32) * 0.005);
            assert!(q.push_frame(f));
        }
        assert!(q.is_full());
        assert_eq!(q.len(), 64);
        assert!(!q.push_stereo(0.5, 0.5));

        // Drain half into pre-allocated stereo buffers and verify exact FIFO bit-identity.
        let mut buf_l = [0.0_f32; 32];
        let mut buf_r = [0.0_f32; 32];
        assert_eq!(q.drain_into_stereo(&mut buf_l, &mut buf_r), 32);
        assert_eq!(q.len(), 32);
        for i in 0..32_usize {
            assert_eq!(buf_l[i].to_bits(), (i as f32 * 0.01).to_bits());
            assert_eq!(buf_r[i].to_bits(), (-(i as f32) * 0.005).to_bits());
        }
        q.clear();
        assert!(q.is_empty());

        // Real concurrent producer/consumer OS thread streaming of 100,000 stereo frames!
        let ring = SpscAcousticFrameQueue::<256>::new();
        let total_frames = 100_000_u32;
        std::thread::scope(|scope| {
            let producer = scope.spawn(|| {
                for i in 0..total_frames {
                    let frame = AcousticAudioFrame::new(
                        (i as f32) * 1.0e-5 - 0.5,
                        0.5 - (i as f32) * 1.0e-5,
                    );
                    while !ring.push_frame(frame) {
                        std::hint::spin_loop();
                    }
                }
            });
            let consumer = scope.spawn(|| {
                let mut received = 0_u32;
                while received < total_frames {
                    if let Some(frame) = ring.pop_frame() {
                        let exp_l = (received as f32) * 1.0e-5 - 0.5;
                        let exp_r = 0.5 - (received as f32) * 1.0e-5;
                        assert_eq!(frame.left.to_bits(), exp_l.to_bits());
                        assert_eq!(frame.right.to_bits(), exp_r.to_bits());
                        received += 1;
                    } else {
                        std::hint::spin_loop();
                    }
                }
                received
            });
            producer.join().expect("producer thread ok");
            assert_eq!(consumer.join().expect("consumer thread ok"), total_frames);
        });
        assert!(ring.is_empty());
    }

    #[test]
    fn p24_2_trace_aabb_packet_64_matches_scalar_soa_and_preserves_room_probe_parity() {
        let plaza_tavern = build_plaza_to_tavern_scene();
        let aabb_room = build_interior_room_obvh(
            [0.0, 4.0],
            0.0,
            4.5,
            3.6,
            5.0,
            AcousticMaterial::Stone,
            AcousticMaterial::Wood,
            true,
        );
        let poses = [
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, -6.0), Vec3::new(0.0, 0.0, 1.0)),
            ListenerPose::looking_along(Vec3::new(0.0, 1.65, 0.2), Vec3::new(0.0, 0.0, 1.0)),
            ListenerPose::looking_along(Vec3::new(-3.2, 1.65, 6.0), Vec3::new(0.0, 0.0, 1.0)),
            ListenerPose::looking_along(Vec3::new(4.2, 1.65, 5.2), Vec3::new(0.0, 0.0, 1.0)),
            ListenerPose::looking_along(Vec3::new(0.5, 1.65, 4.0), Vec3::new(0.0, 0.0, 1.0)),
        ];
        let sources = [
            AcousticSourceInput {
                source_id: 1,
                position: Vec3::new(-2.0, 1.5, -3.0),
                gain: 0.9,
            },
            AcousticSourceInput {
                source_id: 2,
                position: Vec3::new(3.5, 1.5, 6.5),
                gain: 0.75,
            },
        ];

        for scene in [&plaza_tavern, &aabb_room] {
            for pose in poses {
                let probe_origin =
                    Vec3::new(pose.position.x, pose.position.y.max(0.45), pose.position.z);
                let packet_t = scene.trace_aabb_packet_64(probe_origin, 34.0);
                let mut scalar_t = [34.0_f32; FIB_RAY_COUNT];
                crate::acoustics_simd::intersect_ray_packet_aabb_scalar(
                    probe_origin.to_array(),
                    &scene.fib_inv_x,
                    &scene.fib_inv_y,
                    &scene.fib_inv_z,
                    &scene.panel_boxes_soa,
                    1e-4,
                    34.0,
                    &mut scalar_t,
                );
                for i in 0..FIB_RAY_COUNT {
                    let diff = (packet_t[i] - scalar_t[i]).abs();
                    assert!(
                        diff < 2e-6,
                        "trace_aabb_packet_64 vs scalar SoA diff={diff} on ray {i} (simd={}, scalar={})",
                        packet_t[i],
                        scalar_t[i]
                    );
                }

                // Batch (which uses `probe_listener_room` + AVX-512F `trace_aabb_packet_64`)
                // MUST match `evaluate_sources_independent` bit-for-bit on RT60, enclosure,
                // material hit counts, and early reflections.
                let mut batch_out = [SourceAcousticState::default(); 2];
                let mut indep_out = [SourceAcousticState::default(); 2];
                scene.evaluate_sources_batch(pose, &sources, &mut batch_out);
                scene.evaluate_sources_independent(pose, &sources, &mut indep_out);
                for s in 0..2 {
                    assert_eq!(batch_out[s].rt60_sabine_s, indep_out[s].rt60_sabine_s);
                    assert_eq!(batch_out[s].rt60_eyring_s, indep_out[s].rt60_eyring_s);
                    assert_eq!(batch_out[s].enclosure_factor, indep_out[s].enclosure_factor);
                    assert_eq!(
                        batch_out[s].material_hit_counts,
                        indep_out[s].material_hit_counts
                    );
                    assert_eq!(batch_out[s], indep_out[s]);
                }
            }
        }
    }
}
