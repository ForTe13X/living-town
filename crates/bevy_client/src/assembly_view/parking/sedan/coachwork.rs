//! Common platform for generated street cars, in metres. +Z is the nose, +X the driver's side.
//! Sections are shared by the roof-off and closed models. No authored world positions.
use super::{AXLE, RADIUS};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use worldgen::regional::ParkedBody;

type Tint = [u8; 3];
const WHITE: Tint = [255; 3];
const TRIM: Tint = [34, 39, 46];
const SEAL: Tint = [15, 18, 22];
const SILVER: Tint = [204, 216, 228];
const SATIN: Tint = [119, 131, 146];
const LEATHER: Tint = [96, 68, 52];
const STITCH: Tint = [175, 135, 91];

#[derive(Default)]
pub(super) struct Panels {
    vertices: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Panels {
    /// Author both flanks with the same profile. Flip winding on the mirrored side.
    fn quad(&mut self, mut points: [Vec3; 4], outside: Vec3, tint: Tint) {
        let mut normal = (points[2] - points[0])
            .cross(points[3] - points[1])
            .normalize();
        if normal.dot(outside) < 0.0 {
            points.swap(1, 3);
            normal = -normal;
        }
        let color = Color::srgb_u8(tint[0], tint[1], tint[2])
            .to_linear()
            .to_f32_array();
        let i = self.vertices.len() as u32;
        let u = points[1].distance(points[0]);
        let v = points[3].distance(points[0]);
        self.vertices.extend(points.map(|p| p.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.colors.extend([color; 4]);
        self.uv.extend([[0., 0.], [u, 0.], [u, v], [0., v]]);
        self.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    fn block(&mut self, center: Vec3, size: Vec3, tint: Tint) {
        self.oriented(center, size, Quat::IDENTITY, tint);
    }

    fn oriented(&mut self, center: Vec3, size: Vec3, rot: Quat, tint: Tint) {
        let half = size * 0.5;
        for (n, u, v) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::Z, Vec3::X, Vec3::Y),
        ] {
            for sign in [-1., 1.] {
                let c = center + rot * (n * half * sign);
                let a = rot * (u * half);
                let b = rot * (v * half);
                self.quad(
                    [c - a - b, c + a - b, c + a + b, c - a + b],
                    rot * n * sign,
                    tint,
                );
            }
        }
    }

    fn strip(&mut self, a: Vec3, b: Vec3, thickness: f32, tint: Tint) {
        self.oriented(
            (a + b) * 0.5,
            Vec3::new(thickness, thickness, a.distance(b)),
            Quat::from_rotation_arc(Vec3::Z, (b - a).normalize()),
            tint,
        );
    }

    pub(super) fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.vertices);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}

#[derive(Default)]
pub(super) struct Coachwork {
    pub paint: Panels,
    pub bright: Panels,
    pub trim: Panels,
    pub seats: Panels,
    pub roof: Panels,
    pub surround: Panels,
    pub glass: Panels,
    pub headlights: Panels,
    pub running: Panels,
    pub stop: Panels,
}

const DECK: f32 = 0.942;
const REAR: f32 = -2.38;
const FRONT: f32 = 2.36;
const REAR_GLASS: f32 = -1.52;
const SCREEN: f32 = 1.24;

fn width(z: f32) -> f32 {
    let taper = ((z.abs() - 1.87) / 0.51).clamp(0., 1.);
    0.938 - 0.082 * taper * taper - 0.017 * (z * 1.08).cos()
}

fn belt(z: f32) -> f32 {
    DECK - 0.142 * ((z - SCREEN).max(0.) / (FRONT - SCREEN)).powi(2)
        + 0.051 * ((REAR_GLASS - z).max(0.) / (REAR_GLASS - REAR))
}

fn section(z: f32, side: f32) -> [Vec3; 7] {
    let w = width(z);
    let edge = belt(z);
    let dist = (z.abs() - AXLE).abs();
    let sill = if dist <= 0.405 {
        RADIUS + (0.405_f32.powi(2) - dist * dist).max(0.).sqrt()
    } else {
        0.184
    };
    [
        (w - 0.058, sill),
        (w - 0.025, sill + 0.026),
        (w - 0.004, sill.lerp(edge, 0.55)),
        (w, edge - 0.065),
        (w - 0.009, edge - 0.028),
        (w - 0.038, edge - 0.006),
        (w - 0.105, edge + 0.014),
    ]
    .map(|(x, y)| Vec3::new(x * side, y, z))
}

impl Coachwork {
    pub(super) fn build(body: ParkedBody) -> Self {
        let mut car = Self::default();
        car.shell();
        car.greenhouse(body);
        car.cabin(body);
        car.fascias();
        car
    }

