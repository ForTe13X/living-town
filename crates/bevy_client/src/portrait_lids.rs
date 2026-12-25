//! Small additions to an existing face. Inherit the lid rim and upper
//! lip skin. No extra draw, child entity or per-frame vertex work.
use super::{CHANNELS, Fit};
use bevy::{
    mesh::{VertexAttributeValues, morph::MorphAttributes},
    prelude::*,
};

#[path = "portrait_brows.rs"]
mod brows;

const RIM: [usize; 10] = [60, 57, 54, 1, 0, 6, 9, 12, 15, 18];

#[derive(Clone, Copy)]
struct Point {
    source: usize,
    offset: Vec3,
    color: [f32; 4],
    droop: f32,
    oral: bool,
    skin: Option<brows::Attachment>,
}

// Match the neutral centre behind the upper lip. Sweep a continuous,
// recessed oral surface and an upper incisal edge around the dental arch.
// The crown heights vary off-centre. No isolated bright white teeth.
fn oral_surface(fit: Fit, pos: &[[f32; 3]], points: &mut Vec<Point>, triangles: &mut Vec<u32>) {
    const ANCHOR: usize = 474;
    let Some(&anchor) = pos.get(ANCHOR) else {
        return;
    };
    let a = Vec3::from_array(anchor) * 1000.;
    if a.x.abs() > 0.1
        || (a.y - fit.eye.y + fit.mouth_down).abs() > 2.
        || !(16.0..25.0).contains(&(a.z - fit.eye.z))
    {
        return;
    }
    // Each strip has a front-facing winding in the original head space.
    for enamel in [false, true] {
        let radius = if enamel { 12.7 } else { 18.6 };
        for step in -12..=12 {
            let index = (fit.count + points.len()) as u32;
            let x = radius * step as f32 / 12.;
            let taper = x * x / (radius * radius);
            let flute = if step % 6 == 0 { 1. } else { 0. };
            // The skin pulls back below the lower lip when smiling,
            // especially on the narrower heads. Leave room there and
            // turn the ends in far enough to clear both cheeks.
            let depth = if enamel {
                -3.66 - 4.04 * taper - 0.36 * flute
            } else {
                -10.5 - 12. * taper
            };
            let bottom = if enamel {
                -1.09 + 1.12 * taper + 0.25 * flute
            } else {
                -11.
            };
            for top in [false, true] {
                let mut value = if enamel {
                    let tint = if top { 0.39 } else { 0.87 - 0.225 * flute };
                    Vec3::new(0.91, 1.54, 1.98) * tint
                } else {
                    Vec3::new(0.135, 0.035, 0.035)
                };
                // Both corners turn under the lip before the incisors.
                let shade = 1. - taper * if enamel { 0.86 } else { 0.59 };
                value *= shade;
                let y = if top {
                    if enamel { 3.44 } else { 7.2 }
                } else {
                    bottom
                };
                points.push(Point {
                    source: ANCHOR,
                    offset: Vec3::new(x, y, depth) * 0.001,
                    color: value.extend(1.).to_array(),
                    droop: 0.,
                    oral: true,
                    skin: None,
                });
            }
            if step < 12 {
                triangles.extend([0, 2, 1, 1, 2, 3].map(|i| index + i));
            }
        }
    }
}

