//! Resident silhouettes and garment details in the existing joint-local frames.

use super::{Batch, Clothes, InteriorUse, Vec3, block, face::HeadCover, form, ink};

#[path = "wardrobe/tailoring.rs"]
mod tailoring;
use tailoring::Tailoring;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fabric {
    Knit,
    Twill,
    Scrub,
    Denim,
}

#[derive(Clone, Copy)]
pub(super) enum Part {
    Garment,
    Trim,
    Head,
    Sleeve,
    Forearm,
    ForearmFabric,
    Thigh,
    Shin,
    ShinFabric,
}

#[derive(Clone, Copy)]
enum Outfit {
    Home,
    Counter,
    Clinic,
    Scrubs,
    Utility,
    Apron,
    Kitchen,
    Patient,
}

pub(super) struct Wardrobe {
    outfit: Outfit,
    chest: f32,
    waist: f32,
    sleeve: f32,
    leg: f32,
    face: usize,
    hair: usize,
    layer: usize,
    cut: Option<Tailoring>,
}

impl Wardrobe {
    pub(super) fn new(appearance: u64, use_: InteriorUse, patient: bool) -> Self {
        use InteriorUse::*;
        let outfit = if patient {
            Outfit::Patient
        } else {
            match use_ {
                Clinical => Outfit::Clinic,
                Nursing => Outfit::Scrubs,
                Catering | FoodProcessing => Outfit::Kitchen,
                Weaving => Outfit::Apron,
                Retail if appearance.is_multiple_of(2) => Outfit::Apron,
                Retail | Reading | Reception | Meeting => Outfit::Counter,
                Workshop | Woodworking | Metalworking | Service | General => Outfit::Utility,
                Domestic => Outfit::Home,
            }
        };
        // Separate the anatomy, hair and layering seeds from the fitted profession.
        let [chest, waist, sleeve, leg] = [
            [-0.10, -0.14, -0.10, -0.08],
            [0.02, 0.01, 0.01, 0.02],
            [0.16, 0.07, 0.12, 0.10],
            [0.03, 0.18, 0.06, 0.13],
        ][((appearance >> 17) & 3) as usize];
        Self {
            outfit,
            chest,
            waist,
            sleeve,
            leg,
            face: ((appearance >> 37) & 3) as usize,
            hair: ((appearance >> 51) & 3) as usize,
            layer: ((appearance >> 60) & 3) as usize,
            cut: None,
        }
    }

    pub(super) fn tailored(appearance: u64, use_: InteriorUse, patient: bool) -> Self {
        let mut wardrobe = Self::new(appearance, use_, patient);
        wardrobe.cut = Some(Tailoring::new(wardrobe.outfit, appearance));
        wardrobe
    }

    pub(super) fn fabric(&self, part: Part) -> Fabric {
        self.cut.map_or(Fabric::Scrub, |cut| cut.fabric(part))
    }

    pub(super) fn outfit_bucket(&self) -> u8 {
        match self.outfit {
            Outfit::Home => 0,
            Outfit::Counter => 1,
            Outfit::Utility => 2,
            Outfit::Apron => 3,
            Outfit::Kitchen => 4,
            Outfit::Clinic => 5,
            Outfit::Scrubs => 6,
            Outfit::Patient => 7,
        }
    }

    pub(super) fn head_cover(&self) -> HeadCover {
        match self.outfit {
            Outfit::Utility => HeadCover::WorkCap,
            Outfit::Kitchen => HeadCover::KitchenCap,
            _ => HeadCover::Bare,
        }
    }

