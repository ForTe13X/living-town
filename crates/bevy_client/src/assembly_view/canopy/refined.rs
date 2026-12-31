//! Layered branch fans built around a shared, metre-scale tree skeleton.
use super::{Lod, Sprays, color, direction};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use worldgen::ecology::CanopyKind;

const BARK_REPEAT: f32 = 1.8;
pub(super) const ORCHARD_FRUIT_SOCKETS: usize = 7;

#[derive(Clone, Copy)]
struct Limits {
    radius: f32,
    height: f32,
}

impl Limits {
    fn keep(self, p: Vec3) -> Vec3 {
        let width = p.xz().length();
        let horizontal = p.xz() * (self.radius / width.max(self.radius));
        Vec3::new(horizontal.x, p.y.clamp(0., self.height), horizontal.y)
    }
}

#[derive(Default)]
struct Bark {
    surface: Sprays,
    tangents: Vec<[f32; 4]>,
}

impl Bark {
    fn tube(
        &mut self,
        rings: &[(Vec3, f32)],
        sides: usize,
        phase: f32,
        shade: f32,
        limits: Limits,
    ) {
        let first = self.surface.positions.len() as u32;
        let stride = sides as u32 + 1;
        let mut length = 0.;
        let axis = (rings[rings.len() - 1].0 - rings[0].0).normalize();
        let reference = if axis.z.abs() < 0.83 {
            Vec3::Z
        } else {
            Vec3::X
        };
        let grain_offset = phase.rem_euclid(TAU) * 0.13;
        for (i, &(center, radius)) in rings.iter().enumerate() {
            let prev = rings[i.saturating_sub(1)].0;
            let next = rings[(i + 1).min(rings.len() - 1)].0;
            let axis = (next - prev).normalize();
            let u = axis.cross(reference).normalize();
            let v = axis.cross(u);
            length += prev.distance(center);
            for side in 0..=sides {
                let angle = (side % sides) as f32 * TAU / sides as f32;
                let (sin, cos) = angle.sin_cos();
                let normal = u * cos + v * sin;
                let tangent = v * cos - u * sin;
                let rib = 1. + (angle * 3. + phase).cos() * if i == 0 { 0.13 } else { 0.06 };
                let position = limits.keep(center + normal * (radius * rib));
                // Base darkening near ground contact (0.62 at y = 0 -> 1.0 above 0.60 m).
                let base_ao = 0.62 + 0.38 * (position.y / 0.60).clamp(0.0, 1.0);
                self.surface.positions.push(position.to_array());
                self.surface.normals.push(normal.to_array());
                self.surface.uv.push([
                    side as f32 / sides as f32,
                    length / BARK_REPEAT + grain_offset,
                ]);
                self.surface.tints.push(color(
                    [1., 0.98, 0.94],
                    base_ao * shade * (0.94 + 0.06 * (angle + phase).cos()),
                ));
                self.tangents.push(tangent.extend(-1.).to_array());
            }
        }
        for i in 0..rings.len() as u32 - 1 {
            for j in 0..sides as u32 {
                let a = first + i * stride + j;
                self.surface.indices.extend([
                    a,
                    a + 1,
                    a + stride + 1,
                    a,
                    a + stride + 1,
                    a + stride,
                ]);
            }
        }
    }

    fn mesh(self) -> Mesh {
        self.surface
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tangents)
    }
}

struct Spray {
    root: Vec3,
    yaw: f32,
    width: f32,
    reach: f32,
    rise: f32,
    shade: f32,
}

impl Spray {
    fn draw(&self, mesh: &mut Sprays, limits: Limits) {
        let (arch, roll) = (0.12, 0.18);
        let out = direction(self.yaw);
        let across = direction(self.yaw + FRAC_PI_2);
        let bend = 0.09 * self.yaw.sin();
        let twist = roll * (3.0 * self.yaw).cos();
        let first = mesh.positions.len() as u32;
        for t in [0., 0.52, 1.] {
            let arc = 4. * t * (1. - t);
            let center = self.root
                + out * (self.reach * t)
                + across * (bend * t * t)
                + Vec3::Y * (self.rise * t + arch * self.width * arc);
            for side in [-1., 1.] {
                let edge = Vec3::Y * (twist * (0.25 + t));
                let point = limits.keep(center + (across * 0.5 + edge) * (side * self.width));
                // Bias the outer leaves away from the branch axis to give
                // the clump a lit shoulder without a discontinuous normal.
                let normal = (Vec3::Y
                    + out * (arch * (2. * t - 0.6) - 0.38 * self.rise)
                    + across * (side * 0.29 - twist * 0.55))
                    .normalize();
                mesh.positions.push(point.to_array());
                mesh.uv.push([(side + 1.) * 0.5, 1. - t]);
                mesh.normals.push(normal.to_array());
                mesh.tints.push(color(
                    [0.89 + 0.09 * t, 0.97 + 0.03 * t, 0.94 - 0.04 * t],
                    self.shade * (0.71 + 0.29 * t),
                ));
            }
        }
        mesh.indices
            .extend([0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4].map(|i| i + first));
    }

