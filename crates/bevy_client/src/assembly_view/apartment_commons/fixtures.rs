//! Measured lobby fittings on the wall side of a clear common-room cell.
use super::fit::Fixture;
use crate::assembly_view::{Batch, FRAC_PI_2, FacadeFace, Tint, color, work_block::lettering};
use bevy::prelude::{Quat, Vec3};
use worldgen::design::DesignSchool;

const WALL_OFFSET: f32 = -0.46;
const LAMP_HEIGHT: f32 = 1.69;
const LIGHT_DEPTH: f32 = 0.22;

struct Mount {
    origin: Vec3,
    turn: Quat,
}

impl Mount {
    fn new(anchor: Vec3, side: usize) -> Self {
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        Self {
            origin: anchor + turn * (Vec3::Z * WALL_OFFSET),
            turn,
        }
    }

    fn at(&self, local: [f32; 3]) -> Vec3 {
        self.origin + self.turn * Vec3::from_array(local)
    }

    fn block(&self, mesh: &mut Batch, local: [f32; 3], size: [f32; 3], tint: Tint) {
        mesh.oriented_box(self.at(local), Vec3::from_array(size), self.turn, tint);
    }

    fn room_face(&self) -> FacadeFace {
        FacadeFace {
            base: self.origin,
            rotation: self.turn * Quat::from_rotation_y(2. * FRAC_PI_2),
        }
    }

    fn text(&self, mesh: &mut Batch, label: &str, y: f32, z: f32, height: f32) {
        lettering::letters(
            mesh,
            &self.room_face(),
            label,
            Vec3::new(0., y, -z),
            height,
            [0.89, 0.84, 0.70],
        );
    }
}

struct Palette {
    backing: Tint,
    wood: Tint,
    frame: Tint,
    enamel: Tint,
    accent: Tint,
}

impl Palette {
    fn new(school: DesignSchool) -> Self {
        let [backing, wood, frame, enamel, accent] = match school {
            DesignSchool::ArtsAndCrafts => [
                [0.67, 0.60, 0.45],
                [0.53, 0.34, 0.18],
                [0.29, 0.22, 0.14],
                [0.28, 0.39, 0.32],
                [0.73, 0.58, 0.29],
            ],
            DesignSchool::ArtDeco => [
                [0.68, 0.62, 0.54],
                [0.40, 0.26, 0.22],
                [0.23, 0.23, 0.24],
                [0.34, 0.37, 0.42],
                [0.70, 0.55, 0.34],
            ],
            DesignSchool::Bauhaus => [
                [0.69, 0.70, 0.66],
                [0.58, 0.48, 0.35],
                [0.23, 0.28, 0.30],
                [0.34, 0.43, 0.45],
                [0.61, 0.63, 0.59],
            ],
        };
        Self {
            backing: color(backing, 1.),
            wood: color(wood, 1.),
            frame: color(frame, 1.),
            enamel: color(enamel, 1.),
            accent: color(accent, 1.),
        }
    }
}

/// Place the beam at diffuser height, 0.26 m into the room from the cell boundary.
pub(super) fn emitter(anchor: Vec3, side: usize) -> Vec3 {
    Mount::new(anchor, side).at([0., LAMP_HEIGHT, LIGHT_DEPTH])
}

pub(super) fn draw(
    mesh: &mut Batch,
    anchor: Vec3,
    side: usize,
    school: DesignSchool,
    fixture: Fixture,
    level: i8,
    dwellings: usize,
) {
    let palette = Palette::new(school);
    let mount = Mount::new(anchor, side);
    match fixture {
        Fixture::Bench => bench(mesh, &mount, &palette, school),
        Fixture::Planter => planter(mesh, &mount, &palette, school),
        Fixture::Mailbank => {
            let wall = mount.room_face().outward_detail(mesh);
            backing(wall, &mount, &palette, 0.88, 1.64);
            mailbank(wall, &mount, &palette, dwellings);
        }
        Fixture::Noticeboard => {
            let wall = mount.room_face().outward_detail(mesh);
            backing(wall, &mount, &palette, 0.84, 1.65);
            noticeboard(wall, &mount, &palette);
        }
        Fixture::LevelPlaque => {
            let wall = mount.room_face().outward_detail(mesh);
            backing(wall, &mount, &palette, 0.42, 1.67);
            plaque(wall, &mount, &palette, level);
        }
        Fixture::Sconce => {
            let wall = mount.room_face().outward_detail(mesh);
            backing(wall, &mount, &palette, 0.53, 1.92);
            sconce(wall, &mount, &palette, school);
        }
    }
}

fn backing(mesh: &mut Batch, m: &Mount, c: &Palette, width: f32, top: f32) {
    // The fitted board rises from the short cutaway wall; its rear reaches the shared face.
    m.block(mesh, [0., top * 0.5, 0.005], [width, top, 0.080], c.backing);
    for x in [-1., 1.] {
        m.block(
            mesh,
            [x * (width - 0.039) * 0.5, top * 0.5, 0.040],
            [0.039, top, 0.022],
            c.frame,
        );
    }
    m.block(
        mesh,
        [0., 0.060, 0.046],
        [width - 0.021, 0.12, 0.028],
        c.frame,
    );
    m.block(
        mesh,
        [0., top - 0.016, 0.042],
        [width, 0.032, 0.034],
        c.wood,
    );
}

