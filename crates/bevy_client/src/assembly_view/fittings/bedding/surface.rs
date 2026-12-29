//! Cache contact heights once per authored mesh. A longitudinal
//! profile gives the support length and the heel target. For turning
//! feet, test the triangles crossing the query depth at the actual X.
use super::*;
use std::sync::LazyLock;

const BAND_MM: usize = 50;

pub(super) struct Surface {
    pub(super) rear: f32,
    pub(super) front: f32,
    pub(super) side: [f32; 2],
    pub(super) quilt: Box<[f32]>,
    bands: Box<[Vec<[u16; 3]>]>,
}

impl Surface {
    pub(super) fn get(piece: Model) -> &'static Self {
        static PROFILES: LazyLock<std::collections::BTreeMap<Model, Surface>> =
            LazyLock::new(|| {
                library()
                    .pieces
                    .iter()
                    .filter(|(_, model)| {
                        matches!(
                            model.contact,
                            Some(models::Contact(models::Purpose::Sleep, ..))
                        )
                    })
                    .map(|(&name, model)| (name, Surface::measure(model)))
                    .collect()
            });
        &PROFILES[&piece]
    }

    pub(super) fn height(&self, mesh: &Template, q: Vec3) -> Option<f32> {
        let [x, z] = mesh.footprint.map(|v| 0.5 * MM * f32::from(v));
        if q.x.abs() > x || q.z.abs() > z {
            return None;
        }
        let index = ((q.z - self.rear) / MM).round() as usize / BAND_MM;
        let mut top: Option<f32> = None;
        for tri in &self.bands[index.min(self.bands.len() - 1)] {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[usize::from(tri[i])].xyz);
            let det = |u: Vec3, v: Vec3| u.x * v.z - v.x * u.z;
            let area = det(b - a, c - a);
            if area.abs() < 1e-10 {
                continue;
            }
            let u = det(q - a, c - a) / area;
            let v = det(b - a, q - a) / area;
            if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
                let y = a.y + u * (b.y - a.y) + v * (c.y - a.y);
                top = Some(top.map_or(y, |old| old.max(y)));
            }
        }
        top
    }

    fn measure(cloth: &Template) -> Self {
        let models::Contact(_, x, y, z, _) = cloth.contact.expect("sleep surface");
        let lane = f32::from(x) * MM;
        let height = f32::from(y) * MM;
        // The occupied side of a double bed is offset from the origin.
        // Ignore buckles and lamps outside the lane occupied by the shoes.
        let depth = usize::from(cloth.footprint[1]);
        let rear = -0.5 * MM * depth as f32;
        let mut side = [lane; 2];
        let mut bands = vec![Vec::new(); 1 + depth / BAND_MM];
        let mut quilt = vec![0f32; depth + 1];
        let at = |z: f32| ((z - rear) / MM).round().clamp(0., depth as f32) as usize;
        for tri in cloth.indices.chunks_exact(3) {
            let corners = [0, 1, 2].map(|i| cloth.vertices[usize::from(tri[i])].xyz);
            let lo = corners.into_iter().reduce(Vec3::min).expect("triangle");
            let hi = corners.into_iter().reduce(Vec3::max).expect("triangle");
            // Include the neighbours at a band edge for the same
            // barycentric tolerance used by the exact height test.
            for band in &mut bands[at(lo.z - MM) / BAND_MM..=at(hi.z + MM) / BAND_MM] {
                band.push([tri[0], tri[1], tri[2]]);
            }
            if (hi.y - height).abs() < 0.045 && hi.z >= 0.25 && lo.z <= 0.45 {
                side[0] = side[0].min(lo.x);
                side[1] = side[1].max(hi.x);
            }
            if lo.x > lane + 0.25 || hi.x < lane - 0.25 {
                continue;
            }
            for y in &mut quilt[at(lo.z)..=at(hi.z)] {
                *y = y.max(hi.y);
            }
        }
        // Stop short of a footboard, a raised safety rail or a drop off
        // the mattress. Start over the actual support, away from pillows.
        let start = at(f32::from(z) * MM);
        let edge = quilt[start..]
            .iter()
            .position(|y| (*y - height).abs() > 0.05)
            .map_or(depth, |n| n + start);
        Self {
            rear,
            side,
            front: rear + edge as f32 * MM,
            quilt: quilt.into_boxed_slice(),
            bands: bands.into_boxed_slice(),
        }
    }
}