    fn shell(&mut self) {
        // Break the loft at the wheel arches, deck joins, sills and tapered ends.
        let mut cuts = vec![
            REAR, -2.32, -2.22, -2.05, -1.91, REAR_GLASS, -0.90, -0.25, 0.0, 0.55, 0.95, SCREEN,
            1.92, 2.08, 2.23, 2.32, FRONT,
        ];
        for z in [-AXLE, AXLE] {
            cuts.extend([z - 0.41, z + 0.41]);
            for i in 0..=18 {
                cuts.push(z + 0.4049 * (std::f32::consts::PI * i as f32 / 18.).cos());
            }
        }
        cuts.sort_by(f32::total_cmp);
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            for side in [-1., 1.] {
                let p = section(a, side);
                let q = section(b, side);
                let flank = Vec3::X * side;
                for k in 0..6 {
                    let shade = [162, 220, 255, 239, 249, 255][k];
                    self.paint.quad(
                        [p[k], q[k], q[k + 1], p[k + 1]],
                        flank + Vec3::Y * if k >= 4 { 0.65 } else { 0.0 },
                        [shade; 3],
                    );
                }
                // Return inside the wheel well. No solid box behind the turning tires.
                let inside = |v: Vec3| Vec3::new(0.59 * side, v.y, v.z);
                self.trim
                    .quad([p[0], q[0], inside(q[0]), inside(p[0])], Vec3::NEG_Y, SEAL);
                if a >= SCREEN || b <= REAR_GLASS {
                    let ridge = |v: Vec3| Vec3::new(0., v.y + 0.020, v.z);
                    self.paint
                        .quad([p[6], q[6], ridge(q[6]), ridge(p[6])], Vec3::Y, WHITE);
                } else {
                    let sill = |v: Vec3| Vec3::new(0.80 * side, 0.944, v.z);
                    self.trim
                        .quad([p[6], q[6], sill(q[6]), sill(p[6])], Vec3::Y, TRIM);
                }
                // A narrow rolled crease runs all the way from headlamp to tail.
                let t = flank * 0.003;
                self.bright.quad(
                    [
                        p[3] + t,
                        q[3] + t,
                        q[3] + t + Vec3::Y * 0.009,
                        p[3] + t + Vec3::Y * 0.009,
                    ],
                    flank,
                    SATIN,
                );
            }
        }
        self.trim
            .block(Vec3::new(0., 0.27, 0.), Vec3::new(1.24, 0.18, 4.55), SEAL);
        for s in [-1., 1.] {
            self.trim.block(
                Vec3::new(0.885 * s, 0.208, 0.),
                Vec3::new(0.081, 0.071, 2.03),
                TRIM,
            );
            self.bright.block(
                Vec3::new(0.922 * s, 0.244, 0.),
                Vec3::new(0.014, 0.012, 2.0),
                SILVER,
            );
            for z in [-1.00, -0.235, 0.988] {
                let x = s * width(z);
                self.trim.strip(
                    Vec3::new(x - 0.027 * s, 0.245, z),
                    Vec3::new(x + 0.005 * s, 0.867, z),
                    0.011,
                    SEAL,
                );
            }
            for z in [-0.85, -0.073] {
                let pt = Vec3::new(s * width(z), 0.795, z);
                self.trim.block(pt, Vec3::new(0.026, 0.044, 0.198), SEAL);
                self.bright.block(
                    pt + Vec3::new(0.016 * s, 0.011, 0.),
                    Vec3::new(0.028, 0.022, 0.167),
                    SILVER,
                );
            }
            self.trim.strip(
                Vec3::new(0.835 * s, 0.975, 0.85),
                Vec3::new(1.00 * s, 1.045, 0.82),
                0.042,
                TRIM,
            );
            self.paint.oriented(
                Vec3::new(1.041 * s, 1.076, 0.827),
                Vec3::new(0.205, 0.101, 0.115),
                Quat::from_rotation_y(-s * 0.18),
                WHITE,
            );
            self.bright.oriented(
                Vec3::new(1.055 * s, 1.076, 0.767),
                Vec3::new(0.17, 0.078, 0.015),
                Quat::from_rotation_y(-s * 0.18),
                SATIN,
            );
        }
    }

