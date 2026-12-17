//! Small raised pocket welts. Clip in coordinates on the existing
//! panel. A strip inherits UV seams and skin influences from each
//! triangle beneath it, even where the chest curves away sharply.
use super::{Vertex, fan};
use bevy::prelude::*;

// Starting x and drop from the collar, ending x and drop, width (mm).
type Pattern = [f32; 5];

fn pattern(cut: usize) -> &'static [Pattern] {
    match cut {
        // A pair of narrow sloping openings on the short green cut.
        11752 => &[[-83., 424., -110., 307., 17.], [83., 424., 110., 307., 17.]],
        // Wider turnbacks on the other short jacket.
        11842 => &[[53., 389., 127., 361., 26.], [-53., 389., -127., 361., 26.]],
        // A single breast welt on the longer coat.
        11791 => &[[44., 151., 134., 137., 20.]],
        // Two flaps on the field coat.
        11783 => &[[42., 118., 130., 120., 32.], [-42., 118., -130., 120., 32.]],
        _ => &[],
    }
}

// Across the folded band, relief in mm and relative value of the thread.
const PROFILE: [[f32; 3]; 9] = [
    [-0.62, 0.65, 0.84],
    [-0.53, 0.75, 0.36],
    [-0.46, 1.44, 0.53],
    [-0.40, 2.30, 1.20],
    [0.22, 3.37, 1.04],
    [0.31, 3.51, 1.33],
    [0.39, 2.33, 0.76],
    [0.50, 0.89, 0.27],
    [0.59, 0.70, 0.83],
];

// The signed distances of the original three vertices describe a plane
// in barycentric coordinates. Four cuts leave at most seven corners.
fn clip(p: &mut [Vec3; 8], size: usize, d: Vec3) -> usize {
    if size == 0 {
        return 0;
    }
    let before = *p;
    let mut n = 0;
    let mut a = before[size - 1];
    let mut u = d.dot(a);
    for &b in &before[..size] {
        let v = d.dot(b);
        if u * v < 0. {
            p[n] = a.lerp(b, u / (u - v));
            n += 1;
        }
        if v >= 0. {
            p[n] = b;
            n += 1;
        }
        a = b;
        u = v;
    }
    n
}

fn stitch(tri: [Vertex; 3], b: Vec3, gradient: Vec2, relief: f32) -> Vertex {
    let [a, c, d] = tri;
    let mix = |x: Vec3, y: Vec3, z: Vec3| x * b.x + y * b.y + z * b.z;
    let n = mix(a.n, c.n, d.n);
    let n = (n - gradient.extend(0.) * n.z).normalize_or(Vec3::Z);
    let warp = mix(a.t.truncate(), c.t.truncate(), d.t.truncate());
    let warp = warp + Vec3::Z * gradient.dot(warp.truncate());
    let (joints, weights) = Vertex::skin([(a, b.x), (c, b.y), (d, b.z)]);
    Vertex {
        p: mix(a.p, c.p, d.p) + Vec3::Z * (relief * 0.001),
        n,
        t: (warp - n * n.dot(warp)).normalize_or(Vec3::X).extend(a.t.w),
        uv: a.uv * b.x + c.uv * b.y + d.uv * b.z,
        joints,
        weights,
    }
}

