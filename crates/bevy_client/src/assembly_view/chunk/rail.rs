//! Mesh the same graded track bed, bridge seats, boarding edges, stairs
//! and footpaths that support travellers. Clip triangles in local f64.
use super::*;
use bevy::math::DVec3;
use worldgen::regional::rail_surface::{RailFinish, RailStation};

pub(super) fn draw(batch: &mut Batch, r: &RegionalWorld, c: ChunkCoord, lod: Lod) {
    let patch = r.rail_patch(c);
    if patch.plates().is_empty() {
        return;
    }
    let origin = c.origin();
    let shift = DVec3::new(f64::from(origin.x), 0., f64::from(origin.y));
    let safety = color([0.94, 0.72, 0.20], 1.);
    let joint = color([0.31, 0.30, 0.28], 1.);
    for plate in patch.plates() {
        use RailFinish::*;
        let [a, b, d, e] = plate.corners.map(|p| DVec3::from_array(p) - shift);
        let (top, side) = match plate.finish {
            Ballast => ([0.42, 0.405, 0.38], [0.30, 0.29, 0.28]),
            Sleeper => ([0.34, 0.26, 0.20], [0.27, 0.215, 0.17]),
            RunningRail => ([0.74, 0.75, 0.77], [0.38, 0.29, 0.23]),
            Crossing => ([0.26, 0.25, 0.24], [0.23, 0.22, 0.20]),
            Transition => ([0.32, 0.32, 0.32], [0.275, 0.27, 0.25]),
            Platform => ([0.65, 0.635, 0.575], [0.43, 0.40, 0.36]),
            Stair => ([0.69, 0.67, 0.59], [0.46, 0.43, 0.38]),
            Path => ([0.64, 0.61, 0.56], [0.50, 0.47, 0.42]),
        };
        let top = color(top, 1.);
        batch.clipped_face([a, b, d], top);
        batch.clipped_face([a, d, e], top);
        let depth = DVec3::Y * f64::from(plate.depth_m);
        let side = color(side, 1.);
        for (i, (p, q)) in [(a, b), (b, d), (d, e), (e, a)].into_iter().enumerate() {
            if i % 2 == 0 && matches!(plate.finish, Ballast | RunningRail | Transition) {
                continue;
            }
            batch.clipped_face([p - depth, q - depth, q, p], side);
        }
        let mut stripe = |u: f64, v: f64, tint| {
            let line = [a.lerp(b, u), a.lerp(b, v), e.lerp(d, v), e.lerp(d, u)]
                .map(|p| p + DVec3::Y * 0.005);
            batch.clipped_face(line, tint);
        };
        match plate.finish {
            Platform => {
                let pos = (a + d) * 0.5 + shift;
                if let Some(st) = r.rail_stations().iter().find(|st| {
                    st.contains(Point::new(pos.x.round() as i32, pos.z.round() as i32), 0)
                }) {
                    let dist = |p: DVec3| {
                        let q = p + shift;
                        let dx = q.x - f64::from(st.id.x);
                        let dz = q.z - f64::from(st.id.y);
                        dx * dx + dz * dz
                    };
                    let inner = dist(a) < dist(b);
                    let near = if inner { 0.035 } else { 0.89 };
                    stripe(near, near + 0.075, safety);
                    let band = if inner { 0.153 } else { 0.822 };
                    stripe(band, band + 0.025, joint);
                    if lod != Lod::Far {
                        let s = if inner { 0.012 } else { 0.98 };
                        stripe(s, s + 0.008, color([0.86, 0.85, 0.78], 1.));
                    }
                }
                let seam = [a, b, b.lerp(d, 0.014), a.lerp(e, 0.014)].map(|p| p + DVec3::Y * 0.002);
                batch.clipped_face(seam, joint);
            }
            Stair => {
                let s = if a.y > b.y { 0.84 } else { 0.0 };
                stripe(s, s + 0.16, safety);
            }
            Crossing => {
                stripe(0.12, 0.145, joint);
                stripe(0.855, 0.88, joint);
            }
            _ => {}
        }
    }
    if lod == Lod::Far {
        return;
    }
    for st in r.rail_stations().iter().filter(|s| s.id.chunk() == c) {
        shelter(batch, r, *st, origin);
    }
}

