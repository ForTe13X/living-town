//! A glazed admission entrance, poster cases and a shallow illuminated cinema marquee.
use super::{Batch, Lod, Quat, Tint, Vec2, Vec3, color};

// Depth beyond the outside wall. Preserve the normal camera's sight line to
// a standing patron on the sidewalk square immediately in front of the door.
const MARQUEE_DEPTH: f32 = 1.09;

struct Front<'a> {
    mesh: &'a mut Batch,
    sill: Vec3,
    turn: Quat,
}

impl Front<'_> {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.sill + self.turn * Vec3::new(x, y, z)
    }

    fn panel(&mut self, center: [f32; 3], size: [f32; 3], tint: Tint) {
        self.mesh.oriented_box(
            self.at(center[0], center[1], center[2]),
            Vec3::from_array(size),
            self.turn,
            tint,
        );
    }

    fn print(&mut self, xy: [[f32; 2]; 4], z: f32, tint: Tint) {
        self.mesh.face(xy.map(|[x, y]| self.at(x, y, z)), tint);
    }

    /// The front is narrower than the mounting rail, leaving two splayed cheeks.
    fn cornice(&mut self, bottom: f32, top: f32, width: f32, depth: f32, tint: Tint) {
        let outline = [
            (-width, 0.),
            (-width + 0.40, depth),
            (width - 0.40, depth),
            (width, 0.),
        ];
        self.mesh.prism(
            outline.map(|(x, z)| self.at(x, bottom, z)),
            outline.map(|(x, z)| self.at(x, top, z)),
            tint,
        );
    }

    fn stroke(&mut self, a: Vec2, b: Vec2, z: f32, width: f32, tint: Tint) {
        let side = (b - a).perp().normalize() * (width * 0.5);
        self.print(
            [
                (a + side).to_array(),
                (a - side).to_array(),
                (b - side).to_array(),
                (b + side).to_array(),
            ],
            z,
            tint,
        );
    }
}

pub(super) fn draw(mesh: &mut Batch, door: Vec3, inward: [i32; 2], open: bool, lod: Lod) {
    let outward = Vec3::new(-inward[0] as f32, 0., -inward[1] as f32);
    let mut front = Front {
        mesh,
        sill: door + outward * 0.54,
        turn: Quat::from_rotation_y(outward.x.atan2(outward.z)),
    };
    let bronze = color([0.34, 0.30, 0.25], 1.);
    let glass = color([0.57, 0.65, 0.66], 1.);
    let reflection = color([0.68, 0.74, 0.73], 1.);
    let chrome = color([0.67, 0.68, 0.64], 1.);
    let wine = color([0.41, 0.12, 0.12], 1.);
    let cream = color([0.94, 0.88, 0.70], 1.);
    let lamp = color([1., 0.88, 0.60], 1.34);

    // The center remains the simulation's operable door. The two fixed lights are
    // mounted on the neighboring wall squares; their rails continue the door header.
    for x in [-1.05, 1.05] {
        front.panel([x, 1.13, 0.055], [0.97, 2.16, 0.10], bronze);
        front.panel([x, 1.15, 0.115], [0.84, 1.99, 0.02], glass);
        if lod == Lod::Near {
            door_glint(&mut front, x, 0.405, 0.128, reflection);
        }
        front.panel([x, 0.81, 0.135], [0.94, 0.06, 0.035], bronze);
        front.panel([x, 1.86, 0.135], [0.94, 0.045, 0.035], bronze);
    }
    if !open {
        front.panel([0., 1.23, 0.08], [0.83, 1.95, 0.06], bronze);
        front.panel([0., 1.40, 0.122], [0.72, 1.47, 0.02], glass);
        if lod == Lod::Near {
            door_glint(&mut front, 0., 0.35, 0.138, reflection);
        }
        front.panel([0., 0.92, 0.155], [0.74, 0.065, 0.065], chrome);
    }
    front.panel([0., 2.30, 0.065], [3.10, 0.16, 0.12], bronze);
    front.cornice(2.51, 2.61, 3.12, MARQUEE_DEPTH, bronze);
    front.cornice(2.61, 2.66, 3.16, MARQUEE_DEPTH + 0.03, chrome);
    front.cornice(2.66, 3.24, 3.12, MARQUEE_DEPTH, cream);
    front.cornice(3.24, 3.33, 3.18, MARQUEE_DEPTH + 0.04, wine);
    front.cornice(3.33, 3.37, 3.12, MARQUEE_DEPTH + 0.01, chrome);

    if lod != Lod::Far {
        lettering(&mut front, wine, MARQUEE_DEPTH + 0.012);
        for j in -8..=8 {
            front.panel(
                [j as f32 * 0.30, 2.60, MARQUEE_DEPTH + 0.035],
                [0.071, 0.069, 0.046],
                lamp,
            );
        }
    }
    for (x, evening) in [(-3.65, false), (3.65, true)] {
        poster(&mut front, x, evening, lod, bronze);
    }
    if lod == Lod::Near {
        // Small glazed wall lamps light the show cards and mark the ticket entrance.
        for x in [-2.27, 2.27] {
            front.panel([x, 1.93, 0.14], [0.29, 0.50, 0.23], bronze);
            front.panel([x, 1.94, 0.26], [0.22, 0.35, 0.033], lamp);
            front.panel([x, 1.96, 0.29], [0.26, 0.034, 0.025], chrome);
        }
    }
}

