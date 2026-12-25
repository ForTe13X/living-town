//! Camera-space measurements shared by the follow planner and the final lens pass.
use bevy::prelude::{Resource, Transform, Vec2, Vec3, Vec3Swizzles};
use worldgen::Point;

use crate::{VIEW_HEIGHT, manhattan, render_cell};

/// Cardinal outward facade azimuth constants (degrees clockwise from North `0°`).
pub const ASPECT_NORTH_DEG: f32 = 0.0;
pub const ASPECT_EAST_DEG: f32 = 90.0;
pub const ASPECT_SOUTH_DEG: f32 = 180.0;
pub const ASPECT_WEST_DEG: f32 = 270.0;

/// Deterministic top-down orthographic architectural `Plan` view specification (`P22`).
///
/// Supports seamless `Plan ↔ ISO 3D ↔ ArchViz` switching with North-up or building-aligned
/// orientation, automatic footprint-fit orthographic scale, and tight reverse-Z clip planes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanCameraSpec {
    /// Focus center in render-local world coordinates `(x, floor_y, z)`.
    pub focus: Vec3,
    /// Active floorplan `(width_m, depth_m)` in plan-aligned axes to frame cleanly.
    pub footprint_m: Vec2,
    /// Viewport aspect ratio (`width / height`, e.g., `1440.0 / 900.0 = 1.6`).
    pub viewport_aspect: f32,
    /// Plan rotation angle in radians around `+Y` (`0.0` = North `-Z` up, East `+X` right).
    pub yaw_rad: f32,
    /// Context margin multiplier around `footprint_m` (default `1.35`).
    pub padding_factor: f32,
    /// Camera altitude above `focus.y` in metres (`>= 24.0`, default `64.0`).
    pub altitude_m: f32,
    /// Manual zoom multiplier (`1.0` = exact footprint fit).
    pub zoom_scale: f32,
}

impl Default for PlanCameraSpec {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            footprint_m: Vec2::new(14.0, 12.0),
            viewport_aspect: 16.0 / 10.0,
            yaw_rad: 0.0,
            padding_factor: 1.35,
            altitude_m: 64.0,
            zoom_scale: 1.0,
        }
    }
}

impl PlanCameraSpec {
    /// Construct a deterministic `PlanCameraSpec` centered on an active building footprint.
    pub fn for_footprint(
        focus: Vec3,
        footprint_m: Vec2,
        viewport_aspect: f32,
        yaw_rad: f32,
    ) -> Self {
        Self {
            focus,
            footprint_m,
            viewport_aspect,
            yaw_rad,
            ..Self::default()
        }
    }
}

/// Resolved top-down orthographic `Plan` camera pose and projection parameters (`P22`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanCameraPose {
    /// Exact nadir orthographic camera transform (looking straight down `-Y`, zero gimbal lock).
    pub transform: Transform,
    /// Orthographic `scale` relative to `crate::VIEW_HEIGHT` (`16.0 m`).
    pub ortho_scale: f32,
    /// Tight `(near, far)` clip planes preserving reverse-Z depth precision.
    pub near: f32,
    pub far: f32,
    /// World-space screen-right unit vector in the XZ plane.
    pub screen_right: Vec3,
    /// World-space screen-up unit vector in the XZ plane.
    pub screen_up: Vec3,
}

/// Compute the deterministic top-down orthographic [`PlanCameraPose`] for `spec`.
///
/// Uses the rotated horizontal North/building-up axis `(-sin(yaw), 0, -cos(yaw))` as the
/// camera's up vector so `looking_at` along `-Y` is strictly orthonormal with zero gimbal lock.
pub fn compute_plan_camera_pose(spec: PlanCameraSpec) -> PlanCameraPose {
    let focus = if spec.focus.is_finite() {
        spec.focus
    } else {
        Vec3::ZERO
    };
    let footprint_x = if spec.footprint_m.x.is_finite() {
        spec.footprint_m.x.clamp(4.0, 180.0)
    } else {
        14.0
    };
    let footprint_z = if spec.footprint_m.y.is_finite() {
        spec.footprint_m.y.clamp(4.0, 180.0)
    } else {
        12.0
    };
    let aspect = if spec.viewport_aspect.is_finite() && spec.viewport_aspect > 0.0 {
        spec.viewport_aspect.clamp(0.5, 4.0)
    } else {
        16.0 / 10.0
    };
    let yaw = if spec.yaw_rad.is_finite() {
        spec.yaw_rad
    } else {
        0.0
    };
    let padding = if spec.padding_factor.is_finite() && spec.padding_factor > 0.0 {
        spec.padding_factor.clamp(1.05, 3.0)
    } else {
        1.35
    };
    let altitude = if spec.altitude_m.is_finite() && spec.altitude_m > 0.0 {
        spec.altitude_m.clamp(24.0, 240.0)
    } else {
        64.0
    };
    let zoom = if spec.zoom_scale.is_finite() && spec.zoom_scale > 0.0 {
        spec.zoom_scale.clamp(0.35, 4.0)
    } else {
        1.0
    };

    let (sin_y, cos_y) = yaw.sin_cos();
    let screen_up = Vec3::new(-sin_y, 0.0, -cos_y).normalize();
    let screen_right = Vec3::new(cos_y, 0.0, -sin_y).normalize();
    let eye = focus + Vec3::Y * altitude;
    let transform = Transform::from_translation(eye).looking_at(focus, screen_up);

    let needed_height = (footprint_z * padding).max((footprint_x * padding) / aspect);
    let ortho_scale = ((needed_height / VIEW_HEIGHT) * zoom).clamp(0.45, 8.0);
    let near = 0.10_f32;
    let far = (altitude + 120.0).max(256.0);

    PlanCameraPose {
        transform,
        ortho_scale,
        near,
        far,
        screen_right,
        screen_up,
    }
}

/// Compute the deterministic top-down orthographic `Plan` camera [`Transform`] for `spec` (`P22`).
pub fn compute_plan_camera_transform(spec: PlanCameraSpec) -> Transform {
    compute_plan_camera_pose(spec).transform
}

