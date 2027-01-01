//! Cut both ends of a skinned garment using the same cross-section.
//! Only the cached, non-morphing garment passes here. Skinning the new
//! seam to the nearer endpoint makes neighbouring panels shear apart.
use super::{Attribute, FxHashMap, Mesh, Vec2, Vec3};
use bevy::mesh::Indices;

#[derive(Clone, Copy)]
struct Split {
    a: usize,
    b: usize,
    t: f32,
}

impl Split {
    fn lerp(self, stream: &[[f32; 3]]) -> Vec3 {
        Vec3::from(stream[self.a]).lerp(stream[self.b].into(), self.t)
    }
}

/// Interpolate a cut edge or a point inside a panel. Combine weights by
/// joint before truncating the palette, even when a seam reorders them.
pub(in crate::character_cast) fn blend_skin<T: Copy + Default + Ord, const N: usize>(
    joints: &[[T; 4]],
    weights: &[[f32; 4]],
    samples: [(usize, f32); N],
) -> ([T; 4], [f32; 4]) {
    const {
        assert!(N >= 1 && N <= 3);
    }
    let mut merged = [(T::default(), 0.); 12];
    let mut count = 0;
    for (i, share) in samples {
        if share <= 0. {
            continue;
        }
        for (joint, weight) in joints[i].into_iter().zip(weights[i]) {
            if weight <= 0. {
                continue;
            }
            if let Some((_, w)) = merged[..count].iter_mut().find(|(key, _)| *key == joint) {
                *w += share * weight;
            } else {
                merged[count] = (joint, share * weight);
                count += 1;
            }
        }
    }
    merged[..count].sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let sum = merged[..4].iter().map(|(_, w)| *w).sum::<f32>();
    if sum <= f32::EPSILON {
        return (joints[samples[0].0], weights[samples[0].0]);
    }
    (
        std::array::from_fn(|k| merged[k].0),
        std::array::from_fn(|k| merged[k].1 / sum),
    )
}

fn split_skin<T: Copy + Default + Eq + Ord>(
    cuts: &[Split],
    joints: &mut Vec<[T; 4]>,
    weights: &mut Vec<[f32; 4]>,
) {
    for &cut in cuts {
        let (palette, mix) = blend_skin(joints, weights, [(cut.a, 1. - cut.t), (cut.b, cut.t)]);
        joints.push(palette);
        weights.push(mix);
    }
}

pub(in crate::character_cast) fn trim(
    mesh: &mut Mesh,
    height: f32,
    keep_above: bool,
    seated_back: Option<f32>,
) {
    let (Some(Attribute::Float32x3(p)), Some(indices)) =
        (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.indices())
    else {
        return;
    };
    let mut edges = FxHashMap::default();
    let mut cuts = Vec::new();
    let mut out = Vec::with_capacity(indices.len());
    let base = p.len();
    let distance = |i: usize| {
        if keep_above {
            p[i][1] - height
        } else {
            height - p[i][1]
        }
    };
    let mut split = |a: usize, b: usize| {
        let (a, b) = (a.min(b), a.max(b));
        if distance(a) == 0. {
            return a as u32;
        }
        if distance(b) == 0. {
            return b as u32;
        }
        *edges.entry((a, b)).or_insert_with(|| {
            let idx = base + cuts.len();
            cuts.push(Split {
                a,
                b,
                t: (height - p[a][1]) / (p[b][1] - p[a][1]),
            });
            idx as u32
        })
    };
    {
        let mut stream = indices.iter();
        while let (Some(a), Some(b), Some(c)) = (stream.next(), stream.next(), stream.next()) {
            if [a, b, c].iter().any(|&i| i >= base) {
                continue;
            }
            if let Some(y) = seated_back
                && (p[a][2] + p[b][2] + p[c][2]) / 3. <= 0.05
                && [a, b, c].iter().any(|&i| p[i][1] >= y)
            {
                continue;
            }
            let mut poly = [0; 4];
            let mut n = 0;
            for (from, to) in [(a, b), (b, c), (c, a)] {
                if distance(from) >= 0. {
                    poly[n] = from as u32;
                    n += 1;
                }
                if (distance(from) < 0.) != (distance(to) < 0.)
                    && distance(from) != 0.
                    && distance(to) != 0.
                {
                    poly[n] = split(from, to);
                    n += 1;
                }
            }
            for i in 2..n {
                out.extend([poly[0], poly[i - 1], poly[i]]);
            }
        }
    }
    mesh.insert_indices(Indices::U32(out));
    if cuts.is_empty() {
        return;
    }
    if let Some(Attribute::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for &cut in &cuts {
            let at = cut.lerp(v).with_y(height);
            v.push(at.to_array());
        }
    }
    if let Some(Attribute::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
        for &cut in &cuts {
            let normal = cut.lerp(v).normalize_or(Vec3::Z);
            v.push(normal.to_array());
        }
    }
    for layer in [Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_UV_1] {
        if let Some(Attribute::Float32x2(uv)) = mesh.attribute_mut(layer) {
            for &Split { a, b, t } in &cuts {
                uv.push(Vec2::from(uv[a]).lerp(uv[b].into(), t).to_array());
            }
        }
    }
    // The source colours are still cloth parameters at this point.
    // Clipping a skirt under a jacket can add new pinned vertices.
    match mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) {
        Some(Attribute::Float32x4(v)) => {
            for &Split { a, b, t } in &cuts {
                v.push(std::array::from_fn(|k| v[a][k] + (v[b][k] - v[a][k]) * t));
            }
        }
        Some(Attribute::Uint8x4(v)) => {
            for &Split { a, b, t } in &cuts {
                v.push(std::array::from_fn(|k| {
                    (f32::from(v[a][k]) * (1. - t) + f32::from(v[b][k]) * t).round() as u8
                }));
            }
        }
        _ => {}
    }
    if let Some(mut attr) = mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) {
        if let Attribute::Float32x4(weights) = &mut attr {
            match mesh.attribute_mut(Mesh::ATTRIBUTE_JOINT_INDEX) {
                Some(Attribute::Uint16x4(j)) => split_skin(&cuts, j, weights),
                Some(Attribute::Uint8x4(j)) => split_skin(&cuts, j, weights),
                _ => {}
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, attr);
    }
    mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
}