// Use the lower lid's own contact loop. The thin return at its crest
// picks up the existing light and disappears under the lash on closure.
fn margin(
    fit: Fit,
    pos: &[[f32; 3]],
    mirror: usize,
    points: &mut Vec<Point>,
    triangles: &mut Vec<u32>,
) {
    const LOWER: [usize; 11] = [53, 50, 47, 44, 41, 36, 33, 30, 27, 24, 21];
    let mut prev = -18.;
    for i in LOWER {
        let (Some(&pm), Some(&pa)) = (pos.get(i + mirror), pos.get(i)) else {
            return;
        };
        let p = Vec3::from_array(pm) * 1000.;
        let a = Vec3::from_array(pa) * 1000.;
        let d = p - fit.eye;
        if !d.is_finite()
            || !(prev..15.).contains(&d.x)
            || !(-7.7..0.).contains(&d.y)
            || d.z.abs() > 10.
            || p.distance_squared(a * Vec3::new(-1., 1., 1.)) > 0.04
        {
            return;
        }
        prev = d.x;
    }
    for (side, base) in [(-1., 0), (1., mirror)] {
        for (i, src) in LOWER.into_iter().enumerate() {
            let first = (fit.count + points.len()) as u32;
            let u = i as f32 / 10.;
            let rim = 0.26 + 0.74 * (u * std::f32::consts::PI).sin().max(0.);
            let light = 0.44 + 0.33 * (-((u - 0.41) / 0.147).powi(2)).exp();
            for (dy, dz, tint) in [
                (-1.14, 0.18, Vec3::new(0.635, 0.36, 0.34)),
                (-0.13, 0.29, Vec3::new(1.08, 0.845, 0.757) * light),
                (0.57, 0.095, Vec3::new(0.25, 0.131, 0.126)),
            ] {
                points.push(Point {
                    source: base + src,
                    offset: Vec3::new(0., dy * rim, dz) * 0.001,
                    color: tint.extend(1.).to_array(),
                    droop: dy.max(0.) * 0.001 * rim,
                    oral: false,
                    skin: None,
                });
            }
            if i + 1 < LOWER.len() {
                for [a, b, c] in [[0, 3, 1], [1, 3, 4], [1, 4, 2], [2, 4, 5]] {
                    let face = if side > 0. { [a, b, c] } else { [a, c, b] };
                    triangles.extend(face.map(|v: u32| first + v));
                }
            }
        }
    }
}

