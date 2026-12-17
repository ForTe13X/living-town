//! Pressed placket on the four fitted coats. Split just the front panels
//! in the bind pose. Every cut through a shared edge reuses the same vertex,
//! including its joint weights, so the fold follows the fabric when bending.
use super::{Fit, smooth, window};
use bevy::{
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues::*},
    prelude::*,
};
use std::collections::HashMap;

#[path = "coat_welts.rs"]
mod welts;

// Millimetres from the button line, height, normal offset and dye value.
// The underlap is on the left, the rolled and stitched edge on the right.
const PRESS: [[f32; 4]; 11] = [
    [-29., 0., 0., 1.],
    [-24., 0., 0., 0.77],
    [-21., -0.2, -0.09, 0.48],
    [-19., 0.74, 0.12, 1.19],
    [-16., 0.32, 0., 0.94],
    [13., 0.32, 0., 0.94],
    [16., 0.28, -0.19, 0.63],
    [18., 1.54, -0.08, 1.25],
    [20., 1.55, 0.47, 1.10],
    [23., -0.28, 0.25, 0.27],
    [30., 0., 0., 1.],
];

#[derive(Clone, Copy)]
struct Vertex {
    p: Vec3,
    n: Vec3,
    uv: Vec2,
    t: Vec4,
    joints: [u16; 4],
    weights: [f32; 4],
}

// For a displacement along Z, transport the weave by the derivative
// and the normal by its inverse transpose. Both layers keep their own UVs.
fn folded_basis(p: Vec3, n: Vec3, warp: Vec3, offset: impl Fn(Vec3) -> f32) -> (Vec3, Vec3) {
    let slope = |axis| (offset(p + axis * 0.00025) - offset(p - axis * 0.00025)) * 2000.;
    let g = Vec3::new(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z));
    debug_assert!(1. + g.z > 0.25);
    (
        (n - g * (n.z / (1. + g.z))).normalize_or(n),
        (warp + Vec3::Z * g.dot(warp)).normalize_or(warp),
    )
}

// The forward thigh and turning spine compress the waist of the explorer's
// trousers against the placket during a low reach. Take up the slack inside
// the jacket. Fade before the exposed leg, seat and side seams.
fn tuck(p: Vec3) -> f32 {
    -0.050
        * (1. - smooth(p.x.abs(), 0.116, 0.262))
        * smooth(p.z, -0.187, -0.013)
        * window(p.y, 0.793, 0.921, 1.080, 1.140)
}

pub(super) fn waistband(fit: Fit, mesh: &mut Mesh) -> bool {
    use bevy::mesh::morph::MorphAttributes;
    if fit.count != 11791 {
        return false;
    }
    let (Some(Float32x3(p)), Some(Float32x3(n)), Some(Float32x4(t))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        mesh.attribute(Mesh::ATTRIBUTE_TANGENT),
    ) else {
        return false;
    };
    if p.len() != 4144 || p.len() != n.len() || p.len() != t.len() {
        return false;
    }
    let mut target = vec![MorphAttributes::default(); p.len()];
    for (i, &point) in p.iter().enumerate() {
        let point = Vec3::from_array(point);
        let shift = tuck(point);
        if shift == 0. {
            continue;
        }
        let normal = Vec3::from_array(n[i]);
        let warp = Vec4::from_array(t[i]).truncate();
        let (new_normal, new_warp) = folded_basis(point, normal, warp, tuck);
        target[i].position.z = shift;
        target[i].normal = new_normal - normal;
        target[i].tangent = new_warp - warp;
    }
    mesh.set_morph_targets(target);
    mesh.set_morph_target_names(vec!["BendAtWaist".into()]);
    true
}

// Julien’s coat needs an uninterrupted bend from pelvis to ribcage.
// Stiff weights concentrated at the belt turn the button line back on
// itself during a low reach. Also sampled at the lowest button.
pub(super) fn placket_spine(height: f32) -> f32 {
    ((height - 0.936) / 0.264).clamp(0., 1.)
}

