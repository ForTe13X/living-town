// Wave 17 P34 — Atelier Eteru-inspired 4-Pass Toroidal Incompressible 2D GPU Fluid Ground-Mist
// Compute Shader (`@workgroup_size(8, 8, 1)` on a `128 x 128` @ `0.50 m` = `64 x 64 m` sliding
// toroidal window around the camera/player, zero heap reallocation on scroll, 0 texture taps,
// 0 unwrapped `globals.time`, bit-exact integer wrap).
//
// Persistent `@group(0)` bindings:
// - `@binding(0)`: `u_mist: GroundMistUniforms` (dynamic offset slots: phase 0u / 1u for Jacobi)
// - `@binding(1)`: `mist_src: array<vec4<f32>>` (`xy = vel_xz`, `z = density_01`, `w = height_scale_01`)
// - `@binding(2)`: `mist_dst: array<vec4<f32>>` (ping-pong output)
// - `@binding(3)`: `pressure_div: array<vec4<f32>>` (`x = pressure_a`, `y = pressure_b`, `z = divergence`, `w = vorticity`)
// - `@binding(4)`: `actors: array<MistActorImpulseGpu>` (up to 32 live bodies / wakes / landing rings)
//
// 4 race-free compute entry points:
// 1. `mist_advect_and_inject`: toroidal scroll strip reset, RK2 Semi-Lagrangian backtrace
//    advection with bilinear sampling, unified AetherWind breeze + traveling gust wave,
//    direct body displacement (clears ONLY inside `body_radius_m`), counter-rotating dipole
//    wake vortices, radial expanding landing/stride rings, and exponential equilibrium refill.
// 2. `mist_vorticity_and_divergence`: workgroup-shared scalar vorticity `w = (v_e - v_w - u_s + u_n)/(2*dx)`,
//    Vorticity Confinement `F = eps * dx * (normalize(grad|w|) x w)`, post-confinement velocity
//    divergence `div(u)`, and `pressure = 0` seeding.
// 3. `mist_jacobi_pressure`: Jacobi Poisson solver iteration with uniform ping-pong toggle (`0u`/`1u`).
// 4. `mist_project_velocity`: subtracts `grad(p)/(2*dx)`, clamps stable speed, and writes final
//    incompressible field into `mist_src` for direct zero-readback rendering.

struct GroundMistUniforms {
    // x = curr_origin_cell_x, y = curr_origin_cell_z, z = prev_origin_cell_x, w = prev_origin_cell_z
    origin_cells: vec4<i32>,
    // x = grid_n (128u), y = actor_count (<= 32u), z = jacobi_phase (0u or 1u), w = flags (bit 0 = reset_all)
    counts_and_phase: vec4<u32>,
    // x = dt_s, y = wrapped_time_s (% 3600.0), z = pitch_m (0.50), w = target_density (0..1)
    sim_params: vec4<f32>,
    // x = wind_x (m/s), y = wind_z (m/s), z = gust_strength (m/s), w = vorticity_eps
    wind_and_vorticity: vec4<f32>,
    // x = refill_rate (1/s), y = dissipation (1/s), z = max_speed_mps, w = ambient_height_scale
    relax_params: vec4<f32>,
};