    fn greenhouse(&mut self, body: ParkedBody) {
        // Rear and front roof edges, eaves height and half-width. The axles,
        // door sills and driver reference point stay fixed across the family.
        let (rear, back, front, height, half) = match body {
            ParkedBody::Sedan => (REAR_GLASS, -0.855, 0.564, 1.423, 0.687),
            ParkedBody::Wagon => (-2.245, -1.955, 0.584, 1.535, 0.731),
            ParkedBody::CargoVan => (-2.274, -2.150, 0.728, 1.918, 0.785),
            ParkedBody::Compact => (-2.079, -1.403, 0.501, 1.458, 0.673),
        };
        let van = body == ParkedBody::CargoVan;
        // Raked windscreens, two separate pillar-framed side lights, a shallow
        // crowned roof and a weather seal. All lift together in the cutaway.
        for s in [-1., 1.] {
            let low = |z: f32| Vec3::new(0.828 * s, belt(z) + 0.012, z);
            let high = |z: f32| Vec3::new(half * s, height, z);
            let (a, b, c, d) = (low(rear), high(back), high(front), low(SCREEN));
            let (p, q) = if van {
                (low(-0.27), high(-0.27))
            } else {
                (low(rear + 0.268), high(back + 0.163))
            };
            self.glass.quad([p, q, c, d], Vec3::X * s, WHITE);
            self.roof.quad([a, b, q, p], Vec3::X * s, WHITE);
            self.roof.strip(a, b, 0.066, WHITE);
            self.roof.strip(c, d, 0.054, WHITE);
            self.surround.strip(low(-0.235), high(-0.222), 0.066, TRIM);
            self.surround.strip(p, q, 0.028, TRIM);
            if body == ParkedBody::Wagon {
                self.surround.strip(low(-1.29), high(-1.23), 0.051, TRIM);
                for z in [-1.595, 0.229] {
                    self.surround.block(
                        Vec3::new(s * 0.538, height + 0.055, z),
                        Vec3::new(0.073, 0.098, 0.127),
                        TRIM,
                    );
                }
                self.surround.block(
                    Vec3::new(s * 0.538, height + 0.106, -0.683),
                    Vec3::new(0.056, 0.046, 2.059),
                    SATIN,
                );
            }
            self.surround.strip(a, d, 0.037, TRIM);
            self.bright
                .strip(a - Vec3::Y * 0.011, d - Vec3::Y * 0.011, 0.016, SILVER);
            self.roof.strip(b, c, 0.052, WHITE);
            self.surround
                .strip(b - Vec3::Y * 0.024, c - Vec3::Y * 0.024, 0.022, SEAL);
            for (lo, hi, out) in [(a, b, Vec3::NEG_Z), (d, c, Vec3::Z)] {
                self.glass
                    .quad([lo, hi, hi.with_x(0.), lo.with_x(0.)], out, WHITE);
                self.surround.strip(lo, lo.with_x(0.), 0.038, TRIM);
            }
            let crown = |x: f32, z: f32| {
                Vec3::new(
                    x * s,
                    height + 0.061
                        - 0.040 * (x / half).powi(2)
                        - 0.023 * (2. * (z - back) / (front - back) - 1.).powi(2),
                    z,
                )
            };
            for xs in [0., 0.36, 0.59, half].windows(2) {
                for zs in [
                    back,
                    back + 0.15,
                    (front + back) * 0.5,
                    front - 0.139,
                    front,
                ]
                .windows(2)
                {
                    let [p, q, r, t] = [
                        crown(xs[0], zs[0]),
                        crown(xs[1], zs[0]),
                        crown(xs[1], zs[1]),
                        crown(xs[0], zs[1]),
                    ];
                    self.roof.quad([p, q, r, t], Vec3::Y, WHITE);
                }
            }
            for z in [back, front] {
                self.roof.strip(high(z), crown(0., z), 0.052, WHITE);
            }
        }
        let low = Vec3::new(0., belt(rear) + 0.012, rear);
        let high = Vec3::new(0., height, back);
        if van {
            self.roof.strip(low, high, 0.055, WHITE);
            self.surround.block(
                Vec3::new(0., 1.17, -0.344),
                Vec3::new(1.56, 1.38, 0.045),
                TRIM,
            );
        } else if body == ParkedBody::Compact {
            self.roof.block(
                high + Vec3::new(0., 0.04, -0.053),
                Vec3::new(1.382, 0.052, 0.176),
                WHITE,
            );
        }
        let third = low + Vec3::new(0., 0.036, 0.086);
        self.trim.block(third, Vec3::new(0.436, 0.071, 0.091), SEAL);
        self.stop.block(
            third - Vec3::Z * 0.049,
            Vec3::new(0.403, 0.038, 0.008),
            WHITE,
        );
        // Rear defroster filaments are just inside the glass.
        for i in 1..=7 {
            let t = i as f32 / 8.;
            self.surround.block(
                low.lerp(high, t) + Vec3::Z * 0.008,
                Vec3::new(1.50 - 0.225 * t, 0.003, 0.003),
                [102, 68, 47],
            );
        }
    }

