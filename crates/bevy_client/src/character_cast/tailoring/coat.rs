//! Repair the sculpted jacket before building bounds and cloth constraints.
use super::{Mesh, Vec2, Vec3};

/// Closest point on the CC0 bind-pose upper-arm/forearm centerline (`|x| >= 0.22`) for `p`.
#[inline]
fn cc0_arm_axis_closest(p: Vec3) -> Vec3 {
    let side = if p.x >= 0.0 { 1.0_f32 } else { -1.0_f32 };
    let a = Vec3::new(side * 0.18, 1.38, -0.02);
    let b = Vec3::new(side * 0.49, 1.07, 0.01);
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.15);
    a + ab * t
}

fn orient<I: Copy + Into<u32>>(indices: &mut [I], inverted: impl Fn([usize; 3]) -> bool) -> usize {
    let mut count = 0;
    for tri in indices.chunks_exact_mut(3) {
        if inverted(std::array::from_fn(|i| tri[i].into() as usize)) {
            tri.swap(1, 2);
            count += 1;
        }
    }
    count
}

/// Repair inverted panels, stiffness at the waist and the shape of the cuffs.
pub(in crate::character_cast) fn finish(mesh: &mut Mesh) -> usize {
    use bevy::mesh::VertexAttributeValues;

    let Some(VertexAttributeValues::Float32x3(pos_ref)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return 0;
    };
    let Some(VertexAttributeValues::Float32x3(nrm_ref)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return 0;
    };
    let n_verts = pos_ref.len();
    if n_verts < 32 || nrm_ref.len() != n_verts {
        return 0;
    }

    let mut pos: Vec<[f32; 3]> = pos_ref.clone();
    let mut nrm: Vec<[f32; 3]> = nrm_ref.clone();
    const TORSO_CENTER_Z: f32 = 0.015;
    const OUTER_INFLATE_UNDO: f32 = 0.024; // Reverses -12 mm inward shrink -> +12 mm outward shell.
    // Detect inverted upper-torso/sleeve normal orientation (e.g. `garment_30_rain_slicker`
    // and `garment_31_alpine_parka` where `prepare_clean_wardrobe_mesh_ext` shrank inverted
    // upper shells inward while expanding outward-facing skirts & wrist cuff panels).
    let mut hi_total = 0usize;
    let mut hi_inverted = 0usize;
    for (&p_arr, &n_arr) in pos.iter().zip(nrm.iter()) {
        if p_arr[1] > 1.015 && p_arr[0].abs() < 0.22 {
            hi_total += 1;
            let radial = Vec2::new(p_arr[0], p_arr[2] - TORSO_CENTER_Z);
            if radial.x * n_arr[0] + radial.y * n_arr[2] < 0.0 {
                hi_inverted += 1;
            }
        }
    }

    let mut touched = 0usize;
    if hi_total >= 12 && hi_inverted * 2 > hi_total {
        let (y_bot, y_top, fade_band) = (0.38_f32, 1.52_f32, 0.08_f32);
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            let p = Vec3::from_array(*p_arr);
            let n = Vec3::from_array(*n_arr);
            // A flared hem can be as wide as a sleeve. Only follow the
            // arm when the point lies inside its bind-pose envelope.
            let arm = p - cc0_arm_axis_closest(p);
            let sleeve = p.x.abs() >= 0.235 && arm.length_squared() < 0.15 * 0.15;
            let out = if sleeve {
                arm.normalize_or(Vec3::Y)
            } else {
                Vec3::new(p.x, 0., p.z - TORSO_CENTER_Z).normalize_or(Vec3::Z)
            };
            if n.dot(out) < -0.12 {
                let fixed_n = (-n).normalize_or(out);
                *n_arr = fixed_n.to_array();
                let y = p.y;
                if (y_bot..=y_top).contains(&y) {
                    let fade_top = ((y_top - y) / fade_band).clamp(0.0, 1.0);
                    let fade_bot = ((y - y_bot) / fade_band).clamp(0.0, 1.0);
                    let fade = fade_top.min(fade_bot);
                    if sleeve {
                        // Sleeves: re-inflate radially around the arm axis so top/bottom/sides
                        // all restore full clearance cleanly to meet the wrist cuff.
                        let d = out * (OUTER_INFLATE_UNDO * 0.92 * fade);
                        p_arr[0] += d.x;
                        p_arr[1] += d.y;
                        p_arr[2] += d.z;
                    } else if y >= 1.34 {
                        let d = fixed_n * (OUTER_INFLATE_UNDO * fade);
                        p_arr[0] += d.x;
                        p_arr[1] += d.y;
                        p_arr[2] += d.z;
                    } else if fixed_n.y.abs() < 0.78 {
                        let h = Vec2::new(fixed_n.x, fixed_n.z).normalize_or_zero();
                        let d = h * (OUTER_INFLATE_UNDO * fade);
                        p_arr[0] += d.x;
                        p_arr[2] += d.y;
                    }
                }
                touched += 1;
            }
        }
    }

    // Smooth protruding rectangular wrist cuff bars (`|x| >= 0.415, y ∈ [1.00, 1.22]`) so cuffs
    // taper organically onto the forearm sleeve instead of jutting out as detached blocks.
    let mut sleeve_r_sum = [0.0_f32; 2];
    let mut sleeve_r_cnt = [0_u32; 2];
    for &p_arr in &pos {
        let ax = p_arr[0].abs();
        if (0.36..0.425).contains(&ax) && (1.03..=1.26).contains(&p_arr[1]) {
            let side = usize::from(p_arr[0] >= 0.0);
            let p = Vec3::from_array(p_arr);
            let r = (p - cc0_arm_axis_closest(p)).length();
            sleeve_r_sum[side] += r;
            sleeve_r_cnt[side] += 1;
        }
    }
    for side in 0..2 {
        if sleeve_r_cnt[side] == 0 {
            continue;
        }
        let target_max_r = (sleeve_r_sum[side] / sleeve_r_cnt[side] as f32) + 0.0045;
        let sign_ok = |x: f32| if side == 1 { x > 0.0 } else { x < 0.0 };
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            let ax = p_arr[0].abs();
            if sign_ok(p_arr[0]) && ax >= 0.415 && (1.00..=1.22).contains(&p_arr[1]) {
                let p = Vec3::from_array(*p_arr);
                let axis = cc0_arm_axis_closest(p);
                let radial = p - axis;
                let r = radial.length();
                if r > target_max_r && r > 1e-4 {
                    let dir = radial / r;
                    let blend = ((ax - 0.415) / 0.025).clamp(0.35, 1.0);
                    let new_r = r + (target_max_r - r) * (0.85 * blend);
                    let np = axis + dir * new_r;
                    *p_arr = np.to_array();
                    let cur_n = Vec3::from_array(*n_arr);
                    let smooth_n = (cur_n * 0.45 + dir * 0.55).normalize_or(dir);
                    *n_arr = smooth_n.to_array();
                    touched += 1;
                }
            }
        }
    }

    // Eliminate sharp horizontal waist skirt step (`y ∈ [0.93, 1.06], |x| < 0.24`) by matching
    // upper torso and lower skirt radial profiles across 16 azimuth bins and blending seam normals.
    const BINS: usize = 16;
    let mut hi_r_sum = [0.0_f32; BINS];
    let mut hi_r_cnt = [0_u32; BINS];
    let mut lo_r_sum = [0.0_f32; BINS];
    let mut lo_r_cnt = [0_u32; BINS];
    let bin_of = |x: f32, z: f32| -> usize {
        let a = (z - TORSO_CENTER_Z)
            .atan2(x)
            .rem_euclid(std::f32::consts::TAU);
        ((a / std::f32::consts::TAU) * BINS as f32).floor() as usize % BINS
    };
    for &p_arr in &pos {
        if p_arr[0].abs() >= 0.235 {
            continue;
        }
        let r = p_arr[0].hypot(p_arr[2] - TORSO_CENTER_Z);
        let b = bin_of(p_arr[0], p_arr[2]);
        if (1.012..=1.060).contains(&p_arr[1]) {
            hi_r_sum[b] += r;
            hi_r_cnt[b] += 1;
        } else if (0.955..=1.009).contains(&p_arr[1]) {
            lo_r_sum[b] += r;
            lo_r_cnt[b] += 1;
        }
    }
    let mut target_waist_r = [0.0_f32; BINS];
    let mut has_waist_seam = false;
    for b in 0..BINS {
        let hi_r = if hi_r_cnt[b] > 0 {
            Some(hi_r_sum[b] / hi_r_cnt[b] as f32)
        } else {
            None
        };
        let lo_r = if lo_r_cnt[b] > 0 {
            Some(lo_r_sum[b] / lo_r_cnt[b] as f32)
        } else {
            None
        };
        if let (Some(hr), Some(lr)) = (hi_r, lo_r) {
            target_waist_r[b] = hr.max(lr * 0.96) * 0.55 + lr * 0.45;
            if (lr - hr).abs() > 0.005 {
                has_waist_seam = true;
            }
        }
    }
    if has_waist_seam {
        for (p_arr, n_arr) in pos.iter_mut().zip(nrm.iter_mut()) {
            if p_arr[0].abs() >= 0.235 {
                continue;
            }
            let y = p_arr[1];
            if !(0.925..=1.065).contains(&y) {
                continue;
            }
            let b = bin_of(p_arr[0], p_arr[2]);
            let tr = target_waist_r[b];
            if tr <= 0.05 {
                continue;
            }
            let rx = p_arr[0];
            let rz = p_arr[2] - TORSO_CENTER_Z;
            let r = rx.hypot(rz);
            if r < 1e-4 {
                continue;
            }
            let dist_y = (y - 1.006).abs();
            let weight = (1.0 - (dist_y / 0.065)).clamp(0.0, 1.0);
            let s = weight * weight * (3.0 - 2.0 * weight);
            let new_r = r + (tr - r) * (0.78 * s);
            let scale = new_r / r;
            p_arr[0] = rx * scale;
            p_arr[2] = TORSO_CENTER_Z + rz * scale;
            // Blend horizontal normal smoothly outward across the waist join.
            let radial_n = Vec3::new(rx / r, 0.0, rz / r);
            let cur_n = Vec3::from_array(*n_arr);
            let merged_n =
                (cur_n * (1.0 - 0.45 * s) + radial_n * (0.45 * s)).normalize_or(radial_n);
            *n_arr = merged_n.to_array();
            touched += 1;
        }
    }

    // Match winding to the finished panel. Double-sided PBR flips
    // normals on back faces, so a mismatched triangle shades inside out.
    let inverted = |ids: [usize; 3]| {
        if ids.iter().any(|&i| i >= n_verts) {
            return false;
        }
        let [a, b, c] = ids.map(|i| Vec3::from_array(pos[i]));
        let [na, nb, nc] = ids.map(|i| Vec3::from_array(nrm[i]));
        (b - a).cross(c - a).dot(na + nb + nc) < 0.
    };
    use bevy::mesh::Indices;
    touched += match mesh.indices_mut() {
        Some(Indices::U32(ids)) => orient(ids, inverted),
        Some(Indices::U16(ids)) => orient(ids, inverted),
        None => 0,
    };
    if touched > 0 {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

    #[test]
    fn smooth_cc0_outer_coat_mesh_fixes_inverted_torso_waist_step_and_cuff_bars() {
        use bevy::mesh::VertexAttributeValues;

        let mut pos = Vec::new();
        let mut nrm = Vec::new();
        // Inverted-normal shrunk upper torso rings (`y = 1.02..1.30`, `r = 0.140`).
        for yi in 0..4 {
            let y = 1.02 + yi as f32 * 0.08;
            for ai in 0..16 {
                let a = ai as f32 * std::f32::consts::TAU / 16.0;
                let (s, c) = a.sin_cos();
                pos.push([c * 0.140, y, 0.015 + s * 0.140]);
                nrm.push([-c, 0.0, -s]);
            }
        }
        // Outward-normal wider skirt rings (`y = 0.96..1.00`, `r = 0.168`).
        for yi in 0..2 {
            let y = 0.96 + yi as f32 * 0.04;
            for ai in 0..16 {
                let a = ai as f32 * std::f32::consts::TAU / 16.0;
                let (s, c) = a.sin_cos();
                pos.push([c * 0.168, y, 0.015 + s * 0.168]);
                nrm.push([c, 0.0, s]);
            }
        }
        // Proximal sleeve (`x = 0.39`, `r = 0.052`, inverted normals) + protruding cuff bar (`x = 0.45`, `r = 0.080`).
        let s_axis = cc0_arm_axis_closest(Vec3::new(0.39, 1.17, 0.0));
        let c_axis = cc0_arm_axis_closest(Vec3::new(0.45, 1.11, 0.0));
        for ai in 0..8 {
            let a = ai as f32 * std::f32::consts::TAU / 8.0;
            let dir = Vec3::new(0.0, a.cos(), a.sin());
            pos.push((s_axis + dir * 0.052).to_array());
            nrm.push((-dir).to_array());
            pos.push((c_axis + dir * 0.080).to_array());
            nrm.push(dir.to_array());
        }
        let vert_count = pos.len();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);

        let touched = finish(&mut mesh);
        assert!(
            touched > 40,
            "expected inverted torso/cuff/waist vertices smoothed, got {touched}"
        );
        assert_eq!(
            mesh.count_vertices(),
            vert_count,
            "OGC vertex count must be preserved"
        );

        let Some(VertexAttributeValues::Float32x3(out_pos)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(out_nrm)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("missing normals");
        };
        // Every upper-torso normal now faces strictly outward.
        let mut hi_r_sum = 0.0_f32;
        let mut lo_r_sum = 0.0_f32;
        for i in 0..16 {
            let p = out_pos[i];
            let n = out_nrm[i];
            assert!(
                p[0] * n[0] + (p[2] - 0.015) * n[2] > 0.05,
                "torso vertex {i} normal must face outward after smoothing: p={p:?} n={n:?}"
            );
            hi_r_sum += p[0].hypot(p[2] - 0.015);
        }
        for &p in out_pos.iter().take(96).skip(80) {
            lo_r_sum += p[0].hypot(p[2] - 0.015);
        }
        let waist_step = ((lo_r_sum - hi_r_sum) / 16.0).abs();
        assert!(
            waist_step < 0.008,
            "waist step must be smoothed < 8 mm, got {:.4} m",
            waist_step
        );
        // Protruding wrist cuff bar retracted cleanly onto the sleeve.
        for i in 0..8 {
            let s_p = Vec3::from_array(out_pos[96 + i * 2]);
            let c_p = Vec3::from_array(out_pos[96 + i * 2 + 1]);
            let s_r = (s_p - cc0_arm_axis_closest(s_p)).length();
            let c_r = (c_p - cc0_arm_axis_closest(c_p)).length();
            assert!(
                c_r <= s_r + 0.009,
                "cuff radius ({c_r:.4}) must integrate cleanly with sleeve ({s_r:.4})"
            );
        }
    }
}