    // Larger sprays arch up from the twig then sag under the terminal leaves.
    // The ridge fits inside the same plan as the lower-detail leaf fan.
    fn leafy(&self, mesh: &mut Sprays, limits: Limits, leaf: &LeafProfile) {
        let out = direction(self.yaw);
        let across = direction(self.yaw + FRAC_PI_2);
        let phase = (self.root.y * 2.9 + self.yaw * 2.34).sin();
        let twist = (3.0 * self.yaw - self.root.y).cos();
        let peak = leaf.peak + 0.069 * phase;
        let lean = (self.root.y * 3.7 + self.yaw).cos();
        // A bough rolls around its own direction of growth. Derive the roll
        // from its attachment so shared sprays keep their pose across LODs.
        let (roll, flat) =
            (0.61 * (1.9 * self.yaw - 1.05 * self.root.y + phase * 0.35).sin()).sin_cos();
        let flank = across * flat + Vec3::Y * roll;
        let up = Vec3::Y * flat - across * roll;
        let first = mesh.positions.len() as u32;
        for ((side, t), &uv) in [
            (0.0_f32, 0.0_f32),
            (-1., 0.12),
            (-0.96, 0.87),
            (0., 1.),
            (0.96, 0.87),
            (1., 0.12),
        ]
        .into_iter()
        .zip(leaf.uv)
        {
            let radius = side.abs();
            let lift = peak * (0.21 * t - radius * (0.68 + 0.26 * t))
                + side * (0.14 * twist * t + 0.08 * phase - 0.11 * side * phase * t);
            let tip = t * (1. + side * 0.15 * phase) + radius * 0.055 * (2. * t - 1.);
            let point = self.root
                + out * (self.reach * tip * 1.12)
                + flank * (self.width * 0.85 * (side * (0.43 + 0.25 * t) + t * 0.13 * phase))
                + Vec3::Y * (self.rise * t + lift * self.width + t * 0.34 * lean);
            let normal = (Vec3::Y.lerp(up, 0.65) * (1. - radius * 0.35)
                + out * (0.84 * t - 0.31 - 0.24 * self.rise)
                + flank * (side * 0.47 - 0.28 * twist))
                .normalize();
            // Keep terminal leaves inside the stand's clearance. Let the
            // overhang droop so the outer triangles retain depth at the rim.
            let overhang = (point.xz().length() - limits.radius).max(0.);
            let position = limits.keep(point - Vec3::Y * (0.5 * overhang));
            let exposure = (position.y / limits.height).max(position.xz().length() / limits.radius);
            mesh.positions.push(position.to_array());
            mesh.uv.push(uv);
            mesh.normals.push(normal.to_array());
            mesh.tints.push(color(
                [0.78 + 0.18 * t, 0.96 + 0.04 * t, 0.96 - 0.06 * t],
                self.shade
                    * (0.56 + 0.47 * exposure)
                    * (0.63 + 0.36 * t + 0.14 * lift + 0.11 * phase),
            ));
        }
        if leaf.arch {
            // Bisect the centre vein after fitting it to the crown. Raising
            // this new vertex preserves the winding of both sides in plan.
            let v = first as usize;
            let f = 0.46 + 0.09 * twist;
            let vein = Vec3::from_array(mesh.positions[v])
                .lerp(Vec3::from_array(mesh.positions[v + 3]), f);
            let bulge = self.width * (0.152 + 0.059 * phase);
            mesh.positions
                .push(limits.keep(vein + Vec3::Y * bulge).to_array());
            mesh.uv.push(
                Vec2::from_array(leaf.uv[0])
                    .lerp(Vec2::from_array(leaf.uv[3]), f)
                    .to_array(),
            );
            mesh.normals.push(
                (up + Vec3::Y * 0.63 - out * self.rise * 0.4)
                    .normalize()
                    .to_array(),
            );
            mesh.tints.push(color(
                [0.91, 0.99, 0.95],
                self.shade * (0.93 + phase * 0.07),
            ));
            mesh.indices
                .extend([0, 2, 1, 0, 6, 2, 6, 3, 2, 0, 4, 6, 6, 4, 3, 0, 5, 4].map(|i| i + first));
        } else {
            mesh.indices
                .extend([0, 2, 1, 0, 3, 2, 0, 4, 3, 0, 5, 4].map(|i| i + first));
        }
    }
}

// The source stem is off-centre in the oak. Keep it on the twig and
// leave the cutout to describe the lobes instead of slicing them off
// at the straight edges of the mesh. Each row follows the fan winding.
const OAK_SPRAY: [[f32; 2]; 6] = [
    [0.412, 0.988],
    [0.001, 0.94],
    [0.001, 0.001],
    [0.427, 0.001],
    [0.999, 0.001],
    [0.999, 0.86],
];
const BIRCH_SPRAY: [[f32; 2]; 6] = [
    [0.495, 0.989],
    [0.086, 0.891],
    [0.086, 0.001],
    [0.485, 0.001],
    [0.867, 0.001],
    [0.867, 0.824],
];

struct LeafProfile {
    arch: bool,
    width: f32,
    peak: f32,
    uv: &'static [[f32; 2]; 6],
}

impl LeafProfile {
    fn new(oak: bool, lod: Lod) -> Self {
        let (width, peak) = match (oak, lod) {
            (true, Lod::Near) => (0.806, 0.26),
            (true, Lod::Mid) => (1.395, 0.39),
            (true, Lod::Far) => (1.364, 0.39),
            (false, Lod::Near) => (0.667, 0.23),
            (false, Lod::Mid) => (1.386, 0.43),
            (false, Lod::Far) => (1.349, 0.43),
        };
        Self {
            arch: lod == Lod::Near,
            width,
            peak,
            uv: if oak { &OAK_SPRAY } else { &BIRCH_SPRAY },
        }
    }
}

// The oak has irregular, spreading scaffold limbs below the crown's center.
// The birch has more whorls, with a narrower upper crown and pendent tips.
const OAK_BOUGHS: [(f32, f32, f32); 10] = [
    (0.37, 1.11, 0.58),
    (0.45, 1.23, 0.76),
    (0.49, 1.01, 1.04),
    (0.53, 1.26, 0.66),
    (0.57, 1.12, 0.77),
    (0.62, 1.34, 0.58),
    (0.68, 1.20, 0.62),
    (0.72, 0.87, 0.87),
    (0.77, 0.92, 0.58),
    (0.83, 0.78, 0.55),
];
const BIRCH_BOUGHS: [(f32, f32, f32); 12] = [
    (0.36, 0.68, 0.53),
    (0.41, 0.80, 0.48),
    (0.47, 0.78, 0.58),
    (0.52, 0.73, 0.62),
    (0.55, 0.74, 0.55),
    (0.59, 0.84, 0.63),
    (0.64, 0.69, 0.56),
    (0.68, 0.67, 0.62),
    (0.73, 0.62, 0.52),
    (0.77, 0.60, 0.58),
    (0.81, 0.49, 0.47),
    (0.86, 0.42, 0.48),
];