impl Vertex {
    fn skin<const N: usize>(source: [(Self, f32); N]) -> ([u16; 4], [f32; 4]) {
        debug_assert!(N <= 3);
        let mut skin = [(0_u16, 0.0_f32); 12];
        let mut used = 0;
        for (v, scale) in source {
            for (joint, weight) in v.joints.into_iter().zip(v.weights) {
                if weight <= 0. {
                    continue;
                }
                let i = skin[..used]
                    .iter()
                    .position(|a| a.0 == joint)
                    .unwrap_or(used);
                if i == used {
                    used += 1;
                }
                skin[i].0 = joint;
                skin[i].1 += weight * scale;
            }
        }
        skin.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let total = skin[..4].iter().map(|a| a.1).sum::<f32>().max(1e-8);
        (
            std::array::from_fn(|i| skin[i].0),
            std::array::from_fn(|i| skin[i].1 / total),
        )
    }

    fn edge(self, b: Self, x: f32) -> Self {
        let f = ((x - self.p.x) / (b.p.x - self.p.x)).clamp(0., 1.);
        let (joints, weights) = Self::skin([(self, 1. - f), (b, f)]);
        let mut p = self.p.lerp(b.p, f);
        p.x = x;
        let mut t = self.t.lerp(b.t, f);
        t.w = if f < 0.5 { self.t.w } else { b.t.w };
        Self {
            p,
            n: self.n.lerp(b.n, f).normalize_or(self.n),
            uv: self.uv.lerp(b.uv, f),
            t,
            joints,
            weights,
        }
    }

    // The larger cuts have an inset at each side of the lower front.
    // The trousers extend through that return, well above the hem. The
    // narrower cuts need only a few millimetres along the centre back.
    // The placket, armholes and rolled edge remain at the original marks.
    fn ease_hip(&mut self, fit: Fit) {
        let depth = match fit.count {
            11791 => 0.035,
            11783 => 0.027,
            _ => -0.005,
        };
        let ease = |p: Vec3| {
            let Vec3 { x, y, z } = p;
            if depth < 0. {
                depth
                    * (1. - smooth(x.abs(), 0.050, 0.120))
                    * window(z, -0.290, -0.220, -0.181, -0.102)
                    * window(y, 0.770, 0.880, 0.957, 1.070)
            } else {
                depth
                    * window(x.abs(), 0.041, 0.114, 0.168, 0.237)
                    * window(z, -0.121, -0.065, -0.030, 0.044)
                    * window(y, 0.871, 0.935, 1.078, 1.210)
            }
        };
        let p = self.p;
        let shift = ease(p);
        if shift == 0. {
            return;
        }
        let (normal, warp) = folded_basis(p, self.n, self.t.truncate(), ease);
        self.p.z += shift;
        self.n = normal;
        self.t = warp.extend(self.t.w);
    }

    fn drape(&mut self) {
        let Vec3 { x, y, z } = self.p;
        let amount = smooth(z, -0.140, -0.020)
            * (1. - smooth(y, 1.114, 1.195))
            * (1. - smooth(x.abs(), 0.221, 0.285));
        if amount == 0. {
            return;
        }
        let spine = placket_spine(y);
        // The two sides follow their own thigh only near the low corners.
        // At the centre remove that influence so the fastening stays put.
        let leg = (1. - spine) * 0.12 * (x.abs() / 0.12).min(1.);
        let panel = Self {
            joints: [0, 9, if x > 0. { 1 } else { 5 }, 0],
            weights: [1. - spine - leg, spine, leg, 0.],
            ..*self
        };
        (self.joints, self.weights) = Self::skin([(*self, 1. - amount), (panel, amount)]);
    }

    fn press(&mut self, base: f32) -> [f32; 4] {
        let x = self.p.x * 1000.;
        let front = smooth(self.p.z, base, base + 0.037);
        if front <= 0. {
            return [1.; 4];
        }
        let mut dye = 1.;
        if let Some(pair) = PRESS.windows(2).find(|w| w[0][0] <= x && x <= w[1][0]) {
            let [a, h, s, v] = pair[0];
            let [b, k, r, u] = pair[1];
            let f = (x - a) / (b - a);
            dye += front * (v - 1. + f * (u - v));
            self.p.z += 0.001 * front * (h + f * (k - h));
            self.n = (self.n + Vec3::X * (front * (s + f * (r - s)))).normalize_or(self.n);
            let t = self.t.truncate();
            self.t = (t - self.n * t.dot(self.n))
                .normalize_or(t)
                .extend(self.t.w);
        }
        [dye, dye, dye, 1.]
    }
}

fn fan(out: &mut Vec<u16>, p: &[u16]) {
    for edge in p[1..].windows(2) {
        out.extend_from_slice(&[p[0], edge[0], edge[1]]);
    }
}

