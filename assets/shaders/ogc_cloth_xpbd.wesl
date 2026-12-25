// `v50` WGPU Real-Time OGC Cloth & Hair XPBD Compute Shader (`64`-thread workgroups).
// Uses cross-vendor `u32` PCG hashing (`pcg_hash_u32`) for deterministic turbulence and
// analytical dt-invariant exponential damping (`exp(-omega * dt)` / `1.0 - exp(-omega * dt)`).

struct OgcClothVertex {
    // xyz = simulated position (actor-local), w = inv_mass (`0.0` pinned .. `1.0` free; computed as `1.0 - COLOR_0.r` where canonical `COLOR_0.r = 1.0` is pinned and `0.0` is free)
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
    // x = vertex_count, y = edge_count, z = obstacle_count, w = (substeps & 0xffffu) | (wetness_u16 << 16u)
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
const OGC_MIN_SEAM_EXCURSION_M: f32 = 0.035;
const OGC_MAX_TIP_EXCURSION_M: f32 = 0.220;

fn ogc_max_excursion_m(inv_mass: f32, layer_idx: f32) -> f32 {
    let m = clamp(inv_mass, 0.0, 1.0);
    let m_smooth = m * m * (3.0 - 2.0 * m);
    let l = clamp(layer_idx, 0.0, 3.0);
    let layer_gain = clamp(0.36 + 0.30 * l, 0.36, 1.0);
    return OGC_MIN_SEAM_EXCURSION_M
        + (OGC_MAX_TIP_EXCURSION_M - OGC_MIN_SEAM_EXCURSION_M) * m_smooth * layer_gain;
}

fn ogc_layer_shell_offset_m(layer_idx: f32, obstacle_kind: f32) -> f32 {
    let l = clamp(layer_idx, 0.0, 3.0);
    if (obstacle_kind >= 0.5) {
        return 0.0035 + l * 0.0030;
    }
    return 0.0045 + l * 0.0068;
}

fn capsule_closest_point(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let ab = b - a;
    let ab_len_sq = dot(ab, ab);
    var t = 0.0;
    if (ab_len_sq > 1e-8) {
        t = clamp(dot(p - a, ab) / ab_len_sq, 0.0, 1.0);
    }
    return a + ab * t;
}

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
    // P18 OpenPBR wet-weather cloth mass & drag factor packed in counts.w[31:16].
    // Zero wetness is bit-identical to the baseline G1 path.
    let wetness_01 = f32((u_sim.counts.w >> 16u) & 0xffffu) * (1.0 / 65535.0);
    var eff_wind_strength = wind_strength;
    if (wetness_01 > 0.0) {
        let wet_mass = 1.0 + 0.65 * wetness_01;
        eff_wind_strength = wind_strength / wet_mass;
    }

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
    let wind_acc = u_sim.wind_dir.xyz * (eff_wind_strength * gust * clamp(inv_mass, 0.15, 1.0));
    let accel = gravity + wind_acc;

    // Frame-rate-invariant critically-damped tether & aerodynamic drag integrator:
    // exact analytical solution of x'' + 2*omega*x' + omega^2*(x - rest) = accel.
    let tether_base = clamp((1.0 - inv_mass) * 0.36 + v.cloth_meta.y * 0.14 + 0.14, 0.14, 0.85);
    var omega = 12.0 + tether_base * 48.0;
    if (wetness_01 > 0.0) {
        omega = omega * (1.0 + 0.45 * wetness_01);
    }
    let drag_decay = exp(-omega * dt);
    let tether_alpha = 1.0 - exp(-omega * dt);

    let eq_pos = rest + accel / (omega * omega);
    let y0 = cur - eq_pos;
    let c1 = vel + y0 * omega;
    var next_p = mix(cur + c1 * dt, eq_pos, tether_alpha);
    let next_v = (vel - c1 * (omega * dt)) * drag_decay;