    fn cabin(&mut self, body: ParkedBody) {
        self.trim.block(
            Vec3::new(0., 0.305, -0.14),
            Vec3::new(1.61, 0.07, 2.80),
            SEAL,
        );
        for (z, depth) in [(-1.265, 0.52), (1.02, 0.45)] {
            self.trim.block(
                Vec3::new(0., 0.645, z),
                Vec3::new(1.625, 0.615, depth),
                TRIM,
            );
        }
        // Console, shifter and instrument bar. Driver's seat is on the +X side.
        self.trim.block(
            Vec3::new(0., 0.471, 0.23),
            Vec3::new(0.22, 0.24, 1.15),
            TRIM,
        );
        self.seats.block(
            Vec3::new(0., 0.625, -0.11),
            Vec3::new(0.214, 0.076, 0.42),
            LEATHER,
        );
        self.bright.block(
            Vec3::new(0., 0.658, 0.373),
            Vec3::new(0.036, 0.15, 0.041),
            SATIN,
        );
        self.trim.block(
            Vec3::new(0., 0.744, 0.373),
            Vec3::new(0.082, 0.07, 0.08),
            SEAL,
        );
        self.trim.block(
            Vec3::new(0., 0.849, 0.752),
            Vec3::new(1.58, 0.187, 0.265),
            TRIM,
        );
        self.bright.block(
            Vec3::new(0., 0.819, 0.616),
            Vec3::new(1.553, 0.017, 0.015),
            SATIN,
        );
        for x in [0.33, 0.51] {
            self.trim.block(
                Vec3::new(x, 0.902, 0.633),
                Vec3::new(0.181, 0.173, 0.111),
                SEAL,
            );
            self.bright.strip(
                Vec3::new(x, 0.891, 0.574),
                Vec3::new(x - 0.035, 0.929, 0.574),
                0.007,
                SILVER,
            );
        }
        let hub = Vec3::new(0.42, 0.823, 0.407);
        let rim = |i: f32| {
            let (s, c) = (i * std::f32::consts::TAU / 24.).sin_cos();
            hub + Vec3::new(0.172 * c, 0.156 * s, 0.073 * s)
        };
        for i in 0..24 {
            self.trim
                .strip(rim(i as f32), rim((i + 1) as f32), 0.027, SEAL);
        }
        for i in [0., 12., 18.] {
            self.bright.strip(hub, rim(i), 0.027, SATIN);
        }
        self.trim.block(hub, Vec3::new(0.131, 0.082, 0.086), TRIM);
        self.trim
            .strip(hub, Vec3::new(0.42, 0.73, 0.825), 0.088, SEAL);
        for s in [-1., 1.] {
            self.seats.block(
                Vec3::new(0.812 * s, 0.635, -0.09),
                Vec3::new(0.092, 0.60, 2.36),
                LEATHER,
            );
            self.trim.block(
                Vec3::new(0.80 * s, 0.905, -0.135),
                Vec3::new(0.10, 0.083, 2.56),
                TRIM,
            );
            for z in [-0.746, 0.09] {
                self.seats.block(
                    Vec3::new(0.739 * s, 0.679, z),
                    Vec3::new(0.075, 0.093, 0.43),
                    LEATHER,
                );
                self.bright.block(
                    Vec3::new(0.761 * s, 0.798, z + 0.131),
                    Vec3::new(0.027, 0.036, 0.146),
                    SILVER,
                );
            }
            for z in [-0.727, 0.049] {
                if body == ParkedBody::CargoVan && z < 0. {
                    continue;
                }
                let seat = Vec3::new(0.42 * s, 0., z);
                let rake = Quat::from_rotation_x(-0.15);
                let back = seat + Vec3::new(0., 0.723, -0.236);
                self.seats.block(
                    seat + Vec3::new(0., 0.422, 0.),
                    Vec3::new(0.524, 0.165, 0.524),
                    LEATHER,
                );
                self.seats
                    .oriented(back, Vec3::new(0.536, 0.542, 0.131), rake, LEATHER);
                for side in [-1., 1.] {
                    let bolster = back + Vec3::new(0.219 * side, 0., 0.059);
                    self.seats
                        .oriented(bolster, Vec3::new(0.085, 0.516, 0.127), rake, LEATHER);
                    self.seats.oriented(
                        bolster + Vec3::new(0., 0.009, 0.063),
                        Vec3::new(0.008, 0.5, 0.006),
                        rake,
                        STITCH,
                    );
                    self.bright.block(
                        back + Vec3::new(0.083 * side, 0.295, -0.047),
                        Vec3::new(0.014, 0.13, 0.014),
                        SILVER,
                    );
                }
                self.seats.oriented(
                    back + Vec3::new(0., 0.412, -0.043),
                    Vec3::new(0.291, 0.186, 0.116),
                    rake,
                    LEATHER,
                );
            }
        }
    }