/// Smoothly blend between an isometric `ISO 3D` transform and a top-down `Plan` transform
/// using spherical quaternion interpolation (`plan_t` clamped to `[0.0, 1.0]`).
pub fn blend_plan_iso_transform(iso: Transform, plan: Transform, plan_t: f32) -> Transform {
    let t = if plan_t.is_finite() {
        plan_t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Transform {
        translation: iso.translation.lerp(plan.translation, t),
        rotation: iso.rotation.slerp(plan.rotation, t),
        scale: iso.scale.lerp(plan.scale, t),
    }
}

/// Horizon-occluded physical direct sunlight report for a room or dwelling unit (`P22`).
#[derive(Clone, Debug, PartialEq)]
pub struct DirectSunReport {
    /// Total hours per day with unobstructed direct sun reaching at least one window.
    pub hours_day: f32,
    /// Morning (before solar noon) direct sunlight hours.
    pub morning_h: f32,
    /// Afternoon (after solar noon) direct sunlight hours.
    pub afternoon_h: f32,
    /// Human-readable architectural readout, e.g. `"7.3 h · morning & afternoon"`.
    pub label: String,
}

/// Compute pure physical horizon-occluded direct sunlight hours across one solar day (`P22`).
///
/// - `window_aspects`: outward window facade azimuths in degrees clockwise from North
///   (`0°` = North, `90°` = East, `180°` = South, `270°` = West).
/// - `neighbor_heights_m`: opposing neighbor parapet height above the window sill (metres)
///   for each window (missing entries default to `0.0 m`, i.e., unobstructed horizon).
/// - `neighbor_dists_m`: horizontal street/courtyard canyon distance (metres) to the
///   opposing neighbor for each window (missing entries default to unobstructed).
/// - `latitude_deg`: site latitude in degrees (`+` North, `-` South, clamped to `[-66.5, 66.5]`).
/// - `day_of_year`: ordinal day of year in `1..=365` (`81` ≈ equinox, `172` ≈ June solstice,
///   `355` ≈ December solstice).
///
/// Integrates exact NOAA/Spencer solar altitude & azimuth over 720 midpoint steps (`2 min`
/// resolution, strictly symmetric around solar noon) with urban-canyon elevation masking
/// `atan2(h * cos(delta_az), d)` and recessed-reveal grazing cutoff (`±82°`, min altitude `2°`).
pub fn compute_direct_sunlight_hours_day(
    window_aspects: &[f32],
    neighbor_heights_m: &[f32],
    neighbor_dists_m: &[f32],
    latitude_deg: f32,
    day_of_year: u16,
) -> DirectSunReport {
    if window_aspects.is_empty() {
        return DirectSunReport {
            hours_day: 0.0,
            morning_h: 0.0,
            afternoon_h: 0.0,
            label: "0.0 h · indirect light".to_string(),
        };
    }

    let lat_deg = if latitude_deg.is_finite() {
        latitude_deg.clamp(-66.5, 66.5) as f64
    } else {
        45.0_f64
    };
    let lat = lat_deg.to_radians();
    let sin_lat = lat.sin();
    let cos_lat = lat.cos();

    let doy = i32::from(day_of_year.clamp(1, 365));
    let decl_deg = 23.44_f64 * (std::f64::consts::TAU * (doy - 81) as f64 / 365.0).sin();
    let decl = decl_deg.to_radians();
    let sin_decl = decl.sin();
    let cos_decl = decl.cos();

    // Precompute sanitized `(sin_az, cos_az, height_m, dist_m)` for every window.
    let mut windows = Vec::with_capacity(window_aspects.len());
    for (idx, &az_deg) in window_aspects.iter().enumerate() {
        if !az_deg.is_finite() {
            continue;
        }
        let az = (az_deg as f64).rem_euclid(360.0).to_radians();
        let h_raw = neighbor_heights_m.get(idx).copied().unwrap_or(0.0);
        let h = if h_raw.is_finite() {
            (h_raw as f64).max(0.0)
        } else {
            0.0
        };
        let d_raw = neighbor_dists_m.get(idx).copied().unwrap_or(f32::INFINITY);
        let d = if d_raw.is_finite() {
            (d_raw as f64).max(0.0)
        } else {
            f64::INFINITY
        };
        windows.push((az.sin(), az.cos(), h, d));
    }

    if windows.is_empty() {
        return DirectSunReport {
            hours_day: 0.0,
            morning_h: 0.0,
            afternoon_h: 0.0,
            label: "0.0 h · indirect light".to_string(),
        };
    }

    const STEPS: usize = 720;
    const DT_H: f64 = 24.0 / STEPS as f64;
    let min_alt_rad = 2.0_f64.to_radians();
    // Recessed `0.20 m` window reveal blocks extreme grazing angles beyond `±82°`.
    let min_cos_incidence = 82.0_f64.to_radians().cos();

    let mut morning_steps = 0_u32;
    let mut afternoon_steps = 0_u32;

    for step in 0..STEPS {
        let solar_hour = (step as f64 + 0.5) * DT_H;
        let hour_angle = ((solar_hour - 12.0) * 15.0).to_radians();
        let sin_h = hour_angle.sin();
        let cos_h = hour_angle.cos();

        let sin_alt = (sin_lat * sin_decl + cos_lat * cos_decl * cos_h).clamp(-1.0, 1.0);
        let alt = sin_alt.asin();
        if alt < min_alt_rad {
            continue;
        }
        // Exact local ENU horizontal solar components (`+east`, `+north`).
        let east = -cos_decl * sin_h;
        let north = cos_lat * sin_decl - sin_lat * cos_decl * cos_h;
        let horiz_len = east.hypot(north);
        if horiz_len <= 1e-6 {
            continue;
        }
        let inv_horiz = 1.0 / horiz_len;
        let sun_e = east * inv_horiz;
        let sun_n = north * inv_horiz;

        let lit = windows.iter().any(|&(win_e, win_n, h, d)| {
            let cos_daz = sun_e * win_e + sun_n * win_n;
            if cos_daz <= min_cos_incidence {
                return false;
            }
            if h <= 0.0 {
                return true;
            }
            if d <= 1e-4 {
                return false;
            }
            let canyon_obst_rad = (h * cos_daz).atan2(d);
            alt > canyon_obst_rad
        });

        if lit {
            if step < STEPS / 2 {
                morning_steps += 1;
            } else {
                afternoon_steps += 1;
            }
        }
    }

    let morning_h = (f64::from(morning_steps) * DT_H) as f32;
    let afternoon_h = (f64::from(afternoon_steps) * DT_H) as f32;
    let hours_day = morning_h + afternoon_h;
    let label = if hours_day < 0.05 {
        "0.0 h · indirect light".to_string()
    } else if morning_h >= 0.5 && afternoon_h >= 0.5 {
        format!("{hours_day:.1} h · morning & afternoon")
    } else if morning_h >= afternoon_h {
        format!("{hours_day:.1} h · morning")
    } else {
        format!("{hours_day:.1} h · afternoon")
    };

    DirectSunReport {
        hours_day,
        morning_h,
        afternoon_h,
        label,
    }
}

pub(crate) const SENSOR_HEIGHT_M: f32 = 0.024;

/// Default ArchViz perspective camera exponential smoothing sharpness (1/s).
pub const ARCHVIZ_SMOOTH_SHARPNESS: f32 = 4.0;
/// Horizontal sphere-cast clearance radius (m) keeping ArchViz lens clear of walls (`> persp.near`).
pub const ARCHVIZ_CAMERA_CLEARANCE_RADIUS: f32 = 0.24;
/// Minimum preferred horizontal arm length (m) when pulling an occluded ArchViz camera forward.
pub const ARCHVIZ_CAMERA_MIN_ARM: f32 = 0.35;

/// Frame-rate-invariant exponential smoothing factor `1 - exp(-sharpness * dt)` clamped to `[0, 1]`.
///
/// Stepping `x = x + (target - x) * exp_smooth_factor(sharpness, dt)` over total time `T`
/// yields analytical convergence `1 - exp(-sharpness * T)` across `dt = 1/30`, `1/60`, `1/144`.
pub fn exp_smooth_factor(sharpness: f32, dt: f32) -> f32 {
    if !sharpness.is_finite() || !dt.is_finite() || sharpness <= 0.0 || dt <= 0.0 {
        return 0.0;
    }
    (1.0 - (-sharpness * dt).exp()).clamp(0.0, 1.0)
}

/// Frame-rate-invariant ArchViz perspective camera smoothing factor for frame delta `dt` seconds.
pub fn archviz_smooth_factor(dt: f32) -> f32 {
    exp_smooth_factor(ARCHVIZ_SMOOTH_SHARPNESS, dt)
}

pub const HORIZON_ORTHO_FAR_M: f32 = 16_000.0;

/// Compute orthographic `(near, far)` clip planes preserving tight depth-buffer precision
/// (`near = 0.10` for `geo_ortho` whenever camera clearance allows) while remaining safe
/// across isometric zoom extents and multi-kilometer (`16 km`) horizon rings.
pub fn ortho_near_far(geo_ortho: bool, camera_distance: f32, ortho_scale: f32) -> (f32, f32) {
    let dist = if camera_distance.is_finite() && camera_distance > 0.0 {
        camera_distance
    } else {
        68.88
    };
    let scale = if ortho_scale.is_finite() && ortho_scale > 0.0 {
        ortho_scale
    } else {
        1.15
    };
    let fg_reach = scale.max(0.5) * VIEW_HEIGHT * 0.75 + 24.0;
    if geo_ortho {
        let near = if dist > fg_reach {
            0.10
        } else {
            (dist - fg_reach).clamp(-250.0, 0.10)
        };
        (near, HORIZON_ORTHO_FAR_M)
    } else {
        let near = (dist - fg_reach - 60.0).clamp(-400.0, 0.10);
        (near, HORIZON_ORTHO_FAR_M)
    }
}

/// Pulls an ArchViz camera eye forward along the arm from `subject` toward `desired_eye`
/// whenever a swept horizontal clearance sphere of `radius` encounters a solid wall tile or
/// impassable partition edge.
pub fn resolve_archviz_arm_clearance(
    subject: Vec3,
    desired_eye: Vec3,
    radius: f32,
    min_arm: f32,
    render_origin: Point,
    is_tile_open: impl Fn(Point) -> bool,
    can_cross_edge: impl Fn(Point, Point) -> bool,
) -> Vec3 {
    let arm = desired_eye - subject;
    let horiz = arm.xz();
    let dist = horiz.length();
    if !dist.is_finite() || dist <= 1e-4 {
        return desired_eye;
    }
    let radius = if radius.is_finite() {
        radius.clamp(0.05, 0.45)
    } else {
        ARCHVIZ_CAMERA_CLEARANCE_RADIUS
    };
    let min_arm = if min_arm.is_finite() {
        min_arm.max(0.0)
    } else {
        ARCHVIZ_CAMERA_MIN_ARM
    };
    let arm_dir = horiz / dist;
    let diag_unit = std::f32::consts::FRAC_1_SQRT_2;
    let diag_r = radius * diag_unit;
    let probe_dirs = [
        Vec2::new(1.0, 0.0),
        Vec2::new(-1.0, 0.0),
        Vec2::new(0.0, 1.0),
        Vec2::new(0.0, -1.0),
        Vec2::new(diag_unit, diag_unit),
        Vec2::new(diag_unit, -diag_unit),
        Vec2::new(-diag_unit, diag_unit),
        Vec2::new(-diag_unit, -diag_unit),
    ];
    let probe_offsets = [
        Vec2::new(radius, 0.0),
        Vec2::new(-radius, 0.0),
        Vec2::new(0.0, radius),
        Vec2::new(0.0, -radius),
        Vec2::new(diag_r, diag_r),
        Vec2::new(diag_r, -diag_r),
        Vec2::new(-diag_r, diag_r),
        Vec2::new(-diag_r, -diag_r),
    ];

    let can_step_cells = |from_cell: Point, to_cell: Point| -> bool {
        if from_cell == to_cell {
            return true;
        }
        if !is_tile_open(to_cell) {
            return false;
        }
        let d = manhattan(from_cell, to_cell);
        if d == 1 {
            can_cross_edge(from_cell, to_cell)
        } else if d == 2
            && (from_cell.x - to_cell.x).abs() == 1
            && (from_cell.y - to_cell.y).abs() == 1
        {
            let mid_a = Point::new(to_cell.x, from_cell.y);
            let mid_b = Point::new(from_cell.x, to_cell.y);
            let path_a = is_tile_open(mid_a)
                && can_cross_edge(from_cell, mid_a)
                && can_cross_edge(mid_a, to_cell);
            let path_b = is_tile_open(mid_b)
                && can_cross_edge(from_cell, mid_b)
                && can_cross_edge(mid_b, to_cell);
            path_a || path_b
        } else {
            false
        }
    };

    let sphere_clear = |pos_xz: Vec2, center_cell: Point, check_rear: bool| -> bool {
        if !is_tile_open(center_cell) {
            return false;
        }
        for (dir, off) in probe_dirs.iter().zip(probe_offsets.iter()) {
            if !check_rear && dir.dot(arm_dir) < -0.25 {
                continue;
            }
            let probe = pos_xz + *off;
            let probe_cell = render_cell(render_origin, Vec3::new(probe.x, 0.0, probe.y));
            if probe_cell != center_cell && !can_step_cells(center_cell, probe_cell) {
                return false;
            }
        }
        true
    };

    let step_len = (radius * 0.45).clamp(0.06, 0.14);
    let steps = ((dist / step_len).ceil() as usize).clamp(4, 160);
    let mut prev_cell = render_cell(render_origin, subject);
    let mut safe_t = 0.0_f32;
    let mut blocked = false;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let sample = subject.lerp(desired_eye, t);
        let cur_cell = render_cell(render_origin, sample);
        if cur_cell != prev_cell {
            if !can_step_cells(prev_cell, cur_cell) {
                blocked = true;
                break;
            }
            prev_cell = cur_cell;
        }
        let traveled = t * dist;
        let check_rear = traveled >= min_arm.max(radius + 0.15);
        if !sphere_clear(sample.xz(), cur_cell, check_rear) {
            blocked = true;
            break;
        }
        safe_t = t;
    }
    if !blocked {
        return desired_eye;
    }
    subject.lerp(desired_eye, safe_t)
}