// A triangle clipped between parallel planes has at most five corners.
// Keep the untriangulated remainder to avoid cutting fresh diagonals.
fn cut(points: &mut Vec<Vertex>, faces: &[usize], base: f32) -> Option<Vec<u16>> {
    let mut out = Vec::with_capacity(faces.len() + 7500);
    let mut edges = HashMap::new();
    if !faces.len().is_multiple_of(3)
        || faces.len() > 36000
        || faces.iter().any(|&i| i >= points.len())
    {
        return None;
    }
    // When a press line just grazes an existing corner, clipping the
    // adjacent faces can create slivers smaller than a tenth of a mm.
    // Align the shared point once, before deciding which side owns it.
    // Use the same multiplication as the cut so equality is exact.
    for v in points.iter_mut() {
        if v.p.z > base && v.p.x.abs() <= 0.031 {
            for plane in PRESS {
                let x = plane[0] * 0.001;
                if (v.p.x - x).abs() <= 0.00012 {
                    v.p.x = x;
                    break;
                }
            }
        }
    }
    for tri in faces.chunks_exact(3) {
        let mut p = [tri[0] as u16, tri[1] as u16, tri[2] as u16, 0, 0, 0];
        let mut n = 3;
        if tri.iter().any(|&i| points[i].p.z <= base)
            || tri.iter().all(|&i| points[i].p.x <= -0.029)
            || tri.iter().all(|&i| points[i].p.x >= 0.030)
        {
            fan(&mut out, &p[..n]);
            continue;
        }
        for (k, plane) in PRESS.iter().enumerate() {
            let x = plane[0] * 0.001;
            if p[..n].iter().all(|&i| points[i as usize].p.x >= x) {
                continue;
            }
            if p[..n].iter().all(|&i| points[i as usize].p.x <= x) {
                break;
            }
            let (mut left, mut right) = ([0; 6], [0; 6]);
            let (mut l, mut r) = (0, 0);
            for i in 0..n {
                let (a, b) = (p[i], p[(i + 1) % n]);
                let (u, v) = (points[a as usize].p.x, points[b as usize].p.x);
                if u <= x {
                    *left.get_mut(l)? = a;
                    l += 1;
                }
                if u >= x {
                    *right.get_mut(r)? = a;
                    r += 1;
                }
                if (u < x && v > x) || (u > x && v < x) {
                    let key = (a.min(b), a.max(b), k);
                    let j = *edges.entry(key).or_insert_with(|| {
                        let j = points.len() as u16;
                        points.push(points[key.0 as usize].edge(points[key.1 as usize], x));
                        j
                    });
                    if edges.len() > 2000 {
                        return None;
                    }
                    *left.get_mut(l)? = j;
                    l += 1;
                    *right.get_mut(r)? = j;
                    r += 1;
                }
            }
            if l < 3 || r < 3 {
                return None;
            }
            fan(&mut out, &left[..l]);
            p = right;
            n = r;
        }
        fan(&mut out, &p[..n]);
    }
    Some(out)
}