    fn fascias(&mut self) {
        for (z, direction) in [(FRONT, 1.), (REAR, -1.)] {
            let (a, b) = (section(z, 1.), section(z, -1.));
            let out = Vec3::Z * direction;
            for i in 0..6 {
                self.paint
                    .quad([a[i], b[i], b[i + 1], a[i + 1]], out, WHITE);
            }
            self.paint.block(
                Vec3::new(0., belt(z) + 0.016, z - direction * 0.025),
                Vec3::new(1.506, 0.034, 0.05),
                WHITE,
            );
            let at = |x, y, d: f32| Vec3::new(x, y, z + direction * d);
            self.trim
                .block(at(0., 0.268, 0.021), Vec3::new(1.639, 0.15, 0.075), SEAL);
            self.paint.block(
                at(0., 0.423, 0.036),
                Vec3::new(1.712, 0.166, 0.089),
                [229; 3],
            );
            self.bright
                .block(at(0., 0.473, 0.083), Vec3::new(1.695, 0.023, 0.008), SILVER);
            self.trim
                .block(at(0., 0.525, 0.007), Vec3::new(1.681, 0.015, 0.017), TRIM);
        }
        // Deep rear panel with a rolled luggage edge and recessed plate.
        let back = |x, y, d| Vec3::new(x, y, REAR - d);
        self.trim
            .block(back(0., 0.733, 0.008), Vec3::new(1.653, 0.216, 0.026), SEAL);
        self.bright.block(
            back(0., 0.855, 0.017),
            Vec3::new(1.631, 0.019, 0.022),
            SATIN,
        );
        self.bright.block(
            back(0., 0.751, 0.023),
            Vec3::new(0.566, 0.168, 0.022),
            SATIN,
        );
        self.trim.block(
            back(0., 0.751, 0.036),
            Vec3::new(0.536, 0.144, 0.011),
            [224, 216, 181],
        );
        self.trim.block(
            back(-0.24, 0.751, 0.044),
            Vec3::new(0.045, 0.14, 0.006),
            [31, 62, 80],
        );
        self.paint.block(
            back(0., 0.988, 0.005),
            Vec3::new(1.494, 0.044, 0.057),
            WHITE,
        );
        for s in [-1., 1.] {
            self.bright.strip(
                back(0., 0.885, 0.017),
                back(0.075 * s, 0.932, 0.017),
                0.016,
                SILVER,
            );
            self.bright.strip(
                back(0.075 * s, 0.932, 0.017),
                back(0., 0.946, 0.017),
                0.016,
                SILVER,
            );
            self.trim.block(
                back(0.654 * s, 0.91, 0.005),
                Vec3::new(0.009, 0.121, 0.015),
                TRIM,
            );
            self.trim.strip(
                back(0.654 * s, 1.015, 0.),
                Vec3::new(0.742 * s, 0.962, REAR_GLASS),
                0.012,
                SEAL,
            );
            self.trim.block(
                back(0.669 * s, 0.267, 0.061),
                Vec3::new(0.237, 0.035, 0.009),
                [137, 20, 18],
            );
            // Ruby segments share one lens material. Recessed amber and reverse optics
            // stay dark during braking. The two bright bars wrap the lamp cluster.
            for y in [0.664, 0.804] {
                self.running.block(
                    back(0.585 * s, y, 0.038),
                    Vec3::new(0.454, 0.034, 0.047),
                    WHITE,
                );
            }
            self.running.block(
                back(0.791 * s, 0.734, 0.038),
                Vec3::new(0.043, 0.105, 0.047),
                WHITE,
            );
            for i in 0..5 {
                self.stop.block(
                    back((0.503 + 0.053 * i as f32) * s, 0.734, 0.036),
                    Vec3::new(0.044, 0.081, 0.046),
                    WHITE,
                );
            }
            self.bright.block(
                back(0.414 * s, 0.734, 0.031),
                Vec3::new(0.109, 0.077, 0.038),
                SILVER,
            );
            self.bright.block(
                back(0.834 * s, 0.734, 0.024),
                Vec3::new(0.034, 0.167, 0.06),
                [246, 121, 22],
            );
            let nose = |x: f32, y, d| Vec3::new(s * x, y, FRONT + d);
            self.trim.block(
                nose(0.611, 0.659, 0.018),
                Vec3::new(0.444, 0.207, 0.052),
                SEAL,
            );
            for x in [0.487, 0.666] {
                self.bright
                    .block(nose(x, 0.659, 0.04), Vec3::new(0.172, 0.17, 0.025), SILVER);
                self.headlights
                    .block(nose(x, 0.659, 0.054), Vec3::new(0.153, 0.147, 0.035), WHITE);
            }
            self.bright.block(
                nose(0.795, 0.659, 0.044),
                Vec3::new(0.056, 0.159, 0.032),
                [246, 126, 36],
            );
        }
        self.trim.block(
            Vec3::new(0., 0.664, FRONT + 0.023),
            Vec3::new(0.76, 0.252, 0.068),
            SEAL,
        );
        for i in 0..6 {
            self.bright.block(
                Vec3::new(0., 0.555 + i as f32 * 0.044, FRONT + 0.057),
                Vec3::new(0.724, 0.013, 0.025),
                SATIN,
            );
        }
        self.bright.block(
            back(-0.483, 0.189, 0.018),
            Vec3::new(0.149, 0.092, 0.20),
            SATIN,
        );
        self.trim.block(
            back(-0.483, 0.189, 0.12),
            Vec3::new(0.128, 0.076, 0.01),
            SEAL,
        );
    }
}