fn mailbank(mesh: &mut Batch, m: &Mount, c: &Palette, dwellings: usize) {
    let count = dwellings.clamp(1, 42);
    let columns = match count {
        1..=8 => 4,
        9..=20 => 5,
        _ => 7,
    };
    let rows = count.div_ceil(columns);
    let pitch_x = 0.70 / columns as f32;
    let pitch_y = (0.49 / rows as f32).min(0.118);
    let body = rows as f32 * pitch_y;
    let top = 1.47;
    let middle = top - body * 0.5;
    m.block(
        mesh,
        [0., middle + 0.047, 0.133],
        [0.76, body + 0.158, 0.177],
        c.frame,
    );
    m.block(
        mesh,
        [0., top + 0.044, 0.226],
        [0.702, 0.064, 0.021],
        c.enamel,
    );
    m.text(mesh, "MAIL", top + 0.044, 0.238, 0.046);
    for n in 0..count {
        let x = -0.35 + pitch_x * (0.5 + (n % columns) as f32);
        let y = top - pitch_y * (0.5 + (n / columns) as f32);
        m.block(
            mesh,
            [x, y, 0.230],
            [pitch_x - 0.009, pitch_y - 0.008, 0.029],
            c.enamel,
        );
        m.block(
            mesh,
            [x, y + 0.018, 0.247],
            [pitch_x * 0.54, 0.012, 0.009],
            c.frame,
        );
        m.block(
            mesh,
            [x - pitch_x * 0.10, y - 0.016, 0.249],
            [0.024, 0.012, 0.008],
            c.accent,
        );
        m.block(
            mesh,
            [x + pitch_x * 0.26, y - 0.012, 0.249],
            [0.012, 0.016, 0.008],
            c.accent,
        );
    }
    m.block(
        mesh,
        [0., top - body - 0.024, 0.157],
        [0.75, 0.028, 0.226],
        c.wood,
    );
}

fn bench(mesh: &mut Batch, m: &Mount, c: &Palette, school: DesignSchool) {
    for x in [-0.333, 0.333] {
        for z in [0.064, 0.250] {
            m.block(mesh, [x, 0.207, z], [0.065, 0.414, 0.057], c.frame);
        }
        m.block(mesh, [x, 0.573, 0.063], [0.043, 0.32, 0.048], c.frame);
    }
    m.block(mesh, [0., 0.397, 0.145], [0.776, 0.055, 0.177], c.frame);
    if school == DesignSchool::ArtDeco {
        m.block(mesh, [0., 0.444, 0.158], [0.858, 0.073, 0.260], c.enamel);
        m.block(mesh, [0., 0.664, 0.083], [0.824, 0.149, 0.075], c.enamel);
        m.block(mesh, [0., 0.478, 0.286], [0.797, 0.013, 0.007], c.accent);
    } else {
        for z in [0.075, 0.163, 0.251] {
            m.block(mesh, [0., 0.425, z], [0.868, 0.047, 0.076], c.wood);
        }
        for y in [0.588, 0.688] {
            m.block(mesh, [0., y, 0.085], [0.837, 0.066, 0.050], c.wood);
        }
    }
}

fn noticeboard(mesh: &mut Batch, m: &Mount, c: &Palette) {
    let board = color([0.51, 0.40, 0.28], 1.);
    let paper = color([0.87, 0.82, 0.69], 1.);
    let forms = color([0.66, 0.74, 0.69], 1.);
    let ink = color([0.32, 0.34, 0.31], 1.);
    m.block(mesh, [0., 1.297, 0.067], [0.727, 0.561, 0.049], c.frame);
    m.block(mesh, [0., 1.270, 0.097], [0.674, 0.441, 0.021], board);
    m.block(mesh, [0., 1.532, 0.100], [0.683, 0.061, 0.020], c.enamel);
    m.text(mesh, "NOTICE", 1.535, 0.111, 0.046);
    for (x, y, w, h, tint) in [
        (-0.213, 1.293, 0.171, 0.263, paper),
        (0.002, 1.362, 0.192, 0.151, forms),
        (0.002, 1.176, 0.182, 0.118, paper),
        (0.212, 1.269, 0.158, 0.214, paper),
    ] {
        m.block(mesh, [x, y, 0.110], [w, h, 0.006], tint);
        m.block(
            mesh,
            [x, y + h * 0.29, 0.115],
            [w * 0.72, 0.014, 0.005],
            ink,
        );
        for row in [0.09, -0.06, -0.20] {
            m.block(
                mesh,
                [x - 0.011, y + row * h, 0.115],
                [w * 0.62, 0.007, 0.004],
                ink,
            );
        }
        m.block(
            mesh,
            [x, y + h * 0.5 - 0.013, 0.117],
            [0.016, 0.022, 0.010],
            c.accent,
        );
    }
}