#[derive(Clone, Copy)]
enum CrownForm {
    Spreading,
    Upright,
    Forked,
}

impl CrownForm {
    fn lean(self) -> f32 {
        match self {
            Self::Spreading => 1.06,
            Self::Upright => 0.48,
            Self::Forked => 1.76,
        }
    }

    fn branch(self, i: usize, yaw: f32, phase: f32, wings: (f32, f32, f32)) -> (f32, f32, f32) {
        let (start, reach, rise) = wings;
        let sector = (yaw - phase - 0.88).cos();
        match self {
            Self::Spreading => (
                start - 0.032 + 0.023 * (i as f32 * 1.7).cos(),
                reach * (1.22 - start * 0.19),
                rise * (0.71 + start * 0.34),
            ),
            Self::Upright => (
                start + 0.028,
                reach * (0.73 + start * 0.23),
                rise * (1.34 - start * 0.21),
            ),
            Self::Forked => (
                start - 0.039 * sector,
                reach * (0.92 + 0.31 * sector),
                rise * (1.13 + 0.25 * sector),
            ),
        }
    }
}

pub(super) fn model(kind: CanopyKind, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    build(kind, variant, lod, None, 1.)
}

pub(super) fn grounded_model(kind: CanopyKind, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let form = [CrownForm::Spreading, CrownForm::Upright, CrownForm::Forked][variant % 3];
    build(kind, variant, lod, Some(form), 1.)
}

pub(super) fn woodland_model(kind: CanopyKind, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let form = [CrownForm::Spreading, CrownForm::Upright, CrownForm::Forked][variant % 3];
    let spread = match (kind, form) {
        (CanopyKind::Oak, CrownForm::Spreading) => 1.42,
        (CanopyKind::Oak, CrownForm::Upright) => 1.28,
        (CanopyKind::Oak, CrownForm::Forked) => 1.44,
        (CanopyKind::Birch, CrownForm::Spreading) => 1.38,
        (CanopyKind::Birch, CrownForm::Upright) => 1.19,
        (CanopyKind::Birch, CrownForm::Forked) => 1.34,
    };
    build(kind, variant, lod, Some(form), spread)
}

/// Young park birch with a slim pale leader, lifted lower limbs and a tapered crown.
pub(super) fn compact_birch(variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let limits = Limits {
        radius: 1.4,
        height: 4.2,
    };
    let near = lod == Lod::Near;
    let far = lod == Lod::Far;
    let phase = variant as f32 * 2.12;
    let leader = |t: f32| {
        Vec3::Y * (3.89 * t)
            + direction(phase + 1.15 * t) * ((0.09 + 0.035 * variant as f32) * t * t)
    };
    let rings = [
        (leader(0.0), 0.093),
        (leader(0.05), 0.071),
        (leader(0.31), 0.058),
        (leader(0.55), 0.042),
        (leader(0.74), 0.032),
        (leader(0.90), 0.015),
        (leader(1.0), 0.005),
    ];
    let mut bark = Bark::default();
    let mut crown = Sprays::default();
    bark.tube(
        &rings,
        if near {
            10
        } else if far {
            5
        } else {
            7
        },
        phase,
        1.04,
        limits,
    );
    if near {
        for i in 0..3 {
            let yaw = phase + TAU * i as f32 / 3.0;
            let out = direction(yaw);
            bark.tube(
                &[
                    (leader(0.039), 0.053),
                    (out * 0.10 + Vec3::Y * 0.04, 0.034),
                    (out * 0.21, 0.009),
                ],
                4,
                yaw,
                0.84,
                limits,
            );
        }
    }
    for (i, [at, reach, rise]) in [
        [0.41, 0.72, 0.43],
        [0.47, 0.83, 0.36],
        [0.53, 0.79, 0.43],
        [0.59, 0.81, 0.44],
        [0.65, 0.74, 0.46],
        [0.71, 0.61, 0.45],
        [0.77, 0.61, 0.38],
        [0.83, 0.49, 0.33],
        [0.89, 0.35, 0.30],
    ]
    .into_iter()
    .enumerate()
    {
        let yaw = phase + i as f32 * 2.399_96 + 0.14 * (i as f32 * 1.8 + phase).sin();
        let out = direction(yaw);
        let root = leader(at);
        let elbow = root + out * (reach * 0.47) + Vec3::Y * (rise * 0.67);
        let tip = root + out * reach + Vec3::Y * rise;
        let branch = [(root, 0.044 - at * 0.029), (elbow, 0.019), (tip, 0.004)];
        bark.tube(
            &branch,
            if near {
                6
            } else if far {
                3
            } else {
                4
            },
            yaw,
            0.90,
            limits,
        );
        for fork in [-1.0, 1.0] {
            let twig_yaw = yaw + fork * 0.82;
            let join = elbow.lerp(tip, 0.52);
            let end = join + direction(twig_yaw) * (reach * 0.31) + Vec3::Y * (0.15 + 0.05 * fork);
            if near {
                bark.tube(&[(join, 0.014), (end, 0.003)], 4, twig_yaw, 0.85, limits);
            }
            Spray {
                root: end,
                yaw: twig_yaw,
                width: (0.58 - 0.22 * at) * if far { 1.36 } else { 1.0 },
                reach: 0.64 - 0.25 * at,
                rise: -0.16 + 0.29 * at,
                shade: 0.86 + 0.12 * at,
            }
            .draw(&mut crown, limits);
            if near || (!far && fork > 0.0) {
                Spray {
                    root: elbow,
                    yaw: twig_yaw + fork * 0.75,
                    width: 0.39,
                    reach: 0.41,
                    rise: 0.19,
                    shade: 0.75 + 0.14 * at,
                }
                .draw(&mut crown, limits);
            }
        }
        if !far {
            Spray {
                root: tip,
                yaw: yaw + 0.17,
                width: 0.49 - 0.18 * at,
                reach: 0.55 - 0.21 * at,
                rise: 0.10,
                shade: 1.0,
            }
            .draw(&mut crown, limits);
        }
    }
    for i in 0..if near { 6 } else { 4 } {
        Spray {
            root: leader(0.89 + i as f32 * 0.018),
            yaw: phase + i as f32 * 2.399_96,
            width: 0.34,
            reach: 0.40,
            rise: 0.28,
            shade: 1.0,
        }
        .draw(&mut crown, limits);
    }
    (bark.mesh(), crown.mesh())
}