/// A shallow reader board and tiled admission bay on the smaller loop site.
pub(super) fn draw_neighborhood(
    mesh: &mut Batch,
    door: Vec3,
    inward: [i32; 2],
    open: bool,
    lod: Lod,
) {
    const DEPTH: f32 = 0.36;
    let outward = Vec3::new(-inward[0] as f32, 0., -inward[1] as f32);
    let mut front = Front {
        mesh,
        sill: door + outward * 0.532,
        turn: Quat::from_rotation_y(outward.x.atan2(outward.z)),
    };
    let enamel = color([0.13, 0.27, 0.26], 1.);
    let tile = color([0.27, 0.46, 0.40], 1.);
    let glass = color([0.32, 0.47, 0.46], 1.);
    let brass = color([0.67, 0.49, 0.27], 1.);
    let cream = color([0.91, 0.84, 0.65], 1.);
    let lamp = color([1.0, 0.79, 0.49], 1.26);
    for x in [-1.03, 1.03] {
        front.panel([x, 0.47, 0.056], [0.99, 0.93, 0.10], enamel);
        front.panel([x, 1.58, 0.067], [0.95, 1.33, 0.105], brass);
        front.panel([x, 1.58, 0.130], [0.75, 1.10, 0.034], glass);
        for y in [0.27, 0.53, 0.79] {
            front.panel([x, y, 0.113], [0.88, 0.205, 0.026], tile);
        }
        front.panel([x, 1.70, 0.154], [0.78, 0.035, 0.028], brass);
    }
    if !open {
        front.panel([0., 1.13, 0.068], [0.837, 2.11, 0.055], enamel);
        front.panel([0., 1.45, 0.104], [0.673, 1.27, 0.026], glass);
        front.panel([0., 0.88, 0.135], [0.71, 0.067, 0.044], brass);
        front.panel([0., 0.23, 0.111], [0.72, 0.28, 0.034], brass);
    }
    front.panel([0., 2.29, 0.073], [3.06, 0.145, 0.15], enamel);
    front.cornice(2.46, 2.65, 2.13, DEPTH + 0.04, enamel);
    front.cornice(2.65, 3.22, 2.08, DEPTH, cream);
    front.cornice(3.22, 3.32, 2.12, DEPTH + 0.05, enamel);
    front.panel([0., 2.68, DEPTH + 0.018], [3.38, 0.045, 0.047], brass);
    if lod != Lod::Far {
        lettering(&mut front, enamel, DEPTH + 0.012);
        for n in -4..=4 {
            front.panel(
                [0.32 * n as f32, 2.53, DEPTH + 0.045],
                [0.082, 0.055, 0.031],
                lamp,
            );
        }
    }
    for x in [-2.76, 2.76] {
        front.panel([x, 0.51, 0.042], [0.97, 1.02, 0.078], enamel);
        front.panel([x, 1.06, 0.10], [1.05, 0.09, 0.135], brass);
        poster(&mut front, x, x > 0., lod, enamel);
    }
}

fn door_glint(front: &mut Front, x: f32, half: f32, z: f32, tint: Tint) {
    // A single broken reflection remains visible in the canopy's cast shadow.
    front.print(
        [
            [x - half, 0.98],
            [x + half, 1.44],
            [x + half, 1.52],
            [x - half, 1.06],
        ],
        z,
        tint,
    );
}

/// Bent-strip letters on the pale reader board. The slanted strokes retain
/// their thickness when the camera looks along the street.
fn lettering(front: &mut Front, ink: Tint, depth: f32) {
    type Segment = ([f32; 2], [f32; 2]);
    const C: &[Segment] = &[
        ([1., 1.], [0.12, 1.]),
        ([0.12, 1.], [0., 0.83]),
        ([0., 0.83], [0., 0.17]),
        ([0., 0.17], [0.12, 0.]),
        ([0.12, 0.], [1., 0.]),
    ];
    const I: &[Segment] = &[
        ([0.12, 1.], [0.88, 1.]),
        ([0.5, 1.], [0.5, 0.]),
        ([0.12, 0.], [0.88, 0.]),
    ];
    const N: &[Segment] = &[
        ([0., 0.], [0., 1.]),
        ([0., 1.], [1., 0.]),
        ([1., 0.], [1., 1.]),
    ];
    const E: &[Segment] = &[
        ([0., 0.], [0., 1.]),
        ([0., 1.], [1., 1.]),
        ([0., 0.51], [0.78, 0.51]),
        ([0., 0.], [1., 0.]),
    ];
    const M: &[Segment] = &[
        ([0., 0.], [0., 1.]),
        ([0., 1.], [0.5, 0.45]),
        ([0.5, 0.45], [1., 1.]),
        ([1., 1.], [1., 0.]),
    ];
    const A: &[Segment] = &[
        ([0., 0.], [0.5, 1.]),
        ([0.5, 1.], [1., 0.]),
        ([0.23, 0.43], [0.77, 0.43]),
    ];
    for (index, strokes) in [C, I, N, E, M, A].into_iter().enumerate() {
        let offset = Vec2::new((index as f32 - 2.5) * 0.57 - 0.19, 2.735);
        for &(a, b) in strokes {
            let xy = |v| offset + Vec2::from_array(v) * Vec2::new(0.38, 0.40);
            front.stroke(xy(a), xy(b), depth, 0.062, ink);
        }
    }
}

