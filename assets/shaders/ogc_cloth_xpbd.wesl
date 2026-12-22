// `v50` WGPU Real-Time OGC Cloth & Hair XPBD Compute Shader (`64`-thread workgroups).
// Uses cross-vendor `u32` PCG hashing (`pcg_hash_u32`) for deterministic turbulence and
// analytical dt-invariant exponential damping (`exp(-omega * dt)` / `1.0 - exp(-omega * dt)`).

struct OgcClothVertex {
    // xyz = simulated position (actor-local), w = inv_mass (`0.0` pinned .. `1.0` free, from COLOR_0.r)
    pos: vec4<f32>,
    // xyz = previous Verlet position (reconstructed from velocity * dt), w = OGC safety bubble radius m
    prev_pos: vec4<f32>,
    // xyz = rest/skinned target position (actor-local), w = garment layer (0=inner, 1=mid, 2=outer, 3=hair)
    rest_pos: vec4<f32>,
    // x = edge compliance (COLOR_0.a), y = pin tether stiffness, z = vertex seed/actor slot, w = prev_dt
    cloth_meta: vec4<f32>,
};

struct OgcEdgeConstraint {
    a: u32,
    b: u32,
    rest_len: f32,
    compliance: f32,
};

struct OgcCapsuleObstacle {
    // xyz = endpoint A (actor-local), w = obstacle kind (`0.0` = body capsule, `1.0` = furniture SDF)
    a: vec4<f32>,
    // xyz = endpoint B (actor-local), w = effective radius + clearance (m)
    b_radius: vec4<f32>,
};

struct OgcSimUniforms {
    // x = dt, y = elapsed_s, z = wind_strength, w = gravity_y
    dt_time_wind: vec4<f32>,
    // x = vertex_count, y = edge_count, z = obstacle_count, w = substeps
    counts: vec4<u32>,
    // xyz = wind_dir, w = actor_seed_f
    wind_dir: vec4<f32>,
    // x = active_edge_start, y = active_edge_count, z = vertex_offset, w = obstacle_offset
    dispatch_span: vec4<u32>,
};

@group(0) @binding(0) var<uniform> u_sim: OgcSimUniforms;
@group(0) @binding(1) var<storage, read_write> vertices: array<OgcClothVertex>;
@group(0) @binding(2) var<storage, read> edges: array<OgcEdgeConstraint>;
@group(0) @binding(3) var<storage, read> obstacles: array<OgcCapsuleObstacle>;

const OGC_TIME_WRAP_SECS: f32 = 3600.0;