/// Trauma-squared micro screen-shake and tactile interaction recoil state.
///
/// Honors `crate::hud::AccessibilitySettings` (`reduce_motion` -> zero shake/recoil,
/// `screen_shake_scale` -> linear amplitude multiplier).
#[derive(Resource, Clone, Copy, Debug)]
pub struct CameraTrauma {
    /// Normalized trauma in `[0.0, 1.0]`; shake amplitude scales as `trauma * trauma`.
    pub trauma: f32,
    /// Linear trauma decay rate in units per second (frame-rate-invariant).
    pub decay_rate: f32,
    /// Periodic shake evaluation clock wrapped modulo `3600.0` s.
    pub clock: f32,
    /// Maximum translational shake offset in metres at `trauma == 1.0`.
    pub max_offset_m: f32,
    /// Maximum camera roll angle in radians at `trauma == 1.0`.
    pub max_roll_rad: f32,
    /// Exponentially decaying directional interaction recoil offset (metres, camera-local).
    pub recoil_offset: Vec3,
}

impl Default for CameraTrauma {
    fn default() -> Self {
        Self {
            trauma: 0.0,
            decay_rate: 2.6,
            clock: 0.0,
            max_offset_m: 0.18,
            max_roll_rad: 0.014,
            recoil_offset: Vec3::ZERO,
        }
    }
}