// Close each sleeve over the existing lining. The HM08 sleeve ends several
// centimetres up the forearm. Keep the rolled edge on that bone while the
// wrist turns to cradle or refuse the bread. Distances in millimetres.
fn cuff(
    points: &mut Vec<Vertex>,
    tint: &mut Vec<[f32; 4]>,
    faces: &mut Vec<u16>,
    wrist: Vec3,
    axis: Vec3,
    extra: f32,
    fore: u16,
) {
    const STEPS: u16 = 24;
    // (along, radius, normal tilt towards the wrist, value)
    const BAND: [[f32; 4]; 12] = [
        [-58., 32., -0.90, 0.48],
        [-57., 39., -0.59, 0.59],
        [-54., 42., 0., 1.16],
        [-50., 41., 0.26, 0.94],
        [-47., 40., 0., 0.52],
        [-44., 41., -0.22, 0.99],
        [-34., 40., 0.11, 0.93],
        [-23., 38., 0.10, 0.89],
        [-19., 38.4, 0., 1.16],
        [-16., 37., 0.58, 0.83],
        [-15., 32., 0.98, 0.51],
        [-17., 20., 0.84, 0.19],
    ];
    let tangent = axis.cross(Vec3::Y).normalize();
    let bitangent = axis.cross(tangent);
    let first = points.len() as u16;
    // Pull the old flared lip inward, underneath the new fold.
    for v in points.iter_mut().filter(|v| v.joints[0] == fore) {
        let d = v.p * 1000. - wrist;
        let at = d.dot(axis);
        let radial = d - axis * at;
        let blend = smooth(at, -61., -43.);
        if blend > 0. && radial.length_squared() < 65. * 65. {
            v.p -= 0.001 * blend * (radial - radial.clamp_length_max(33. + extra));
            v.weights = [1., 0., 0., 0.];
        }
    }
    for (j, [at, r, z, value]) in BAND.into_iter().enumerate() {
        for i in 0..=STEPS {
            let u = i as f32 / STEPS as f32;
            let a = if i == STEPS {
                0.
            } else {
                u * std::f32::consts::TAU
            };
            let (s, c) = a.sin_cos();
            let out = tangent * c + bitangent * s;
            let radial = r + extra + 0.42 * (a * 3. + 0.092 * at).cos();
            let p = (wrist + axis * (at + 0.84 * s) + out * radial) * 0.001;
            let n = out * (1. - z * z).sqrt() + axis * z;
            let t = (-tangent * s + bitangent * c).extend(1.);
            points.push(Vertex {
                p,
                n,
                t,
                uv: Vec2::new(u * 0.143, (at + 58.) * 0.00064),
                joints: [fore, 0, 0, 0],
                weights: [1., 0., 0., 0.],
            });
            tint.push([value, value, value, 1.]);
            if i < STEPS && j + 1 < BAND.len() {
                let a = first + j as u16 * (STEPS + 1) + i;
                let b = a + STEPS + 1;
                faces.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
}

pub(super) fn tailor(fit: Fit, mesh: &mut Mesh) -> bool {
    // Left wrist and forearm direction from inverse bind transforms.
    let (len, base, wrist, axis, extra) = match fit.count {
        11752 => (
            6417,
            -0.02,
            Vec3::new(440.14, 1018.35, 66.13),
            Vec3::new(0.519, -0.568, 0.638),
            -1.,
        ),
        11842 => (
            6408,
            -0.02,
            Vec3::new(451.94, 1045.55, 73.06),
            Vec3::new(0.519, -0.560, 0.645),
            0.,
        ),
        11791 => (
            6540,
            -0.071,
            Vec3::new(503.26, 1124.30, 73.85),
            Vec3::new(0.507, -0.482, 0.715),
            3.,
        ),
        11783 => (
            6447,
            -0.071,
            Vec3::new(509.78, 1135.39, 77.78),
            Vec3::new(0.503, -0.482, 0.717),
            4.,
        ),
        _ => return false,
    };
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList
        || mesh.attributes().count() != 6
        || mesh.attributes().any(|(_, v)| v.len() != len)
    {
        return false;
    }
    let (
        Some(Float32x3(p)),
        Some(Float32x3(n)),
        Some(Float32x2(uv)),
        Some(Float32x4(t)),
        Some(Uint16x4(joints)),
        Some(Float32x4(weights)),
        Some(indices),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        mesh.attribute(Mesh::ATTRIBUTE_TANGENT),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
        mesh.indices(),
    )
    else {
        return false;
    };
    if indices.len() > 36000 {
        return false;
    }
    let mut points: Vec<_> = (0..len)
        .map(|i| Vertex {
            p: p[i].into(),
            n: n[i].into(),
            uv: uv[i].into(),
            t: t[i].into(),
            joints: joints[i],
            weights: weights[i],
        })
        .collect();
    let Some(mut faces) = cut(&mut points, &indices.iter().collect::<Vec<_>>(), base) else {
        return false;
    };
    if points.len() == len {
        return false;
    }
    // Broad occlusion under the rolled edge shared by all three cuts.
    // The large jacket stays cached once per source, independent of dye.
    let (hem, neck_z) = match fit.count {
        11752 => (1.3544, -0.100),
        11842 => (1.3881, -0.100),
        11791 => (1.5032, -0.1215),
        _ => (1.5206, -0.1244),
    };
    let mut tint = points
        .iter_mut()
        .map(|v| {
            v.ease_hip(fit);
            let mut dye = v.press(base);
            let y = v.p.y - hem;
            if y > -0.048 {
                let radius = v.p.x.hypot(v.p.z - neck_z);
                let side = smooth(v.p.x.abs(), 0.074, 0.124);
                let tuck =
                    (1. - smooth(radius, 0.112, 0.154)) * smooth(y - 0.054 * side, -0.048, 0.002);
                for channel in &mut dye[..3] {
                    *channel *= 1. - 0.36 * tuck;
                }
            }
            dye
        })
        .collect::<Vec<_>>();
    welts::sew(fit.count, hem, base, &mut points, &mut tint, &mut faces);
    // Carry the inserted welt vertices with the same fabric. The split
    // edges must agree on the weights of every coincident point.
    if fit.count == 11791 {
        for v in &mut points {
            v.drape();
        }
    }
    for (sign, fore) in [(1., 13), (-1., 23)] {
        let side = Vec3::new(sign, 1., 1.);
        cuff(
            &mut points,
            &mut tint,
            &mut faces,
            side * wrist,
            side * axis.normalize(),
            extra,
            fore,
        );
    }
    mesh.insert_indices(Indices::U16(faces));
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        points.iter().map(|v| v.p.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        points.iter().map(|v| v.n.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_TANGENT,
        points.iter().map(|v| v.t.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        points.iter().map(|v| v.uv.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        Uint16x4(points.iter().map(|v| v.joints).collect()),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
        points.iter().map(|v| v.weights).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn continuous_drape_preserves_the_centre_line_and_leaves_the_back_alone() {
        let fit = |p| {
            let mut v = Vertex {
                p,
                n: Vec3::Z,
                uv: Vec2::ZERO,
                t: Vec4::X,
                joints: [10, 0, 0, 0],
                weights: [1., 0., 0., 0.],
            };
            v.drape();
            assert_eq!(v.p, p);
            assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
            assert!(v.weights.iter().all(|w| *w >= 0.));
            v
        };
        for x in [-0.144, 0.144] {
            let v = fit(Vec3::new(x, 0.934, 0.));
            assert_eq!(v.joints[1], if x > 0. { 1 } else { 5 });
            assert!((v.weights[1] - 0.12).abs() < 1e-6);
        }
        for i in 0..=16 {
            let p = Vec3::new(0., 0.936 + i as f32 * 0.01, 0.017);
            let v = fit(p);
            for (j, w) in v.joints.into_iter().zip(v.weights) {
                if w > 0. {
                    assert!(matches!(j, 0 | 9));
                    let s = i as f32 / 26.4;
                    assert!((w - if j == 9 { s } else { 1. - s }).abs() < 1e-6);
                }
            }
        }
        for p in [
            Vec3::new(0., 1., -0.2),
            Vec3::new(0., 1.21, 0.02),
            Vec3::new(-0.36, 1., 0.),
        ] {
            assert_eq!(fit(p).joints[0], 10);
        }
    }

    #[test]
    fn low_reach_compresses_the_front_without_folding_through_the_back() {
        assert_eq!(tuck(Vec3::new(0., 0.975, 0.)), -0.05);
        for p in [
            Vec3::new(0., 0.79, 0.),
            Vec3::new(0., 1., -0.192),
            Vec3::new(0., 1.16, 0.),
        ] {
            assert_eq!(tuck(p), 0.);
        }
        for x in [0., 0.15, -0.17, 0.21] {
            for y in [0.81, 0.87, 0.95, 1.04] {
                let mut last = -0.24;
                for z in -22..=3 {
                    let p = Vec3::new(x, y, z as f32 * 0.01);
                    let (n, w) = folded_basis(p, Vec3::Z, Vec3::X, tuck);
                    assert!(n.dot(w).abs() < 0.0001);
                    let folded = p.z + tuck(p);
                    assert!(folded > last + 0.005);
                    last = folded;
                }
            }
        }
    }

    #[test]
    fn hip_ease_follows_the_panel_and_keeps_the_placket_and_weave() {
        for (name, mm) in [
            ("char_julien_parisian_", 35.),
            ("char_marcus_engineer_", 27.),
            ("char_elena_alpine_", -5.),
            ("char_claire_parisian_", -5.),
        ] {
            let fit = super::super::fit(name).unwrap();
            let at = |p| {
                let mut v = Vertex {
                    p,
                    n: Vec3::Z,
                    t: Vec4::X,
                    uv: Vec2::ZERO,
                    joints: [0; 4],
                    weights: [1., 0., 0., 0.],
                };
                v.ease_hip(fit);
                assert!((v.n.length() - 1.).abs() < 0.0001);
                assert!(v.n.dot(v.t.truncate()).abs() < 0.0001);
                v.p.z - p.z
            };
            let middle = if mm > 0. {
                Vec3::new(0.126, 1., -0.042)
            } else {
                Vec3::new(0.032, 0.92, -0.197)
            };
            assert!((at(middle) * 1000. - mm).abs() < 0.01);
            assert_eq!(at(middle), at(middle * Vec3::new(-1., 1., 1.)));
            for x in [0., 0.030, 0.31] {
                assert_eq!(at(Vec3::new(x, 1.043, 0.008)), 0.);
            }
            for x in [0.032, 0.084, 0.156, 0.189] {
                let mut prev = f32::NEG_INFINITY;
                for z in -300..65 {
                    let v = Vec3::new(x, middle.y, z as f32 * 0.001);
                    let now = v.z + at(v);
                    assert!(now > prev);
                    prev = now;
                }
            }
        }
    }

    #[test]
    fn wrists_can_rotate_without_dragging_the_folded_edge() {
        for s in [-1., 1.] {
            let (mut vs, mut tint, mut ix) = (Vec::new(), Vec::new(), Vec::new());
            let forward = Vec3::new(0.52 * s, -0.56, 0.645).normalize();
            cuff(&mut vs, &mut tint, &mut ix, Vec3::ZERO, forward, 0., 13);
            assert_eq!(vs.len(), tint.len());
            for ring in vs.chunks_exact(25) {
                assert_eq!(ring[0].p, ring[24].p);
            }
            for tri in ix.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| vs[tri[i] as usize]);
                assert!((b.p - a.p).cross(c.p - a.p).dot(a.n + b.n + c.n) > 0.);
                assert!(a.n.is_normalized() && a.t.truncate().dot(a.n).abs() < 0.0001);
                assert!(a.p.dot(forward) < -0.013 && a.joints[0] == 13 && a.weights[0] == 1.);
            }
        }
    }

    #[test]
    fn a_press_line_near_two_adjacent_triangles_reuses_the_corner() {
        let x = PRESS[0][0] * 0.001;
        let mut points = [
            (x - 0.000052, 0., 0.04),
            (x + 0.003, 0., 0.04),
            (x + 0.003, 0.01, 0.04),
            (x - 0.000052, 0.01, 0.04),
            (x - 0.000052, 0.01, -0.10),
        ]
        .map(|(u, v, z)| Vertex {
            p: Vec3::new(u, v, z),
            n: Vec3::Z,
            uv: Vec2::new(u, v),
            t: Vec4::X,
            weights: [1., 0., 0., 0.],
            joints: [0; 4],
        })
        .to_vec();
        let back = points[4].p;
        let indices = cut(&mut points, &[0, 1, 2, 0, 2, 3], -0.071).unwrap();
        assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
        assert_eq!(points.len(), 5);
        for i in [0, 3] {
            assert_eq!(points[i].p.x, x);
        }
        assert_eq!(points[4].p, back);
    }

    #[test]
    fn cut_preserves_winding_area_and_shared_bent_edges() {
        let mut points = [(-0.04, 0.), (0.04, 0.), (0.04, 0.3), (-0.04, 0.3)]
            .map(|(x, y)| Vertex {
                p: Vec3::new(x, y, 0.07),
                n: Vec3::Z,
                uv: Vec2::new(x, y),
                t: Vec4::new(1., 0., 0., 1.),
                weights: [0.8, 0.2, 0., 0.],
                joints: [if y > 0. { 10 } else { 9 }, 0, 0, 0],
            })
            .to_vec();
        let faces = cut(&mut points, &[0, 1, 2, 0, 2, 3], 0.)
            .expect("a planar coat panel crosses the seam");
        assert_eq!(points.len(), 4 + 3 * PRESS.len());
        let mut area = 0.;
        for tri in faces.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| points[tri[i] as usize].p);
            let size = (b - a).cross(c - a).z;
            assert!(size > 0.);
            area += size * 0.5;
        }
        assert!((area - 0.024).abs() < 0.00001);
        for v in &mut points {
            let w = |joint| {
                v.joints
                    .into_iter()
                    .zip(v.weights)
                    .filter(|(j, _)| *j == joint)
                    .map(|(_, w)| w)
                    .sum::<f32>()
            };
            assert!((w(0) - 0.2).abs() < 1e-5 && (w(10) - v.p.y * 0.8 / 0.3).abs() < 1e-5);
            assert!(v.p.truncate().distance(v.uv) < 1e-6);
            v.press(0.);
            assert!(v.n.is_normalized() && v.t.truncate().dot(v.n).abs() < 1e-5);
        }
    }
}
