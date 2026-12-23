// Wave 5A P9 — Ring-1 Toroidal Continuum Granular & Shallow-Water Wake WGPU Compute Shader.
// `@workgroup_size(8, 8, 1)` two-pass race-free toroidal clipmap solver (`256 x 256` @ `0.50 m`
// covering the `128 x 128 m` Ring-1 sliding window):
// 1. `continuum_prepare_and_stamp`: zeroes newly uncovered toroidal scroll strips, applies queued
//    mass-conserving `FootwearSpecV12` / `Car` / `Rv` / `Bicycle` granular tracks, capillary
//    pore-water squeeze, and hull/footfall shallow-water wake impulses, and snapshots `wave_h`.
// 2. `continuum_step_grid`: advances dt-invariant exponential precipitation/wind track healing
//    (`1.0 - exp(-heal_rate * dt)`), pore-water relaxation, and 9-point isotropic 2D damped
//    shallow-water wave propagation with outer-edge sponge absorption.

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
@group(0) @binding(2) var<storage, read_write> wave_h_prev: array<f32>;
@group(0) @binding(3) var<storage, read> stamps: array<ContinuumStampGpu>;

const RING1_TIME_WRAP_SECS: f32 = 3600.0;
const PI_F32: f32 = 3.14159265;

fn rem_euclid_i32(v: i32, m: i32) -> i32 {
    return ((v % m) + m) % m;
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
    wave_h_prev[idx] = c.wave_h;
}

@compute @workgroup_size(8, 8, 1)
fn continuum_step_grid(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = u_ring1.counts.x;
    if (gid.x >= n || gid.y >= n) {
        return;
    }
    let idx = gid.y * n + gid.x;
    if (idx >= arrayLength(&cells) || idx >= arrayLength(&wave_h_prev)) {
        return;
    }

    let dt = clamp(u_ring1.timing_and_heal.x, 1.0 / 960.0, 1.0 / 30.0);
    // Wrap elapsed simulation clock (% 3600.0) so f32 trigonometric/phase terms never lose precision.
    let elapsed_wrapped = max(u_ring1.timing_and_heal.y, 0.0) % RING1_TIME_WRAP_SECS;
    let wind_shimmer = 1.0 + 0.002 * sin(elapsed_wrapped * 0.5);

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

    let h_c = wave_h_prev[idx];
    let h_w = select(0.0, wave_h_prev[gid.y * n + tx_w], has_w);
    let h_e = select(0.0, wave_h_prev[gid.y * n + tx_e], has_e);
    let h_n = select(0.0, wave_h_prev[tz_n * n + gid.x], has_n);
    let h_s = select(0.0, wave_h_prev[tz_s * n + gid.x], has_s);
    let h_nw = select(0.0, wave_h_prev[tz_n * n + tx_w], has_n && has_w);
    let h_ne = select(0.0, wave_h_prev[tz_n * n + tx_e], has_n && has_e);
    let h_sw = select(0.0, wave_h_prev[tz_s * n + tx_w], has_s && has_w);
    let h_se = select(0.0, wave_h_prev[tz_s * n + tx_e], has_s && has_e);

    let pitch = max(u_ring1.timing_and_heal.z, 0.05);
    let inv_dx2 = 1.0 / (pitch * pitch);
    let lap = ((2.0 / 3.0) * (h_w + h_e + h_n + h_s)
        + (1.0 / 6.0) * (h_nw + h_ne + h_sw + h_se)
        - (10.0 / 3.0) * h_c) * inv_dx2;

    let edge_dist = min(min(local_x, n_i - 1 - local_x), min(local_z, n_i - 1 - local_z));
    let sponge = f32(max(4 - edge_dist, 0)) * 3.5;
    let wave_damping = max(u_ring1.water_and_wetness.w, 0.0);
    let half_damp = exp(-0.5 * (wave_damping + sponge) * dt);

    var c = cells[idx];
    let accel = u_ring1.water_and_wetness.z * lap - 0.35 * h_c;
    var v_next = (c.wave_vel * half_damp + accel * dt) * half_damp;
    var h_next = clamp(h_c + v_next * dt, -0.45, 0.45);
    if (abs(h_next) <= 1e-6 && abs(v_next) <= 1e-6) {
        h_next = 0.0;
        v_next = 0.0;
    }
    c.wave_h = h_next;
    c.wave_vel = v_next;

    // Dt-invariant exponential precipitation/wind granular healing & pore-water relaxation.
    let heal_rate = max(u_ring1.timing_and_heal.w, 0.0) * wind_shimmer;
    let heal_alpha = 1.0 - exp(-heal_rate * dt);
    c.granular_h = c.granular_h * (1.0 - heal_alpha);
    if (abs(c.granular_h) <= 1e-6) {
        c.granular_h = 0.0;
    }

    let ambient_wet = clamp(u_ring1.water_and_wetness.y, 0.0, 1.0);
    let wet_alpha = 1.0 - exp(-max(u_ring1.water_and_wetness.x, 0.0) * dt);
    c.pore_wetness = clamp(mix(c.pore_wetness, ambient_wet, wet_alpha), 0.0, 1.0);

    cells[idx] = c;
}