pub(super) fn wheel() -> (Panels, Panels) {
    // Revolve axial offset and radius about the hub. The wheel can then roll
    // about local X and steer about chassis Y without counter-rotating the rim.
    let mut rubber = Panels::default();
    let mut alloy = Panels::default();
    let ring = |i: usize, x: f32, r: f32| {
        let (s, c) = (std::f32::consts::TAU * i as f32 / 32.).sin_cos();
        Vec3::new(x, r * c, r * s)
    };
    for i in 0..32 {
        let lathe = |mesh: &mut Panels, profile: &[(f32, f32)], tint| {
            for pair in profile.windows(2) {
                let [(x0, r0), (x1, r1)] = [pair[0], pair[1]];
                let n = Vec3::X * (r0 - r1) + ring(i, 0., x1 - x0);
                mesh.quad(
                    [
                        ring(i, x0, r0),
                        ring(i + 1, x0, r0),
                        ring(i + 1, x1, r1),
                        ring(i, x1, r1),
                    ],
                    n,
                    tint,
                );
            }
        };
        lathe(
            &mut rubber,
            &[
                (-0.100, 0.185),
                (-0.114, 0.285),
                (-0.081, RADIUS),
                (0.081, RADIUS),
                (0.114, 0.291),
                (0.119, 0.249),
                (0.111, 0.202),
                (0.063, 0.191),
            ],
            TRIM,
        );
        lathe(
            &mut rubber,
            &[(0.117, 0.268), (0.12, 0.263), (0.118, 0.258)],
            [52, 56, 61],
        );
        lathe(
            &mut alloy,
            &[
                (0.09, 0.201),
                (0.119, 0.207),
                (0.128, 0.205),
                (0.128, 0.184),
                (0.06, 0.183),
            ],
            SILVER,
        );
        lathe(&mut alloy, &[(0.065, 0.182), (0.065, 0.028)], [54, 60, 65]);
        lathe(
            &mut alloy,
            &[(0.113, 0.064), (0.135, 0.048), (0.135, 0.009)],
            SATIN,
        );
    }
    for i in 0..8 {
        let rot = Quat::from_rotation_x(std::f32::consts::TAU * i as f32 / 8.);
        alloy.oriented(
            rot * Vec3::new(0.109, 0.116, 0.),
            Vec3::new(0.021, 0.148, 0.035),
            rot,
            SILVER,
        );
        alloy.oriented(
            rot * Vec3::new(0.136, 0.035, 0.),
            Vec3::new(0.008, 0.011, 0.011),
            rot,
            SEAL,
        );
    }
    alloy.block(
        Vec3::new(0.129, 0., 0.),
        Vec3::new(0.016, 0.033, 0.033),
        SILVER,
    );
    (rubber, alloy)
}