impl CameraTrauma {
    /// Add trauma in `[0.0, 1.0]`, clamping safely for non-finite inputs.
    pub fn add_trauma(&mut self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
        }
    }

    /// Add a subtle directional interaction recoil impulse and optional trauma kick.
    pub fn add_interaction_recoil(&mut self, impulse: Vec3, trauma: f32) {
        if impulse.is_finite() {
            self.recoil_offset = (self.recoil_offset + impulse).clamp_length_max(0.20);
        }
        self.add_trauma(trauma);
    }

    /// Advance trauma and recoil decay by `dt` seconds (frame-rate-invariant).
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.25);
        self.clock = (self.clock + dt).rem_euclid(3600.0);
        self.trauma = (self.trauma - self.decay_rate.max(0.0) * dt).max(0.0);
        let recoil_decay = (-14.0 * dt).exp();
        self.recoil_offset *= recoil_decay;
        if self.recoil_offset.length_squared() < 1e-7 {
            self.recoil_offset = Vec3::ZERO;
        }
    }

    /// Evaluate `(camera_local_offset, roll_rad)` using trauma-squared scaling.
    ///
    /// Returns exact `(Vec3::ZERO, 0.0)` when `reduce_motion` is true or `screen_shake_scale <= 0`.
    pub fn sample(&self, reduce_motion: bool, screen_shake_scale: f32) -> (Vec3, f32) {
        if reduce_motion || !screen_shake_scale.is_finite() || screen_shake_scale <= 0.0 {
            return (Vec3::ZERO, 0.0);
        }
        let scale = screen_shake_scale.clamp(0.0, 2.0);
        let trauma = self.trauma.clamp(0.0, 1.0);
        if trauma <= 1e-5 && self.recoil_offset == Vec3::ZERO {
            return (Vec3::ZERO, 0.0);
        }
        let shake = trauma * trauma * scale;
        let t = self.clock;
        let nx = (t * 37.0).sin() * 0.65 + (t * 73.3 + 1.1).sin() * 0.35;
        let ny = (t * 41.7 + 2.3).sin() * 0.65 + (t * 89.1 + 0.4).sin() * 0.35;
        let nz = (t * 29.3 + 4.7).sin() * 0.65 + (t * 61.9 + 2.1).sin() * 0.35;
        let nr = (t * 33.1 + 1.7).sin() * 0.65 + (t * 67.7 + 3.5).sin() * 0.35;
        let offset =
            Vec3::new(nx, ny * 0.6, nz) * (self.max_offset_m * shake) + self.recoil_offset * scale;
        let roll = nr * self.max_roll_rad * shake;
        (offset, roll)
    }

    /// Evaluate shake & recoil honoring `AccessibilitySettings` when present.
    pub fn sample_with_accessibility(
        &self,
        settings: Option<&crate::hud::AccessibilitySettings>,
    ) -> (Vec3, f32) {
        match settings {
            Some(a11y) => self.sample(a11y.reduce_motion, a11y.effective_shake_scale()),
            None => self.sample(false, 1.0),
        }
    }
}

/// Isometric screen-space camera dead-zone and subtle velocity lookahead tracker.
#[derive(Resource, Clone, Copy, Debug)]
pub struct IsoCameraFeelState {
    /// Current dead-zone anchored focus point in render-local XZ space.
    pub anchor_xz: Option<Vec2>,
    /// Previous subject XZ position for velocity estimation.
    pub prev_subject_xz: Option<Vec2>,
    /// Exponentially smoothed horizontal velocity (m/s).
    pub smoothed_vel_xz: Vec2,
    /// Current smoothed lookahead offset in world XZ (m).
    pub lookahead_xz: Vec2,
    /// Screen-space dead-zone half-width in metres at zoom `1.0`.
    pub dead_zone_radius_m: f32,
    /// Maximum velocity lookahead lead in metres at zoom `1.0`.
    pub max_lookahead_m: f32,
    /// Lookahead horizon in seconds.
    pub lookahead_time_s: f32,
}

impl Default for IsoCameraFeelState {
    fn default() -> Self {
        Self {
            anchor_xz: None,
            prev_subject_xz: None,
            smoothed_vel_xz: Vec2::ZERO,
            lookahead_xz: Vec2::ZERO,
            dead_zone_radius_m: 0.45,
            max_lookahead_m: 1.35,
            lookahead_time_s: 0.24,
        }
    }
}

impl IsoCameraFeelState {
    /// Snap anchor directly to `subject_xz` and clear velocity/lookahead state.
    pub fn snap(&mut self, subject_xz: Vec2) {
        self.anchor_xz = Some(subject_xz);
        self.prev_subject_xz = Some(subject_xz);
        self.smoothed_vel_xz = Vec2::ZERO;
        self.lookahead_xz = Vec2::ZERO;
    }

