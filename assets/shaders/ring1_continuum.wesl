// Wave 5A P9 + Wave 5B P16 + Wave 16 P32 — Ring-1 Toroidal Continuum Granular, Wet-Sand
// Avalanche, Capillary Moisture Diffusion & Breaking Shallow-Water Wake WGPU Compute Shader
// with DOOM: The Dark Ages Variable-Rate Compute Shader (VRCS) Wave Retirement.
// `@workgroup_size(8, 8, 1)` three-pass race-free toroidal clipmap solver (`256 x 256` @ `0.50 m`
// covering the `128 x 128 m` Ring-1 sliding window):
// 1. `continuum_prepare_and_stamp`: zeroes newly uncovered toroidal scroll strips, applies queued
//    mass-conserving `FootwearSpecV12` / `Car` / `Rv` / `Bicycle` granular tracks, capillary
//    pore-water squeeze, and hull/footfall shallow-water wake impulses, and snapshots
//    `vec4(wave_h, granular_h, pore_wetness, wave_vel)` into `wave_h_prev`.
// 2. `continuum_classify_vrcs_tiles`: `var<workgroup>` shared reduction over each `8 x 8` tile
//    (including 1-cell wave, avalanche-slope, and capillary-gradient halos) classifying
//    `0u = Dormant0x0`, `1u = Healing2x2`, or `2u = Active1x1` into `tile_rates`.
// 3. `continuum_step_grid`: retires `Dormant0x0` waves immediately (`return`), runs `2x2` quad
//    leader wet-sand healing + capillary diffusion for `Healing2x2`, and runs full-rate 9-point
//    isotropic 2D damped/breaking shallow-water wave propagation + symmetric mass-conserving
//    angle-of-repose granular avalanche + capillary moisture diffusion + adhesion-modulated
//    healing for `Active1x1`.

struct ContinuumCellGpu {
    granular_h: f32,
    pore_wetness: f32,
    wave_h: f32,
    wave_vel: f32,
};

struct ContinuumStampGpu {
    // xy = world_xz, z = cos(yaw), w = sin(yaw)
    pose_trig: vec4<f32>,
    // x = eff_half_width_m, y = eff_half_length_m, z = rim_span_ratio, w = dep_scale_m (negative)
    footprint: vec4<f32>,
    // x = rim_scale_m (positive), y = pore_wetness_gain, z = wake_impulse_mps, w = wake_radius_m
    response: vec4<f32>,
    // x = rim_lateral_bias, y = heel_concentration, z = wake_ring_counter_scale, w = max_rut_depth_m
    rheology: vec4<f32>,
};

