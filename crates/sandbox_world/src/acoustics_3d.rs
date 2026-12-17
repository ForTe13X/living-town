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
    fib_dirs: [Vec3; FIB_RAY_COUNT],
    fib_inv_dirs: [Vec3; FIB_RAY_COUNT],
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
        let fib_dirs = generate_fibonacci_sphere_dirs();
        let fib_inv_dirs = std::array::from_fn(|i| safe_inv_dir(fib_dirs[i]));
        Self {
            nodes,
            panels,
            fib_dirs,
            fib_inv_dirs,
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

        let mut stack = [(0u32, 0.0f32); 32];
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
                    (Some(tl), Some(tr)) => {
                        if tl < tr {
                            stack[sp] = (right, tr);
                            stack[sp + 1] = (left, tl);
                        } else {
                            stack[sp] = (left, tl);
                            stack[sp + 1] = (right, tr);
                        }
                        sp += 2;
                    }
                    (Some(tl), None) => {
                        stack[sp] = (left, tl);
                        sp += 1;
                    }
                    (None, Some(tr)) => {
                        stack[sp] = (right, tr);
                        sp += 1;
                    }
                    (None, None) => {}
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

        let mut stack = [0u32; 32];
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
            } else {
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
        for ((&dir, &inv_dir), hit_slot) in self
            .fib_dirs
            .iter()
            .zip(self.fib_inv_dirs.iter())
            .zip(hits.iter_mut())
        {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