fn build(
    kind: CanopyKind,
    variant: usize,
    lod: Lod,
    form: Option<CrownForm>,
    crown_spread: f32,
) -> (Mesh, Mesh) {
    let oak = kind == CanopyKind::Oak;
    let (limits, stem, radius, profile) = if oak {
        (
            Limits {
                radius: 2.05 * crown_spread,
                height: 5.10,
            },
            4.43,
            0.17,
            OAK_BOUGHS.as_slice(),
        )
    } else {
        (
            Limits {
                radius: 1.48 * crown_spread,
                height: 6.00,
            },
            5.45,
            0.107,
            BIRCH_BOUGHS.as_slice(),
        )
    };
    let phase = variant as f32 * 1.93;
    let lean = if oak { 0.33 } else { 0.20 } * form.map_or(1., CrownForm::lean);
    let bow = direction(phase - 1.1) * (0.55 * lean);
    let spine = |t: f32| {
        Vec3::Y * (stem * t)
            + direction(phase + 0.5 + t * 1.54) * (lean * t * t)
            + bow * (PI * t).sin()
    };
    let rings = [
        (spine(0.), radius * 1.43),
        (spine(0.08), radius * 1.05),
        (spine(0.29), radius * 0.90),
        (spine(0.46), radius * 0.72),
        (spine(0.64), radius * 0.48),
        (spine(0.83), radius * 0.24),
        (spine(1.), radius * 0.07),
    ];
    let near = lod == Lod::Near;
    let far = lod == Lod::Far;
    let mut bark = Bark::default();
    let mut crown = Sprays::default();
    if far {
        bark.tube(
            &[rings[0], rings[1], rings[3], rings[5], rings[6]],
            5,
            phase,
            1.,
            limits,
        );
    } else {
        bark.tube(&rings, if near { 11 } else { 8 }, phase, 1., limits);
    }
    if near {
        let roots = if oak { 5 } else { 3 };
        for i in 0..roots {
            let yaw = phase + TAU * i as f32 / roots as f32;
            let out = direction(yaw);
            bark.tube(
                &[
                    (spine(0.065) + out * (radius * 0.46), radius * 0.57),
                    (out * (radius * 1.48) + Vec3::Y * 0.073, radius * 0.36),
                    (
                        out * (radius * (2.26 + 0.28 * yaw.sin())) + Vec3::Y * 0.017,
                        0.018,
                    ),
                ],
                4,
                yaw,
                0.85,
                limits,
            );
        }
    }
    let leaf = LeafProfile::new(oak, lod);
    let terminal = LeafProfile { arch: true, ..leaf };
    for (i, &branch) in profile.iter().enumerate() {
        let yaw = phase + i as f32 * 2.39996;
        let (yaw, (start, reach, rise)) = if let Some(form) = form {
            let tangent = yaw + 0.21 * (i as f32 * 1.73 + phase).sin();
            (tangent, form.branch(i, tangent, phase, branch))
        } else {
            (yaw, branch)
        };
        let reach = reach * crown_spread;
        let spread = 0.93 + 0.15 * (yaw * 1.48 + phase).sin();
        let out = direction(yaw);
        let side = direction(yaw + FRAC_PI_2);
        let root = spine(start);
        let leader = (yaw - phase + start * 5.1).cos();
        let rise = Vec3::Y * rise * (1. + 0.28 * leader);
        let elbow = root
            + out * (reach * spread * (0.46 + 0.08 * leader))
            + rise * (0.47 + 0.21 * (yaw * 2.1).cos())
            + side * (0.11 * leader);
        let tip = root + out * (reach * spread) + rise + side * (0.18 * (i as f32).sin());
        let collar = radius * (0.63 - 0.39 * start) * (1. + 0.27 * (yaw + phase).sin());
        let bough = [(root, collar), (elbow, collar * 0.64), (tip, 0.006)];
        if far {
            bark.tube(&[bough[0], bough[2]], 3, yaw, 0.94, limits);
        } else {
            bark.tube(&bough, if near { 5 } else { 4 }, yaw, 0.91, limits);
        }
        let leaf_width =
            (if oak { 1.12 } else { 0.86 }) * (1.19 - 0.32 * start) * crown_spread * leaf.width;
        let leaf_reach = (if oak { 0.93 } else { 0.76 }) * crown_spread;
        for fork in [-1., 1.] {
            let twig_yaw = yaw + fork * (0.88 + 0.18 * (yaw + fork * 1.21).cos());
            let crotch = elbow.lerp(tip, 0.42 + 0.16 * fork * leader);
            let drop = if matches!(form, Some(CrownForm::Spreading)) && !oak {
                -0.14
            } else {
                0.15
            };
            let twig = crotch + direction(twig_yaw) * (0.40 * reach) + Vec3::Y * drop;
            if near {
                let tiplet = twig + direction(twig_yaw - fork * 0.63) * 0.22 + Vec3::Y * 0.10;
                bark.tube(
                    &[(crotch, 0.026), (twig, 0.013), (tiplet, 0.004)],
                    3,
                    twig_yaw,
                    0.83,
                    limits,
                );
                Spray {
                    root: crotch,
                    yaw: yaw + fork * 1.44,
                    width: leaf_width * 0.93,
                    reach: leaf_reach * 0.97,
                    rise: if oak { -0.25 } else { -0.39 },
                    shade: 0.74,
                }
                .leafy(&mut crown, limits, &leaf);
                Spray {
                    root: tiplet,
                    yaw: twig_yaw - fork * 0.79,
                    width: leaf_width * 0.77,
                    reach: leaf_reach * 0.69,
                    rise: 0.47 + 0.21 * twig_yaw.cos(),
                    shade: 0.98,
                }
                .leafy(&mut crown, limits, &leaf);
            } else if !far && fork > 0. {
                bark.tube(&[(crotch, 0.026), (twig, 0.004)], 3, twig_yaw, 0.87, limits);
            }
            Spray {
                root: twig,
                yaw: twig_yaw + fork * 0.22,
                width: leaf_width,
                reach: leaf_reach,
                rise: (if oak { -0.39 } else { -0.6 })
                    + 0.48 * start
                    + 0.29 * (yaw + fork * 1.34).sin(),
                shade: 0.88 + 0.12 * start,
            }
            .leafy(&mut crown, limits, &leaf);
        }
        Spray {
            root: elbow.lerp(tip, 0.68),
            yaw: yaw + 0.29 * (yaw + phase).sin(),
            width: leaf_width * 1.08,
            reach: leaf_reach * 1.20,
            rise: (if oak { 0.48 } else { 0.23 }) + 0.20 * yaw.cos(),
            shade: 1.,
        }
        .leafy(&mut crown, limits, &terminal);
        if near {
            Spray {
                root: elbow,
                yaw: yaw - PI * 0.71,
                width: leaf_width * 0.91,
                reach: leaf_reach * 0.81,
                rise: 0.27,
                shade: 0.76 + 0.17 * start,
            }
            .leafy(&mut crown, limits, &leaf);
        }
    }
    let crest = if near { 8 } else { 5 };
    for i in 0..crest {
        Spray {
            root: spine(0.84 + 0.13 * i as f32 / crest as f32),
            yaw: phase + i as f32 * 2.39996,
            width: (if oak { 1.07 } else { 0.84 }) * crown_spread,
            reach: (if oak { 0.98 } else { 0.78 }) * crown_spread,
            rise: 0.43 + 0.17 * i as f32 / crest as f32,
            shade: 0.91 + 0.08 * i as f32 / crest as f32,
        }
        .leafy(&mut crown, limits, if far { &leaf } else { &terminal });
    }
    // Bake shelter under the crown into the existing colour stream. Keep
    // pale birch bark and let the outer twigs catch the light.
    let core = if oak { 0.57 } else { 0.88 };
    for (&point, tint) in bark.surface.positions.iter().zip(&mut bark.surface.tints) {
        let p = Vec3::from_array(point);
        let edge = (p.xz().length() / limits.radius).max((2. * p.y / limits.height - 1.).max(0.));
        let light = core + (1. - core) * edge;
        for channel in &mut tint[..3] {
            *channel *= light;
        }
    }
    (bark.mesh(), crown.mesh())
}

