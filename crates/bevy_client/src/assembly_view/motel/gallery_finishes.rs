//! Grain runs down a gallery, with staggered joints across the individual floorboards.
use super::*;
use worldgen::motel::{GalleryBoardSpecies, GalleryDeckFinish};

fn grain(seed: u32) -> f32 {
    let h = seed
        .wrapping_mul(0x9e3779b9)
        .rotate_right(10)
        .wrapping_mul(0x85ebca6b);
    (h >> 16) as f32 / 65535.
}

pub(super) fn surface(
    mesh: &mut Batch,
    p: Point,
    base: Vec3,
    site: &MotelSite,
    g: &MotelGallery,
    f: Finish,
) {
    let (_, depth) = coordinates(site, p);
    let inward = ground(site.inward);
    let run = if depth < 0 {
        Vec3::new(inward.z.abs(), 0., inward.x.abs())
    } else {
        inward
    };
    let side = Vec3::new(-run.z, 0., run.x);
    let turn = Quat::from_rotation_y(run.x.atan2(run.z));
    let tile = (ground(p).dot(run)) as i32;
    let cross = (ground(p).dot(side)) as i32;
    let at = |a: f32, b: f32, h: f32| base + side * a + run * b + Vec3::Y * h;
    let mut rect = |a, b, h, w, l, height, tint| {
        mesh.oriented_box(at(a, b, h), Vec3::new(w, height, l), turn, tint)
    };
    match g.finish {
        GalleryDeckFinish::Boards => {
            let pine = g.board_species == Some(GalleryBoardSpecies::Pine);
            // Exterior stain weathers to brown even on the wider, knotty pine strips.
            let wood = color(
                match (g.district_fit.is_some(), pine) {
                    (true, true) => [0.355, 0.260, 0.188],
                    (true, false) => [0.421, 0.319, 0.247],
                    (false, true) => [0.652, 0.496, 0.334],
                    (false, false) => [0.540, 0.384, 0.260],
                },
                1.,
            );
            let count = if pine { 5 } else { 6 };
            let plank = 1. / count as f32;
            // Each board runs continuously through adjoining squares until a true butt joint.
            for lane in 0..count {
                let row = cross * count + lane;
                let stagger = (row.wrapping_mul(11)).rem_euclid(3);
                let end = (tile + stagger).rem_euclid(3) == 0;
                let board = (tile + stagger).div_euclid(3);
                let seed = (row as u32)
                    .wrapping_mul(7)
                    .wrapping_add((board as u32).wrapping_mul(31));
                let x = -0.5 + plank * (lane as f32 + 0.5);
                let color = shade(wood, 0.89 + grain(seed) * 0.19);
                rect(
                    x,
                    if end { 0.004 } else { 0. },
                    0.010,
                    plank - 0.007,
                    if end { 0.992 } else { 1. },
                    0.019,
                    color,
                );
                for i in 0..if pine { 2 } else { 3 } {
                    let q = seed
                        .wrapping_add(i * 13)
                        .wrapping_add((tile as u32).wrapping_mul(191));
                    let a = x + (grain(q.wrapping_add(1)) - 0.5) * (plank - 0.036);
                    rect(
                        a,
                        (grain(q.wrapping_add(2)) - 0.5) * 0.4,
                        0.020,
                        0.005 + grain(q.wrapping_add(3)) * 0.006,
                        0.28 + grain(q.wrapping_add(4)) * 0.22,
                        0.0015,
                        shade(color, 0.91),
                    );
                }
                if end {
                    for sign in [-1., 1.] {
                        rect(
                            x + sign * plank * 0.27,
                            -0.461,
                            0.020,
                            0.012,
                            0.012,
                            0.002,
                            shade(color, 0.55),
                        );
                    }
                }
                if pine && seed.wrapping_add(tile as u32).is_multiple_of(11) {
                    rect(
                        x + 0.034,
                        0.114,
                        0.020,
                        0.032,
                        0.065,
                        0.002,
                        shade(color, 0.72),
                    );
                }
            }
        }
        GalleryDeckFinish::Tile => {
            for (i, x) in [-0.250, 0.250].into_iter().enumerate() {
                for (j, z) in [-0.250, 0.250].into_iter().enumerate() {
                    let n = (p.x as u32)
                        .wrapping_mul(7)
                        .wrapping_add(p.y as u32)
                        .wrapping_add((i * 5 + j) as u32);
                    rect(
                        x,
                        z,
                        0.009,
                        0.487,
                        0.487,
                        0.018,
                        shade(color([0.646, 0.569, 0.462], 1.), 0.92 + grain(n) * 0.11),
                    );
                }
            }
        }
        GalleryDeckFinish::Concrete => {
            rect(
                0.,
                0.,
                0.004,
                if cross.rem_euclid(2) == 0 { 0.988 } else { 1. },
                if tile.rem_euclid(3) == 0 { 0.988 } else { 1. },
                0.009,
                shade(f.slab, 1.04),
            );
        }
    }
}

