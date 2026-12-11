//! Original metre-scale wildlife meshes. Local -Z is the direction of travel.
use super::{Batch, Tint, color};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};
use worldgen::ecology::Species;

type Swatch = [u8; 3];
type Coat = [Swatch; 3];
const DARK: Swatch = [38, 34, 31];
const IVORY: Swatch = [225, 215, 183];
const HARE: Coat = [[138, 105, 72], [167, 135, 94], [206, 186, 147]];
const GROUSE: Coat = [[113, 82, 61], [147, 108, 74], [189, 164, 124]];
const GREY: Coat = [[108, 108, 100], [165, 160, 143], [184, 177, 158]];
const GREEN: Coat = [[42, 90, 79], [36, 105, 86], [39, 67, 62]];

fn pigment(c: Swatch) -> Tint {
    color(c.map(|v| f32::from(v) / 255.0), 1.0)
}

// Each cross-section gives its center, half-width, and depth perpendicular
// to its spine. Narrow changing sections form the pointed ears, feather
// vanes and bill as well as the curved shoulder and breast profiles.
fn surface(mesh: &mut Batch, sections: &[[f32; 5]], coat: Coat) {
    const SIDES: usize = 10;
    let base = mesh.positions.len() as u32;
    let center = |i: usize| Vec3::from_array([sections[i][0], sections[i][1], sections[i][2]]);
    for (i, section) in sections.iter().enumerate() {
        let spine =
            (center((i + 1).min(sections.len() - 1)) - center(i.saturating_sub(1))).normalize();
        let right = (Vec3::X - spine * spine.x).normalize();
        let back = spine.cross(right);
        for a in 0..SIDES {
            let (sin, cos) = (TAU * a as f32 / SIDES as f32).sin_cos();
            let v = right * (section[3] * cos) + back * (section[4] * sin);
            mesh.positions.push((center(i) + v).to_array());
            mesh.normals.push([0.; 3]);
            let rgb = if sin > 0.42 {
                coat[0]
            } else if sin < -0.42 {
                coat[2]
            } else {
                coat[1]
            };
            mesh.colors.push(pigment(rgb));
        }
    }
    // Area-weighted normals keep the silhouette low-poly while lighting the
    // shoulders, cheeks and neck as continuous curved surfaces.
    let mut triangle = |a: usize, b: usize, c: usize| {
        let indices = [a, b, c].map(|i| base + i as u32);
        let [p, q, r] = indices.map(|i| Vec3::from_array(mesh.positions[i as usize]));
        let normal = (q - p).cross(r - p);
        for i in indices {
            let n = &mut mesh.normals[i as usize];
            *n = (Vec3::from_array(*n) + normal).to_array();
        }
        mesh.indices.extend(indices);
    };
    for row in 0..sections.len() - 1 {
        for j in 0..SIDES {
            let a = row * SIDES + j;
            let b = row * SIDES + (j + 1) % SIDES;
            triangle(a, b, b + SIDES);
            triangle(a, b + SIDES, a + SIDES);
        }
    }
    let end = (sections.len() - 1) * SIDES;
    for j in 1..SIDES - 1 {
        triangle(0, j + 1, j);
        triangle(end, end + j, end + j + 1);
    }
    for n in &mut mesh.normals[base as usize..] {
        *n = Vec3::from_array(*n).normalize_or_zero().to_array();
    }
}

fn oval(mesh: &mut Batch, at: [f32; 3], radii: [f32; 3], pitch: f32, coat: Coat) {
    let origin = Vec3::from_array(at);
    let rotate = Quat::from_rotation_x(pitch);
    let sections: [[f32; 5]; 7] = std::array::from_fn(|i| {
        let angle = PI * (i as f32 / 6.0 - 0.5);
        let scale = angle.cos().max(0.035);
        let p = origin + rotate * Vec3::new(0., 0., angle.sin() * radii[2]);
        [p.x, p.y, p.z, radii[0] * scale, radii[1] * scale]
    });
    surface(mesh, &sections, coat);
}

fn eyes(mesh: &mut Batch, x: f32, y: f32, z: f32, radius: f32, rim: Swatch) {
    for side in [-1., 1.] {
        let eye = [side * x, y, z];
        oval(
            mesh,
            eye,
            [radius * 0.50, radius, radius * 0.90],
            0.,
            [rim; 3],
        );
        oval(
            mesh,
            [side * (x + radius * 0.27), y, z],
            [radius * 0.43, radius * 0.80, radius * 0.69],
            0.,
            [DARK; 3],
        );
    }
}

