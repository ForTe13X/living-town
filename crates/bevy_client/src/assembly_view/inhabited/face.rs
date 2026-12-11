//! Procedural resident heads, layered over shared neck and pose geometry.

use super::{Batch, Clothes, Vec3, ink};
use std::f32::consts::TAU;

pub(super) enum HeadCover {
    Bare,
    WorkCap,
    KitchenCap,
}

const SCALP_TOP: f32 = 0.293;
const RING_SIDES: usize = 24;
type Tint = [f32; 4];

pub(super) fn mesh_with_zones(
    appearance: u64,
    age: u8,
    clothes: &Clothes,
    cover: HeadCover,
) -> (Batch, Vec<f32>) {
    let shape = Shape::new(appearance, age);
    let skin = ink(clothes.skin);
    let warm = blend(skin, ink([159, 88, 75]), 0.19);
    let hair = blend(
        ink(clothes.hair),
        ink([193, 187, 172]),
        shape.maturity * (0.44 + sample(appearance, 40) * 0.43),
    );
    let mut head = Batch::default();
    let mut zones = Vec::new();

    loft(&mut head, shape.rows.len(), RING_SIDES, |row, angle| {
        let [y, width, front, back] = shape.rows[row];
        let p = shape.section(y, width, front, back, angle);
        let cheek = 0.6 * falloff(p.y, 0.141, 0.057) * falloff(p.x.abs(), 0.071, 0.058);
        let tint = blend(skin, warm, cheek * angle.cos().max(0.));
        (p, tint)
    });
    zones.resize(head.positions.len(), 0.2);

    shape.features(&mut head, skin, warm, hair, appearance, &mut zones);
    let hair_start = head.positions.len();
    shape.hair(&mut head, hair, appearance, &cover);
    zones.resize(head.positions.len(), 0.8);
    let _ = hair_start;
    let cover_zone = match cover {
        HeadCover::WorkCap => 0.4,
        HeadCover::Bare | HeadCover::KitchenCap => 0.0,
    };
    shape.cover(&mut head, &cover, clothes);
    zones.resize(head.positions.len(), cover_zone);
    (head, zones)
}

struct Shape {
    /// Height, width radius, face radius, skull radius in metres from the neck.
    rows: [[f32; 4]; 13],
    maturity: f32,
    eye_spacing: f32,
    eye_height: f32,
    eye_tilt: f32,
}

impl Shape {
    fn new(appearance: u64, age: u8) -> Self {
        let maturity = ((f32::from(age) - 34.) / 42.).clamp(0., 1.);
        let youth = ((33. - f32::from(age)) / 15.).clamp(0., 1.);
        let jaw = 0.85 + sample(appearance, 4) * 0.30;
        let breadth = 0.91 + sample(appearance, 12) * 0.18;
        let depth = 0.90 + sample(appearance, 29) * 0.20;
        let mut rows = [
            [0.025, 0.052, 0.056, 0.049],
            [0.047, 0.065 * jaw, 0.072, 0.067],
            [0.069, 0.080 * jaw, 0.087, 0.075],
            [0.086, 0.086 * jaw, 0.088, 0.085],
            [0.109, 0.093 * jaw, 0.089, 0.093],
            [0.132, 0.097 * breadth + 0.004 * youth, 0.093, 0.101],
            [0.154, 0.105 * breadth, 0.095, 0.108],
            [0.181, 0.107 * breadth, 0.094, 0.112],
            [0.202, 0.107 * breadth, 0.099, 0.112],
            [0.231, 0.103 * breadth, 0.094, 0.108],
            [0.255, 0.092 * breadth, 0.083, 0.095],
            [0.277, 0.067 * breadth, 0.058, 0.071],
            [SCALP_TOP, 0.027, 0.028, 0.036],
        ];
        for row in &mut rows {
            row[2] *= depth;
            row[3] *= depth;
        }
        Self {
            rows,
            maturity,
            eye_spacing: 0.040 + 0.008 * sample(appearance, 16),
            eye_height: 0.173 + 0.016 * sample(appearance, 55),
            eye_tilt: (sample(appearance, 57) - 0.5) * 0.44,
        }
    }