pub(super) fn orchard(variant: usize) -> (Mesh, Mesh, [Vec3; ORCHARD_FRUIT_SOCKETS]) {
    let limits = Limits {
        radius: 0.70,
        height: 2.10,
    };
    let phase = variant as f32 * 1.93;
    let axis = direction(phase);
    let middle = Vec3::Y * 0.80 + axis * 0.03;
    let shoulder = Vec3::Y * 1.12 + axis * 0.064;
    let lead = Vec3::Y * 1.73 + axis * 0.11;
    let mut bark = Bark::default();
    let mut crown = Sprays::default();
    bark.tube(
        &[
            (Vec3::ZERO, 0.082),
            (Vec3::Y * 0.12, 0.066),
            (middle, 0.056),
            (shoulder, 0.039),
            (lead, 0.008),
        ],
        9,
        phase,
        0.96,
        limits,
    );
    let fruit = std::array::from_fn(|i| {
        let yaw =
            phase + TAU * i as f32 / ORCHARD_FRUIT_SOCKETS as f32 + 0.12 * (i as f32 + phase).cos();
        let out = direction(yaw);
        let root = middle.lerp(shoulder, 0.134 * i as f32);
        let elbow = root + out * 0.25 + Vec3::Y * 0.18;
        let tip = elbow + out * (0.20 + 0.04 * yaw.sin()) + Vec3::Y * 0.23;
        bark.tube(
            &[(root, 0.028), (elbow, 0.019), (tip, 0.005)],
            6,
            yaw,
            0.87,
            limits,
        );
        for (angle, rise, width) in [(-1., 0.18, 0.39), (0.8, 0.22, 0.39), (0.1, 0.24, 0.32)] {
            Spray {
                root: elbow.lerp(tip, 0.34 + 0.37 * (1. + angle) * 0.5),
                yaw: yaw + angle,
                width,
                reach: 0.27,
                rise,
                shade: 0.89 + 0.06 * rise,
            }
            .draw(&mut crown, limits);
        }
        tip - Vec3::Y * 0.055
    });
    for i in 0..7 {
        Spray {
            root: lead.lerp(shoulder, 0.14 * i as f32),
            yaw: phase + i as f32 * 2.39996,
            width: 0.43,
            reach: 0.32,
            rise: 0.29,
            shade: 0.93 + 0.01 * i as f32,
        }
        .draw(&mut crown, limits);
    }
    (bark.mesh(), crown.mesh(), fruit)
}