fn shelter(batch: &mut Batch, r: &RegionalWorld, st: RailStation, origin: Point) {
    let steel = color([0.21, 0.29, 0.29], 1.);
    let soffit = color([0.75, 0.70, 0.59], 1.);
    let roof = color([0.25, 0.39, 0.37], 1.);
    let brass = color([0.88, 0.66, 0.24], 1.);
    let at = |s: i32, u: i32| {
        let p = st.at(s, u);
        let x = f64::from(p.x);
        let z = f64::from(p.y);
        let y = r
            .rail_patch(p.chunk())
            .height(x, z)
            .expect("platform top under shelter");
        ground_rel(p, origin).with_y(y)
    };
    // Cantilevered canopies sit behind the boarding strip. Keep both
    // access flights and the warning edge free of supports.
    for side in [-1, 1] {
        let axis = (at(9, side * 3) - at(-9, side * 3)).normalize();
        let out = (at(0, side * 4) - at(0, side * 3)).normalize();
        let across = axis.cross(Vec3::Y).normalize();
        let up = across.cross(axis);
        let rot = Quat::from_mat3(&Mat3::from_cols(axis, up, across));
        for end in [-1, 1] {
            let center = at(6 * end, side * 3);
            let mut member = |s: f32, y: f32, u: f32, size: Vec3, tint: Tint| {
                batch.oriented_box(center + axis * s + Vec3::Y * y + out * u, size, rot, tint);
            };
            for s in [-2.2, 2.2] {
                member(s, 1.46, 1.35, Vec3::new(0.13, 3.03, 0.13), steel);
                member(s, 0.15, 1.35, Vec3::new(0.20, 0.35, 0.20), steel);
                member(s, 2.90, 0.20, Vec3::new(0.10, 0.18, 2.52), steel);
                member(s, 2.78, 0.88, Vec3::new(0.12, 0.13, 0.92), steel);
            }
            member(0., 3.02, 0.15, Vec3::new(6.49, 0.09, 2.62), soffit);
            member(0., 3.11, 0.15, Vec3::new(6.63, 0.105, 2.72), roof);
            member(0., 3.055, -1.20, Vec3::new(6.67, 0.16, 0.07), steel);
            member(0., 3.04, -1.24, Vec3::new(6.67, 0.034, 0.02), brass);
            for i in -5..=5 {
                member(
                    i as f32 * 0.59,
                    3.17,
                    0.15,
                    Vec3::new(0.038, 0.04, 2.72),
                    steel,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use worldgen::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::contact_chunk};

    // Sample rendered upward-facing triangles, including clipped edges. Ignore
    // the canopy. Its posts should be clear of every usable platform centre.
    fn top(mesh: &Batch, at: Vec2, limit: f32) -> Option<f32> {
        let mut y: Option<f32> = None;
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from(mesh.positions[i as usize]));
            let (b, c) = (b - a, c - a);
            let det = b.xz().perp_dot(c.xz());
            if det >= -1e-8 {
                continue;
            }
            let dx = at - a.xz();
            let u = dx.perp_dot(c.xz()) / det;
            let v = b.xz().perp_dot(dx) / det;
            if u.min(v).min(1. - u - v) < -0.0001 {
                continue;
            }
            let h = a.y + u * b.y + v * c.y;
            if h < limit {
                y = Some(y.map_or(h, |old| old.max(h)));
            }
        }
        y
    }

    #[test]
    fn clipped_rails_and_platforms_support_live_passengers_across_chunk_seams() {
        for seed in [42, 573114, 99173] {
            let r = RegionalWorld::load_or_build_cached(seed, V3).expect("regional world");
            let mut points = 0;
            let mut seams = 0;
            let mut stair_tests = 0;
            for st in r.rail_stations() {
                let mut batches = BTreeMap::new();
                let mut check = |x: f64, z: f64| {
                    let c = contact_chunk(x, z);
                    let support = r.rail_patch(c).height(x, z).expect("walking surface");
                    let batch = batches.entry(c).or_insert_with(|| {
                        let mut mesh = Batch::default();
                        draw(&mut mesh, &r, c, Lod::Near);
                        mesh
                    });
                    let origin = c.origin();
                    let local = Vec2::new(
                        (x - f64::from(origin.x)) as f32,
                        (z - f64::from(origin.y)) as f32,
                    );
                    let drawn = top(batch, local, support + 2.).expect("no hole under traveller");
                    assert!(
                        (drawn - support).abs() < 0.006,
                        "{seed} {x},{z} top={drawn} contact={support}"
                    );
                    points += 1;
                };
                for s in -22..=22 {
                    let p = st.at(s, 0);
                    let d = st.tangent();
                    for u in [-4., -3., -2., -0.7175, 0.7175, 2., 3., 4.] {
                        let (x, z) = (f64::from(p.x) - d[1] * u, f64::from(p.y) + d[0] * u);
                        check(x, z);
                        if s < 22 && p.chunk() != st.at(s + 1, 0).chunk() {
                            for ds in [0.49, 0.51] {
                                check(x + d[0] * ds, z + d[1] * ds);
                            }
                            seams += 1;
                        }
                    }
                }
                for side in [-1, 1] {
                    for i in 5..=6 {
                        let p = st.at(0, side * i);
                        check(f64::from(p.x), f64::from(p.y));
                        stair_tests += 1;
                    }
                }
            }
            eprintln!(
                "{seed}: {points} contacts with native triangles including {seams} seam pairs, {stair_tests} stair contacts"
            );
            assert!(points > 1800 && seams > 40 && stair_tests >= 32);
        }
    }
}