    /// Shift tracked coordinates when the client rebases `render_origin`.
    pub fn rebase(&mut self, origin_shift_xz: Vec2) {
        if origin_shift_xz == Vec2::ZERO {
            return;
        }
        if let Some(anchor) = &mut self.anchor_xz {
            *anchor += origin_shift_xz;
        }
        if let Some(prev) = &mut self.prev_subject_xz {
            *prev += origin_shift_xz;
        }
    }

    /// Step the isometric screen-space dead zone and velocity lookahead by `dt` seconds.
    ///
    /// When `reduce_motion` is true, snaps immediately to `subject` with zero lookahead.
    pub fn step(
        &mut self,
        subject: Vec3,
        camera_right_xz: Vec2,
        camera_up_xz: Vec2,
        zoom_scale: f32,
        dt: f32,
        reduce_motion: bool,
    ) -> Vec3 {
        let subject_xz = subject.xz();
        if reduce_motion || !dt.is_finite() || dt <= 0.0 {
            self.snap(subject_xz);
            return subject;
        }
        let Some(mut anchor) = self.anchor_xz else {
            self.snap(subject_xz);
            return subject;
        };
        let prev = self.prev_subject_xz.unwrap_or(subject_xz);
        let jump = subject_xz - prev;
        if jump.length_squared() > 16.0 * 16.0 {
            self.snap(subject_xz);
            return subject;
        }
        let inst_vel = (jump / dt).clamp_length_max(14.0);
        let vel_alpha = exp_smooth_factor(6.5, dt);
        self.smoothed_vel_xz = self.smoothed_vel_xz.lerp(inst_vel, vel_alpha);
        if self.smoothed_vel_xz.length_squared() < 1e-4 {
            self.smoothed_vel_xz = Vec2::ZERO;
        }
        self.prev_subject_xz = Some(subject_xz);

        let zoom = if zoom_scale.is_finite() && zoom_scale > 0.0 {
            zoom_scale.clamp(0.65, 2.4)
        } else {
            1.0
        };
        let right = camera_right_xz.normalize_or_zero();
        let up = camera_up_xz.normalize_or_zero();
        let (right, up) = if right.length_squared() > 0.5 && up.length_squared() > 0.5 {
            (right, up)
        } else {
            (Vec2::X, Vec2::NEG_Y)
        };
        let dz_x = (self.dead_zone_radius_m.max(0.0) * zoom).clamp(0.0, 2.0);
        let dz_y = (self.dead_zone_radius_m.max(0.0) * 0.75 * zoom).clamp(0.0, 1.5);
        let delta = subject_xz - anchor;
        let sx = delta.dot(right);
        let sy = delta.dot(up);
        if sx.abs() > dz_x {
            anchor += right * (sx - sx.signum() * dz_x);
        }
        if sy.abs() > dz_y {
            anchor += up * (sy - sy.signum() * dz_y);
        }
        if self.smoothed_vel_xz.length_squared() < 0.04 {
            anchor = anchor.lerp(subject_xz, exp_smooth_factor(2.0, dt));
        }
        self.anchor_xz = Some(anchor);

        let desired_lookahead = if self.smoothed_vel_xz.length() >= 0.25 {
            (self.smoothed_vel_xz * self.lookahead_time_s.max(0.0))
                .clamp_length_max((self.max_lookahead_m.max(0.0) * zoom).clamp(0.0, 3.0))
        } else {
            Vec2::ZERO
        };
        self.lookahead_xz = self
            .lookahead_xz
            .lerp(desired_lookahead, exp_smooth_factor(4.5, dt));
        if self.lookahead_xz.length_squared() < 1e-5 {
            self.lookahead_xz = Vec2::ZERO;
        }

        let final_xz = anchor + self.lookahead_xz;
        Vec3::new(final_xz.x, subject.y, final_xz.y)
    }
}

pub(crate) fn lens_fov_y_35mm() -> f32 {
    2.0 * (SENSOR_HEIGHT_M / (2.0 * 0.035)).atan()
}

/// Depth of field follows the plane perpendicular to the final camera axis.
/// Off-centre subjects at equal depth must focus at the same distance.
pub(crate) fn subject_depth(eye: Vec3, forward: Vec3, subject: Vec3) -> Option<f32> {
    let depth = (subject - eye).dot(forward.normalize_or_zero());
    (depth.is_finite() && depth > 0.0).then(|| depth.clamp(0.35, 80.0))
}

/// Evaluate the shot against the lighting pass, never the prior frame's grade.
pub(crate) fn exposure_ev(
    base: f32,
    castle: bool,
    daytime: bool,
    nocturne: bool,
    film_bias: f32,
) -> f32 {
    let scene = if castle {
        8.45
    } else if daytime {
        base.min(12.65)
    } else if nocturne {
        base.max(10.65)
    } else {
        base
    };
    (scene
        + if film_bias.is_finite() {
            film_bias
        } else {
            0.0
        })
    .clamp(5.0, 15.0)
}

/// Estimate eye line from rendered stature when the rig is still streaming.
pub(crate) fn eye_height(scale: f32, seated: bool) -> f32 {
    let stature = 1.718 * scale.clamp(0.65, 1.25);
    if seated {
        0.45 + 0.42 * stature
    } else {
        0.935 * stature
    }
}

