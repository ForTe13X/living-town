//! Clip high precision transport geometry after sampling its structural
//! profile and before packing small coordinates into a mesh.
use super::{Batch, Tint};
use bevy::math::DVec3;
use worldgen::CHUNK_SIZE;

impl Batch {
    pub(in crate::assembly_view) fn clipped_face<const N: usize>(
        &mut self,
        corners: [DVec3; N],
        tint: Tint,
    ) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero();
        if normal == DVec3::ZERO {
            return;
        }
        let lo = -0.5;
        let hi = lo + f64::from(CHUNK_SIZE);
        let scratch;
        let polygon: &[DVec3] = if corners
            .iter()
            .all(|p| p.x >= lo && p.z >= lo && p.x <= hi && p.z <= hi)
        {
            &corners
        } else {
            scratch = clip_to_chunk(corners);
            &scratch
        };
        if polygon.len() < 3 {
            return;
        }
        let start = self.positions.len() as u32;
        for point in polygon {
            self.positions.push(point.as_vec3().to_array());
            self.normals.push(normal.as_vec3().to_array());
            self.colors.push(tint);
        }
        for i in 1..polygon.len() as u32 - 1 {
            let [a, b, c] = [polygon[0], polygon[i as usize], polygon[i as usize + 1]];
            if (b - a).cross(c - a).length_squared() > 1.0e-16 {
                self.indices.extend([start, start + i, start + i + 1]);
            }
        }
    }
}

/// Clip only the original faces. A chunk boundary creates no artificial
/// end cap or railing post. Integer tile centers put each boundary at n-.5.
fn clip_to_chunk<const N: usize>(corners: [DVec3; N]) -> Vec<DVec3> {
    let lo = -0.5;
    let hi = f64::from(CHUNK_SIZE) + lo;
    let mut polygon = corners.to_vec();
    let mut buffer = Vec::with_capacity(8);
    for (axis, clip, keep_above) in [(0, lo, true), (0, hi, false), (2, lo, true), (2, hi, false)] {
        let Some(&last) = polygon.last() else {
            break;
        };
        let inside = |point: DVec3| {
            if keep_above {
                point[axis] >= clip
            } else {
                point[axis] <= clip
            }
        };
        let mut a = last;
        for &b in &polygon {
            if inside(a) != inside(b) {
                let mut edge = a.lerp(b, (clip - a[axis]) / (b[axis] - a[axis]));
                edge[axis] = clip;
                buffer.push(edge);
            }
            if inside(b) {
                buffer.push(b);
            }
            a = b;
        }
        std::mem::swap(&mut polygon, &mut buffer);
        buffer.clear();
    }
    polygon
}