    fn section(&self, y: f32, width: f32, front: f32, back: f32, angle: f32) -> Vec3 {
        let (sine, cosine) = angle.sin_cos();
        let x = width * sine;
        let z = if cosine >= 0. {
            self.features_depth(x, y, front, cosine)
        } else {
            back * cosine
        };
        Vec3::new(x, y, z - 0.004)
    }

    fn scalp(&self, y: f32, angle: f32) -> Vec3 {
        let [width, front, back] = self.dimensions(y);
        self.section(y, width, front, back, angle)
    }

    fn dimensions(&self, y: f32) -> [f32; 3] {
        let Some(pair) = self.rows.windows(2).find(|pair| y <= pair[1][0]) else {
            let [_, width, front, back] = self.rows[self.rows.len() - 1];
            return [width, front, back];
        };
        let t = ((y - pair[0][0]) / (pair[1][0] - pair[0][0])).clamp(0., 1.);
        std::array::from_fn(|i| pair[0][i + 1] * (1. - t) + pair[1][i + 1] * t)
    }

    fn front(&self, x: f32, y: f32) -> f32 {
        let [width, front, _] = self.dimensions(y);
        let cosine = (1. - (x / width).powi(2)).max(0.).sqrt();
        self.features_depth(x, y, front, cosine) - 0.004
    }

    fn features_depth(&self, x: f32, y: f32, depth: f32, cosine: f32) -> f32 {
        let eye_x = (x.abs() - self.eye_spacing).abs();
        let sockets = falloff(y, self.eye_height, 0.025) * falloff(eye_x, 0., 0.031);
        let cheeks = falloff(y, 0.131, 0.034) * falloff(x.abs(), 0.064, 0.039);
        let center = 1. - x.abs() / 0.13;
        let nose = falloff(y, 0.137, 0.050) * falloff(x, 0., 0.023);
        depth * cosine.powf(0.72) - 0.010 * sockets + 0.029 * nose + 0.006 * cheeks
            - self.maturity * 0.007 * cheeks * center
    }