// A pruned trunk carrying a fan of high, ascending scaffold limbs. In the
// upper crown the leaders arch and carry outward hanging sprays.
pub(super) fn street_elm(variant: usize, lod: Lod) -> (Mesh, Mesh, f32) {
    let limits = Limits {
        radius: 2.68,
        height: 7.20,
    };
    let phase = 1.57 * variant as f32;
    let spine =
        |t: f32| Vec3::Y * (limits.height * t) + direction(phase + 1.25 * t) * (0.32 * t * t);
    let trunk = [
        (spine(0.0), 0.24),
        (spine(0.09), 0.205),
        (spine(0.27), 0.169),
        (spine(0.435), 0.143),
        (spine(0.53), 0.105),
        (spine(0.67), 0.027),
    ];
    let mut bark = Bark::default();
    let mut leaves = Sprays::default();
    let wide_sides = match lod {
        Lod::Near => 8,
        Lod::Mid => 5,
        Lod::Far => 3,
    };
    let trunk_proxy = [trunk[0], trunk[2], trunk[3], trunk[5]];
    bark.tube(
        if lod == Lod::Far {
            &trunk_proxy
        } else {
            &trunk[..]
        },
        wide_sides,
        phase,
        0.95,
        limits,
    );
    let trunk_vertices = bark.surface.positions.len();
    for (arm, root_height) in [0.451, 0.479, 0.451, 0.473, 0.489, 0.463]
        .into_iter()
        .enumerate()
    {
        let spread = (1.94 * arm as f32 + phase).sin();
        let yaw = phase + arm as f32 * TAU / 6. + 0.17 * spread;
        let out = direction(yaw);
        let side = direction(yaw + FRAC_PI_2);
        let lift = if arm == variant { 0.019 } else { 0.0 };
        let curve = |radius: f32, height: f32| {
            out * (limits.radius * radius)
                + side * (0.23 * spread * radius)
                + Vec3::Y * (limits.height * (height + lift))
        };
        let elbow = curve(0.23, 0.635);
        let reach = curve(0.58, 0.802 + 0.022 * spread);
        let bend = curve(0.84, 0.879 + 0.016 * spread);
        let tip = curve(0.92, 0.849 + 0.017 * spread);
        let fork = [
            (spine(root_height), 0.125),
            (elbow, 0.101),
            (reach, 0.073),
            (bend, 0.039),
            (tip, 0.013),
        ];
        let fork_proxy = [fork[0], fork[1], fork[2], fork[4]];
        bark.tube(
            if lod == Lod::Far {
                &fork_proxy
            } else {
                &fork[..]
            },
            wide_sides,
            yaw,
            0.89 + 0.045 * spread,
            limits,
        );

        // The same sprays keep the crown outline and its open underside at
        // every distance. Closer forks carry smaller leaves between them.
        let apex_rise = if arm == variant {
            1.0
        } else {
            0.46 + 0.21 * spread
        };
        for (root, heading, width, length, rise, shade) in [
            (bend, yaw + 0.24, 1.42, 1.05, apex_rise, 0.98),
            (tip, yaw + 0.98, 1.14, 0.78, -0.55, 0.91),
            (tip, yaw - 0.86, 1.07, 0.89, -0.43, 0.88),
            (reach, yaw + PI - 0.52, 1.37, 1.09, 0.63, 0.89),
            (bend, yaw + PI + 0.46, 1.29, 1.40, 0.55, 0.92),
        ] {
            Spray {
                root,
                yaw: heading,
                width,
                reach: length,
                rise,
                shade: shade + 0.055 * spread,
            }
            .draw(&mut leaves, limits);
        }

        // Layer sprays at differing heights and bearings around the upper
        // fork to carry shade through the gaps between its terminal branches.
        let cluster = reach.lerp(bend, 0.36 + 0.11 * spread);
        let layers = match lod {
            Lod::Near => 11,
            Lod::Mid => 7,
            Lod::Far => 2,
        };
        for (root, angle, width, length, rise, shade) in [
            (cluster, 2.09, 1.73, 1.33, 0.39, 0.97),
            (bend.lerp(tip, 0.44), -1.24, 1.66, 1.16, -0.08, 1.02),
            (reach, -2.13, 1.55, 1.16, 0.69, 0.90),
            (cluster, -0.74, 1.51, 1.26, -0.22, 0.85),
            (bend, 1.44, 1.52, 1.25, -0.47, 0.92),
            (reach, 2.91, 1.65, 1.26, 0.28, 0.88),
            (bend, 2.71, 1.35, 1.39, 0.33, 0.99),
            (cluster, 0.63, 1.34, 1.35, 0.21, 1.00),
            (cluster, -2.91, 1.39, 1.06, -0.27, 0.84),
            (tip, 2.10, 1.21, 1.18, -0.44, 0.91),
            (reach, 1.27, 1.12, 0.97, 0.82, 0.95),
        ]
        .into_iter()
        .take(layers)
        {
            Spray {
                root,
                yaw: yaw + angle + 0.21 * spread,
                width: width * (0.96 + 0.12 * spread),
                reach: length,
                rise,
                shade: shade + 0.065 * spread,
            }
            .draw(&mut leaves, limits);
        }

        if lod == Lod::Far {
            continue;
        }
        for (sign, root) in [(-1.0, elbow.lerp(reach, 0.42)), (1.0, reach)] {
            let heading = yaw + sign * (0.87 + 0.15 * spread);
            let base = root + direction(heading) * 0.55 + Vec3::Y * 0.47;
            let twig = base + direction(heading + sign * 0.32) * 0.43 + Vec3::Y * 0.16;
            bark.tube(
                &[(root, 0.053), (base, 0.028), (twig, 0.011)],
                if lod == Lod::Near { 5 } else { 3 },
                heading,
                0.86,
                limits,
            );
            Spray {
                root: twig,
                yaw: heading,
                width: 0.96,
                reach: 0.68,
                rise: 0.42,
                shade: 0.94,
            }
            .draw(&mut leaves, limits);
            if lod == Lod::Near {
                Spray {
                    root: base,
                    yaw: heading - sign * 0.73,
                    width: 0.70,
                    reach: 0.78,
                    rise: -0.30,
                    shade: 0.82,
                }
                .draw(&mut leaves, limits);
            }
        }
    }
    // Share the authored material inputs. The elm has grayer bark and deep
    // summer-green foliage with warmer highlights in the outer sprays.
    for tint in &mut bark.surface.tints {
        tint[0] *= 0.82;
        tint[1] *= 0.88;
        tint[2] *= 0.91;
    }
    for tint in &mut leaves.tints {
        tint[0] *= 0.83;
        tint[1] *= 0.96;
        tint[2] *= 0.72;
    }
    let crown_floor = bark.surface.positions[trunk_vertices..]
        .iter()
        .chain(&leaves.positions)
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    (bark.mesh(), leaves.mesh(), crown_floor)
}