    pub(super) fn fit(&self, part: Part, batch: &mut Batch, clothes: &Clothes) {
        if let Some(cut) = self.cut {
            match part {
                Part::Head => *batch = self.head(clothes),
                _ => cut.fit(part, batch, clothes, self),
            }
            return;
        }
        match part {
            Part::Garment => self.garment(batch, clothes),
            Part::Head => *batch = self.head(clothes),
            Part::Sleeve => self.sleeve(batch, clothes),
            Part::Thigh if matches!(self.outfit, Outfit::Utility) => {
                let patch = mix(clothes.trousers, clothes.shirt, 3);
                form(
                    batch,
                    0.,
                    0.024,
                    &[
                        [-0.29, 0.064, 0.062],
                        [-0.25, 0.075, 0.071],
                        [-0.16, 0.073, 0.069],
                    ],
                    patch,
                );
            }
            Part::Shin => self.footwear(batch, clothes),
            Part::Trim | Part::Forearm | Part::Thigh | Part::ForearmFabric | Part::ShinFabric => {}
        }
        // The weight falls to zero at the joint seams and leaves the wrist and sole in place.
        for (point, normal) in batch.positions.iter_mut().zip(&mut batch.normals) {
            let y = point[1];
            let width = match part {
                Part::Garment | Part::Trim => {
                    1.0 + self.chest * bell(y, 1.08, 0.15) + self.waist * bell(y, 0.91, 0.19)
                }
                Part::Sleeve => 1.0 + self.sleeve * bell(y, -0.112, 0.102),
                Part::Thigh => 1.0 + self.leg * bell(y, -0.177, 0.125),
                Part::Shin => 1.0 + self.leg * 0.55 * bell(y, -0.126, 0.095),
                Part::Head | Part::Forearm | Part::ForearmFabric | Part::ShinFabric => 1.0,
            };
            let depth = 1.0 + (width - 1.0) * 0.62;
            point[0] *= width;
            point[2] *= depth;
            let [x, y, z] = *normal;
            *normal = Vec3::new(x / width, y, z / depth)
                .normalize_or_zero()
                .to_array();
        }
    }

    fn garment(&self, m: &mut Batch, c: &Clothes) {
        let dark = mix(c.shirt, c.trousers, 2);
        let facing = mix(c.shirt, c.accent, 2);
        match self.outfit {
            Outfit::Clinic => {
                // A short coat and offset placket keep the knees free when seated.
                form(
                    m,
                    0.,
                    0.,
                    &[
                        [0.746, 0.189, 0.133],
                        [0.782, 0.19, 0.139],
                        [0.954, 0.177, 0.132],
                    ],
                    c.shirt,
                );
                front_panel(
                    m,
                    [
                        [0.014, 0.757, 0.14],
                        [0.038, 0.757, 0.14],
                        [0.043, 1.168, 0.151],
                        [0.017, 1.191, 0.148],
                    ],
                    dark,
                );
                for side in [-1., 1.] {
                    patch_pocket(m, [0.102 * side, 0.865, 0.133], facing, c.shirt);
                }
            }
            Outfit::Scrubs => {
                neck_facing(m, [48, 106, 112]);
                patch_pocket(m, [-0.103, 0.907, 0.13], dark, facing);
                form(
                    m,
                    0.,
                    0.,
                    &[[0.801, 0.18, 0.133], [0.834, 0.18, 0.136]],
                    dark,
                );
            }
            Outfit::Utility => {
                // The back yoke and two-tone sleeve caps are visible following a worker.
                form(
                    m,
                    0.,
                    -0.012,
                    &[
                        [1.075, 0.181, 0.135],
                        [1.111, 0.201, 0.142],
                        [1.195, 0.209, 0.133],
                        [1.229, 0.197, 0.115],
                    ],
                    dark,
                );
                front_panel(
                    m,
                    [
                        [-0.016, 0.867, 0.131],
                        [0.017, 0.867, 0.131],
                        [0.017, 1.185, 0.151],
                        [-0.016, 1.185, 0.151],
                    ],
                    c.accent,
                );
            }
            Outfit::Kitchen | Outfit::Apron => {
                let canvas = if matches!(self.outfit, Outfit::Kitchen) {
                    [177, 201, 182]
                } else {
                    [187, 159, 105]
                };
                form(
                    m,
                    0.,
                    0.042,
                    &[
                        [0.697, 0.166, 0.128],
                        [0.733, 0.169, 0.13],
                        [0.821, 0.165, 0.126],
                    ],
                    canvas,
                );
                patch_pocket(m, [-0.091, 0.788, 0.159], [102, 94, 71], canvas);
                form(
                    m,
                    0.,
                    -0.156,
                    &[
                        [0.823, 0.042, 0.023],
                        [0.858, 0.054, 0.024],
                        [0.879, 0.041, 0.019],
                    ],
                    c.accent,
                );
            }
            Outfit::Patient => {
                let binding = mix(c.shirt, c.accent, 2);
                form(
                    m,
                    0.,
                    0.,
                    &[
                        [0.558, 0.205, 0.151],
                        [0.599, 0.204, 0.150],
                        [0.621, 0.201, 0.148],
                    ],
                    binding,
                );
                front_panel(
                    m,
                    [
                        [-0.082, 0.796, 0.133],
                        [-0.050, 0.796, 0.137],
                        [0.055, 1.127, 0.146],
                        [0.015, 1.182, 0.146],
                    ],
                    binding,
                );
            }
            Outfit::Home | Outfit::Counter => {
                // A shaped knit layer, with the knit family changing on the appearance seed.
                let body = if self.layer.is_multiple_of(2) {
                    dark
                } else {
                    facing
                };
                form(
                    m,
                    0.,
                    -0.014,
                    &[
                        [0.814, 0.182, 0.14],
                        [0.872, 0.172, 0.136],
                        [1.02, 0.174, 0.14],
                        [1.124, 0.193, 0.134],
                    ],
                    body,
                );
                let trim = if self.layer < 2 { c.accent } else { c.trousers };
                neck_facing(m, trim);
                if matches!(self.outfit, Outfit::Counter) {
                    patch_pocket(m, [0.103, 1.105, 0.141], body, trim);
                } else if self.layer.is_multiple_of(2) {
                    front_panel(
                        m,
                        [
                            [-0.014, 0.834, 0.133],
                            [0.014, 0.834, 0.133],
                            [0.014, 1.101, 0.153],
                            [-0.014, 1.101, 0.153],
                        ],
                        trim,
                    );
                }
            }
        }
    }