    fn features(
        &self,
        m: &mut Batch,
        skin: Tint,
        warm: Tint,
        hair: Tint,
        appearance: u64,
        zones: &mut Vec<f32>,
    ) {
        let shadow = blend(skin, ink([51, 30, 27]), 0.62);
        let eyelid = blend(warm, hair, 0.36);
        let iris = ink([[79, 57, 43], [77, 103, 98], [111, 100, 56], [75, 84, 106]]
            [((appearance >> 49) & 3) as usize]);
        let lip = blend(warm, ink([139, 72, 65]), 0.51);
        for side in [-1., 1.] {
            let x = side * self.eye_spacing;
            let y = self.eye_height;
            let tilt = side * self.eye_tilt;
            let eye = |u, v| [x + u, y + v + tilt * u];
            self.patch(m, eye(0., 0.), [0.023, 0.0096], tilt, 0.004, eyelid);
            self.patch(
                m,
                eye(0., 0.),
                [0.020, 0.0069],
                tilt,
                0.006,
                ink([196, 181, 162]),
            );
            self.patch(m, eye(0.0005, 0.), [0.0074, 0.0068], 0., 0.008, iris);
            self.patch(
                m,
                eye(0.0005, 0.),
                [0.0036, 0.0044],
                0.,
                0.010,
                ink([43, 35, 29]),
            );
            self.patch(
                m,
                eye(0.0017, 0.0017),
                [0.0019, 0.0016],
                0.,
                0.012,
                ink([232, 217, 192]),
            );
            zones.resize(m.positions.len(), 0.0);
            self.patch(
                m,
                eye(0., 0.021),
                [0.0225, 0.0044],
                tilt + side * 0.11,
                0.0045,
                blend(hair, ink([52, 42, 36]), 0.35),
            );
            zones.resize(m.positions.len(), 0.8);
            self.patch(
                m,
                [side * 0.014, 0.116],
                [0.0065, 0.0026],
                side * 0.28,
                0.0035,
                shadow,
            );
            if self.maturity > 0.20 {
                let color = blend(skin, eyelid, self.maturity * 0.43);
                self.patch(
                    m,
                    eye(side * 0.004, -0.015),
                    [0.022, 0.0022],
                    tilt,
                    0.0025,
                    color,
                );
                let fold_x = side * (0.036 + 0.005 * self.maturity);
                self.patch(
                    m,
                    [fold_x, 0.105],
                    [0.004, 0.018],
                    -side * 0.49,
                    0.0027,
                    color,
                );
            }
            let ear_x = side * self.dimensions(0.138)[0] * 0.96;
            zones.resize(m.positions.len(), 0.2);
            loft(m, 5, 10, |row, angle| {
                let shape = [0.31, 0.80, 1.0, 0.91, 0.38][row];
                let y = 0.097 + row as f32 * 0.018 - self.maturity * 0.005;
                let center = Vec3::new(ear_x - side * 0.007, y, -0.009);
                let offset = Vec3::new(0.026 * angle.sin(), 0., 0.022 * angle.cos()) * shape;
                (center + offset, blend(skin, warm, 0.68))
            });
            zones.resize(m.positions.len(), 0.2);
        }
        let width = 0.027 + sample(appearance, 59) * 0.009;
        self.patch(m, [0., 0.086], [width, 0.008], 0., 0.004, lip);
        self.patch(
            m,
            [0., 0.088],
            [width, 0.0029],
            0.,
            0.006,
            blend(lip, shadow, 0.56),
        );
        self.patch(
            m,
            [0., 0.083],
            [width * 0.69, 0.0031],
            0.,
            0.006,
            blend(lip, skin, 0.26),
        );
        zones.resize(m.positions.len(), 0.2);
        // Subtle beard/stubble tint band on ~25% of mature residents (hair zone).
        if (appearance >> 45) & 3 == 1 && self.maturity > 0.0 {
            let beard_y = 0.068;
            self.patch(
                m,
                [0., beard_y],
                [0.048, 0.024],
                0.,
                0.0035,
                blend(hair, ink([64, 54, 46]), 0.32),
            );
            zones.resize(m.positions.len(), 0.8);
        }
        // Subtle dark-rimmed eyeglasses on ~25% of residents for readable silhouette variety.
        if (appearance >> 47) & 3 == 2 {
            let frame = ink([44, 46, 52]);
            let y = self.eye_height;
            let z = self.front(self.eye_spacing, y) + 0.015;
            for side in [-1., 1.] {
                let cx = side * self.eye_spacing;
                m.box_at(
                    Vec3::new(cx, y + 0.013, z),
                    Vec3::new(0.044, 0.0045, 0.006),
                    frame,
                );
                m.box_at(
                    Vec3::new(cx, y - 0.012, z),
                    Vec3::new(0.042, 0.004, 0.006),
                    frame,
                );
                m.box_at(
                    Vec3::new(cx + side * 0.021, y, z),
                    Vec3::new(0.004, 0.026, 0.006),
                    frame,
                );
                m.box_at(
                    Vec3::new(cx - side * 0.020, y, z),
                    Vec3::new(0.004, 0.024, 0.006),
                    frame,
                );
            }
            m.box_at(
                Vec3::new(0.0, y + 0.005, z + 0.001),
                Vec3::new(self.eye_spacing * 0.8, 0.004, 0.005),
                frame,
            );
            zones.resize(m.positions.len(), 0.0);
        }
    }

    fn patch(
        &self,
        m: &mut Batch,
        center: [f32; 2],
        size: [f32; 2],
        tilt: f32,
        rise: f32,
        color: Tint,
    ) {
        // Project small feature meshes back onto the same proportions as the face.
        let [x, y] = center;
        let first = m.positions.len() as u32;
        vertex(
            m,
            Vec3::new(x, y, self.front(x, y) + rise + 0.002),
            Vec3::Z,
            color,
        );
        const SIDES: u32 = 10;
        for k in 0..SIDES {
            let angle = TAU * k as f32 / SIDES as f32;
            let u = size[0] * angle.cos();
            let v = size[1] * angle.sin() + u * tilt;
            let px = x + u;
            let py = y + v;
            let normal = Vec3::new(x * 5.0, 0., 1.).normalize();
            vertex(
                m,
                Vec3::new(px, py, self.front(px, py) + rise),
                normal,
                color,
            );
            m.indices
                .extend([first, first + 1 + k, first + 1 + (k + 1) % SIDES]);
        }
    }