struct Ring1ContinuumUniforms {
    // x = curr_origin_cell_x, y = curr_origin_cell_z, z = prev_origin_cell_x, w = prev_origin_cell_z
    origin_cells: vec4<i32>,
    // x = grid_n, y = stamp_count, z = substeps, w = first_substep_flag (1u = scroll + stamp, 0u = wave/heal step)
    counts: vec4<u32>,
    // x = sub_dt_s, y = elapsed_s, z = cell_pitch_m, w = heal_rate_per_s
    timing_and_heal: vec4<f32>,
    // x = wetness_relax_rate_per_s, y = ambient_wetness_01, z = wave_c_sq, w = wave_damping_per_s
    water_and_wetness: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_ring1: Ring1ContinuumUniforms;
@group(0) @binding(1) var<storage, read_write> cells: array<ContinuumCellGpu>;
// Snapshot written at end of `continuum_prepare_and_stamp`: vec4(wave_h, granular_h, pore_wetness, wave_vel)
@group(0) @binding(2) var<storage, read_write> wave_h_prev: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> stamps: array<ContinuumStampGpu>;
@group(0) @binding(4) var<storage, read_write> tile_rates: array<u32>;

const RING1_TIME_WRAP_SECS: f32 = 3600.0;
const PI_F32: f32 = 3.14159265;
const VRCS_RATE_DORMANT_0X0: u32 = 0u;
const VRCS_RATE_HEALING_2X2: u32 = 1u;
const VRCS_RATE_ACTIVE_1X1: u32 = 2u;
const GRANULAR_SLUMP_RATE_PER_S: f32 = 6.0;
const CAPILLARY_DIFFUSION_M2_PER_S: f32 = 0.045;
const WAVE_BREAKING_SLOPE_THRESHOLD: f32 = 0.16;

var<workgroup> vrcs_tile_reduce: array<u32, 64>;

fn rem_euclid_i32(v: i32, m: i32) -> i32 {
    return ((v % m) + m) % m;
}

// P32: Angle-of-repose critical slope tan(theta) vs pore wetness.
// Dry sand (0.0) ~ 0.625 (tan 32 deg), damp capillary cohesion peak (0.35) ~ 0.966 (tan 44 deg),
// saturated liquefied sand (1.0) ~ 0.325 (tan 18 deg).
fn wet_sand_repose_slope(pore_wetness: f32) -> f32 {
    let w = clamp(pore_wetness, 0.0, 1.0);
    let dry_slope = 0.625;
    let damp_peak = 0.966;
    let sat_slope = 0.325;
    if (w <= 0.35) {
        let t = w / 0.35;
        let s = t * t * (3.0 - 2.0 * t);
        return mix(dry_slope, damp_peak, s);
    }
    let t = (w - 0.35) / 0.65;
    let s = t * t * (3.0 - 2.0 * t);
    return mix(damp_peak, sat_slope, s);
}

// P32: Wet-sand adhesion healing rate multiplier vs pore wetness.
// Damp cohesive sand heals slower (~0.48x), while saturated/flooded sand washes faster (~1.60x).
fn wet_sand_heal_multiplier(pore_wetness: f32) -> f32 {
    let w = clamp(pore_wetness, 0.0, 1.0);
    let dry_mult = 1.0;
    let damp_mult = 0.48;
    let flooded_mult = 1.60;
    if (w <= 0.35) {
        let t = w / 0.35;
        let s = t * t * (3.0 - 2.0 * t);
        return mix(dry_mult, damp_mult, s);
    }
    let t = (w - 0.35) / 0.65;
    let s = t * t * (3.0 - 2.0 * t);
    return mix(damp_mult, flooded_mult, s);
}

// Symmetric mass-conserving pairwise granular avalanche flux: flux(c, n) == -flux(n, c) identically.
fn granular_pair_flux(
    h_c: f32,
    w_c: f32,
    h_n: f32,
    w_n: f32,
    pitch: f32,
    slump_rate_dt: f32,
) -> f32 {
    let dh = h_n - h_c;
    let abs_dh = abs(dh);
    let crit = 0.5 * (wet_sand_repose_slope(w_c) + wet_sand_repose_slope(w_n)) * pitch;
    if (abs_dh > crit) {
        return slump_rate_dt * sign(dh) * (abs_dh - crit);
    }
    return 0.0;
}

@compute @workgroup_size(8, 8, 1)
fn continuum_prepare_and_stamp(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = u_ring1.counts.x;
    if (gid.x >= n || gid.y >= n) {
        return;
    }
    let idx = gid.y * n + gid.x;
    if (idx >= arrayLength(&cells) || idx >= arrayLength(&wave_h_prev)) {
        return;
    }

    var c = cells[idx];
    let n_i = i32(n);
    let curr_ox = u_ring1.origin_cells.x;
    let curr_oz = u_ring1.origin_cells.y;
    let orig_mod_x = rem_euclid_i32(curr_ox, n_i);
    let orig_mod_z = rem_euclid_i32(curr_oz, n_i);
    let local_x = rem_euclid_i32(i32(gid.x) - orig_mod_x, n_i);
    let local_z = rem_euclid_i32(i32(gid.y) - orig_mod_z, n_i);
    let gx = curr_ox + local_x;
    let gz = curr_oz + local_z;
    let ambient_wet = clamp(u_ring1.water_and_wetness.y, 0.0, 1.0);

    if (u_ring1.counts.w != 0u) {
        let prev_ox = u_ring1.origin_cells.z;
        let prev_oz = u_ring1.origin_cells.w;
        if (gx < prev_ox || gx >= prev_ox + n_i || gz < prev_oz || gz >= prev_oz + n_i) {
            c.granular_h = 0.0;
            c.pore_wetness = ambient_wet;
            c.wave_h = 0.0;
            c.wave_vel = 0.0;
        }

        let pitch = max(u_ring1.timing_and_heal.z, 0.05);
        let wx = (f32(gx) + 0.5) * pitch;
        let wz = (f32(gz) + 0.5) * pitch;
        let stamp_limit = min(u_ring1.counts.y, arrayLength(&stamps));

        for (var si: u32 = 0u; si < stamp_limit; si = si + 1u) {
            let st = stamps[si];
            let dx = wx - st.pose_trig.x;
            let dz = wz - st.pose_trig.y;

            // 1. Mass-conserving oriented granular depression + lateral rim deposition.
            let dep_scale = st.footprint.w;
            let rim_scale = st.response.x;
            if (dep_scale < -1e-7 && rim_scale > 1e-7) {
                let eff_hw = max(st.footprint.x, 0.04);
                let eff_hl = max(st.footprint.y, eff_hw);
                let rim_span = clamp(st.footprint.z, 0.5, 2.5);
                let cy = st.pose_trig.z;
                let sy = st.pose_trig.w;
                let u_right = dx * cy - dz * sy;
                let v_fwd = dx * sy + dz * cy;
                let seg_len = max(eff_hl - eff_hw, 0.0);
                let dv = v_fwd - clamp(v_fwd, -seg_len, seg_len);
                let q = sqrt((u_right * u_right + dv * dv) / (eff_hw * eff_hw));

                if (q < 1.0) {
                    let core = (1.0 - q * q) * (1.0 - q * q);
                    let heel_conc = st.rheology.y;
                    let heel_f = select(
                        1.0 - 0.15 * min(heel_conc, 1.0),
                        1.0 + 0.45 * heel_conc,
                        v_fwd < 0.0,
                    );
                    let w = core * max(heel_f, 0.35);
                    let max_rut = max(st.rheology.w, 0.05);
                    c.granular_h = max(c.granular_h + dep_scale * w, -max_rut);
                    c.pore_wetness = clamp(c.pore_wetness + st.response.y * 0.55 * core, 0.0, 1.0);
                } else if (q < 1.0 + rim_span) {
                    let phase = ((q - 1.0) / rim_span) * PI_F32;
                    let radial = sin(phase) * sin(phase);
                    let dist_sq = u_right * u_right + dv * dv;
                    let lat_cos_sq = select(0.5, (u_right * u_right) / dist_sq, dist_sq > 1e-6);
                    let w = radial * (1.0 + st.rheology.x * lat_cos_sq);
                    c.granular_h = clamp(c.granular_h + rim_scale * w, -0.35, 0.35);
                    c.pore_wetness = clamp(c.pore_wetness + st.response.y * 0.16 * radial, 0.0, 1.0);
                }
            }

            // 2. Mass-balanced radial shallow-water wake velocity impulse.
            let wake_imp = st.response.z;
            if (abs(wake_imp) > 1e-7) {
                let core_r = max(st.response.w, 0.82 * pitch);
                let outer_r = core_r * 1.75;
                let r = sqrt(dx * dx + dz * dz);
                if (r < core_r) {
                    let rq = r / core_r;
                    let rw = (1.0 - rq * rq) * (1.0 - rq * rq);
                    c.wave_vel = clamp(c.wave_vel + wake_imp * rw, -3.5, 3.5);
                } else if (r < outer_r) {
                    let phase = ((r - core_r) / (outer_r - core_r)) * PI_F32;
                    let rw = sin(phase) * sin(phase);
                    c.wave_vel = clamp(c.wave_vel - st.rheology.z * rw, -3.5, 3.5);
                }
            }
        }
    }

    cells[idx] = c;
    wave_h_prev[idx] = vec4<f32>(c.wave_h, c.granular_h, c.pore_wetness, c.wave_vel);
}

@compute @workgroup_size(8, 8, 1)
fn continuum_classify_vrcs_tiles(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(local_invocation_index) lidx: u32,
    @builtin(workgroup_id) wg_id: vec3<u32>,
) {
    let n = u_ring1.counts.x;
    let ambient_wet = clamp(u_ring1.water_and_wetness.y, 0.0, 1.0);
    let pitch = max(u_ring1.timing_and_heal.z, 0.05);
    var local_rate: u32 = VRCS_RATE_DORMANT_0X0;

    if (n > 0u && gid.x < n && gid.y < n) {
        let idx = gid.y * n + gid.x;
        let c_len = arrayLength(&cells);
        let w_len = arrayLength(&wave_h_prev);
        if (idx < c_len && idx < w_len) {
            let c = cells[idx];
            let snap_c = wave_h_prev[idx];
            let h_c = snap_c.x;
            let g_c = snap_c.y;
            let w_c = clamp(snap_c.z, 0.0, 1.0);
            let slope_c = wet_sand_repose_slope(w_c);

            var has_wave = abs(h_c) > 1e-6 || abs(c.wave_h) > 1e-6 || abs(c.wave_vel) > 1e-6;
            var has_avalanche = false;
            var has_cap_grad = false;

            let n_i = i32(n);
            let orig_mod_x = rem_euclid_i32(u_ring1.origin_cells.x, n_i);
            let orig_mod_z = rem_euclid_i32(u_ring1.origin_cells.y, n_i);
            let local_x = rem_euclid_i32(i32(gid.x) - orig_mod_x, n_i);
            let local_z = rem_euclid_i32(i32(gid.y) - orig_mod_z, n_i);

            let tx_w = (gid.x + n - 1u) % n;
            let tx_e = (gid.x + 1u) % n;
            let tz_n = (gid.y + n - 1u) % n;
            let tz_s = (gid.y + 1u) % n;

            let has_w = local_x > 0;
            let has_e = local_x + 1 < n_i;
            let has_n = local_z > 0;
            let has_s = local_z + 1 < n_i;

            // Inspect 4-neighbor orthogonal halo for symmetric granular avalanche promotion
            // (both sides of a steep inter-tile edge promote identically -> strict mass conservation),
            // lateral capillary moisture gradients, and approaching orthogonal wave energy.
            var halo_peak = 0.0;
            if (has_w) {
                let sn = wave_h_prev[gid.y * n + tx_w];
                halo_peak = max(halo_peak, abs(sn.x));
                let wn = clamp(sn.z, 0.0, 1.0);
                let crit = 0.5 * (slope_c + wet_sand_repose_slope(wn)) * pitch;
                if (abs(sn.y - g_c) > crit) { has_avalanche = true; }
                if (abs(wn - w_c) > 1e-4) { has_cap_grad = true; }
            }
            if (has_e) {
                let sn = wave_h_prev[gid.y * n + tx_e];
                halo_peak = max(halo_peak, abs(sn.x));
                let wn = clamp(sn.z, 0.0, 1.0);
                let crit = 0.5 * (slope_c + wet_sand_repose_slope(wn)) * pitch;
                if (abs(sn.y - g_c) > crit) { has_avalanche = true; }
                if (abs(wn - w_c) > 1e-4) { has_cap_grad = true; }
            }
            if (has_n) {
                let sn = wave_h_prev[tz_n * n + gid.x];
                halo_peak = max(halo_peak, abs(sn.x));
                let wn = clamp(sn.z, 0.0, 1.0);
                let crit = 0.5 * (slope_c + wet_sand_repose_slope(wn)) * pitch;
                if (abs(sn.y - g_c) > crit) { has_avalanche = true; }
                if (abs(wn - w_c) > 1e-4) { has_cap_grad = true; }
            }
            if (has_s) {
                let sn = wave_h_prev[tz_s * n + gid.x];
                halo_peak = max(halo_peak, abs(sn.x));
                let wn = clamp(sn.z, 0.0, 1.0);
                let crit = 0.5 * (slope_c + wet_sand_repose_slope(wn)) * pitch;
                if (abs(sn.y - g_c) > crit) { has_avalanche = true; }
                if (abs(wn - w_c) > 1e-4) { has_cap_grad = true; }
            }

            // Inspect diagonal 1-cell wave halo on the 8x8 tile perimeter so approaching 9-pt waves
            // wake adjacent tiles on the exact substep they cross the tile boundary.
            if (!has_wave && (lid.x == 0u || lid.x == 7u || lid.y == 0u || lid.y == 7u)) {
                if (has_n && has_w) { halo_peak = max(halo_peak, abs(wave_h_prev[tz_n * n + tx_w].x)); }
                if (has_n && has_e) { halo_peak = max(halo_peak, abs(wave_h_prev[tz_n * n + tx_e].x)); }
                if (has_s && has_w) { halo_peak = max(halo_peak, abs(wave_h_prev[tz_s * n + tx_w].x)); }
                if (has_s && has_e) { halo_peak = max(halo_peak, abs(wave_h_prev[tz_s * n + tx_e].x)); }
            }
            if (halo_peak > 1e-6) {
                has_wave = true;
            }

            let has_healing = abs(c.granular_h) > 1e-6
                || abs(c.pore_wetness - ambient_wet) > 1e-4
                || has_cap_grad;
            if (has_wave || has_avalanche) {
                local_rate = VRCS_RATE_ACTIVE_1X1;
            } else if (has_healing) {
                local_rate = VRCS_RATE_HEALING_2X2;
            }
        }
    }

    vrcs_tile_reduce[lidx] = local_rate;
    workgroupBarrier();

    for (var stride: u32 = 32u; stride > 0u; stride = stride >> 1u) {
        if (lidx < stride) {
            vrcs_tile_reduce[lidx] = max(vrcs_tile_reduce[lidx], vrcs_tile_reduce[lidx + stride]);
        }
        workgroupBarrier();
    }

    if (lidx == 0u && n > 0u) {
        let tiles_x = (n + 7u) / 8u;
        let tile_idx = wg_id.y * tiles_x + wg_id.x;
        if (tile_idx < arrayLength(&tile_rates)) {
            tile_rates[tile_idx] = vrcs_tile_reduce[0];
        }
    }
}

@compute @workgroup_size(8, 8, 1)
fn continuum_step_grid(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wg_id: vec3<u32>,
) {
    let n = u_ring1.counts.x;
    if (gid.x >= n || gid.y >= n) {
        return;
    }
    let idx = gid.y * n + gid.x;
    let c_len = arrayLength(&cells);
    if (idx >= c_len || idx >= arrayLength(&wave_h_prev)) {
        return;
    }

    // P16 VRCS wave retirement: retire entire 8x8 dormant tiles immediately (`0u = Dormant0x0`).
    let tiles_x = (n + 7u) / 8u;
    let tile_idx = wg_id.y * tiles_x + wg_id.x;
    var tile_rate: u32 = VRCS_RATE_ACTIVE_1X1;
    if (tile_idx < arrayLength(&tile_rates)) {
        tile_rate = tile_rates[tile_idx];
    }
    if (tile_rate == VRCS_RATE_DORMANT_0X0) {
        return;
    }

    let dt = clamp(u_ring1.timing_and_heal.x, 1.0 / 960.0, 1.0 / 30.0);
    // Wrap elapsed simulation clock (% 3600.0) so f32 trigonometric/phase terms never lose precision.
    let elapsed_wrapped = max(u_ring1.timing_and_heal.y, 0.0) % RING1_TIME_WRAP_SECS;
    let wind_shimmer = 1.0 + 0.002 * sin(elapsed_wrapped * 0.5);
    let pitch = max(u_ring1.timing_and_heal.z, 0.05);
    let inv_dx2 = 1.0 / (pitch * pitch);
    let cap_rate_dt = clamp(CAPILLARY_DIFFUSION_M2_PER_S * dt * inv_dx2, 0.0, 0.22);
    let n_i = i32(n);
    let orig_mod_x = rem_euclid_i32(u_ring1.origin_cells.x, n_i);
    let orig_mod_z = rem_euclid_i32(u_ring1.origin_cells.y, n_i);

    if (tile_rate == VRCS_RATE_HEALING_2X2) {
        // 2x2 quad leader evaluates wet-sand adhesion healing + lateral capillary moisture
        // diffusion from immutable `wave_h_prev` snapshot and broadcasts across the 2x2 quad.
        if ((lid.x & 1u) != 0u || (lid.y & 1u) != 0u) {
            return;
        }
        let base_heal_rate = max(u_ring1.timing_and_heal.w, 0.0) * wind_shimmer;
        let ambient_wet = clamp(u_ring1.water_and_wetness.y, 0.0, 1.0);
        let wet_alpha = 1.0 - exp(-max(u_ring1.water_and_wetness.x, 0.0) * dt);

        for (var qy: u32 = 0u; qy < 2u; qy = qy + 1u) {
            let cy = gid.y + qy;
            if (cy >= n) {
                continue;
            }
            let local_qz = rem_euclid_i32(i32(cy) - orig_mod_z, n_i);
            let tz_qn = (cy + n - 1u) % n;
            let tz_qs = (cy + 1u) % n;
            let has_qn = local_qz > 0;
            let has_qs = local_qz + 1 < n_i;

            for (var qx: u32 = 0u; qx < 2u; qx = qx + 1u) {
                let cx = gid.x + qx;
                if (cx >= n) {
                    continue;
                }
                let q_idx = cy * n + cx;
                if (q_idx >= c_len) {
                    continue;
                }
                let local_qx = rem_euclid_i32(i32(cx) - orig_mod_x, n_i);
                let tx_qw = (cx + n - 1u) % n;
                let tx_qe = (cx + 1u) % n;
                let has_qw = local_qx > 0;
                let has_qe = local_qx + 1 < n_i;

                let q_snap = wave_h_prev[q_idx];
                let w_q = clamp(q_snap.z, 0.0, 1.0);
                var cap_diff_q = 0.0;
                if (has_qw) { cap_diff_q = cap_diff_q + (clamp(wave_h_prev[cy * n + tx_qw].z, 0.0, 1.0) - w_q); }
                if (has_qe) { cap_diff_q = cap_diff_q + (clamp(wave_h_prev[cy * n + tx_qe].z, 0.0, 1.0) - w_q); }
                if (has_qn) { cap_diff_q = cap_diff_q + (clamp(wave_h_prev[tz_qn * n + cx].z, 0.0, 1.0) - w_q); }
                if (has_qs) { cap_diff_q = cap_diff_q + (clamp(wave_h_prev[tz_qs * n + cx].z, 0.0, 1.0) - w_q); }

                let heal_keep_q = exp(-base_heal_rate * wet_sand_heal_multiplier(w_q) * dt);
                var qc = cells[q_idx];
                qc.wave_h = 0.0;
                qc.wave_vel = 0.0;
                qc.granular_h = q_snap.y * heal_keep_q;
                if (abs(qc.granular_h) <= 1e-6) {
                    qc.granular_h = 0.0;
                }
                let w_diffused_q = clamp(w_q + cap_rate_dt * cap_diff_q, 0.0, 1.0);
                qc.pore_wetness = clamp(mix(w_diffused_q, ambient_wet, wet_alpha), 0.0, 1.0);
                cells[q_idx] = qc;
            }
        }
        return;
    }

    let local_x = rem_euclid_i32(i32(gid.x) - orig_mod_x, n_i);
    let local_z = rem_euclid_i32(i32(gid.y) - orig_mod_z, n_i);

    let tx_w = (gid.x + n - 1u) % n;
    let tx_e = (gid.x + 1u) % n;
    let tz_n = (gid.y + n - 1u) % n;
    let tz_s = (gid.y + 1u) % n;

    let has_w = local_x > 0;
    let has_e = local_x + 1 < n_i;
    let has_n = local_z > 0;
    let has_s = local_z + 1 < n_i;

    let snap_c = wave_h_prev[idx];
    let h_c = snap_c.x;
    let g_c = snap_c.y;
    let w_c = clamp(snap_c.z, 0.0, 1.0);

    var snap_w = vec4<f32>(0.0);
    var snap_e = vec4<f32>(0.0);
    var snap_n = vec4<f32>(0.0);
    var snap_s = vec4<f32>(0.0);
    if (has_w) { snap_w = wave_h_prev[gid.y * n + tx_w]; }
    if (has_e) { snap_e = wave_h_prev[gid.y * n + tx_e]; }
    if (has_n) { snap_n = wave_h_prev[tz_n * n + gid.x]; }
    if (has_s) { snap_s = wave_h_prev[tz_s * n + gid.x]; }

    let h_w = snap_w.x;
    let h_e = snap_e.x;
    let h_n = snap_n.x;
    let h_s = snap_s.x;
    let h_nw = select(0.0, wave_h_prev[tz_n * n + tx_w].x, has_n && has_w);
    let h_ne = select(0.0, wave_h_prev[tz_n * n + tx_e].x, has_n && has_e);
    let h_sw = select(0.0, wave_h_prev[tz_s * n + tx_w].x, has_s && has_w);
    let h_se = select(0.0, wave_h_prev[tz_s * n + tx_e].x, has_s && has_e);

    let lap = ((2.0 / 3.0) * (h_w + h_e + h_n + h_s)
        + (1.0 / 6.0) * (h_nw + h_ne + h_sw + h_se)
        - (10.0 / 3.0) * h_c) * inv_dx2;

    let edge_dist = min(min(local_x, n_i - 1 - local_x), min(local_z, n_i - 1 - local_z));
    let sponge = f32(max(4 - edge_dist, 0)) * 3.5;
    let wave_damping = max(u_ring1.water_and_wetness.w, 0.0);
    let half_damp = exp(-0.5 * (wave_damping + sponge) * dt);

    var c = cells[idx];
    let accel = u_ring1.water_and_wetness.z * lap - 0.35 * h_c;
    var v_next = (snap_c.w * half_damp + accel * dt) * half_damp;

    // P32: Shallow-water wave-crest breaking dissipation & turbulent shoreline run-up moisture.
    let wave_slope = length(vec2<f32>(h_e - h_w, h_s - h_n)) / (2.0 * pitch);
    let break_excess = max(wave_slope - WAVE_BREAKING_SLOPE_THRESHOLD, 0.0);
    var runup_wet_gain = 0.0;
    if (break_excess > 0.0) {
        let break_damp = exp(-min(break_excess * 18.0, 14.0) * dt);
        v_next = v_next * break_damp;
        runup_wet_gain = min(break_excess * 1.45 * dt, 0.18);
    }

    var h_next = clamp(h_c + v_next * dt, -0.45, 0.45);
    if (abs(h_next) <= 1e-6 && abs(v_next) <= 1e-6) {
        h_next = 0.0;
        v_next = 0.0;
    }
    c.wave_h = h_next;
    c.wave_vel = v_next;

    // P32: Symmetric mass-conserving 4-neighbor granular avalanche flux + lateral capillary diffusion.
    let slump_rate_dt = clamp(GRANULAR_SLUMP_RATE_PER_S * dt, 0.0, 0.22);
    var slump_flux = 0.0;
    var cap_diff = 0.0;
    if (has_w) {
        let w_n = clamp(snap_w.z, 0.0, 1.0);
        slump_flux = slump_flux + granular_pair_flux(g_c, w_c, snap_w.y, w_n, pitch, slump_rate_dt);
        cap_diff = cap_diff + (w_n - w_c);
    }
    if (has_e) {
        let w_n = clamp(snap_e.z, 0.0, 1.0);
        slump_flux = slump_flux + granular_pair_flux(g_c, w_c, snap_e.y, w_n, pitch, slump_rate_dt);
        cap_diff = cap_diff + (w_n - w_c);
    }
    if (has_n) {
        let w_n = clamp(snap_n.z, 0.0, 1.0);
        slump_flux = slump_flux + granular_pair_flux(g_c, w_c, snap_n.y, w_n, pitch, slump_rate_dt);
        cap_diff = cap_diff + (w_n - w_c);
    }
    if (has_s) {
        let w_n = clamp(snap_s.z, 0.0, 1.0);
        slump_flux = slump_flux + granular_pair_flux(g_c, w_c, snap_s.y, w_n, pitch, slump_rate_dt);
        cap_diff = cap_diff + (w_n - w_c);
    }

    // Dt-invariant exponential precipitation/wind granular healing modulated by wet-sand adhesion.
    let heal_rate = max(u_ring1.timing_and_heal.w, 0.0) * wind_shimmer * wet_sand_heal_multiplier(w_c);
    let heal_alpha = 1.0 - exp(-heal_rate * dt);
    c.granular_h = (g_c + slump_flux) * (1.0 - heal_alpha);
    if (abs(c.granular_h) <= 1e-6) {
        c.granular_h = 0.0;
    }

    let w_diffused = clamp(w_c + cap_rate_dt * cap_diff + runup_wet_gain, 0.0, 1.0);
    let ambient_wet = clamp(u_ring1.water_and_wetness.y, 0.0, 1.0);
    let wet_alpha = 1.0 - exp(-max(u_ring1.water_and_wetness.x, 0.0) * dt);
    c.pore_wetness = clamp(mix(w_diffused, ambient_wet, wet_alpha), 0.0, 1.0);

    cells[idx] = c;
}