    fn sleeve(&self, m: &mut Batch, c: &Clothes) {
        match self.outfit {
            Outfit::Utility | Outfit::Counter | Outfit::Home => {
                // Overlapping rolled fabric tapers before the elbow pivot.
                form(
                    m,
                    0.,
                    0.,
                    &[
                        [-0.237, 0.066, 0.069],
                        [-0.218, 0.079, 0.076],
                        [-0.185, 0.081, 0.077],
                        [-0.164, 0.075, 0.074],
                    ],
                    mix(c.shirt, c.trousers, 2),
                );
                if matches!(self.outfit, Outfit::Utility) {
                    form(
                        m,
                        0.,
                        -0.007,
                        &[
                            [-0.106, 0.079, 0.081],
                            [-0.045, 0.089, 0.089],
                            [0.021, 0.071, 0.071],
                        ],
                        mix(c.shirt, c.trousers, 2),
                    );
                }
            }
            Outfit::Clinic | Outfit::Scrubs => {
                let binding = mix(c.shirt, c.accent, 2);
                form(
                    m,
                    0.,
                    0.,
                    &[
                        [-0.205, 0.073, 0.073],
                        [-0.182, 0.078, 0.076],
                        [-0.154, 0.076, 0.076],
                    ],
                    binding,
                );
            }
            Outfit::Patient | Outfit::Apron | Outfit::Kitchen => {}
        }
    }

    fn footwear(&self, m: &mut Batch, c: &Clothes) {
        if matches!(self.outfit, Outfit::Patient) {
            form(
                m,
                0.,
                0.067,
                &[
                    [-0.339, 0.081, 0.10],
                    [-0.312, 0.074, 0.101],
                    [-0.292, 0.061, 0.082],
                ],
                mix(c.shirt, c.accent, 3),
            );
        } else if matches!(self.outfit, Outfit::Utility) {
            // A raised leather toe overlay stays within the shoe's ground envelope.
            form(
                m,
                0.,
                0.087,
                &[
                    [-0.348, 0.079, 0.076],
                    [-0.329, 0.075, 0.081],
                    [-0.304, 0.062, 0.065],
                ],
                [101, 78, 61],
            );
        }
    }

