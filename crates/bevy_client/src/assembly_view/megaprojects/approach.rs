//! A single owner per pair of surveyed ribs, even when the approach
//! changes heading or crosses a chunk boundary.

use super::{
    Batch, CableDeck, Point, Quat, Surface, SurfaceProjection, Tint, Vec3, color,
    projected_surface_oriented_box, span_beam_surface,
};
use worldgen::regional::{ApproachSection, ApproachStation};

struct Frame(Point);

impl Frame {
    fn project(&self, xz: [f64; 2], y: f32) -> Vec3 {
        Vec3::new(
            (xz[0] - f64::from(self.0.x)) as f32,
            y,
            (xz[1] - f64::from(self.0.y)) as f32,
        )
    }

    fn rib(&self, rib: ApproachStation, across: f64, rise: f32) -> Vec3 {
        self.project(rib.at(across), rib.y_at(across) + rise)
    }
}

fn plate(batch: &mut Batch, [a, b, c, d]: [Vec3; 4], tint: Tint, surface: Surface) {
    let u = (b - a).normalize_or_zero();
    let n = (d - a).cross(b - a).normalize_or_zero();
    batch.projected_surface_face(
        [a, d, c, b],
        tint,
        surface,
        SurfaceProjection {
            origin: a,
            u,
            v: u.cross(n).normalize_or_zero(),
        },
    );
}