fn plaque(mesh: &mut Batch, m: &Mount, c: &Palette, level: i8) {
    let y = 1.46;
    m.block(mesh, [0., y, 0.065], [0.300, 0.245, 0.041], c.accent);
    m.block(mesh, [0., y, 0.089], [0.270, 0.213, 0.019], c.enamel);
    if level == 0 {
        m.text(mesh, "G", y, 0.1, 0.145);
        return;
    }
    let number = level.to_string();
    let scale = (2. / number.len() as f32).min(1.0);
    const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    const SEGMENTS: [[f32; 4]; 7] = [
        [0., 0.067, 0.061, 0.016],
        [0.030, 0.037, 0.016, 0.053],
        [0.030, -0.037, 0.016, 0.053],
        [0., -0.067, 0.061, 0.016],
        [-0.030, -0.037, 0.016, 0.053],
        [-0.030, 0.037, 0.016, 0.053],
        [0., 0., 0.061, 0.016],
    ];
    let ink = color([0.91, 0.86, 0.70], 1.);
    for (index, symbol) in number.bytes().enumerate() {
        let x = (index as f32 - (number.len() - 1) as f32 * 0.5) * 0.093 * scale;
        let bits = if symbol == b'-' {
            0x40
        } else {
            DIGITS[(symbol - b'0') as usize]
        };
        for (bit, [dx, dy, w, h]) in SEGMENTS.into_iter().enumerate() {
            if bits & (1 << bit) != 0 {
                m.block(
                    mesh,
                    [x + dx * scale, y + dy * scale, 0.101],
                    [w * scale, h * scale, 0.006],
                    ink,
                );
            }
        }
    }
}

fn sconce(mesh: &mut Batch, m: &Mount, c: &Palette, school: DesignSchool) {
    let y = LAMP_HEIGHT;
    let glass = color([0.92, 0.81, 0.56], 1.08);
    m.block(mesh, [0., y, 0.063], [0.159, 0.254, 0.042], c.frame);
    m.block(mesh, [0., y, 0.117], [0.184, 0.168, 0.098], glass);
    let ledge = match school {
        DesignSchool::ArtsAndCrafts => 0.198,
        DesignSchool::ArtDeco => 0.234,
        DesignSchool::Bauhaus => 0.206,
    };
    for sign in [-1., 1.] {
        m.block(
            mesh,
            [0., y + sign * 0.091, 0.118],
            [ledge, 0.026, 0.131],
            c.accent,
        );
    }
    if school != DesignSchool::Bauhaus {
        for x in [-0.060, 0.060] {
            m.block(mesh, [x, y, 0.172], [0.014, 0.144, 0.012], c.frame);
        }
    }
}

fn planter(mesh: &mut Batch, m: &Mount, c: &Palette, school: DesignSchool) {
    let outer = if school == DesignSchool::ArtsAndCrafts {
        c.wood
    } else {
        c.enamel
    };
    m.block(mesh, [0., 0.029, 0.149], [0.377, 0.058, 0.205], c.frame);
    m.block(mesh, [0., 0.141, 0.149], [0.416, 0.187, 0.240], outer);
    m.block(
        mesh,
        [0., 0.239, 0.149],
        [0.383, 0.015, 0.201],
        color([0.27, 0.21, 0.13], 1.),
    );
    for sign in [-1., 1.] {
        m.block(
            mesh,
            [sign * 0.206, 0.249, 0.149],
            [0.030, 0.047, 0.252],
            c.accent,
        );
        m.block(
            mesh,
            [0., 0.249, 0.149 + sign * 0.112],
            [0.387, 0.047, 0.028],
            c.accent,
        );
    }
    let greens = [[0.26, 0.38, 0.23], [0.34, 0.48, 0.29], [0.45, 0.53, 0.29]];
    for (i, [x, z, tall]) in [
        [-0.166, 0.148, 0.32],
        [-0.111, 0.213, 0.43],
        [-0.069, 0.066, 0.46],
        [-0.015, 0.240, 0.37],
        [0.012, 0.092, 0.535],
        [0.090, 0.123, 0.48],
        [0.097, 0.245, 0.39],
        [0.162, 0.174, 0.355],
    ]
    .into_iter()
    .enumerate()
    {
        let base = m.at([x * 0.37, 0.246, 0.15]);
        let wing = 0.031 + 0.004 * (i % 3) as f32;
        let left = m.at([x * 0.71 - wing, tall, 0.05 + z * 0.65]);
        let right = m.at([x * 0.71 + wing, tall - 0.012, 0.05 + z * 0.65]);
        let fold = m.at([x * 0.77, tall + 0.016, 0.018 + z * 0.76]);
        let tip = m.at([x, tall - 0.030, z]);
        let leaf = greens[i % greens.len()];
        for (corners, tint) in [
            ([base, fold, tip, left], color(leaf, 0.90)),
            ([base, right, tip, fold], color(leaf, 1.12)),
        ] {
            mesh.face(corners, tint);
            let mut back = corners;
            back.reverse();
            mesh.face(back, tint);
        }
    }
}