fn pcg_hash_u32(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn pcg_unit_f32(v_in: u32) -> f32 {
    return f32(pcg_hash_u32(v_in) & 0x00ffffffu) / f32(0x01000000u);
}

fn capsule_signed_dist_and_normal(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, radius: f32) -> vec4<f32> {
    let ab = b - a;
    let ab_len_sq = dot(ab, ab);
    var t = 0.0;
    if (ab_len_sq > 1e-8) {
        t = clamp(dot(p - a, ab) / ab_len_sq, 0.0, 1.0);
    }
    let closest = a + ab * t;
    let diff = p - closest;
    let dist = length(diff);
    if (dist < 1e-5) {
        return vec4<f32>(0.0, 0.0, 1.0, -radius);
    }
    return vec4<f32>(diff / dist, dist - radius);
}

@compute @workgroup_size(64, 1, 1)
fn verlet_predict(@builtin(global_invocation_id) gid: vec3<u32>) {
    let v_idx = u_sim.dispatch_span.z + gid.x;
    if (gid.x >= u_sim.counts.x || v_idx >= arrayLength(&vertices)) {
        return;
    }

    var v = vertices[v_idx];
    let inv_mass = v.pos.w;
    if (inv_mass <= 0.001) {
        v.prev_pos = vec4<f32>(v.rest_pos.xyz, v.prev_pos.w);
        v.pos = vec4<f32>(v.rest_pos.xyz, inv_mass);
        v.cloth_meta.w = 0.0;
        vertices[v_idx] = v;
        return;
    }

    let dt = clamp(u_sim.dt_time_wind.x, 1.0 / 240.0, 1.0 / 30.0);
    // Midpoint wrapped simulation clock (% 3600.0) preserves f32 precision across long sessions
    // and achieves O(dt^2) frame-rate invariance for smooth wind forcing across 30/60/144 Hz.
    let elapsed = (max(u_sim.dt_time_wind.y, 0.0) + 0.5 * dt) % OGC_TIME_WRAP_SECS;
    let wind_strength = u_sim.dt_time_wind.z;
    let gravity = vec3<f32>(0.0, u_sim.dt_time_wind.w, 0.0);

    let cur = v.pos.xyz;
    let rest = v.rest_pos.xyz;
    let prev_dt = v.cloth_meta.w;
    var vel = vec3<f32>(0.0, 0.0, 0.0);
    if (prev_dt > 1e-5) {
        vel = (cur - v.prev_pos.xyz) / prev_dt;
    }

    // Deterministic smoothly interpolated PCG gust turbulence (bit-exact integer hash).
    let gust_phase = elapsed * 6.0;
    let g0 = u32(floor(gust_phase));
    let gf = fract(gust_phase);
    let base_seed = u32(max(v.cloth_meta.z, 0.0)) ^ (v_idx * 1664525u);
    let j0 = pcg_unit_f32(base_seed + g0);
    let j1 = pcg_unit_f32(base_seed + g0 + 1u);
    let jitter = (mix(j0, j1, gf) - 0.5) * 0.28;
    let wave_a = cos(elapsed * 2.3 + rest.x * 4.2 + rest.y * 2.8);
    let wave_b = sin(elapsed * 4.7 - rest.z * 5.1);
    let gust = 0.70 + 0.32 * wave_a + 0.16 * wave_b + jitter;
    let wind_acc = u_sim.wind_dir.xyz * (wind_strength * gust * clamp(inv_mass, 0.15, 1.0));
    let accel = gravity + wind_acc;

    // Frame-rate-invariant critically-damped tether & aerodynamic drag integrator:
    // exact analytical solution of x'' + 2*omega*x' + omega^2*(x - rest) = accel.
    let tether_base = clamp((1.0 - inv_mass) * 0.36 + v.cloth_meta.y * 0.14 + 0.14, 0.14, 0.85);
    let omega = 12.0 + tether_base * 48.0;
    let drag_decay = exp(-omega * dt);
    let tether_alpha = 1.0 - exp(-omega * dt);

    let eq_pos = rest + accel / (omega * omega);
    let y0 = cur - eq_pos;
    let c1 = vel + y0 * omega;
    var next_p = mix(cur + c1 * dt, eq_pos, tether_alpha);
    let next_v = (vel - c1 * (omega * dt)) * drag_decay;

    // Guard against runaway excursion and torso collapse.
    let disp = next_p - rest;
    let max_excursion = 0.055;
    let dlen = length(disp);
    if (dlen > max_excursion) {
        next_p = rest + (disp / dlen) * max_excursion;
    }

    v.prev_pos = vec4<f32>(next_p - next_v * dt, v.prev_pos.w);
    v.pos = vec4<f32>(next_p, inv_mass);
    v.cloth_meta.w = dt;
    vertices[v_idx] = v;
}

@compute @workgroup_size(64, 1, 1)
fn xpbd_solve_edges(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u_sim.dispatch_span.y) {
        return;
    }
    let e_idx = u_sim.dispatch_span.x + gid.x;
    if (e_idx >= arrayLength(&edges)) {
        return;
    }
    let edge = edges[e_idx];
    let v_count = arrayLength(&vertices);
    if (edge.a >= v_count || edge.b >= v_count) {
        return;
    }

    var va = vertices[edge.a];
    var vb = vertices[edge.b];
    let wa = va.pos.w;
    let wb = vb.pos.w;
    let w_sum = wa + wb;
    if (w_sum <= 1e-5) {
        return;
    }

    let delta = vb.pos.xyz - va.pos.xyz;
    let dist = length(delta);
    if (dist < 1e-6) {
        return;
    }

    let dt = clamp(u_sim.dt_time_wind.x, 1.0 / 240.0, 1.0 / 30.0);
    let alpha = edge.compliance / (dt * dt * 1e5);
    let c = dist - edge.rest_len;
    let lambda = -c / (w_sum + alpha);
    let corr = (delta / dist) * lambda;

    if (wa > 0.0) {
        va.pos = vec4<f32>(va.pos.xyz - corr * wa, wa);
        vertices[edge.a] = va;
    }
    if (wb > 0.0) {
        vb.pos = vec4<f32>(vb.pos.xyz + corr * wb, wb);
        vertices[edge.b] = vb;
    }
}

@compute @workgroup_size(64, 1, 1)
fn ogc_capsule_project(@builtin(global_invocation_id) gid: vec3<u32>) {
    let v_idx = u_sim.dispatch_span.z + gid.x;
    if (gid.x >= u_sim.counts.x || v_idx >= arrayLength(&vertices)) {
        return;
    }

    var v = vertices[v_idx];
    if (v.pos.w <= 0.001) {
        return;
    }

    var p = v.pos.xyz;
    let bubble = max(v.prev_pos.w, 0.004);
    let layer_idx = v.rest_pos.w;
    let layer_offset = layer_idx * 0.004 + 0.003;

    let obs_start = u_sim.dispatch_span.w;
    let obs_end = min(obs_start + u_sim.counts.z, arrayLength(&obstacles));
    for (var oi = obs_start; oi < obs_end; oi = oi + 1u) {
        let ob = obstacles[oi];
        let sd_n = capsule_signed_dist_and_normal(p, ob.a.xyz, ob.b_radius.xyz, ob.b_radius.w);
        let sd = sd_n.w;
        if (sd < layer_offset) {
            // SIGGRAPH-2025 OGC bubble projection with strict safety floor for deep contacts.
            let needed = layer_offset - sd;
            let push = select(min(needed, bubble), needed, sd < 0.0);
            p = p + sd_n.xyz * push;
        }
    }

    v.pos = vec4<f32>(p, v.pos.w);
    vertices[v_idx] = v;
}