pub(super) fn bind(fit: Fit, mesh: &mut Mesh, targets: &mut Vec<MorphAttributes>) -> bool {
    use VertexAttributeValues::*;
    let n = fit.count;
    let mirror = match n {
        11752 => 5966,
        11842 => 6011,
        11791 => 5982,
        11783 => 5978,
        _ => return false,
    };
    if targets.len() != n * CHANNELS
        || mesh.indices().is_none()
        || mesh.attributes().any(|(_, v)| {
            v.len() != n || !matches!(v, Float32x2(_) | Float32x3(_) | Float32x4(_) | Uint16x4(_))
        })
    {
        return false;
    }
    let Some(Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return false;
    };
    // Reject an altered vertex order before adding triangles or morphs.
    let mut last = -20.;
    for i in RIM {
        let (Some(&pa), Some(&pb)) = (pos.get(i), pos.get(i + mirror)) else {
            return false;
        };
        let a = Vec3::from_array(pa) * 1000.;
        let b = Vec3::from_array(pb) * 1000.;
        let d = b - fit.eye;
        if !d.is_finite()
            || d.x <= last
            || d.x.abs() > 15.
            || d.y.abs() > 5.
            || d.z.abs() > 10.
            || b.distance_squared(a * Vec3::new(-1., 1., 1.)) > 0.04
        {
            return false;
        }
        last = d.x;
    }
    let mut points = Vec::with_capacity(610);
    let mut triangles = Vec::with_capacity(834);
    for (side, base) in [(-1., 0), (1., mirror)] {
        for (i, source) in RIM.into_iter().enumerate() {
            let index = n + points.len();
            let t = i as f32 / 9.;
            let thick = 0.16 + 0.84 * (t * std::f32::consts::PI).sin().max(0.);
            let reach = (2.59 + 2.24 * t) * thick;
            let source = source + base;
            let dark = [0.082, 0.053, 0.042, 1.];
            let root = [0.251, 0.141, 0.105, 1.];
            let add = |offset: Vec3, color, droop| Point {
                source,
                offset: 0.001 * offset,
                color,
                droop,
                oral: false,
                skin: None,
            };
            points.push(add(Vec3::new(0., 0.78 * thick, 0.31), root, 0.));
            points.push(add(
                Vec3::new(0., -0.47 * thick, 0.21 + 0.41 * thick),
                dark,
                0.00012,
            ));
            // A tuft grows from a sub-millimetre root, not the entire
            // distance to the next point on the lid (nearly 4 mm).
            points.push(add(
                Vec3::new(side * 0.49 * thick, -0.38 * thick, 0.28 + 0.35 * thick),
                dark,
                0.00012,
            ));
            let tip = Vec3::new(
                side * reach * 0.50,
                if i % 2 == 0 { 1.12 } else { 0.73 },
                reach + 0.68,
            );
            points.push(add(tip, dark, 0.00168 * thick));
            if i + 1 < RIM.len() {
                for [a, b, c] in [[0, 1, 4], [1, 5, 4], [1, 3, 2]] {
                    let face = if side > 0. { [a, b, c] } else { [a, c, b] };
                    triangles.extend(face.map(|v: u32| v + index as u32));
                }
            }
        }
    }
    margin(fit, pos, mirror, &mut points, &mut triangles);
    oral_surface(fit, pos, &mut points, &mut triangles);
    if let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        && let Some(indices) = mesh.indices()
    {
        brows::shape(fit, pos, uv, indices.iter(), &mut points, &mut triangles);
    }
    for (attr, v) in mesh.attributes_mut() {
        match v {
            Float32x3(xs) if attr.id == Mesh::ATTRIBUTE_POSITION.id => {
                for p in &points {
                    xs.push((Vec3::from_array(xs[p.source]) + p.offset).to_array())
                }
            }
            Float32x4(xs) if attr.id == Mesh::ATTRIBUTE_COLOR.id => {
                xs.extend(points.iter().map(|p| p.color))
            }
            Float32x2(xs) if attr.id == Mesh::ATTRIBUTE_UV_0.id => {
                for p in &points {
                    // Borrow an unmarked portion of the same diffuse atlas.
                    xs.push(if p.oral || p.skin.is_some() {
                        [0.372, 0.142]
                    } else {
                        xs[p.source]
                    });
                }
            }
            Float32x3(xs) if attr.id == Mesh::ATTRIBUTE_NORMAL.id => {
                for p in &points {
                    let normal = Vec3::new(40. * p.offset.x, -0.015, 1.).normalize();
                    xs.push(if p.oral {
                        normal.to_array()
                    } else {
                        xs[p.source]
                    });
                }
            }
            Float32x4(xs) if attr.id == Mesh::ATTRIBUTE_TANGENT.id => {
                for p in &points {
                    let t = Vec3::new(1., 0., -40. * p.offset.x).normalize();
                    xs.push(if p.oral {
                        t.extend(1.).to_array()
                    } else {
                        xs[p.source]
                    });
                }
            }
            Float32x2(xs) => copy(xs, &points),
            Float32x3(xs) => copy(xs, &points),
            Float32x4(xs) => copy(xs, &points),
            Uint16x4(xs) => copy(xs, &points),
            _ => {}
        }
    }
    let Some(indices) = mesh.indices_mut() else {
        return false;
    };
    indices.extend(triangles);
    let width = n + points.len();
    targets.resize(width * CHANNELS, MorphAttributes::default());
    for i in (0..CHANNELS).rev() {
        targets.copy_within(i * n..(i + 1) * n, i * width);
        for (j, p) in points.iter().enumerate() {
            let mut delta = targets[i * width + p.source];
            if let Some(patch) = p.skin {
                delta.position = patch.offset(&targets[i * width..i * width + n]);
            } else if p.oral {
                // Keep the upper dental arch rigid as the jaw opens. Only
                // neutral head proportions should move it with the profile.
                if !(5..8).contains(&i) {
                    delta = MorphAttributes::default();
                } else {
                    delta.normal = Vec3::ZERO;
                    delta.tangent = Vec3::ZERO;
                }
            } else if i == 0 {
                delta.position.y -= p.droop;
            }
            targets[i * width + n + j] = delta;
        }
    }
    true
}