    // Guard against runaway excursion and torso collapse while allowing natural outer hem & hair drape.
    let disp = next_p - rest;
    let max_excursion = ogc_max_excursion_m(inv_mass, v.rest_pos.w);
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
    let bubble_bonus = clamp(bubble - 0.008, 0.0, 0.0025);
    let layer_idx = clamp(v.rest_pos.w, 0.0, 3.0);

    let obs_start = u_sim.dispatch_span.w;
    let obs_end = min(obs_start + u_sim.counts.z, arrayLength(&obstacles));

    var furn_n = vec3<f32>(0.0, 0.0, 0.0);
    var has_furn_contact = false;

    // Pass 1: Chair / table FurnAffordanceSDF obstacles (`ob.a.w >= 0.5`).
    let furn_offset = ogc_layer_shell_offset_m(layer_idx, 1.0) + bubble_bonus * 0.5;
    for (var oi = obs_start; oi < obs_end; oi = oi + 1u) {
        let ob = obstacles[oi];
        if (ob.a.w < 0.5) {
            continue;
        }
        let sd_n = capsule_signed_dist_and_normal(p, ob.a.xyz, ob.b_radius.xyz, ob.b_radius.w);
        if (sd_n.w < furn_offset) {
            p = p + sd_n.xyz * (furn_offset - sd_n.w);
            furn_n = sd_n.xyz;
            has_furn_contact = true;
        }
    }

    // Pass 2: Ordered multi-layer (`0 -> 1 -> 2 -> 3`) body capsule safety-bubble projection
    // with exact Gram-Schmidt lateral tangent escape when pinched against seated furniture.
    let body_offset = ogc_layer_shell_offset_m(layer_idx, 0.0) + bubble_bonus;
    for (var oi = obs_start; oi < obs_end; oi = oi + 1u) {
        let ob = obstacles[oi];
        if (ob.a.w >= 0.5) {
            continue;
        }
        let sd_n = capsule_signed_dist_and_normal(p, ob.a.xyz, ob.b_radius.xyz, ob.b_radius.w);
        if (sd_n.w < body_offset) {
            let r_target = ob.b_radius.w + body_offset;
            if (has_furn_contact && dot(sd_n.xyz, furn_n) < -0.05) {
                let closest = capsule_closest_point(p, ob.a.xyz, ob.b_radius.xyz);
                let rel = p - closest;
                let d_n = dot(rel, furn_n);
                if (abs(d_n) < r_target) {
                    var lat = rel - furn_n * d_n;
                    let ab = ob.b_radius.xyz - ob.a.xyz;
                    let ab_sq = dot(ab, ab);
                    if (ab_sq > 1e-8) {
                        let ab_in_plane = ab - furn_n * dot(ab, furn_n);
                        let ab_p_sq = dot(ab_in_plane, ab_in_plane);
                        if (ab_p_sq > 1e-8) {
                            lat = lat - ab_in_plane * (dot(lat, ab_in_plane) / ab_p_sq);
                        }
                    }
                    let lat_len = length(lat);
                    var lat_dir = vec3<f32>(1.0, 0.0, 0.0);
                    if (lat_len > 1e-5) {
                        lat_dir = lat / lat_len;
                    } else {
                        let fallback = cross(furn_n, vec3<f32>(0.0, 0.0, 1.0));
                        let flen = length(fallback);
                        if (flen > 1e-5) {
                            lat_dir = fallback / flen;
                        }
                    }
                    let r_lat_needed = sqrt(max(r_target * r_target - d_n * d_n, 0.0));
                    if (lat_len < r_lat_needed) {
                        p = p + lat_dir * (r_lat_needed - lat_len);
                    }
                    let post = capsule_signed_dist_and_normal(p, ob.a.xyz, ob.b_radius.xyz, ob.b_radius.w);
                    if (post.w < body_offset) {
                        p = p + post.xyz * (body_offset - post.w);
                    }
                    continue;
                }
            }
            p = p + sd_n.xyz * (body_offset - sd_n.w);
        }
    }

    v.pos = vec4<f32>(p, v.pos.w);
    vertices[v_idx] = v;
}