    fn head(&self, c: &Clothes) -> Batch {
        let mut m = Batch::default();
        let [jaw, cheek, cranium, depth] = [
            [0.083, 0.105, 0.117, 0.103],
            [0.071, 0.103, 0.114, 0.112],
            [0.096, 0.119, 0.125, 0.106],
            [0.085, 0.111, 0.122, 0.116],
        ][self.face];
        form(
            &mut m,
            0.,
            0.008,
            &[
                [0.025, 0.061, 0.072],
                [0.049, jaw, 0.093],
                [0.117, cheek, depth],
                [0.188, cranium, depth],
                [0.241, cranium * 0.94, depth * 0.94],
                [0.284, cranium * 0.74, depth * 0.80],
            ],
            c.skin,
        );
        let cheeks = mix(c.skin, [184, 118, 96], 1);
        form(
            &mut m,
            0.,
            depth + 0.002,
            &[
                [0.119, 0.017, 0.020],
                [0.134, 0.019, 0.029],
                [0.176, 0.013, 0.014],
            ],
            cheeks,
        );
        for side in [-1., 1.] {
            form(
                &mut m,
                side * (cheek - 0.003),
                -0.001,
                &[
                    [0.103, 0.016, 0.024],
                    [0.153, 0.022, 0.026],
                    [0.18, 0.014, 0.020],
                ],
                cheeks,
            );
            block(
                &mut m,
                [side * 0.044, 0.171, depth - 0.003],
                [0.026, 0.011, 0.013],
                mix(c.hair, c.skin, 1),
            );
        }
        form(
            &mut m,
            0.,
            -0.016,
            &[
                [0.198, cranium + 0.001, depth + 0.004],
                [0.247, cranium + 0.002, depth + 0.006],
                [0.299, cranium * 0.82, depth * 0.91],
                [0.322, cranium * 0.51, depth * 0.65],
            ],
            c.hair,
        );
        match self.outfit {
            Outfit::Kitchen => {
                form(
                    &mut m,
                    0.,
                    -0.011,
                    &[
                        [0.237, cranium + 0.012, depth + 0.021],
                        [0.284, cranium + 0.020, depth + 0.024],
                        [0.345, cranium + 0.016, depth + 0.013],
                        [0.361, cranium * 0.88, depth * 0.83],
                    ],
                    [220, 222, 200],
                );
            }
            Outfit::Utility => {
                form(
                    &mut m,
                    0.,
                    -0.013,
                    &[
                        [0.224, cranium + 0.012, depth + 0.018],
                        [0.273, cranium + 0.008, depth + 0.018],
                        [0.317, cranium * 0.88, depth * 0.89],
                        [0.332, cranium * 0.63, depth * 0.7],
                    ],
                    mix(c.shirt, c.trousers, 2),
                );
                form(
                    &mut m,
                    0.,
                    0.089,
                    &[
                        [0.223, cranium * 0.91, 0.094],
                        [0.240, cranium * 0.96, 0.099],
                    ],
                    c.trousers,
                );
            }
            _ => self.hair_shape(&mut m, c),
        }
        m
    }

    fn hair_shape(&self, m: &mut Batch, c: &Clothes) {
        match self.hair {
            0 => form(
                m,
                0.,
                -0.083,
                &[
                    [0.140, 0.097, 0.039],
                    [0.192, 0.116, 0.055],
                    [0.257, 0.105, 0.06],
                ],
                c.hair,
            ),
            1 => {
                form(
                    m,
                    0.,
                    -0.112,
                    &[
                        [0.141, 0.050, 0.048],
                        [0.188, 0.072, 0.062],
                        [0.227, 0.057, 0.050],
                    ],
                    c.hair,
                );
                form(
                    m,
                    0.,
                    -0.099,
                    &[[0.203, 0.048, 0.041], [0.217, 0.051, 0.045]],
                    c.accent,
                );
            }
            2 => form(
                m,
                -0.038,
                0.019,
                &[
                    [0.237, 0.076, 0.092],
                    [0.302, 0.087, 0.091],
                    [0.331, 0.050, 0.058],
                ],
                mix(c.hair, c.skin, 1),
            ),
            _ => form(
                m,
                0.009,
                -0.059,
                &[
                    [0.088, 0.07, 0.035],
                    [0.141, 0.107, 0.047],
                    [0.225, 0.119, 0.062],
                    [0.266, 0.094, 0.054],
                ],
                c.hair,
            ),
        }
    }
}

