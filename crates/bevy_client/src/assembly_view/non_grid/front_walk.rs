//! Exterior walking surfaces are projections of the fitted ground plan.
//! Divide the finish in its own plane so joints and nosings never raise
//! a second, invisible support height above the walking surface.
use super::*;
use worldgen::regional::{FrontWalk, WalkCourse, WalkFinish};

pub(super) fn draw(
    batch: &mut Batch,
    origin: Point,
    walk: &FrontWalk,
    accent: Tint,
    snow: worldgen::WinterSnowDriftProfile,
) {
    let stone = color([0.70, 0.685, 0.645], 1.);
    let trim = color([0.47, 0.455, 0.42], 1.);
    let joint = color([0.245, 0.24, 0.23], 1.);
    for course in walk.courses() {
        let frame = CourseFrame { origin, course };
        let w = course.width_m * 0.5;
        let d = course.run_m;
        let face = |x, z| frame.vertex(x, z);
        let upper = [face(-w, d), face(w, d), face(w, 0.), face(-w, 0.)];
        let lower = upper.map(|v| Vec3::new(v.x, course.underside_y, v.z));
        for i in 0..4 {
            let j = (i + 1) % 4;
            let a = lower[i];
            let b = lower[j];
            let c = upper[j];
            let e = upper[i];
            batch.projected_surface_face_colors(
                [a, b, c, e],
                [mul_tint(trim, 0.56), mul_tint(trim, 0.56), trim, trim],
                Surface::TowerDressedStone,
                SurfaceProjection {
                    origin: a,
                    u: (b - a).normalize(),
                    v: Vec3::NEG_Y,
                },
            );
        }
        let front = matches!(course.finish, WalkFinish::Tread | WalkFinish::Landing);
        let edge: f64 = if front { 0.074 } else { 0.012 };
        let nose = d - edge.min(d * 0.34);
        let border = if front { 0.096 } else { 0.124 };
        let inner = (w - border).max(w * 0.52);
        let concrete = Surface::FrontageBroomConcrete;
        let (surface, tint) = if course.finish == WalkFinish::Path {
            (Surface::CornerClaySetts, color([0.64, 0.455, 0.35], 1.))
        } else {
            (concrete, stone)
        };
        let stripe = |batch: &mut Batch, lo, hi, a, b, tint, surface| {
            let quad = [face(lo, b), face(hi, b), face(hi, a), face(lo, a)];
            projected_quad(
                batch,
                quad,
                (quad[1] - quad[0]).normalize(),
                (quad[0] - quad[3]).normalize(),
                tint,
                surface,
            );
        };
        stripe(batch, -inner, inner, 0., nose, tint, surface);
        let lip = if front { mul_tint(stone, 1.10) } else { joint };
        stripe(batch, -w, w, nose, d, lip, Surface::TowerDressedStone);
        for sign in [-1., 1.] {
            let (lo, hi) = if sign < 0. { (-w, -inner) } else { (inner, w) };
            if course.finish == WalkFinish::Landing && nose > 0.28 {
                // Threshold inlay. This narrow face is cut from the flush
                // border by material, with no raised kerb to trip over.
                stripe(batch, lo, hi, 0., nose - 0.16, trim, concrete);
                stripe(
                    batch,
                    lo,
                    hi,
                    nose - 0.16,
                    nose - 0.065,
                    accent,
                    Surface::CornerClaySetts,
                );
                stripe(batch, lo, hi, nose - 0.065, nose, trim, concrete);
            } else {
                stripe(batch, lo, hi, 0., nose, trim, concrete);
            }
            if snow.active && course.finish == WalkFinish::Path {
                let clear = (snow.footpath_trench_cleared_width_m * 0.5).clamp(0.55, 0.75);
                if w as f32 - clear < 0.08 {
                    continue;
                }
                let width = (w as f32 - clear).min(0.16);
                let h = snow.footpath_trench_berm_height_m.clamp(0.12, 0.28);
                let mid = face(sign * (w - f64::from(width) * 0.5), d * 0.5);
                let up = face(0., d) - face(0., 0.);
                let rot = Quat::from_rotation_y(
                    (course.direction[0] as f32).atan2(course.direction[1] as f32),
                ) * Quat::from_rotation_x(-up.y.atan2(d as f32));
                draw_box_projected(
                    batch,
                    mid + Vec3::Y * (h * 0.34),
                    rot,
                    Vec3::new(width, h, d as f32),
                    color([0.94, 0.96, 0.99], 1.),
                    Surface::UpperLimewash,
                );
            }
        }
    }
}