pub(super) fn draw(batch: &mut Batch, origin: Point, section: &ApproachSection) {
    let frame = Frame(origin);
    let (a, b) = (section.a, section.b);
    let concrete = color([0.72, 0.73, 0.69], 1.);
    let steel = color([0.27, 0.30, 0.35], 1.);
    let walk = color([0.81, 0.80, 0.76], 1.);
    let asphalt = color([0.22, 0.23, 0.25], 1.);
    let yellow = color([0.92, 0.74, 0.28], 1.);
    let white = color([0.92, 0.93, 0.94], 1.);
    let line = |x0, x1, hw, h| {
        [
            frame.rib(a, x0 - hw, h),
            frame.rib(a, x0 + hw, h),
            frame.rib(b, x1 + hw, h),
            frame.rib(b, x1 - hw, h),
        ]
    };
    let at = |side| section.footway(side).map(|(p, y)| frame.project(p, y));
    for panel in section.road_panels() {
        plate(
            batch,
            panel.map(|(p, y)| frame.project(p, y)),
            asphalt,
            Surface::Asphalt,
        );
    }
    let dropped = |v: Vec3| v - Vec3::Y * 1.18;
    let underside = [
        frame.rib(a, -a.half_width(), -1.18),
        frame.rib(b, -b.half_width(), -1.18),
        frame.rib(b, b.half_width(), -1.18),
        frame.rib(a, a.half_width(), -1.18),
    ];
    plate(batch, underside, concrete, Surface::Concrete);
    if section.has_median() {
        let top = line(0., 0., CableDeck::MEDIAN_HALF_M, 0.81);
        let bottom = line(0., 0., CableDeck::MEDIAN_HALF_M, 0.);
        plate(batch, top, concrete, Surface::Concrete);
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            batch.surface_face(
                [bottom[i], top[i], top[j], bottom[j]],
                concrete,
                Surface::Concrete,
            );
        }
    }
    for side in [-1_i8, 1] {
        let sign = f64::from(side);
        let walkway = at(side);
        plate(batch, walkway, walk, Surface::Terrazzo);
        let (outer, inner) = if side == 1 { (1, 0) } else { (0, 1) };
        let ca = walkway[inner];
        let cb = walkway[3 - inner];
        let da = walkway[outer];
        let db = walkway[3 - outer];
        let wall = |batch: &mut Batch, mut q: [Vec3; 4]| {
            if side < 0 {
                q.reverse();
            }
            batch.surface_face(q, concrete, Surface::Concrete);
        };
        wall(
            batch,
            [
                ca,
                cb,
                cb - Vec3::Y * b.walk_rise,
                ca - Vec3::Y * a.walk_rise,
            ],
        );
        wall(
            batch,
            [
                da,
                dropped(da) - Vec3::Y * a.walk_rise,
                dropped(db) - Vec3::Y * b.walk_rise,
                db,
            ],
        );
        let stripe = |r: ApproachStation| (r.road_half_width - 0.27) * sign;
        plate(
            batch,
            line(stripe(a), stripe(b), 0.065, 0.008),
            white,
            Surface::UpperLimewash,
        );
        plate(
            batch,
            line(0.56 * sign, 0.56 * sign, 0.065, 0.008),
            yellow,
            Surface::UpperLimewash,
        );
        if section.index.is_multiple_of(2) {
            plate(
                batch,
                line(stripe(a) * 0.55, stripe(b) * 0.55, 0.058, 0.008),
                white,
                Surface::UpperLimewash,
            );
        }
        if b.remaining > 3.0 {
            let rail =
                |r: ApproachStation| frame.rib(r, sign * (r.half_width() - 0.08), r.walk_rise);
            let (ra, rb) = (rail(a), rail(b));
            for h in [0.54, 1.02] {
                span_beam_surface(
                    batch,
                    ra + Vec3::Y * h,
                    rb + Vec3::Y * h,
                    0.095,
                    0.095,
                    steel,
                    Surface::Sheet,
                );
            }
            span_beam_surface(
                batch,
                ra,
                ra + Vec3::Y * 1.04,
                0.12,
                0.12,
                steel,
                Surface::Sheet,
            );
        }
    }

    // T-piers at regular stations with a continuous soffit above. Embed the
    // shaft in the bank, omitting it where the slab already meets the fill.
    let rise = a.roadway_y - a.terrain_y;
    if a.distance > 0. && (a.distance / 18.).floor() < (b.distance / 18.).floor() && rise > 1.85 {
        let rot = Quat::from_rotation_y(a.tangent[0].atan2(a.tangent[1]) as f32);
        let shaft = rise - 0.9;
        projected_surface_oriented_box(
            batch,
            frame.rib(a, 0., -1.80 - shaft * 0.5),
            Vec3::new(3.1, shaft, 1.95),
            rot,
            concrete,
            Surface::TowerDressedStone,
        );
        projected_surface_oriented_box(
            batch,
            frame.rib(a, 0., -1.53),
            Vec3::new(a.half_width() as f32 * 1.66, 0.98, 2.5),
            rot,
            concrete,
            Surface::Concrete,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::ChunkGeometry;
    use sandbox_world::{Sandbox, WorldSource, site_cast_sim::CrowdGroundingScratch};
    use worldgen::{ChunkCoord, PCG_V3_REGION_GENERATOR_VERSION as V3, regional::WorldFeatures};

    // Read back the emitted mesh, including its diagonal and winding. A
    // duplicated height formula in a test would miss a rotated face or a
    // differently triangulated bank.
    fn check_faces(
        world: &Sandbox,
        stamp: &mut CrowdGroundingScratch,
        mesh: &Batch,
        origin: Point,
        walks: bool,
    ) -> usize {
        let mut n = 0;
        for &(index, material) in &mesh.surface_quads {
            if material != Surface::Asphalt && !(walks && material == Surface::Terrazzo) {
                continue;
            }
            for face in mesh.indices[index..index + 6].chunks_exact(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|i| Vec3::from_array(mesh.positions[face[i] as usize]));
                assert!(
                    (b - a).cross(c - a).y > 1e-5,
                    "upward, non-degenerate deck at {origin:?}"
                );
                let sample = (a + b + c) / 3.;
                let wx = f64::from(origin.x) + f64::from(sample.x);
                let wz = f64::from(origin.y) + f64::from(sample.z);
                let drawn = crate::rendered_walkable_surface_y(world, origin, sample.x, sample.z);
                let shifted = crate::rendered_walkable_surface_y(
                    world,
                    Point::new(origin.x + 48, origin.y - 24),
                    sample.x - 48.,
                    sample.z + 24.,
                );
                let (crowd, _) = stamp.resolve_world_surface_y(world, [wx as f32, wz as f32]);
                assert!(
                    (sample.y - drawn).abs() < 0.002,
                    "mesh {} drawn {drawn} at {wx} {wz}",
                    sample.y
                );
                assert!(
                    (drawn - shifted).abs() < 1e-4,
                    "rebase {drawn} to {shifted}"
                );
                assert!((drawn - crowd).abs() < 0.004, "crowd {crowd} drawn {drawn}");
                n += 1;
            }
        }
        n
    }

    #[test]
    fn actual_bevy_triangles_ground_wheels_and_the_crowd_across_rebases() {
        for seed in [42, 573114, 99173] {
            verify_deck(seed);
        }
    }

    fn verify_deck(seed: u64) {
        let mut features = WorldFeatures::for_version(V3);
        features.megaprojects = true;
        let world = Sandbox::new_region_with_features(seed, V3, features).unwrap();
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("region")
        };
        let mut stamp = CrowdGroundingScratch::new();
        let mut n = 0;
        for plan in region.megaprojects() {
            let Some(deck) = plan.cable_deck() else {
                continue;
            };
            let mut geom = ChunkGeometry::default();
            super::super::emit_cable_crossing_detail(&mut geom, plan, Vec3::ZERO);
            let main = check_faces(&world, &mut stamp, &geom.foundation, deck.anchor, false);
            assert_eq!(main, CableDeck::SEGMENTS * 2);
            n += main;
            let owner = plan.owner_chunk;
            let mut approaches = 0;
            for z in -20..=20 {
                for x in -20..=20 {
                    let cc = ChunkCoord::new(owner.x + x, owner.y + z);
                    for section in region.cable_approaches_in_chunk(cc) {
                        if section.crossing != deck.id || section.owner() != cc {
                            continue;
                        }
                        let mut mesh = Batch::default();
                        draw(&mut mesh, cc.origin(), section);
                        let count = check_faces(&world, &mut stamp, &mesh, cc.origin(), true);
                        assert_eq!(count, 2 * (section.road_panels().count() + 2));
                        approaches += 1;
                        n += count;
                    }
                }
            }
            assert!(approaches > 30);
        }
        assert!(n > 500);
        eprintln!(
            "{seed}, {n} native mesh triangle centroids checked against rebase, support and crowd heights"
        );
    }
}