/// Head-and-shoulders framing in the cast gallery. Leave space towards the gaze.
pub(crate) fn portrait_pose(subject: Vec3, yaw: f32) -> (Vec3, Vec3) {
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    (
        subject + forward * 1.02 + right * 0.285 + Vec3::Y * 0.035,
        subject + right * 0.065 - Vec3::Y * 0.108,
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FollowFrame {
    pub eye: Vec3,
    pub look: Vec3,
    pub subject: Vec3,
    pub indoor: bool,
}

impl FollowFrame {
    pub fn fov_y(self, cinema_35mm: bool) -> f32 {
        if cinema_35mm {
            lens_fov_y_35mm()
        } else {
            (if self.indoor { 48.0_f32 } else { 44.0_f32 }).to_radians()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_keeps_the_eyes_above_centre_across_turns_and_heights() {
        for height in [1.13, 1.55, 1.74] {
            for yaw in [-2.35, 0.0, 0.48, 2.85] {
                let eyes = Vec3::new(-0.45, height, 0.1);
                let (cam, look) = portrait_pose(eyes, yaw);
                let forward = (look - cam).normalize();
                let right = forward.cross(Vec3::Y).normalize();
                let up = right.cross(forward);
                let depth = subject_depth(cam, forward, eyes).expect("in front");
                let span = 2.0 * depth * (lens_fov_y_35mm() / 2.0).tan();
                let y = 0.5 - up.dot(eyes - cam) / span;
                assert!((0.31..0.40).contains(&y));
                // The four real unit-scale skins span about 0.22–0.24 m at the head.
                // Leave room for hair and shoulders while resolving a close expression.
                assert!((0.28..0.36).contains(&(0.22 / span)), "small head");
                assert!((0.30..0.38).contains(&(0.24 / span)), "tall head");
                assert!(y * span > 0.18, "hair clearance");
            }
        }
    }

    #[test]
    fn exposure_offsets_reference_scene_light_and_survive_day_night_cuts() {
        for frame in 0..600 {
            let day = frame < 300;
            let base = if day { 13.0 } else { 9.6 };
            let value = exposure_ev(base, false, day, !day, -0.08);
            assert!((value - if day { 12.57 } else { 10.57 }).abs() < 1e-4);
        }
        assert_eq!(exposure_ev(12.0, true, true, false, f32::NAN), 8.45);
        assert_eq!(exposure_ev(12.0, false, false, false, 8.0), 15.0);
    }

    #[test]
    fn offset_portraits_focus_on_the_same_plane() {
        let eye = Vec3::new(1.0, 2.0, 5.0);
        assert_eq!(
            subject_depth(eye, -Vec3::Z, Vec3::new(3.0, 2.0, 2.0)),
            Some(3.0)
        );
        assert_eq!(
            subject_depth(eye, -Vec3::Z, Vec3::new(1.0, 2.0, 2.0)),
            Some(3.0)
        );
        assert_eq!(subject_depth(eye, Vec3::Z, Vec3::ZERO), None);
        assert_eq!(subject_depth(eye, Vec3::ZERO, eye), None);
        assert_eq!(subject_depth(eye, Vec3::NAN, Vec3::ZERO), None);
    }

    #[test]
    fn thirty_five_mm_sets_a_physical_vertical_field_and_tracks_seated_subjects() {
        let frame = FollowFrame {
            eye: Vec3::ZERO,
            look: Vec3::Z,
            subject: Vec3::Z,
            indoor: true,
        };
        assert!((frame.fov_y(true).to_degrees() - 37.8493).abs() < 0.01);
        assert!((frame.fov_y(false).to_degrees() - 48.0).abs() < 0.01);
        assert!(eye_height(1.0, true) < eye_height(1.0, false) - 0.35);
        assert!(eye_height(0.8, false) < eye_height(1.1, false));
        assert_eq!(
            subject_depth(frame.eye, frame.look - frame.eye, frame.subject),
            Some(1.0)
        );
    }

    #[test]
    fn archviz_exponential_smoothing_is_frame_rate_invariant_across_30_60_144_hz() {
        let simulate = |hz: usize| -> f32 {
            let dt = 1.0 / hz as f32;
            let steps = hz * 2; // 2.0 seconds
            let mut value = 0.0_f32;
            let target = 10.0_f32;
            for _ in 0..steps {
                let alpha = archviz_smooth_factor(dt);
                value += (target - value) * alpha;
            }
            value
        };
        let v30 = simulate(30);
        let v60 = simulate(60);
        let v144 = simulate(144);
        let expected = 10.0 * (1.0 - (-ARCHVIZ_SMOOTH_SHARPNESS * 2.0).exp());
        for (label, v) in [("30Hz", v30), ("60Hz", v60), ("144Hz", v144)] {
            let rel_err = (v - expected).abs() / expected;
            assert!(
                rel_err < 0.015,
                "{label} diverged from analytical target: got {v}, expected {expected} (err={rel_err})"
            );
        }
        assert!((v30 - v144).abs() / v144 < 0.015);
        assert!((v60 - v144).abs() / v144 < 0.015);
        assert_eq!(archviz_smooth_factor(0.0), 0.0);
        assert_eq!(archviz_smooth_factor(-0.1), 0.0);
        assert_eq!(archviz_smooth_factor(f32::NAN), 0.0);
    }

    #[test]
    fn ortho_near_far_preserves_geo_ortho_precision_and_zoom_safety() {
        // Outdoor geology_v3 (310 m camera distance) preserves near = 0.10 even at wide overview zoom.
        let (near_std, far_std) = ortho_near_far(true, 310.0, 1.15);
        assert_eq!(near_std, 0.10);
        assert_eq!(far_std, 16_000.0);
        let (near_wide, _) = ortho_near_far(true, 310.0, 6.8);
        assert_eq!(near_wide, 0.10);

        // Indoor geo_ortho at standard zoom also preserves near = 0.10.
        let (near_in, _) = ortho_near_far(true, 68.88, 1.15);
        assert_eq!(near_in, 0.10);

        // Extreme overview zoom at close indoor distance backs near off smoothly so roofs never clip.
        let (near_close_wide, _) = ortho_near_far(true, 68.88, 6.8);
        assert!((-250.0..0.0).contains(&near_close_wide));

        // Standard ISO tightens near dramatically relative to legacy -1000.0 while extending far to 16 km.
        let (iso_near, iso_far) = ortho_near_far(false, 68.88, 1.15);
        assert!((-100.0..=0.10).contains(&iso_near));
        assert_eq!(iso_far, 16_000.0);
    }

    #[test]
    fn archviz_arm_clearance_pulls_forward_before_walls_and_thin_partitions() {
        let origin = Point::new(0, 0);
        let subject = Vec3::new(0.0, 1.55, 0.0);
        let desired = Vec3::new(3.0, 1.55, 0.0);

        // 1. Unobstructed 1-tile hallway along X (walls at z = +-1): camera stays at desired_eye.
        let clear = resolve_archviz_arm_clearance(
            subject,
            desired,
            ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
            ARCHVIZ_CAMERA_MIN_ARM,
            origin,
            |p| p.y == 0,
            |a, b| a.y == 0 && b.y == 0,
        );
        assert!((clear - desired).length() < 1e-4);

        // 2. Solid wall tile at x = 2 (wall face at x = 1.5): camera stops >= radius in front of 1.5.
        let wall_pulled = resolve_archviz_arm_clearance(
            subject,
            desired,
            ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
            ARCHVIZ_CAMERA_MIN_ARM,
            origin,
            |p| p.x < 2,
            |a, b| a.x < 2 && b.x < 2,
        );
        assert!(
            wall_pulled.x <= 1.5 - ARCHVIZ_CAMERA_CLEARANCE_RADIUS + 0.05,
            "camera clipped solid wall at x=1.5: x={}",
            wall_pulled.x
        );
        assert!(
            wall_pulled.x > 0.8,
            "camera pulled too close: x={}",
            wall_pulled.x
        );

        // 3. Thin partition edge between x = 0 and x = 1 (wall face at x = 0.5): camera stops before 0.5.
        let thin_pulled = resolve_archviz_arm_clearance(
            subject,
            desired,
            ARCHVIZ_CAMERA_CLEARANCE_RADIUS,
            ARCHVIZ_CAMERA_MIN_ARM,
            origin,
            |_| true,
            |a, b| !((a.x == 0 && b.x == 1) || (a.x == 1 && b.x == 0)),
        );
        assert!(
            thin_pulled.x <= 0.5 - ARCHVIZ_CAMERA_CLEARANCE_RADIUS + 0.05,
            "camera clipped thin partition at x=0.5: x={}",
            thin_pulled.x
        );
    }

    #[test]
    fn camera_trauma_respects_reduce_motion_shake_scale_and_dt_invariant_decay() {
        let mut t30 = CameraTrauma::default();
        let mut t60 = CameraTrauma::default();
        let mut t144 = CameraTrauma::default();
        for t in [&mut t30, &mut t60, &mut t144] {
            t.add_interaction_recoil(Vec3::new(0.05, -0.02, 0.0), 0.8);
        }
        // Check reduce_motion zeroes shake and recoil immediately.
        assert_eq!(t60.sample(true, 1.0), (Vec3::ZERO, 0.0));
        assert_eq!(t60.sample(false, 0.0), (Vec3::ZERO, 0.0));

        // Advance 0.20s at 30Hz, 60Hz, and 144Hz -> trauma and recoil match closely.
        for _ in 0..6 {
            t30.step(1.0 / 30.0);
        }
        for _ in 0..12 {
            t60.step(1.0 / 60.0);
        }
        for _ in 0..29 {
            t144.step(0.20 / 29.0);
        }
        assert!((t30.trauma - t60.trauma).abs() < 1e-4);
        assert!((t60.trauma - t144.trauma).abs() < 1e-4);
        assert!((t30.recoil_offset - t144.recoil_offset).length() < 1e-4);

        let (off_full, roll_full) = t60.sample(false, 1.0);
        let (off_half, roll_half) = t60.sample(false, 0.5);
        assert!(off_full.length() > 0.0 || roll_full.abs() > 0.0);
        assert!((off_half - off_full * 0.5).length() < 1e-5);
        assert!((roll_half - roll_full * 0.5).abs() < 1e-6);
    }

    #[test]
    fn iso_camera_dead_zone_lookahead_and_reduce_motion_behave_cleanly() {
        let mut feel = IsoCameraFeelState::default();
        let start = Vec3::new(0.0, 0.0, 0.0);
        let right = Vec2::X;
        let up = Vec2::NEG_Y;

        // First frame snaps directly to subject.
        assert_eq!(feel.step(start, right, up, 1.0, 1.0 / 60.0, false), start);

        // Moving slightly inside the dead zone does not drag the anchor immediately.
        let micro = Vec3::new(0.12, 0.0, 0.0);
        let _ = feel.step(micro, right, up, 1.0, 1.0 / 60.0, false);
        assert!(feel.anchor_xz.unwrap().x.abs() < 0.05);

        // Walking steadily east pulls the anchor and generates positive +X lookahead.
        let mut last_focus = start;
        for step in 1..=45 {
            let pos = Vec3::new(step as f32 * 0.12, 0.0, 0.0);
            last_focus = feel.step(pos, right, up, 1.0, 1.0 / 60.0, false);
        }
        assert!(
            feel.lookahead_xz.x > 0.15,
            "expected positive east lookahead while walking east, got {:?}",
            feel.lookahead_xz
        );
        assert!(last_focus.x > 45.0 * 0.12 - feel.dead_zone_radius_m);

        // reduce_motion snaps cleanly with zero lookahead.
        let reduced = feel.step(Vec3::new(10.0, 0.0, 2.0), right, up, 1.0, 1.0 / 60.0, true);
        assert_eq!(reduced, Vec3::new(10.0, 0.0, 2.0));
        assert_eq!(feel.lookahead_xz, Vec2::ZERO);
    }

    #[test]
    fn plan_camera_pose_is_nadir_orthonormal_and_fits_rotated_footprints() {
        let focus = Vec3::new(12.0, 7.86, -8.0);
        for yaw in [0.0_f32, 0.42, std::f32::consts::FRAC_PI_2, -1.1] {
            let spec = PlanCameraSpec::for_footprint(focus, Vec2::new(18.0, 11.0), 1.6, yaw);
            let pose = compute_plan_camera_pose(spec);
            let tf = compute_plan_camera_transform(spec);
            assert_eq!(pose.transform, tf);
            assert!(tf.translation.is_finite() && tf.rotation.is_finite());
            assert!((tf.translation.x - focus.x).abs() < 1e-4);
            assert!((tf.translation.z - focus.z).abs() < 1e-4);
            assert!(tf.translation.y >= focus.y + 24.0);
            // Camera looks straight down (-Y) with screen_up matching rotated North (-Z).
            assert!(
                tf.forward().as_vec3().abs_diff_eq(Vec3::NEG_Y, 1e-4),
                "plan forward must be -Y, got {:?}",
                tf.forward()
            );
            assert!(
                tf.up().as_vec3().abs_diff_eq(pose.screen_up, 1e-4),
                "plan up must match rotated screen_up"
            );
            assert!(
                tf.right().as_vec3().abs_diff_eq(pose.screen_right, 1e-4),
                "plan right must match rotated screen_right"
            );
            assert!(pose.near > 0.0 && pose.near <= 0.10);
            assert!(pose.far > spec.altitude_m + 60.0);
            // Orthographic vertical & horizontal spans must cover padded footprint.
            let visible_h = pose.ortho_scale * VIEW_HEIGHT;
            let visible_w = visible_h * spec.viewport_aspect;
            assert!(visible_h >= spec.footprint_m.y * spec.padding_factor - 1e-3);
            assert!(visible_w >= spec.footprint_m.x * spec.padding_factor - 1e-3);
        }

        // North-up (`yaw = 0`) places World +X on screen right and World -Z on screen up.
        let north_up = compute_plan_camera_pose(PlanCameraSpec::default());
        assert!(north_up.screen_right.abs_diff_eq(Vec3::X, 1e-5));
        assert!(north_up.screen_up.abs_diff_eq(Vec3::NEG_Z, 1e-5));

        // Seamless ISO <-> Plan blend matches endpoints cleanly.
        let iso = Transform::from_translation(focus + Vec3::new(36.0, 43.0, 40.0))
            .looking_at(focus, Vec3::Y);
        let plan = compute_plan_camera_transform(PlanCameraSpec::for_footprint(
            focus,
            Vec2::new(14.0, 12.0),
            1.6,
            0.0,
        ));
        let start = blend_plan_iso_transform(iso, plan, 0.0);
        let mid = blend_plan_iso_transform(iso, plan, 0.5);
        let end = blend_plan_iso_transform(iso, plan, 1.0);
        assert!(start.translation.abs_diff_eq(iso.translation, 1e-4));
        assert!(end.translation.abs_diff_eq(plan.translation, 1e-4));
        assert!(mid.forward().as_vec3().y < iso.forward().as_vec3().y);
        assert!(mid.forward().as_vec3().y > plan.forward().as_vec3().y);
    }

    #[test]
    fn direct_sunlight_hours_obeys_cardinal_symmetry_and_neighbor_obstruction_drop() {
        let lat = 48.0_f32;
        let equinox = 81_u16;
        let summer = 172_u16;
        let winter = 355_u16;

        // 1. Exact East vs. West mirror symmetry around solar noon.
        let east =
            compute_direct_sunlight_hours_day(&[ASPECT_EAST_DEG], &[6.0], &[18.0], lat, equinox);
        let west =
            compute_direct_sunlight_hours_day(&[ASPECT_WEST_DEG], &[6.0], &[18.0], lat, equinox);
        assert!(
            (east.hours_day - west.hours_day).abs() < 1e-4,
            "East ({:.3} h) and West ({:.3} h) must be symmetric",
            east.hours_day,
            west.hours_day
        );
        assert!((east.morning_h - west.afternoon_h).abs() < 1e-4);
        assert!((east.afternoon_h - west.morning_h).abs() < 1e-4);
        assert!(east.morning_h > 3.0 && east.afternoon_h < 0.05);
        assert!(west.afternoon_h > 3.0 && west.morning_h < 0.05);
        assert!(east.label.contains("morning") && !east.label.contains("afternoon"));
        assert!(west.label.contains("afternoon") && !west.label.contains("morning"));

        // 2. South vs. North contrast in Northern hemisphere (South symmetric, North minimal).
        let south_eq =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[0.0], &[50.0], lat, equinox);
        let north_eq =
            compute_direct_sunlight_hours_day(&[ASPECT_NORTH_DEG], &[0.0], &[50.0], lat, equinox);
        assert!(
            (south_eq.morning_h - south_eq.afternoon_h).abs() < 1e-4,
            "South facade must have equal morning ({}) and afternoon ({}) sun",
            south_eq.morning_h,
            south_eq.afternoon_h
        );
        assert!(south_eq.hours_day > 9.0);
        assert_eq!(north_eq.hours_day, 0.0);
        assert!(south_eq.label.contains("morning & afternoon"));
        assert!(north_eq.label.contains("indirect light"));

        // Summer solstice gives grazing morning/evening sun on North, winter gives 0.0 h.
        let north_summer =
            compute_direct_sunlight_hours_day(&[ASPECT_NORTH_DEG], &[0.0], &[50.0], lat, summer);
        let north_winter =
            compute_direct_sunlight_hours_day(&[ASPECT_NORTH_DEG], &[0.0], &[50.0], lat, winter);
        assert!(north_summer.hours_day > 1.5);
        assert_eq!(north_winter.hours_day, 0.0);

        // 3. Dual-aspect East + West unit (LINDEN style) combines morning & afternoon cleanly.
        let dual = compute_direct_sunlight_hours_day(
            &[ASPECT_EAST_DEG, ASPECT_WEST_DEG],
            &[10.0, 10.0],
            &[22.0, 22.0],
            52.0,
            summer,
        );
        assert!(dual.morning_h > 2.5 && dual.afternoon_h > 2.5);
        assert!((dual.hours_day - (dual.morning_h + dual.afternoon_h)).abs() < 1e-4);
        assert!(
            dual.label.contains("h · morning & afternoon"),
            "unexpected dual-aspect label: {}",
            dual.label
        );

        // 4. Tall neighboring obstruction strictly drops direct sunlight hours.
        // On a South facade in winter (solar profile angle rises from 0 deg at sunrise/sunset
        // to 18.6 deg at noon at lat 48), progressively taller opposite streetwalls at 12 m cut
        // direct sun step-by-step:
        let open_winter =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[0.0], &[12.0], lat, winter);
        let mid_winter =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[3.0], &[12.0], lat, winter);
        let tall_winter =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[8.0], &[12.0], lat, winter);
        assert!(
            open_winter.hours_day > mid_winter.hours_day + 1.0,
            "3m neighbor at 12m must reduce winter South sun: open={:.2}, mid={:.2}",
            open_winter.hours_day,
            mid_winter.hours_day
        );
        assert!(
            mid_winter.hours_day > tall_winter.hours_day + 1.0,
            "8m neighbor at 12m must block winter South sun: mid={:.2}, tall={:.2}",
            mid_winter.hours_day,
            tall_winter.hours_day
        );
        assert_eq!(tall_winter.hours_day, 0.0);

        // On an East facade at equinox, solar altitude ramps 0..42 deg while facing East, so
        // an 8 m neighbor and 24 m tower at 12 m progressively clip low-morning direct sun:
        let east_open =
            compute_direct_sunlight_hours_day(&[ASPECT_EAST_DEG], &[0.0], &[12.0], lat, equinox);
        let east_mid =
            compute_direct_sunlight_hours_day(&[ASPECT_EAST_DEG], &[8.0], &[12.0], lat, equinox);
        let east_tall =
            compute_direct_sunlight_hours_day(&[ASPECT_EAST_DEG], &[24.0], &[12.0], lat, equinox);
        assert!(
            east_open.hours_day > east_mid.hours_day + 1.0,
            "8m neighbor at 12m must reduce equinox East sun: open={:.2}, mid={:.2}",
            east_open.hours_day,
            east_mid.hours_day
        );
        assert!(
            east_mid.hours_day > east_tall.hours_day + 0.5,
            "24m tower at 12m must further cut equinox East sun: mid={:.2}, tall={:.2}",
            east_mid.hours_day,
            east_tall.hours_day
        );

        // Exact equinox South-plane theorem: at lat 48, equinox sun moves in a 42.0 deg plane
        // (cot 48 = 0.9004), so an 8 m streetwall at 12 m (33.7 deg) never crosses it, whereas
        // a 12 m streetwall at 12 m (45.0 deg > 42.0 deg) blocks the entire equinox plane:
        let eq_below_plane =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[8.0], &[12.0], lat, equinox);
        let eq_above_plane =
            compute_direct_sunlight_hours_day(&[ASPECT_SOUTH_DEG], &[12.0], &[12.0], lat, equinox);
        assert!((eq_below_plane.hours_day - south_eq.hours_day).abs() < 1e-4);
        assert_eq!(eq_above_plane.hours_day, 0.0);

        // 5. Empty window slice returns clean indirect-light report.
        let windowless = compute_direct_sunlight_hours_day(&[], &[], &[], lat, equinox);
        assert_eq!(windowless.hours_day, 0.0);
        assert_eq!(windowless.label, "0.0 h · indirect light");
    }
}