    fn hair(&self, m: &mut Batch, tint: Tint, appearance: u64, cover: &HeadCover) {
        let style = ((appearance >> 35) % 6) as usize;
        let [temple, nape, fringe, crown]: [f32; 4] = [
            [0.192, 0.176, 0.240, 0.011], // tapered
            [0.174, 0.151, 0.221, 0.025], // parted
            [0.181, 0.165, 0.224, 0.026], // wavy
            [0.198, 0.186, 0.242, 0.004], // close crop
            [0.126, 0.096, 0.224, 0.018], // bob
            [0.174, 0.136, 0.239, 0.011], // tied
        ][style];
        let temple = match cover {
            HeadCover::Bare => temple,
            _ => temple.max(0.176),
        };
        let sweep = if appearance & 8 == 0 { -1. } else { 1. };
        let highlight = ink([204, 187, 164]);
        loft(m, 9, RING_SIDES, |row, angle| {
            let (sine, cosine) = angle.sin_cos();
            let front = cosine.max(0.).powf(2.3);
            let back = (-cosine).max(0.);
            let part = if style == 1 || style == 2 {
                0.023 * sine * sweep
            } else {
                0.
            };
            let hairline = temple
                + front * (fringe - temple + part)
                + back * (nape - temple)
                + self.maturity * 0.015 * front * sine.abs();
            let u = row as f32 / 8.;
            let y = hairline + (SCALP_TOP - hairline) * u;
            let mut p = self.scalp(y, angle);
            let wave = if style == 2 {
                (angle * 7. + u * 5.).sin() * 0.005
            } else {
                0.
            };
            let bulk = if style == 3 {
                0.003
            } else {
                0.009 + 0.005 * (1. - u)
            };
            let edge = (u * 6.).min(1.);
            p += Vec3::new(sine, 0., cosine) * (0.001 + (bulk + wave) * edge);
            p.y += crown * u.powi(4);
            let strands = 0.08
                + 0.08 * (angle * 7. + u * 4. * sweep).cos()
                + self.maturity * 0.15 * sine.abs() * (1. - u);
            (p, blend(tint, highlight, strands))
        });
        if style == 5 && matches!(cover, HeadCover::Bare) {
            loft(m, 6, 12, |row, angle| {
                let [y, width, depth] = [
                    [0.088, 0.028, 0.025],
                    [0.113, 0.052, 0.045],
                    [0.152, 0.057, 0.050],
                    [0.182, 0.051, 0.047],
                    [0.201, 0.043, 0.048],
                    [0.217, 0.021, 0.029],
                ][row];
                let z = -0.126 - 0.029 * (5 - row) as f32 / 5.;
                (
                    Vec3::new(width * angle.sin(), y, z + depth * angle.cos()),
                    tint,
                )
            });
        }
    }

    fn cover(&self, m: &mut Batch, cover: &HeadCover, clothes: &Clothes) {
        let (tint, rows): (Tint, [[f32; 2]; 5]) = match cover {
            HeadCover::Bare => return,
            HeadCover::WorkCap => (
                blend(ink(clothes.shirt), ink(clothes.trousers), 0.61),
                [
                    [0.229, 0.012],
                    [0.246, 0.015],
                    [0.277, 0.025],
                    [0.307, 0.016],
                    [0.321, 0.0],
                ],
            ),
            HeadCover::KitchenCap => (
                ink([222, 213, 185]),
                [
                    [0.229, 0.012],
                    [0.248, 0.015],
                    [0.282, 0.028],
                    [0.322, 0.049],
                    [0.350, 0.033],
                ],
            ),
        };
        loft(m, rows.len(), 20, |row, angle| {
            let [y, ease] = rows[row];
            let (sine, cosine) = angle.sin_cos();
            let [width, front, back] = self.dimensions(y.min(0.273));
            let dark = if row == 0 { 0.19 } else { 0. };
            (
                Vec3::new(
                    (width + ease) * sine,
                    y,
                    ((front + back) * 0.5 + ease) * cosine - 0.003,
                ),
                blend(tint, ink([66, 62, 55]), dark),
            )
        });
        if matches!(cover, HeadCover::WorkCap) {
            loft(m, 4, 16, |row, angle| {
                let [y, half_width, half_depth] = [
                    [0.223, 0.095, 0.072],
                    [0.230, 0.105, 0.080],
                    [0.236, 0.103, 0.079],
                    [0.240, 0.088, 0.069],
                ][row];
                let p = Vec3::new(
                    half_width * angle.sin(),
                    y,
                    0.080 + half_depth * angle.cos(),
                );
                (p, blend(tint, ink([38, 41, 39]), 0.22))
            });
        }
    }
}