fn hare(m: &mut Batch) {
    surface(
        m,
        &[
            [0., 0.27, -0.23, 0.035, 0.040],
            [0., 0.24, -0.18, 0.076, 0.115],
            [0., 0.225, -0.06, 0.105, 0.130],
            [0., 0.215, 0.10, 0.125, 0.145],
            [0., 0.195, 0.19, 0.093, 0.111],
            [0., 0.185, 0.235, 0.040, 0.060],
        ],
        HARE,
    );
    for s in [-1., 1.] {
        // Powerful folded haunch, long metatarsus and slender foreleg.
        oval(
            m,
            [s * 0.086, 0.158, 0.105],
            [0.055, 0.115, 0.102],
            -0.43,
            HARE,
        );
        oval(
            m,
            [s * 0.097, 0.036, 0.058],
            [0.035, 0.033, 0.112],
            0.02,
            HARE,
        );
        surface(
            m,
            &[
                [s * 0.061, 0.055, -0.13, 0.018, 0.017],
                [s * 0.065, 0.12, -0.13, 0.023, 0.025],
                [s * 0.068, 0.216, -0.094, 0.035, 0.040],
            ],
            HARE,
        );
        oval(
            m,
            [s * 0.061, 0.025, -0.153],
            [0.021, 0.025, 0.048],
            0.,
            HARE,
        );
    }
    oval(
        m,
        [0., 0.255, 0.217],
        [0.038, 0.046, 0.056],
        -0.7,
        [DARK, IVORY, IVORY],
    );
    surface(
        m,
        &[
            [0., 0.333, -0.346, 0.022, 0.020],
            [0., 0.339, -0.311, 0.049, 0.044],
            [0., 0.36, -0.273, 0.062, 0.068],
            [0., 0.356, -0.222, 0.056, 0.065],
            [0., 0.333, -0.189, 0.036, 0.044],
        ],
        HARE,
    );
    oval(m, [0., 0.34, -0.346], [0.019, 0.013, 0.010], 0., [DARK; 3]);
    eyes(m, 0.053, 0.375, -0.285, 0.015, [191, 166, 120]);
    for s in [-1., 1.] {
        let ear = |t: f32, y: f32, z: f32, w: f32, d: f32| [s * (0.027 + t * 0.044), y, z, w, d];
        let tip = if s < 0.0 { 0.037 } else { 0.0 };
        surface(
            m,
            &[
                ear(0., 0.393, -0.240, 0.022, 0.019),
                ear(0.3, 0.445, -0.227, 0.026, 0.018),
                ear(0.68, 0.522, -0.201 + tip, 0.023, 0.014),
                ear(0.90, 0.554, -0.191 + tip, 0.012, 0.009),
            ],
            [[177, 132, 117], HARE[0], HARE[0]],
        );
        surface(
            m,
            &[
                ear(0.90, 0.554, -0.191 + tip, 0.012, 0.009),
                ear(1., 0.574, -0.180 + tip, 0.003, 0.002),
            ],
            [DARK; 3],
        );
    }
}

fn grouse(m: &mut Batch) {
    // The fan has individual buff-tipped feathers and a broad subterminal
    // dark band, broadest at its outer edge.
    for f in -3..=3 {
        let spread = f as f32 / 3.;
        let tip = [
            spread * 0.113,
            0.205 + (1. - spread.abs()) * 0.027,
            0.267 - spread.abs() * 0.029,
        ];
        let feather = |t: f32, w, d| {
            [
                tip[0] * t,
                0.158 + (tip[1] - 0.158) * t,
                0.10 + (tip[2] - 0.10) * t,
                w,
                d,
            ]
        };
        surface(
            m,
            &[feather(0., 0.008, 0.005), feather(0.7, 0.024, 0.008)],
            GROUSE,
        );
        surface(
            m,
            &[feather(0.7, 0.024, 0.008), feather(0.91, 0.024, 0.006)],
            [DARK; 3],
        );
        surface(
            m,
            &[feather(0.91, 0.024, 0.006), feather(1., 0.018, 0.004)],
            [IVORY; 3],
        );
    }
    for s in [-1., 1.] {
        let leg = [128, 111, 81];
        surface(
            m,
            &[
                [s * 0.039, 0.018, -0.012, 0.008, 0.008],
                [s * 0.043, 0.075, 0.018, 0.010, 0.009],
                [s * 0.045, 0.13, 0.005, 0.021, 0.025],
            ],
            [leg; 3],
        );
        for i in [-1., 0., 1.] {
            surface(
                m,
                &[
                    [
                        s * 0.039 + i * 0.018,
                        0.004,
                        -0.061 + i.abs() * 0.007,
                        0.002,
                        0.002,
                    ],
                    [s * 0.039, 0.014, -0.012, 0.006, 0.004],
                ],
                [leg; 3],
            );
        }
    }
    surface(
        m,
        &[
            [0., 0.197, -0.168, 0.026, 0.034],
            [0., 0.178, -0.124, 0.068, 0.085],
            [0., 0.162, -0.04, 0.084, 0.089],
            [0., 0.159, 0.065, 0.080, 0.070],
            [0., 0.159, 0.156, 0.040, 0.038],
            [0., 0.162, 0.177, 0.015, 0.012],
        ],
        GROUSE,
    );
    for s in [-1., 1.] {
        oval(
            m,
            [s * 0.066, 0.183, 0.035],
            [0.027, 0.046, 0.122],
            0.14,
            GROUSE,
        );
        for i in 0..3 {
            oval(
                m,
                [
                    s * 0.088,
                    0.200 - i as f32 * 0.008,
                    -0.025 + i as f32 * 0.039,
                ],
                [0.006, 0.006, 0.021],
                0.40,
                [[196, 167, 124]; 3],
            );
        }
    }
    oval(m, [0., 0.239, -0.125], [0.045, 0.062, 0.055], 0.25, GROUSE);
    oval(m, [0., 0.290, -0.156], [0.041, 0.044, 0.050], 0.0, GROUSE);
    surface(
        m,
        &[
            [0., 0.287, -0.228, 0.002, 0.002],
            [0., 0.293, -0.193, 0.019, 0.011],
        ],
        [DARK; 3],
    );
    eyes(m, 0.036, 0.296, -0.169, 0.008, [184, 115, 71]);
    for s in [-1., 1.] {
        oval(
            m,
            [s * 0.034, 0.253, -0.13],
            [0.019, 0.027, 0.034],
            0.36,
            [DARK, [74, 56, 44], GROUSE[1]],
        );
    }
}