struct CourseFrame<'a> {
    origin: Point,
    course: &'a WalkCourse,
}

impl CourseFrame<'_> {
    fn vertex(&self, across: f64, along: f64) -> Vec3 {
        let c = self.course;
        let [x, z] = c.point(across, along);
        let [a, b] = c.top_y;
        Vec3::new(
            (x - f64::from(self.origin.x)) as f32,
            a + (b - a) * (along / c.run_m) as f32,
            (z - f64::from(self.origin.y)) as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{PCG_V3_REGION_GENERATOR_VERSION, RegionalWorld, contact_chunk};

    #[test]
    fn finished_faces_match_physical_contacts_under_origin_shifts() {
        let mut totals = [0_usize; 3];
        let mut seams = 0;
        for seed in [42, 573114, 99173] {
            let region = RegionalWorld::load_or_build_cached(seed, PCG_V3_REGION_GENERATOR_VERSION)
                .expect("town");
            let spawn = region.non_grid_start_point();
            let mut lots: Vec<_> = region
                .non_grid_towns()
                .iter()
                .flat_map(|t| &t.buildings)
                .filter(|b| b.storeys > 0)
                .collect();
            lots.sort_unstable_by_key(|b| {
                (
                    spawn.x.abs_diff(b.door_world.x) + spawn.y.abs_diff(b.door_world.y),
                    b.id,
                )
            });
            for b in lots.into_iter().take(128) {
                let at = b.approach_world;
                let walk = region.front_walk(b, None);
                let plan_area: f64 = walk.courses().iter().map(|c| c.width_m * c.run_m).sum();
                assert!(plan_area > 0.);
                for origin in [at, Point::new(at.x - 48, at.y + 72)] {
                    let mut batch = Batch::default();
                    draw(
                        &mut batch,
                        origin,
                        &walk,
                        color([0.4, 0.35, 0.3], 1.),
                        Default::default(),
                    );
                    let mut area = 0.;
                    for tri in batch.indices.chunks_exact(3) {
                        let [u, v, w] = [tri[0], tri[1], tri[2]]
                            .map(|i| Vec3::from_array(batch.positions[i as usize]));
                        let cross = (v - u).cross(w - u);
                        assert!(cross.is_finite() && cross.length_squared() > 0.);
                        if cross.y.abs() < cross.length() * 0.05 {
                            continue;
                        }
                        assert!(cross.y > 0.);
                        area += f64::from(cross.y) * 0.5;
                        let mid = (u + v + w) / 3.;
                        let [x, z] = [
                            f64::from(mid.x) + f64::from(origin.x),
                            f64::from(mid.z) + f64::from(origin.y),
                        ];
                        let course = walk
                            .courses()
                            .iter()
                            .find(|c| c.height(x, z).is_some())
                            .expect("face lies on fitted course");
                        let coord = contact_chunk(x, z);
                        seams += usize::from(coord != at.chunk());
                        let support = region.ground_patch(coord, None).surface_y(x, z, 0.);
                        assert!(
                            (support - mid.y).abs() < 0.0005,
                            "{seed} {at:?} {course:?} {mid:?} {support}"
                        );
                        totals[match course.finish {
                            WalkFinish::Landing => 0,
                            WalkFinish::Tread => 1,
                            WalkFinish::Path => 2,
                        }] += 1;
                    }
                    assert!((area - plan_area).abs() < 0.0001, "{area} vs {plan_area}");
                }
            }
        }
        eprintln!("Landing, tread and path triangles {totals:?}, {seams} across chunk edges");
        assert!(totals.into_iter().all(|n| n > 200) && seams >= 40);
    }
}