fn mix(a: [u8; 3], b: [u8; 3], quarters: u16) -> [u8; 3] {
    std::array::from_fn(|i| {
        ((u16::from(a[i]) * (4 - quarters) + u16::from(b[i]) * quarters) / 4) as u8
    })
}

fn bell(y: f32, center: f32, radius: f32) -> f32 {
    let t = (1.0 - (y - center).abs() / radius).max(0.);
    t * t * (3.0 - 2.0 * t)
}

fn front_panel(m: &mut Batch, corners: [[f32; 3]; 4], color: [u8; 3]) {
    m.face(corners.map(Vec3::from_array), ink(color));
}

fn patch_pocket(m: &mut Batch, [x, y, z]: [f32; 3], base: [u8; 3], edge: [u8; 3]) {
    form(
        m,
        x,
        z,
        &[
            [y - 0.038, 0.043, 0.014],
            [y - 0.023, 0.055, 0.025],
            [y + 0.029, 0.053, 0.024],
        ],
        base,
    );
    block(m, [x, y + 0.027, z + 0.021], [0.104, 0.014, 0.014], edge);
}

fn neck_facing(m: &mut Batch, color: [u8; 3]) {
    front_panel(
        m,
        [
            [-0.012, 1.058, 0.15],
            [0.017, 1.087, 0.152],
            [-0.068, 1.242, 0.112],
            [-0.102, 1.225, 0.114],
        ],
        color,
    );
    front_panel(
        m,
        [
            [-0.017, 1.087, 0.153],
            [0.012, 1.059, 0.151],
            [0.105, 1.226, 0.116],
            [0.069, 1.242, 0.113],
        ],
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::{super::forearm, *};

    #[test]
    fn clinical_coat_and_scrubs_use_different_coverage() {
        let appearance = 2_u64;
        let jacket = Wardrobe::tailored(appearance, InteriorUse::Clinical, false);
        let scrub = Wardrobe::tailored(appearance, InteriorUse::Nursing, false);
        let clothing = Clothes::fitted(appearance, InteriorUse::Clinical, false);
        let mut coat_cuff = Batch::default();
        let mut scrub_cuff = Batch::default();
        jacket.fit(Part::ForearmFabric, &mut coat_cuff, &clothing);
        scrub.fit(Part::ForearmFabric, &mut scrub_cuff, &clothing);
        assert!(!coat_cuff.indices.is_empty());
        assert!(scrub_cuff.indices.is_empty());
        assert_eq!(jacket.fabric(Part::ForearmFabric), Fabric::Scrub);
        assert_eq!(scrub.fabric(Part::ShinFabric), Fabric::Scrub);
    }

    #[test]
    fn fitted_uniforms_keep_hand_and_sole_contacts() {
        for (appearance, use_, patient) in [
            (2, InteriorUse::Workshop, false),
            (11, InteriorUse::Nursing, false),
            (13, InteriorUse::Domestic, false),
            (17, InteriorUse::Clinical, true),
        ] {
            let outfit = Wardrobe::tailored(appearance, use_, patient);
            let clothing = Clothes::fitted(appearance, use_, patient);
            let mut arm = forearm(&clothing);
            let original_hand = arm.positions.clone();
            outfit.fit(Part::Forearm, &mut arm, &clothing);
            assert_eq!(arm.positions, original_hand);

            let mut boots = Batch::default();
            outfit.fit(Part::Shin, &mut boots, &clothing);
            assert_eq!(
                boots.positions.iter().map(|p| p[1]).reduce(f32::min),
                Some(-0.374)
            );
            assert!(boots.positions.contains(&[0.0, -0.353, 0.037 + 0.135]));

            let mut calf = Batch::default();
            outfit.fit(Part::ShinFabric, &mut calf, &clothing);
            assert!(calf.positions.iter().all(|p| p[1] > -0.330));
            assert_eq!(
                calf.positions.iter().map(|p| p[1]).reduce(f32::max),
                Some(0.020)
            );
        }
    }
}