/// Ten reusable stamps. The number comes from the saved vehicle, independent
/// of where it happens to be parked. +X reads left when viewed from behind.
pub(super) fn plate_digit(value: usize) -> Panels {
    let mut ink = Panels::default();
    let segments = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f][value];
    for (i, (x, y)) in [
        (0., 2.),
        (-1., 1.),
        (-1., -1.),
        (0., -2.),
        (1., -1.),
        (1., 1.),
        (0., 0.),
    ]
    .into_iter()
    .enumerate()
    {
        if segments & (1 << i) != 0 {
            let (w, h) = if x == 0. {
                (0.045, 0.012)
            } else {
                (0.012, 0.042)
            };
            ink.block(
                Vec3::new(0.023 * x, 0.023 * y, 0.),
                Vec3::new(w, h, 0.003),
                SEAL,
            );
        }
    }
    ink
}

pub(super) fn stamp_position(place: usize) -> Vec3 {
    Vec3::new(-0.188 + place as f32 * 0.083, 0.751, REAR - 0.050)
}

#[cfg(test)]
mod tests {
    use super::super::TRACK;
    use super::*;

    fn verify(mesh: &Panels) {
        assert!(!mesh.vertices.is_empty());
        assert_eq!(mesh.normals.len(), mesh.vertices.len());
        assert_eq!(mesh.colors.len(), mesh.vertices.len());
        assert_eq!(mesh.uv.len(), mesh.vertices.len());
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(mesh.vertices[i as usize]));
            let normal = Vec3::from_array(mesh.normals[tri[0] as usize]);
            assert!(
                normal.is_normalized() && (b - a).cross(c - a).dot(normal) > 0.,
                "invalid winding {a} {b} {c} / {normal}"
            );
        }
    }

    #[test]
    fn all_parts_are_textured_non_degenerate_and_wound_outward() {
        for body in super::super::super::CAR_BODIES {
            let car = Coachwork::build(body);
            let (rubber, alloy) = wheel();
            for p in [
                &car.paint,
                &car.bright,
                &car.trim,
                &car.seats,
                &car.roof,
                &car.surround,
                &car.glass,
                &car.stop,
                &car.running,
                &car.headlights,
                &rubber,
                &alloy,
            ] {
                verify(p);
            }
            for i in 0..10 {
                verify(&plate_digit(i));
            }
            let low = rubber
                .vertices
                .iter()
                .map(|v| v[1])
                .fold(f32::INFINITY, f32::min);
            assert!((low + RADIUS).abs() < 1e-5);
            for p in &car.running.vertices {
                assert!(p[2] < REAR && p[0].abs() < width(REAR));
            }
        }
    }

    #[test]
    fn tyres_fit_under_both_fenders_at_full_lock() {
        let (rubber, _) = wheel();
        for sign in [-1., 1.] {
            for v in &rubber.vertices {
                let p = Quat::from_rotation_y(0.47 * sign) * Vec3::from_array(*v)
                    + Vec3::new(TRACK, RADIUS, AXLE);
                if p.y >= RADIUS {
                    assert!(section(p.z, 1.)[0].y >= p.y, "arch clips {p}");
                }
            }
        }
    }
}
