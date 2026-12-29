//! Small silhouettes in the support's tangent plane. Dimensions are
//! millimetres on a 136 mm serving. The support controls the scale.
use super::*;

struct Dish<'a> {
    batch: &'a mut Batch,
    frame: Frame,
    mm: f32,
}

impl Dish<'_> {
    fn slice(&mut self, center: [f32; 3], size: [f32; 3], yaw: f32, tint: Tint) {
        self.batch.oriented_box(
            self.frame.point(Vec3::from_array(center) * self.mm),
            Vec3::from_array(size) * self.mm,
            self.frame.rot * Quat::from_rotation_y(yaw),
            tint,
        );
    }

    fn oval(&mut self, base: [f32; 3], radii: [f32; 2], height: f32, tint: Tint) {
        const SIDES: usize = 14;
        let center = self.frame.point(Vec3::from_array(base) * self.mm);
        let ring = |fraction: f32, y: f32| -> [Vec3; SIDES] {
            std::array::from_fn(|i| {
                let (z, x) = (-(i as f32) * std::f32::consts::TAU / SIDES as f32).sin_cos();
                center
                    + self.frame.rot
                        * Vec3::new(x * radii[0] * fraction, y * height, z * radii[1] * fraction)
                        * self.mm
            })
        };
        let lo = ring(1., 0.);
        let mid = ring(0.93, 0.66);
        let hi = ring(0.75, 1.);
        for i in 0..SIDES {
            let j = (i + 1) % SIDES;
            self.batch
                .face([lo[i], lo[j], mid[j], mid[i]], mul_tint(tint, 0.71));
            self.batch.face([mid[i], mid[j], hi[j], hi[i]], tint);
        }
        self.batch
            .triangle_fan_colors(&hi.map(|p| (p, tint)), Vec3::Y);
        let mut bottom = lo.map(|p| (p, mul_tint(tint, 0.61)));
        bottom.reverse();
        self.batch.triangle_fan_colors(&bottom, Vec3::NEG_Y);
    }
}

pub(in crate::assembly_view::fittings) fn morsel(
    batch: &mut Batch,
    origin: Vec3,
    rot: Quat,
    item: ItemKind,
) {
    use ItemKind::*;
    let tint = match item {
        Egg | PreparedBreakfast => [1., 0.65, 0.10],
        Apple | Preserves => [0.78, 0.12, 0.06],
        SaladGreens => [0.32, 0.59, 0.10],
        Ham | Meat | FishFillet => [0.7, 0.33, 0.18],
        Milk => [0.96, 0.95, 0.88],
        _ => [0.76, 0.51, 0.23],
    };
    let mut bite = Dish {
        batch,
        frame: Frame { origin, rot },
        mm: MM,
    };
    bite.oval([0.; 3], [8.; 2], 11., color(tint, 1.));
}

pub(super) fn dish(
    batch: &mut Batch,
    frame: Frame,
    radius: f32,
    item: ItemKind,
    heat: f32,
    portion: f32,
) {
    use ItemKind::*;
    let mut food = Dish {
        batch,
        frame,
        mm: radius / 68. * portion.sqrt(),
    };
    let brown = |raw, done| mix_color(raw, done, heat);
    match item {
        Egg | PreparedBreakfast => {
            let white = brown([0.93, 0.79, 0.47], [0.99, 0.96, 0.86]);
            food.oval([0., 0., 0.], [60., 48.], 4., white);
            food.oval([-10., 4., 3.], [23., 22.], 11., color([1., 0.61, 0.06], 1.));
            if item == PreparedBreakfast {
                for z in [-29., -13., 3.] {
                    food.slice(
                        [30., 7., z],
                        [16., 6., 10.],
                        -0.28,
                        color([0.31, 0.59, 0.14], 1.),
                    );
                }
            }
        }
        FishFillet | Meat | Ham => {
            let flesh = if item == FishFillet {
                brown([0.92, 0.43, 0.30], [1., 0.77, 0.56])
            } else {
                brown([0.81, 0.27, 0.24], [0.55, 0.31, 0.16])
            };
            food.oval([0.; 3], [59., 33.], 12., flesh);
            for x in [-30., -10., 10., 30.] {
                food.slice(
                    [x, 12., 0.],
                    [4., 2., 32.],
                    0.31,
                    mul_tint(flesh, 1. - 0.62 * heat),
                );
            }
        }
        Bacon => {
            for x in [-24., 0., 24.] {
                food.slice(
                    [x, 3., 0.],
                    [18., 6., 91.],
                    0.,
                    brown([0.97, 0.59, 0.54], [0.65, 0.26, 0.12]),
                );
                food.slice(
                    [x + 4., 6., 0.],
                    [4., 2., 90.],
                    0.,
                    brown([1., 0.89, 0.73], [0.94, 0.66, 0.24]),
                );
            }
        }
        PastaPack | Beans | Mushrooms | SaladGreens => {
            let (tint, size) = match item {
                PastaPack => ([1., 0.79, 0.29], [20., 6., 7.]),
                Beans => ([0.68, 0.23, 0.09], [13., 8., 8.]),
                Mushrooms => ([0.77, 0.59, 0.44], [18., 9., 16.]),
                _ => ([0.39, 0.69, 0.17], [20., 10., 19.]),
            };
            if matches!(item, PastaPack | Beans) {
                food.oval([0.; 3], [61.; 2], 21., mul_tint(color(tint, 1.), 0.72));
            }
            for i in 0..24 {
                let angle = i as f32 * 2.4;
                let radius = 10. * (i as f32 + 0.5).sqrt();
                let (s, c) = angle.sin_cos();
                let y = if matches!(item, PastaPack | Beans) {
                    21.
                } else {
                    0.
                };
                food.slice(
                    [c * radius, y + size[1] * 0.5, s * radius],
                    size,
                    angle * 0.6,
                    color(tint, 0.75 + 0.25 * c),
                );
            }
        }
        Apple | Orange => {
            let tint = if item == Apple {
                [0.78, 0.12, 0.06]
            } else {
                [1., 0.51, 0.03]
            };
            food.oval([0.; 3], [31.; 2], 54., color(tint, 1.));
            food.slice(
                [0., 58., 0.],
                [4., 10., 4.],
                0.,
                color([0.28, 0.19, 0.06], 1.),
            );
        }
        Milk => {
            food.oval([0.; 3], [33.; 2], 78., color([0.69, 0.86, 0.92], 1.));
            food.oval([0., 78., 0.], [29.; 2], 2., color([1., 0.99, 0.93], 1.));
        }
        _ => {
            let crust = brown([0.83, 0.58, 0.31], [0.64, 0.36, 0.12]);
            food.slice([0., 5., 0.], [90., 10., 84.], 0.17, crust);
            let middle = match item {
                Preserves => [0.66, 0.13, 0.14],
                ConvenienceSandwich => [0.48, 0.66, 0.14],
                PastryBox => [0.98, 0.74, 0.31],
                _ => [0.96, 0.77, 0.48],
            };
            food.slice([0., 11., 0.], [79., 3., 75.], 0.17, color(middle, 1.));
            if item == ConvenienceSandwich {
                food.slice([0., 18., 0.], [90., 10., 84.], 0.17, crust);
            }
        }
    }
}