struct MistActorImpulseGpu {
    // xy = world_xz (m), zw = vel_xz (m/s)
    pos_vel: vec4<f32>,
    // x = body_radius_m, y = wake_curl_strength, z = ring_impulse_strength, w = ring_radius_m
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_mist: GroundMistUniforms;
@group(0) @binding(1) var<storage, read_write> mist_src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> mist_dst: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> pressure_div: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> actors: array<MistActorImpulseGpu>;

const MIST_TIME_WRAP_SECS: f32 = 3600.0;

// Workgroup shared tiles for 100% race-free vorticity -> confinement -> divergence in Pass 2:
// 14x14 velocity -> 12x12 scalar vorticity -> 10x10 confined velocity -> 8x8 divergence.
var<workgroup> wg_vel: array<vec2<f32>, 196>;
var<workgroup> wg_omega: array<f32, 144>;
var<workgroup> wg_vconf: array<vec2<f32>, 100>;

fn rem_euclid_i32(v: i32, m: i32) -> i32 {
    return ((v % m) + m) % m;
}

fn toroidal_slot(gx: i32, gz: i32, n: u32) -> u32 {
    let n_i = i32(n);
    let tx = u32(rem_euclid_i32(gx, n_i));
    let tz = u32(rem_euclid_i32(gz, n_i));
    return tz * n + tx;
}

fn inside_window(gx: i32, gz: i32, ox: i32, oz: i32, n_i: i32) -> bool {
    return gx >= ox && gx < ox + n_i && gz >= oz && gz < oz + n_i;
}

fn clamp_vel_speed(v: vec2<f32>, max_spd: f32) -> vec2<f32> {
    let spd_sq = dot(v, v);
    let lim = max(max_spd, 1.0);
    if (spd_sq > lim * lim) {
        return v * (lim / sqrt(spd_sq));
    }
    return v;
}

fn read_prev_cell(
    gx: i32,
    gz: i32,
    prev_ox: i32,
    prev_oz: i32,
    n: u32,
    bg: vec4<f32>,
) -> vec4<f32> {
    let n_i = i32(n);
    if (!inside_window(gx, gz, prev_ox, prev_oz, n_i)) {
        return bg;
    }
    let idx = toroidal_slot(gx, gz, n);
    if (idx >= arrayLength(&mist_src)) {
        return bg;
    }
    return mist_src[idx];
}

fn sample_prev_bilinear(
    fx: f32,
    fz: f32,
    prev_ox: i32,
    prev_oz: i32,
    n: u32,
    bg: vec4<f32>,
) -> vec4<f32> {
    let gx0 = i32(floor(fx));
    let gz0 = i32(floor(fz));
    let ux = clamp(fx - f32(gx0), 0.0, 1.0);
    let uz = clamp(fz - f32(gz0), 0.0, 1.0);
    let c00 = read_prev_cell(gx0, gz0, prev_ox, prev_oz, n, bg);
    let c10 = read_prev_cell(gx0 + 1, gz0, prev_ox, prev_oz, n, bg);
    let c01 = read_prev_cell(gx0, gz0 + 1, prev_ox, prev_oz, n, bg);
    let c11 = read_prev_cell(gx0 + 1, gz0 + 1, prev_ox, prev_oz, n, bg);
    return mix(mix(c00, c10, ux), mix(c01, c11, ux), uz);
}

fn eval_ambient_aether_wind(wx: f32, wz: f32, t: f32, wind_xz: vec2<f32>, gust_strength: f32) -> vec2<f32> {
    if (gust_strength <= 1e-5) {
        return wind_xz;
    }
    let wlen = length(wind_xz);
    let wdir = select(vec2<f32>(0.8660254, 0.5), wind_xz / max(wlen, 1e-4), wlen > 1e-4);
    let wperp = vec2<f32>(-wdir.y, wdir.x);
    let pos = vec2<f32>(wx, wz);
    let along = dot(pos, wdir);
    let across = dot(pos, wperp);
    let gust_front = sin(along * 0.14 - t * 1.15 + 0.65 * sin(across * 0.09 + t * 0.35));
    let eddy_cross = cos(wx * 0.11 - wz * 0.13 + t * 0.72);
    return wind_xz
        + wdir * (gust_strength * 0.55 * gust_front)
        + wperp * (gust_strength * 0.32 * eddy_cross);
}

// ============================================================================
// Pass 1: Scroll Strip Init + RK2 Semi-Lagrangian Advection + AetherWind + Actor Injection
// ============================================================================
@compute @workgroup_size(8, 8, 1)
fn mist_advect_and_inject(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = u_mist.counts_and_phase.x;
    if (n == 0u || gid.x >= n || gid.y >= n) {
        return;
    }
    let n_i = i32(n);
    let curr_ox = u_mist.origin_cells.x;
    let curr_oz = u_mist.origin_cells.y;
    let prev_ox = u_mist.origin_cells.z;
    let prev_oz = u_mist.origin_cells.w;

    let gx = curr_ox + i32(gid.x);
    let gz = curr_oz + i32(gid.y);
    let idx = toroidal_slot(gx, gz, n);
    if (idx >= arrayLength(&mist_src) || idx >= arrayLength(&mist_dst)) {
        return;
    }

    let dt = clamp(u_mist.sim_params.x, 1.0 / 240.0, 0.05);
    let wrapped_t = max(u_mist.sim_params.y, 0.0) % MIST_TIME_WRAP_SECS;
    let pitch = max(u_mist.sim_params.z, 0.05);
    let inv_pitch = 1.0 / pitch;
    let target_density = clamp(u_mist.sim_params.w, 0.0, 1.0);
    let wind_xz = u_mist.wind_and_vorticity.xy;
    let gust_strength = max(u_mist.wind_and_vorticity.z, 0.0);
    let refill_rate = max(u_mist.relax_params.x, 0.0);
    let dissipation = max(u_mist.relax_params.y, 0.0);
    let max_speed = max(u_mist.relax_params.z, 1.0);
    let ambient_h = clamp(u_mist.relax_params.w, 0.25, 1.25);

    let bg = vec4<f32>(wind_xz.x, wind_xz.y, target_density, ambient_h);
    let reset_all = (u_mist.counts_and_phase.w & 1u) != 0u;
    let newly_uncovered = reset_all || !inside_window(gx, gz, prev_ox, prev_oz, n_i);

    let wx = (f32(gx) + 0.5) * pitch;
    let wz = (f32(gz) + 0.5) * pitch;
    let ambient_vel = eval_ambient_aether_wind(wx, wz, wrapped_t, wind_xz, gust_strength);

    var adv = bg;
    if (!newly_uncovered) {
        let cur = mist_src[idx];
        let mid_x = f32(gx) - 0.5 * cur.x * dt * inv_pitch;
        let mid_z = f32(gz) - 0.5 * cur.y * dt * inv_pitch;
        let vel_mid = sample_prev_bilinear(mid_x, mid_z, prev_ox, prev_oz, n, bg).xy;
        let back_x = f32(gx) - vel_mid.x * dt * inv_pitch;
        let back_z = f32(gz) - vel_mid.y * dt * inv_pitch;
        adv = sample_prev_bilinear(back_x, back_z, prev_ox, prev_oz, n, bg);
    } else {
        adv = vec4<f32>(ambient_vel.x, ambient_vel.y, target_density, ambient_h);
    }

    let vel_keep = exp(-dissipation * dt);
    var vel = mix(ambient_vel, adv.xy, vel_keep);

    let refill_alpha = 1.0 - exp(-refill_rate * dt);
    var density = mix(adv.z, target_density, refill_alpha);
    let h_alpha = 1.0 - exp(-(refill_rate * 1.35) * dt);
    var height_scale = mix(adv.w, ambient_h, h_alpha);

    let actor_limit = min(u_mist.counts_and_phase.y, arrayLength(&actors));
    for (var ai: u32 = 0u; ai < actor_limit; ai = ai + 1u) {
        let act = actors[ai];
        let ax = act.pos_vel.x;
        let az = act.pos_vel.y;
        let body_vel = act.pos_vel.zw;
        let body_r = max(act.params.x, 0.0);
        let wake_curl = max(act.params.y, 0.0);
        let ring_str = max(act.params.z, 0.0);
        let ring_r = max(act.params.w, pitch * 0.75);

        let rel = vec2<f32>(wx - ax, wz - az);
        let r_sq = dot(rel, rel);
        let r = sqrt(r_sq);

        // 1. Direct body/foot displacement: clears density ONLY where actor touches it (`r < body_radius_m`),
        //    and imparts smooth C-infinity body velocity & shoulder parting (zero center discontinuity).
        if (body_r > 1e-4) {
            if (r < body_r) {
                let q = r / body_r;
                let w = (1.0 - q * q) * (1.0 - q * q);
                let clear_f = clamp(w * (0.82 + 0.18 * (1.0 - exp(-18.0 * dt))), 0.0, 0.96);
                density = density * (1.0 - clear_f);
                height_scale = max(height_scale * (1.0 - 0.50 * w), 0.18);
            }
            let sigma_v = max(body_r * 0.95, pitch * 1.55);
            let cutoff_v2 = (sigma_v * 3.0) * (sigma_v * 3.0);
            if (r_sq < cutoff_v2) {
                let w_v = exp(-r_sq / (2.0 * sigma_v * sigma_v));
                let body_spd = length(body_vel);
                let smooth_part = (rel / sigma_v) * (0.22 * body_spd + 0.12);
                let push_vel = body_vel + smooth_part;
                vel = mix(vel, push_vel, clamp(w_v * 0.85, 0.0, 0.88));
            }
        }

        // 2. Counter-rotating dipole wake vortices behind moving body (`|v| > 0.15 m/s`).
        let spd = length(body_vel);
        if (spd > 0.15 && wake_curl > 1e-4 && body_r > 1e-4) {
            let fwd = body_vel / spd;
            let left_n = vec2<f32>(-fwd.y, fwd.x);
            let back_off = body_r * 1.15;
            let flank_off = body_r * 0.95;
            let sigma = max(body_r * 0.92, pitch * 1.30);
            let inv_two_sig2 = 0.5 / (sigma * sigma);

            let c_left = vec2<f32>(ax, az) - fwd * back_off + left_n * flank_off;
            let c_right = vec2<f32>(ax, az) - fwd * back_off - left_n * flank_off;

            let rel_l = vec2<f32>(wx, wz) - c_left;
            let rel_r = vec2<f32>(wx, wz) - c_right;
            let d2_l = dot(rel_l, rel_l);
            let d2_r = dot(rel_r, rel_r);
            let cutoff2 = (sigma * 3.5) * (sigma * 3.5);
            let curl_gain = wake_curl * min(spd / 1.8, 2.2) * min(dt * 14.0, 1.0);

            if (d2_l < cutoff2) {
                let wl = exp(-d2_l * inv_two_sig2);
                vel = vel + vec2<f32>(-rel_l.y, rel_l.x) * (curl_gain * wl);
            }
            if (d2_r < cutoff2) {
                let wr = exp(-d2_r * inv_two_sig2);
                vel = vel - vec2<f32>(-rel_r.y, rel_r.x) * (curl_gain * wr);
            }
        }

        // 3. Expanding radial landing / heavy stride / wind-cast ring impulse.
        if (ring_str > 0.01) {
            let band = max(0.55, ring_r * 0.34);
            let dr = r - ring_r;
            let ring_w = exp(-(dr * dr) / (2.0 * band * band));
            if (ring_w > 1e-4) {
                let r_dir = select(vec2<f32>(0.0, 0.0), rel / max(r, 1e-4), r > 1e-4);
                let step_gain = min(dt * 12.0, 1.0);
                vel = vel + r_dir * (ring_str * ring_w * step_gain);
                let ring_clear = clamp(ring_w * ring_str * 0.26 * step_gain, 0.0, 0.84);
                density = density * (1.0 - ring_clear);
                height_scale = clamp(height_scale + ring_w * ring_str * 0.10 * dt, 0.18, 1.45);
            }
        }
    }

    vel = clamp_vel_speed(vel, max_speed);
    density = clamp(density, 0.0, 1.0);
    height_scale = clamp(height_scale, 0.18, 1.45);
    mist_dst[idx] = vec4<f32>(vel.x, vel.y, density, height_scale);
}

// ============================================================================
// Pass 2: Scalar Vorticity + Vorticity Confinement + Post-Confinement Divergence + Zero Pressure
// ============================================================================
@compute @workgroup_size(8, 8, 1)
fn mist_vorticity_and_divergence(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(local_invocation_index) lidx: u32,
    @builtin(workgroup_id) wg_id: vec3<u32>,
) {
    let n = u_mist.counts_and_phase.x;
    let n_i = i32(n);
    let curr_ox = u_mist.origin_cells.x;
    let curr_oz = u_mist.origin_cells.y;
    let dt = clamp(u_mist.sim_params.x, 1.0 / 240.0, 0.05);
    let pitch = max(u_mist.sim_params.z, 0.05);
    let inv_two_dx = 0.5 / pitch;
    let vort_eps = max(u_mist.wind_and_vorticity.w, 0.0);
    let max_speed = max(u_mist.relax_params.z, 1.0);
    let dst_len = arrayLength(&mist_dst);

    let bx = i32(wg_id.x * 8u);
    let bz = i32(wg_id.y * 8u);

    // Stage A: load 14x14 velocity tile (offsets [-3..+10] around workgroup origin) from `mist_dst`.
    for (var k: u32 = lidx; k < 196u; k = k + 64u) {
        let tx = i32(k % 14u);
        let tz = i32(k / 14u);
        var v = vec2<f32>(0.0, 0.0);
        if (n > 0u) {
            let lx = clamp(bx + tx - 3, 0, n_i - 1);
            let lz = clamp(bz + tz - 3, 0, n_i - 1);
            let s_idx = toroidal_slot(curr_ox + lx, curr_oz + lz, n);
            if (s_idx < dst_len) {
                v = mist_dst[s_idx].xy;
            }
        }
        wg_vel[k] = v;
    }
    workgroupBarrier();

    // Stage B: compute 12x12 scalar vorticity `omega = (v_e - v_w - u_s + u_n) / (2 * dx)`.
    for (var k: u32 = lidx; k < 144u; k = k + 64u) {
        let ox = k % 12u;
        let oz = k / 12u;
        let vx = ox + 1u;
        let vz = oz + 1u;
        let v_e = wg_vel[vz * 14u + (vx + 1u)].y;
        let v_w = wg_vel[vz * 14u + (vx - 1u)].y;
        let u_s = wg_vel[(vz + 1u) * 14u + vx].x;
        let u_n = wg_vel[(vz - 1u) * 14u + vx].x;
        wg_omega[k] = (v_e - v_w - u_s + u_n) * inv_two_dx;
    }
    workgroupBarrier();

    // Stage C: apply 10x10 Vorticity Confinement `F = eps * dx * (normalize(grad|omega|) x omega)`.
    for (var k: u32 = lidx; k < 100u; k = k + 64u) {
        let cx = k % 10u;
        let cz = k / 10u;
        let ox = cx + 1u;
        let oz = cz + 1u;
        let w_c = wg_omega[oz * 12u + ox];
        let abs_e = abs(wg_omega[oz * 12u + (ox + 1u)]);
        let abs_w = abs(wg_omega[oz * 12u + (ox - 1u)]);
        let abs_s = abs(wg_omega[(oz + 1u) * 12u + ox]);
        let abs_n = abs(wg_omega[(oz - 1u) * 12u + ox]);
        let eta = vec2<f32>(abs_e - abs_w, abs_s - abs_n) * inv_two_dx;
        let eta_len = length(eta);
        var dv = vec2<f32>(0.0, 0.0);
        if (vort_eps > 1e-5 && eta_len > 1e-5) {
            let n_hat = eta / eta_len;
            let force = vec2<f32>(n_hat.y, -n_hat.x) * (vort_eps * pitch * w_c);
            dv = clamp_vel_speed(force * dt, 1.5);
        }
        let base_v = wg_vel[(cz + 2u) * 14u + (cx + 2u)];
        wg_vconf[k] = clamp_vel_speed(base_v + dv, max_speed);
    }
    workgroupBarrier();

    // Stage D: compute exact post-confinement divergence `div(u)` on 8x8 tile and seed pressure = 0.
    if (n > 0u && gid.x < n && gid.y < n) {
        let gx = curr_ox + i32(gid.x);
        let gz = curr_oz + i32(gid.y);
        let idx = toroidal_slot(gx, gz, n);
        if (idx < arrayLength(&mist_src) && idx < dst_len && idx < arrayLength(&pressure_div)) {
            let vx = lid.x + 1u;
            let vz = lid.y + 1u;
            let u_e = wg_vconf[vz * 10u + (vx + 1u)].x;
            let u_w = wg_vconf[vz * 10u + (vx - 1u)].x;
            let v_s = wg_vconf[(vz + 1u) * 10u + vx].y;
            let v_n = wg_vconf[(vz - 1u) * 10u + vx].y;
            let div_c = (u_e - u_w + v_s - v_n) * inv_two_dx;
            let omega_c = wg_omega[(lid.y + 2u) * 12u + (lid.x + 2u)];
            let v_conf = wg_vconf[vz * 10u + vx];
            let dst_c = mist_dst[idx];

            mist_src[idx] = vec4<f32>(v_conf.x, v_conf.y, dst_c.z, dst_c.w);
            pressure_div[idx] = vec4<f32>(0.0, 0.0, div_c, omega_c);
        }
    }
}

// ============================================================================
// Pass 3: Jacobi Pressure Poisson Solver (Ping-Pong via `counts_and_phase.z` = 0u / 1u)
// ============================================================================
@compute @workgroup_size(8, 8, 1)
fn mist_jacobi_pressure(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = u_mist.counts_and_phase.x;
    if (n == 0u || gid.x >= n || gid.y >= n) {
        return;
    }
    let n_i = i32(n);
    let curr_ox = u_mist.origin_cells.x;
    let curr_oz = u_mist.origin_cells.y;
    let lx = i32(gid.x);
    let lz = i32(gid.y);
    let idx = toroidal_slot(curr_ox + lx, curr_oz + lz, n);
    let pd_len = arrayLength(&pressure_div);
    if (idx >= pd_len) {
        return;
    }

    let lx_w = max(lx - 1, 0);
    let lx_e = min(lx + 1, n_i - 1);
    let lz_n = max(lz - 1, 0);
    let lz_s = min(lz + 1, n_i - 1);

    let i_w = toroidal_slot(curr_ox + lx_w, curr_oz + lz, n);
    let i_e = toroidal_slot(curr_ox + lx_e, curr_oz + lz, n);
    let i_n = toroidal_slot(curr_ox + lx, curr_oz + lz_n, n);
    let i_s = toroidal_slot(curr_ox + lx, curr_oz + lz_s, n);

    let phase = u_mist.counts_and_phase.z & 1u;
    var p_w = 0.0;
    var p_e = 0.0;
    var p_n = 0.0;
    var p_s = 0.0;
    if (phase == 0u) {
        p_w = pressure_div[i_w].x;
        p_e = pressure_div[i_e].x;
        p_n = pressure_div[i_n].x;
        p_s = pressure_div[i_s].x;
    } else {
        p_w = pressure_div[i_w].y;
        p_e = pressure_div[i_e].y;
        p_n = pressure_div[i_n].y;
        p_s = pressure_div[i_s].y;
    }

    let pitch = max(u_mist.sim_params.z, 0.05);
    let div_c = pressure_div[idx].z;
    let p_next = 0.25 * (p_w + p_e + p_n + p_s - pitch * pitch * div_c);

    if (phase == 0u) {
        pressure_div[idx].y = p_next;
    } else {
        pressure_div[idx].x = p_next;
    }
}

// ============================================================================
// Pass 4: Velocity Pressure-Gradient Projection (`u -= grad(p) / (2 * dx)`) into `mist_src`
// ============================================================================
@compute @workgroup_size(8, 8, 1)
fn mist_project_velocity(@builtin(global_invocation_id) gid: vec3<u32>) {
    let n = u_mist.counts_and_phase.x;
    if (n == 0u || gid.x >= n || gid.y >= n) {
        return;
    }
    let n_i = i32(n);
    let curr_ox = u_mist.origin_cells.x;
    let curr_oz = u_mist.origin_cells.y;
    let lx = i32(gid.x);
    let lz = i32(gid.y);
    let idx = toroidal_slot(curr_ox + lx, curr_oz + lz, n);
    if (idx >= arrayLength(&mist_src) || idx >= arrayLength(&pressure_div)) {
        return;
    }

    let lx_w = max(lx - 1, 0);
    let lx_e = min(lx + 1, n_i - 1);
    let lz_n = max(lz - 1, 0);
    let lz_s = min(lz + 1, n_i - 1);

    let i_w = toroidal_slot(curr_ox + lx_w, curr_oz + lz, n);
    let i_e = toroidal_slot(curr_ox + lx_e, curr_oz + lz, n);
    let i_n = toroidal_slot(curr_ox + lx, curr_oz + lz_n, n);
    let i_s = toroidal_slot(curr_ox + lx, curr_oz + lz_s, n);

    let phase = u_mist.counts_and_phase.z & 1u;
    let p_w = select(pressure_div[i_w].x, pressure_div[i_w].y, phase != 0u);
    let p_e = select(pressure_div[i_e].x, pressure_div[i_e].y, phase != 0u);
    let p_n = select(pressure_div[i_n].x, pressure_div[i_n].y, phase != 0u);
    let p_s = select(pressure_div[i_s].x, pressure_div[i_s].y, phase != 0u);

    let pitch = max(u_mist.sim_params.z, 0.05);
    let inv_two_dx = 0.5 / pitch;
    let grad_p = vec2<f32>(p_e - p_w, p_s - p_n) * inv_two_dx;

    let cur = mist_src[idx];
    let max_speed = max(u_mist.relax_params.z, 1.0);
    let vel = clamp_vel_speed(cur.xy - grad_p, max_speed);
    mist_src[idx] = vec4<f32>(vel.x, vel.y, cur.z, cur.w);
}