/// v18 Whittaker biome evergreen conifers (`style`: `0` = MontanePine, `1` = Spruce, `2` = AlpineFir).
/// Straight tapered reddish-brown trunk with whorled conical evergreen needle boughs.
pub(super) fn conifer_model(style: u8, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let spread = (variant as f32 - 1.0) * 0.14;
    let (height, base_r, crown_start, crown_r, bough_droop) = match style {
        0 => (8.8 + spread * 1.4, 0.22, 0.24, 2.55 + spread * 0.32, -0.16),
        2 => (7.6 + spread * 1.1, 0.18, 0.12, 1.65 + spread * 0.18, -0.36),
        _ => (8.2 + spread * 1.2, 0.20, 0.15, 2.18 + spread * 0.25, -0.28),
    };
    let limits = Limits {
        radius: crown_r * 1.25,
        height: height + 0.6,
    };
    let mut bark = Bark::default();
    let mut leaves = Sprays::default();
    let lean_x = (variant as f32 - 1.0) * 0.08;
    let lean_z = if variant == 1 { -0.06 } else { 0.05 };
    let sides = match lod {
        Lod::Near => 7,
        Lod::Mid => 5,
        Lod::Far => 4,
    };
    bark.tube(
        &[
            (Vec3::ZERO, base_r * 1.28),
            (
                Vec3::new(lean_x * 0.25, height * 0.18, lean_z * 0.25),
                base_r * 0.88,
            ),
            (
                Vec3::new(lean_x * 0.55, height * 0.52, lean_z * 0.55),
                base_r * 0.52,
            ),
            (
                Vec3::new(lean_x * 0.85, height * 0.84, lean_z * 0.85),
                base_r * 0.22,
            ),
            (Vec3::new(lean_x, height, lean_z), 0.03),
        ],
        sides,
        variant as f32 * 1.37,
        0.92,
        limits,
    );

    // Six directions in each whorl. Keep the three load-bearing limbs at
    // each distance and widen them slightly to cover the missing twigs.
    const FORKS: [f32; 6] = [0., 2., 4., 1., 3., 5.];
    let (count, segments, width) = match lod {
        Lod::Near => (6, 2, 0.94),
        Lod::Mid => (5, 1, 1.0),
        Lod::Far => (3, 1, 1.16),
    };
    let tiers = 8;
    let phase0 = variant as f32 * 2.79 + style as f32 * 1.15;
    for tier in 0..tiers {
        let f = tier as f32 / (tiers - 1) as f32;
        let leader = f.powi(3);
        let y = height * (crown_start + 0.068 + f * (0.805 - crown_start) + 0.183 * f * (1. - f));
        let reach = crown_r * (1.0 - f * 0.91).powf(0.60);
        let whorl_phase = tier as f32 * 0.765 + phase0 + (phase0 + tier as f32 * 1.7).cos() * 0.18;
        for (i, &fork) in FORKS.iter().take(count).enumerate() {
            let theta = whorl_phase + fork * (TAU / 6.);
            let phase = (theta * 3.74 + tier as f32 * 5.2).sin();
            let twist = (theta * 5.61 + tier as f32 * 1.67).cos();
            let yaw = theta + 0.17 * phase;
            let dir = direction(yaw);
            let across = direction(yaw + FRAC_PI_2);
            let secondary = i >= 3;
            let len = reach * (1.03 + phase * 0.13) * if secondary { 0.74 } else { 1.0 };
            let root = Vec3::new(lean_x, height, lean_z) * (y / height)
                + Vec3::Y
                    * ((0.21 * twist + if secondary { 0.22 } else { 0. }) * (1. - leader * 0.2));
            let shade = 0.48 + 0.26 * f + 0.093 * phase + spread * 0.3;
            let roll = (0.66 + 1.25 * f) * (0.91 * twist + 0.38 * phase) * (1. - leader * 0.29);
            let wing = (across + (Vec3::Y + dir * 0.33) * roll).normalize();
            let span =
                width * (reach * 0.49 + 0.86 - 0.14 * leader) * if secondary { 0.75 } else { 1.0 };
            let rise = (bough_droop + phase * 0.16 - 0.09) * len - 0.22
                + 0.19 * twist
                + leader * (1.48 + if i == 0 { 0.41 } else { -0.07 + 0.35 * phase });
            // Account for the low edge of a rolled spray, not just its centre.
            let rise = rise.max(0.25 + wing.y.abs() * span - root.y);
            // A bent strip near the camera becomes one tilted quad at distance.
            // Keep the stem on the trunk and mirror the UVs about the midrib.
            let flip = if twist > 0. { 1. } else { -1. };
            let k = leaves.positions.len() as u32;
            for line in 0..=segments {
                let t = line as f32 / segments as f32;
                let bow = 4. * t * (1. - t);
                let p = root
                    + dir * (len * t)
                    + Vec3::Y * (rise * t - len * (0.09 - phase * 0.05) * bow)
                    + across * (len * t * t * 0.12 * twist);
                let half_width = span * (0.67 + (0.23 - 0.24 * leader) * t + 0.045 * bow);
                // Match the envelope of the needle spray. Trim empty corners
                // in UV and model space together, keeping the midrib fixed.
                // The close strip has a middle row to support a wider shelf.
                let radius = if segments == 2 {
                    0.222 + 0.06 * t + 0.085 * bow
                } else {
                    0.266 + 0.072 * t
                };
                let offset = 0.02 - 0.04 * t;
                for side in [-1., 1.] {
                    let sample = side * radius + flip * offset;
                    let q = limits.keep(p + wing * (sample * (half_width / 0.35)));
                    let normal =
                        (Vec3::Y + dir * (0.21 + t * 0.53) + across * (side * 0.37)).normalize();
                    leaves.positions.push(q.to_array());
                    leaves.normals.push(normal.to_array());
                    leaves.uv.push([0.5 + sample * flip, 0.904 - t * 0.85]);
                    leaves
                        .tints
                        .push(color([0.96, 1., 0.86], shade * (0.78 + 0.33 * t)));
                }
                if line > 0 {
                    let a = k + (line - 1) * 2;
                    leaves.indices.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
                }
            }
        }
    }

    for tint in &mut bark.surface.tints {
        tint[0] *= 0.82;
        tint[1] *= 0.68;
        tint[2] *= 0.58;
    }
    let needle_rgb = match style {
        0 => [0.38, 0.61, 0.39], // Montane pine warm emerald
        2 => [0.31, 0.48, 0.47], // Cold blue-green alpine fir
        _ => [0.32, 0.51, 0.40], // Deep spruce green
    };
    for tint in &mut leaves.tints {
        tint[0] *= needle_rgb[0];
        tint[1] *= needle_rgb[1];
        tint[2] *= needle_rgb[2];
    }
    (bark.mesh(), leaves.mesh())
}