fn mallard(m: &mut Batch) {
    let breast = [[110, 68, 53], [137, 78, 56], [167, 137, 109]];
    surface(
        m,
        &[
            [0., 0.069, -0.191, 0.028, 0.032],
            [0., 0.076, -0.148, 0.074, 0.073],
            [0., 0.066, -0.065, 0.090, 0.084],
            [0., 0.060, 0.037, 0.098, 0.080],
            [0., 0.063, 0.146, 0.067, 0.056],
            [0., 0.094, 0.234, 0.024, 0.017],
        ],
        GREY,
    );
    oval(m, [0., 0.096, -0.125], [0.078, 0.075, 0.068], 0.12, breast);
    for s in [-1., 1.] {
        oval(
            m,
            [s * 0.073, 0.090, 0.058],
            [0.029, 0.042, 0.127],
            0.12,
            GREY,
        );
        // Violet-blue speculum and its white border stay visible from above.
        oval(
            m,
            [s * 0.089, 0.108, 0.088],
            [0.013, 0.018, 0.058],
            0.25,
            [IVORY; 3],
        );
        oval(
            m,
            [s * 0.092, 0.111, 0.091],
            [0.012, 0.016, 0.045],
            0.25,
            [[55, 68, 138], [63, 80, 151], [42, 51, 84]],
        );
    }
    surface(
        m,
        &[
            [0., 0.13, -0.144, 0.039, 0.034],
            [0., 0.162, -0.150, 0.034, 0.030],
        ],
        breast,
    );
    surface(
        m,
        &[
            [0., 0.161, -0.15, 0.035, 0.031],
            [0., 0.171, -0.153, 0.034, 0.031],
        ],
        [IVORY; 3],
    );
    surface(
        m,
        &[
            [0., 0.17, -0.153, 0.034, 0.031],
            [0., 0.202, -0.157, 0.036, 0.032],
        ],
        GREEN,
    );
    oval(m, [0., 0.224, -0.169], [0.046, 0.048, 0.059], -0.18, GREEN);
    let gold = [[203, 163, 58], [186, 134, 45], [132, 94, 41]];
    surface(
        m,
        &[
            [0., 0.211, -0.286, 0.007, 0.004],
            [0., 0.213, -0.273, 0.020, 0.006],
            [0., 0.215, -0.241, 0.023, 0.009],
            [0., 0.217, -0.213, 0.018, 0.011],
        ],
        gold,
    );
    eyes(m, 0.039, 0.232, -0.192, 0.008, [61, 75, 61]);
    oval(
        m,
        [0., 0.107, 0.197],
        [0.021, 0.018, 0.048],
        -0.42,
        [DARK; 3],
    );
}

pub(super) fn animal_mesh(species: Species) -> Mesh {
    let mut batch = Batch::default();
    match species {
        Species::Hare => hare(&mut batch),
        Species::Grouse => grouse(&mut batch),
        Species::Mallard => mallard(&mut batch),
    }
    batch.into_mesh()
}

pub(super) fn wake_mesh() -> Mesh {
    let mut mesh = Batch::default();
    // Two elliptical crests open behind the breast and widen into the wake.
    for (rx, rz, tail, weight) in [(0.22, 0.36, 0.08, 1.0), (0.31, 0.43, 0.15, 0.72)] {
        let samples = 36;
        let edge = |i: usize, outer: bool| {
            let t = i as f32 / samples as f32;
            let angle = -0.78 * PI + t * 1.56 * PI;
            let width = if outer {
                0.006 + 0.014 * (PI * t).sin()
            } else {
                0.0
            };
            Vec3::new(
                angle.sin() * (rx + width),
                0.005,
                tail + angle.cos() * (rz + width),
            )
        };
        for i in 0..samples {
            let crest = (PI * (i as f32 + 0.5) / samples as f32).sin();
            let mut tint = pigment([164, 202, 194]);
            tint[3] = (0.10 + 0.45 * crest) * weight;
            mesh.face(
                [
                    edge(i, false),
                    edge(i, true),
                    edge(i + 1, true),
                    edge(i + 1, false),
                ],
                tint,
            );
        }
    }
    mesh.into_mesh()
}