fn poster(f: &mut Front, x: f32, evening: bool, lod: Lod, metal: Tint) {
    let paper = color([0.90, 0.80, 0.60], 1.);
    let sky = if evening {
        color([0.31, 0.18, 0.31], 1.)
    } else {
        color([0.11, 0.35, 0.38], 1.)
    };
    let gold = color([0.97, 0.65, 0.24], 1.);
    f.panel([x, 1.43, 0.12], [1.13, 1.67, 0.21], metal);
    f.panel([x, 1.45, 0.235], [0.98, 1.49, 0.022], paper);
    f.panel([x, 1.50, 0.256], [0.85, 1.25, 0.016], sky);
    f.panel([x, 2.28, 0.17], [1.23, 0.095, 0.32], metal);
    if lod == Lod::Far {
        return;
    }
    let dir = if evening { -1. } else { 1. };
    let star = x + dir * 0.18;
    f.print(
        [
            [star - 0.11, 1.76],
            [star, 1.63],
            [star + 0.11, 1.76],
            [star, 1.89],
        ],
        0.273,
        gold,
    );
    // Original cut-paper artwork goes on the planar inset, behind the projecting lid.
    if evening {
        f.print(
            [
                [x - 0.33, 1.08],
                [x + 0.34, 1.08],
                [x + 0.14, 1.37],
                [x - 0.11, 1.69],
            ],
            0.274,
            paper,
        );
        f.print(
            [
                [x - 0.32, 1.08],
                [x - 0.04, 1.08],
                [x + 0.14, 1.37],
                [x - 0.11, 1.69],
            ],
            0.275,
            gold,
        );
    } else {
        f.print(
            [
                [x - 0.40, 1.11],
                [x + 0.40, 1.11],
                [x + 0.40, 1.24],
                [x - 0.40, 1.56],
            ],
            0.274,
            gold,
        );
        f.print(
            [
                [x - 0.40, 1.11],
                [x + 0.40, 1.11],
                [x + 0.40, 1.38],
                [x - 0.40, 1.18],
            ],
            0.275,
            paper,
        );
    }
    f.panel([x, 0.83, 0.272], [0.65, 0.04, 0.01], metal);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn street_facing_marquee_leaves_the_nearest_walker_visible() {
        use bevy::{
            math::Affine3A,
            prelude::{Ray3d, Transform},
        };
        let camera =
            Transform::from_translation(crate::CAMERA_OFFSET).looking_at(Vec3::ZERO, Vec3::Y);
        for inward in [[-1, 0], [0, -1]] {
            let mut batch = Batch::default();
            draw(
                &mut batch,
                Vec3::Y * super::super::FLOOR,
                inward,
                false,
                Lod::Near,
            );
            let mesh = batch.into_mesh();
            let feet = Vec3::new(-inward[0] as f32, 0., -inward[1] as f32);
            let right = camera.right().as_vec3() * 0.21;
            for subject in [
                feet + Vec3::Y * 0.19,
                feet + Vec3::Y * 1.48,
                feet + Vec3::Y * 0.88 - right,
                feet + Vec3::Y * 0.88 + right,
            ] {
                let ray = Ray3d::new(subject + camera.back().as_vec3() * 25., -camera.back());
                assert!(!super::super::exterior_blocks_actor(
                    &mesh,
                    &Affine3A::IDENTITY,
                    ray,
                    25.
                ));
            }
        }
    }

    #[test]
    fn opening_the_door_clears_the_admission_leaf_in_every_orientation_and_lod() {
        for inward in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            let right = Vec3::new(inward[1] as f32, 0., -inward[0] as f32);
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for open in [false, true] {
                    let mut mesh = Batch::default();
                    draw(&mut mesh, Vec3::ZERO, inward, open, lod);
                    let below_header = mesh
                        .positions
                        .iter()
                        .map(|p| Vec3::from_array(*p))
                        .filter(|p| p.y < 2.2);
                    assert!(below_header.clone().any(|p| p.dot(right).abs() > 0.5));
                    assert_eq!(
                        below_header.clone().any(|p| p.dot(right).abs() < 0.5),
                        !open
                    );
                }
            }
        }
    }
}