fn copy<T: Copy>(xs: &mut Vec<T>, points: &[Point]) {
    for p in points {
        xs.push(xs[p.source])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_upper_dental_arch_stays_behind_the_lip_and_faces_outward() {
        let fit = super::super::fit("cc0_portrait_claire_Body").expect("supported portrait skin");
        let mut vs = vec![[0.; 3]; fit.count];
        vs[474] = [0., 1.492, 0.045];
        let mut p = vec![];
        let mut t = vec![];
        oral_surface(fit, &vs, &mut p, &mut t);
        assert_eq!((p.len(), t.len()), (100, 288));
        assert!(
            p.iter()
                .all(|v| v.oral && v.offset.z < -0.0036 && v.source == 474)
        );
        // Conservative envelope of the chin 5.5 to 11 mm below the anchor.
        // Swept over four face bases, eight identity corners and eleven
        // expressions. Check the actual triangles at each integer mm.
        let skin_mm = [
            9.2, 9.3, 9.5, 9.7, 10., 10.3, 10.7, 11., 11.3, 11.6, 11.8, 12.1, 12.7, 13.4, 13.9,
            14.5, 15.1, 15.6, 16.2, 16.4,
        ];
        let floor: Vec<_> = p[..50]
            .iter()
            .step_by(2)
            .map(|v| v.offset * 1000.)
            .collect();
        for x in -74_i32..=74 {
            let x = x as f32 / 4.;
            let segment = floor
                .windows(2)
                .find(|s| s[0].x <= x && x <= s[1].x)
                .unwrap();
            let a = segment[0];
            let b = segment[1];
            let edge = a.lerp(b, (x - a.x) / (b.x - a.x));
            assert!(edge.z < -skin_mm[x.abs().round() as usize] - 0.8);
        }
        let enamel = &p[50..];
        let central = enamel[24];
        assert!(enamel[0].color[0] < central.color[0] * 0.24);
        assert!(enamel[0].offset.z < central.offset.z - 0.003);
        for f in t.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| p[f[i] as usize - fit.count].offset);
            assert!((b - a).cross(c - a).z > 0.);
        }
    }

    #[test]
    fn deformed_lid_and_margin_keep_the_same_skin_and_morph_order() {
        use bevy::{
            asset::RenderAssetUsages,
            mesh::{Indices, PrimitiveTopology},
        };
        let fit = super::super::fit("cc0_portrait_claire_Body").expect("supported portrait skin");
        let n = fit.count;
        let mut m = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        let mut vs = vec![[0.; 3]; n];
        let mut targets = vec![MorphAttributes::default(); CHANNELS * n];
        m.insert_indices(Indices::U16(vec![0, 1, 2]));
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vs.clone());
        assert!(!bind(fit, &mut m, &mut targets));
        for (i, src) in RIM.into_iter().enumerate() {
            let p = (fit.eye + Vec3::X * (i as f32 * 2. - 10.)) * 0.001;
            vs[src + 5966] = p.to_array();
            vs[src] = [-p.x, p.y, p.z];
            for j in 0..CHANNELS {
                targets[j * n + src].position = Vec3::X * (i + 100 * j) as f32
            }
        }
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vs);
        m.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[18, 0, 0, 0]; n]),
        );
        assert!(bind(fit, &mut m, &mut targets));
        assert_eq!(targets.len(), CHANNELS * (n + 80));
        assert!(m.attributes().all(|(_, v)| v.len() == n + 80));
        assert!(
            m.indices()
                .expect("new lids keep triangle indices")
                .iter()
                .all(|index| index < n + 80)
        );
        for j in 0..CHANNELS {
            assert_eq!(
                targets[j * (n + 80) + n + 12].position.x,
                (3 + 100 * j) as f32
            );
        }
    }
}