/// v18 biome specialty trees (`style`: `0` = gnarled desert Juniper, `1` = weeping riparian Willow).
pub(super) fn arid_tree_model(style: u8, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let spread = (variant as f32 - 1.0) * 0.16;
    let is_willow = style == 1;
    let height = if is_willow { 6.2 } else { 3.1 } + spread * 0.7;
    let radius = if is_willow { 2.65 } else { 1.45 } + spread * 0.22;
    let limits = Limits {
        radius: radius * 1.25,
        height: height + 0.5,
    };
    let mut bark = Bark::default();
    let mut leaves = Sprays::default();
    let sides = if lod == Lod::Near { 6 } else { 4 };
    let twist = (variant as f32 - 0.5) * 0.42;
    bark.tube(
        &[
            (Vec3::ZERO, if is_willow { 0.24 } else { 0.16 }),
            (
                Vec3::new(twist * 0.4, height * 0.28, -twist * 0.3),
                if is_willow { 0.17 } else { 0.11 },
            ),
            (
                Vec3::new(-twist * 0.2, height * 0.62, twist * 0.4),
                if is_willow { 0.10 } else { 0.065 },
            ),
        ],
        sides,
        variant as f32,
        0.90,
        limits,
    );
    let branches = if lod == Lod::Near { 5 } else { 3 };
    for i in 0..branches {
        let yaw = i as f32 * TAU / branches as f32 + variant as f32 * 0.85;
        let root = Vec3::new(0.0, height * if is_willow { 0.46 } else { 0.38 }, 0.0);
        let tip = root
            + direction(yaw) * (radius * 0.62)
            + Vec3::Y * (height * if is_willow { 0.38 } else { 0.42 });
        bark.tube(
            &[
                (root, 0.08),
                (root.lerp(tip, 0.55) + Vec3::Y * 0.18, 0.045),
                (tip, 0.018),
            ],
            if lod == Lod::Near { 4 } else { 3 },
            yaw,
            0.85,
            limits,
        );
        let sprays = if lod == Lod::Near { 3 } else { 2 };
        for s in 0..sprays {
            let syaw = yaw + (s as f32 - 1.0) * 0.68;
            Spray {
                root: root.lerp(tip, 0.55 + 0.2 * s as f32),
                yaw: syaw,
                width: if is_willow { 1.35 } else { 0.88 },
                reach: if is_willow { 1.45 } else { 0.78 },
                rise: if is_willow { -0.82 } else { 0.18 },
                shade: 0.86 + 0.10 * (s as f32),
            }
            .draw(&mut leaves, limits);
        }
    }
    let (bark_rgb, leaf_rgb) = if is_willow {
        ([0.74, 0.70, 0.62], [0.76, 0.92, 0.66]) // Pale grey-brown bark, silvery-sage willow fronds
    } else {
        ([0.78, 0.66, 0.54], [0.58, 0.68, 0.44]) // Weathered desert cedar bark, muted sage juniper
    };
    for tint in &mut bark.surface.tints {
        tint[0] *= bark_rgb[0];
        tint[1] *= bark_rgb[1];
        tint[2] *= bark_rgb[2];
    }
    for tint in &mut leaves.tints {
        tint[0] *= leaf_rgb[0];
        tint[1] *= leaf_rgb[1];
        tint[2] *= leaf_rgb[2];
    }
    (bark.mesh(), leaves.mesh())
}