pub(super) fn sew(
    cut: usize,
    collar: f32,
    base: f32,
    points: &mut Vec<Vertex>,
    tints: &mut Vec<[f32; 4]>,
    faces: &mut Vec<u16>,
) {
    let last = faces.len();
    for &[u, v, x, y, width] in pattern(cut) {
        let start = vec2(u, collar * 1000. - v);
        let seam = vec2(x - u, v - y);
        let length = seam.length();
        let along = seam / length;
        let across = along.perp() * u.signum();
        let (count, cursor) = (points.len(), faces.len());
        let mut area = 0.;
        // Only the outward surface of the original panels. Never use
        // the lining or a previous strip as the base of another one.
        for t in (0..last).step_by(3) {
            let main = [0, 1, 2].map(|k| faces[t + k] as usize);
            let [a, b, c] = main.map(|i| points[i].p);
            if a.z.min(b.z).min(c.z) <= base || (b - a).cross(c - a).z <= 0. {
                continue;
            }
            let xy = [a, b, c].map(|p| p.truncate() * 1000. - start);
            let h = Vec3::from_array(xy.map(|p| p.dot(across)));
            if h.max_element() < -0.62 * width || h.min_element() > 0.59 * width {
                continue;
            }
            let d = Vec3::from_array(xy.map(|p| p.dot(along)));
            if d.max_element() < 0. || d.min_element() > length {
                continue;
            }
            let tri = main.map(|i| points[i]);
            let mut strip = [Vec3::ZERO; 8];
            strip[..3].copy_from_slice(&[Vec3::X, Vec3::Y, Vec3::Z]);
            let n = clip(&mut strip, 3, d);
            let n = clip(&mut strip, n, Vec3::splat(length) - d);
            if n < 3 {
                continue;
            }
            for section in PROFILE.windows(2) {
                let [low, z0, ink0] = section[0];
                let [high, z1, ink1] = section[1];
                let mut p = strip;
                let m = clip(&mut p, n, h - Vec3::splat(low * width));
                let m = clip(&mut p, m, Vec3::splat(high * width) - h);
                if m < 3 {
                    continue;
                }
                let mut ids = [0_u16; 8];
                let gradient = across * ((z1 - z0) / ((high - low) * width));
                for (i, &q) in p[..m].iter().enumerate() {
                    let s = ((h.dot(q) / width - low) / (high - low)).clamp(0., 1.);
                    let value = ink0 + (ink1 - ink0) * s;
                    ids[i] = points.len() as u16;
                    points.push(stitch(tri, q, gradient, z0 + (z1 - z0) * s));
                    tints.push([value, value, value, 1.]);
                }
                let origin = points[ids[0] as usize].p;
                for edge in ids[1..m].windows(2) {
                    let [a, b] = [edge[0], edge[1]].map(|i| points[i as usize].p - origin);
                    area += a.cross(b).z * 500_000.;
                }
                fan(faces, &ids[..m]);
            }
            if points.len() - count > 1024 {
                break;
            }
        }
        // A revised mesh can have a gap or overlapping layers. In that
        // case keep the original panel whole.
        if points.len() - count > 1024 || (area / (length * width * 1.21) - 1.).abs() > 0.001 {
            points.truncate(count);
            tints.truncate(count);
            faces.truncate(cursor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_welt_follows_the_underlying_deformation_and_stays_on_one_surface() {
        let mut v = [(0.035, 1.3), (0.15, 1.3), (0.15, 1.43), (0.035, 1.43)]
            .map(|(x, y)| Vertex {
                p: Vec3::new(x, y, 0.021),
                n: Vec3::Z,
                t: Vec4::X,
                uv: vec2(x, y),
                joints: [4, 6, 7, 0],
                weights: [x, y - 1.30, 2.30 - x - y, 0.],
            })
            .to_vec();
        let mut tint = vec![[1.; 4]; 4];
        let mut faces = vec![0, 1, 2, 0, 2, 3];
        sew(11791, 1.5032, -0.071, &mut v, &mut tint, &mut faces);
        assert!(v.len() > 40 && v.len() < 200 && tint.len() == v.len());
        for p in &v[4..] {
            assert!(p.p.truncate().distance(p.uv) < 1e-5 && (0.0216..0.0246).contains(&p.p.z));
            let influence = |j| {
                p.joints
                    .into_iter()
                    .zip(p.weights)
                    .filter(|(i, _)| *i == j)
                    .map(|(_, w)| w)
                    .sum::<f32>()
            };
            assert!(
                (influence(4) - p.p.x).abs() < 1e-5 && (influence(6) - (p.p.y - 1.30)).abs() < 1e-5
            );
            assert!(p.n.is_normalized() && p.n.dot(p.t.truncate()).abs() < 1e-5);
        }
        for mut faces in [
            vec![0, 1, 2],
            vec![0, 1, 2, 0, 2, 3, 0, 2, 3],
            vec![2, 1, 0, 3, 2, 0],
        ] {
            v.truncate(4);
            tint.truncate(4);
            let orig = faces.clone();
            sew(11791, 1.5032, -0.071, &mut v, &mut tint, &mut faces);
            assert_eq!((v.len(), tint.len(), faces), (4, 4, orig));
        }
    }
}