/// A weatherproof prismatic shade in a cast housing, mounted on an opaque wall socket.
pub(super) fn sconce(mesh: &mut Batch, at: Vec3, turn: Quat, f: Finish) {
    let mut block = |x, y, z, w, h, d, t| {
        mesh.oriented_box(at + turn * Vec3::new(x, y, z), Vec3::new(w, h, d), turn, t)
    };
    block(0., 1.845, -0.081, 0.189, 0.339, 0.087, f.steel);
    block(
        0.,
        1.855,
        -0.136,
        0.157,
        0.255,
        0.079,
        color([0.993, 0.896, 0.684], 1.),
    );
    for y in [1.695, 2.000] {
        block(0., y, -0.138, 0.220, 0.055, 0.129, f.paint);
    }
    for x in [-0.066, 0.066] {
        block(x, 1.851, -0.182, 0.014, 0.278, 0.017, f.steel);
    }
    for y in [1.785, 1.913] {
        block(0., y, -0.181, 0.164, 0.013, 0.017, f.trim);
    }
}

pub(super) fn chair(m: &mut Batch, base: Vec3, face: u8, f: Finish) {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(face));
    let at = |x, y, z| base + turn * Vec3::new(x, y, z);
    for side in [-1., 1.] {
        let x = side * 0.259;
        beam(
            m,
            at(x, 0.028, -0.254),
            at(x, 0.435, -0.215),
            0.033,
            0.036,
            f.trim,
        );
        beam(
            m,
            at(x, 0.028, 0.261),
            at(x, 0.891, 0.223),
            0.033,
            0.039,
            f.trim,
        );
        beam(
            m,
            at(x, 0.438, -0.250),
            at(x, 0.438, 0.255),
            0.037,
            0.037,
            f.trim,
        );
        beam(
            m,
            at(x, 0.604, -0.165),
            at(x, 0.604, 0.230),
            0.053,
            0.033,
            f.paint,
        );
        beam(
            m,
            at(x, 0.438, -0.134),
            at(x, 0.604, -0.165),
            0.021,
            0.021,
            f.trim,
        );
    }
    for (y, z) in [(0.440, -0.218), (0.445, 0.218), (0.891, 0.223)] {
        beam(m, at(-0.271, y, z), at(0.271, y, z), 0.035, 0.034, f.trim);
    }
    for (i, x) in [-0.190, -0.095, 0., 0.095, 0.190].into_iter().enumerate() {
        let t = if i % 2 == 0 {
            f.paint
        } else {
            shade(f.trim, 0.82)
        };
        m.oriented_box(at(x, 0.439, 0.), Vec3::new(0.076, 0.019, 0.435), turn, t);
        m.oriented_box(at(x, 0.663, 0.223), Vec3::new(0.076, 0.440, 0.024), turn, t);
    }
    for (y, z) in [(0.509, 0.206), (0.647, 0.206), (0.783, 0.206)] {
        m.oriented_box(at(0., y, z), Vec3::new(0.487, 0.039, 0.015), turn, f.paint);
    }
}