fn vertex(m: &mut Batch, p: Vec3, normal: Vec3, color: Tint) {
    m.positions.push(p.to_array());
    m.normals.push(normal.to_array());
    m.colors.push(color);
}

fn loft(m: &mut Batch, rows: usize, sides: usize, sample: impl Fn(usize, f32) -> (Vec3, Tint)) {
    let first = m.positions.len();
    let index = |row, side| first + row * sides + side;
    for row in 0..rows {
        for side in 0..sides {
            let angle = TAU * side as f32 / sides as f32;
            let (p, tint) = sample(row, angle);
            vertex(m, p, Vec3::ZERO, tint);
        }
    }
    for row in 0..rows {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let before = (side + sides - 1) % sides;
            let point = |row, side| Vec3::from_array(m.positions[index(row, side)]);
            let across = point(row, next) - point(row, before);
            let up = point((row + 1).min(rows - 1), side) - point(row.saturating_sub(1), side);
            let a = index(row, side);
            m.normals[a] = across.cross(up).normalize_or_zero().to_array();
            if row + 1 < rows {
                let [a, b, c, d] = [
                    a,
                    index(row, next),
                    index(row + 1, next),
                    index(row + 1, side),
                ]
                .map(|i| i as u32);
                m.indices.extend([a, b, c, a, c, d]);
            }
        }
    }
    for row in [0, rows - 1] {
        let cap = m.positions.len() as u32;
        let normal = if row == 0 { Vec3::NEG_Y } else { Vec3::Y };
        for side in 0..sides {
            let i = index(row, side);
            vertex(m, Vec3::from_array(m.positions[i]), normal, m.colors[i]);
        }
        for side in 1..sides as u32 - 1 {
            let (a, b) = (cap + side, cap + side + 1);
            let corners = if row == 0 { [cap, b, a] } else { [cap, a, b] };
            m.indices.extend(corners);
        }
    }
}

fn blend(low: Tint, high: Tint, amount: f32) -> Tint {
    std::array::from_fn(|i| low[i] * (1. - amount) + high[i] * amount)
}

fn falloff(value: f32, at: f32, width: f32) -> f32 {
    let t = (1. - ((value - at) / width).abs()).max(0.);
    t * t * (3. - 2. * t)
}

fn sample(appearance: u64, shift: u32) -> f32 {
    ((appearance >> shift) & 31) as f32 / 31.
}

#[cfg(test)]
mod tests {
    use super::super::InteriorUse;
    use super::*;

    fn mesh(appearance: u64, age: u8, clothes: &Clothes, cover: HeadCover) -> Batch {
        mesh_with_zones(appearance, age, clothes, cover).0
    }

    #[test]
    fn age_shapes_resident_faces_without_moving_the_neck() {
        let appearance = 0x7219_9134_abcd_4321;
        let clothes = Clothes::fitted(appearance, InteriorUse::Domestic, false);
        let young = mesh(appearance, 20, &clothes, HeadCover::Bare);
        let old = mesh(appearance, 76, &clothes, HeadCover::Bare);
        let same = mesh(appearance, 76, &clothes, HeadCover::Bare);
        assert_eq!(young.positions[..RING_SIDES], old.positions[..RING_SIDES]);
        assert_ne!(young.positions, old.positions);
        assert_ne!(young.colors, old.colors);
        assert_eq!(old.positions, same.positions);
        assert_eq!(old.colors, same.colors);

        for m in [old, mesh(appearance, 76, &clothes, HeadCover::KitchenCap)] {
            assert_eq!(m.positions.len(), m.normals.len());
            assert_eq!(m.positions.len(), m.colors.len());
            assert!(m.positions.len() < 1600);
            assert!(m.indices.iter().all(|i| (*i as usize) < m.positions.len()));
            assert!(
                m.normals
                    .iter()
                    .all(|n| Vec3::from_array(*n).is_normalized())
            );
        }
    }
}
