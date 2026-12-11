use super::*;
use work_block::office::Fixture;

pub(super) fn draw(mesh: &mut Batch, at: Vec3, turn: Quat, kind: DressingKind, variant: u8) {
    let mut f = Fixture { mesh, at, turn };
    match kind {
        DressingKind::Bonsai => bonsai(&mut f, variant),
        DressingKind::Earthenware => pottery(&mut f, variant),
        DressingKind::Bookcase => bookcase(&mut f),
        DressingKind::Computer => computer(&mut f, variant),
        DressingKind::Paperwork => papers(&mut f, variant),
        DressingKind::Painting | DressingKind::Register => {}
    }
}

const WALNUT: [f32; 3] = [0.435, 0.269, 0.159];
const HONEY: [f32; 3] = [0.672, 0.478, 0.290];
const BLACK: [f32; 3] = [0.12, 0.143, 0.141];
const PAPER: [f32; 3] = [0.916, 0.865, 0.715];

fn bonsai(f: &mut Fixture, variant: u8) {
    // A shallow flared pot, a root flare, an alternating trunk and asymmetric pads read in silhouette.
    let side = if variant.is_multiple_of(2) { 1. } else { -1. };
    let glaze = if variant.is_multiple_of(3) {
        [0.477, 0.269, 0.165]
    } else {
        [0.222, 0.322, 0.312]
    };
    f.rings(
        [0., 0., 0.],
        Quat::IDENTITY,
        &[
            [0.003, 0.089, 0.064],
            [0.019, 0.089, 0.064],
            [0.025, 0.115, 0.077],
            [0.082, 0.137, 0.094],
            [0.094, 0.139, 0.096],
            [0.098, 0.127, 0.087],
        ],
        glaze,
    );
    f.rings(
        [0., 0.096, 0.],
        Quat::IDENTITY,
        &[[0., 0.122, 0.085], [0.008, 0.112, 0.08]],
        [0.239, 0.211, 0.138],
    );
    let bark = [0.376, 0.267, 0.166];
    f.rings(
        [0., 0.099, 0.],
        Quat::IDENTITY,
        &[
            [0., 0.059, 0.043],
            [0.039, 0.040, 0.033],
            [0.072, 0.029, 0.022],
        ],
        bark,
    );
    let trunk = [
        [0., 0.139, 0.],
        [-0.051 * side, 0.234, 0.011],
        [0.028 * side, 0.315, 0.014],
        [0.006, 0.384, -0.007],
        [0.035 * side, 0.442, 0.],
    ];
    for (i, p) in trunk.windows(2).enumerate() {
        f.bar(p[0], p[1], 0.040 - i as f32 * 0.007, bark);
    }
    let pads = [
        (-0.124, 0.272, 0.018, 0.103),
        (0.105, 0.329, -0.025, 0.096),
        (-0.052, 0.375, -0.026, 0.086),
        (0.038, 0.446, 0.005, 0.073),
    ];
    for (i, (x, y, z, rad)) in pads.into_iter().enumerate() {
        let x = x * side;
        f.bar(trunk[i], [x, y - 0.014, z], 0.020 - i as f32 * 0.002, bark);
        for (j, (dx, dz, k)) in [
            (-0.32, -0.07, 0.84),
            (0.27, -0.14, 0.80),
            (0.03, 0.24, 0.69),
        ]
        .into_iter()
        .enumerate()
        {
            let light = (i + j) as f32 * 0.009;
            f.rings(
                [x + dx * rad, y + 0.010 * j as f32, z + dz * rad],
                Quat::IDENTITY,
                &[
                    [-0.022, rad * k * 0.58, rad * k * 0.46],
                    [-0.011, rad * k, rad * k * 0.66],
                    [0.014, rad * k * 0.88, rad * k * 0.61],
                    [0.034, rad * k * 0.36, rad * k * 0.32],
                ],
                [0.147 + light, 0.329 + light, 0.186 + light],
            );
        }
    }
}

fn pottery(f: &mut Fixture, variant: u8) {
    let pigments = [
        [0.693, 0.332, 0.182],
        [0.30, 0.516, 0.509],
        [0.715, 0.527, 0.260],
    ];
    let clay = pigments[usize::from(variant) % 3];
    f.rings(
        [-0.041, 0., 0.028],
        Quat::IDENTITY,
        &[
            [0., 0.050, 0.050],
            [0.019, 0.069, 0.062],
            [0.075, 0.091, 0.080],
            [0.155, 0.096, 0.082],
            [0.224, 0.067, 0.059],
            [0.264, 0.043, 0.040],
            [0.284, 0.045, 0.042],
            [0.298, 0.056, 0.053],
        ],
        clay,
    );
    f.rings(
        [-0.041, 0.299, 0.028],
        Quat::IDENTITY,
        &[[0., 0.042, 0.039], [0.001, 0.042, 0.039]],
        BLACK,
    );
    for y in [0.109, 0.128] {
        f.rings(
            [-0.041, y, 0.028],
            Quat::IDENTITY,
            &[[0., 0.098, 0.084], [0.007, 0.098, 0.084]],
            [0.831, 0.626, 0.399],
        );
    }
    // Loop of a hand-thrown jug and a smaller shallow bowl share one tabletop setting.
    let handle = [
        [0.015, 0.236, 0.03],
        [0.079, 0.237, 0.03],
        [0.099, 0.199, 0.03],
        [0.09, 0.150, 0.03],
        [0.046, 0.12, 0.03],
    ];
    for p in handle.windows(2) {
        f.bar(p[0], p[1], 0.017, clay);
    }
    f.rings(
        [0.09, 0., -0.08],
        Quat::IDENTITY,
        &[
            [0., 0.033, 0.032],
            [0.013, 0.047, 0.044],
            [0.053, 0.075, 0.068],
            [0.064, 0.078, 0.069],
        ],
        [0.573, 0.39, 0.237],
    );
    f.rings(
        [0.09, 0.062, -0.08],
        Quat::IDENTITY,
        &[[0., 0.066, 0.057], [0.004, 0.069, 0.061]],
        [0.323, 0.242, 0.174],
    );
}

fn bookcase(f: &mut Fixture) {
    f.block([0., 0.065, 0.017], [0.829, 0.122, 0.449], WALNUT);
    f.block(
        [0., 0.918, 0.233],
        [0.837, 1.595, 0.037],
        [0.328, 0.227, 0.164],
    );
    for x in [-0.423, 0.423] {
        f.block([x, 0.916, 0.013], [0.038, 1.595, 0.48], HONEY);
    }
    for h in [0.172, 0.660, 1.105, 1.442, 1.692] {
        f.block([0., h, 0.010], [0.862, 0.042, 0.477], HONEY);
        f.block([0., h - 0.015, -0.233], [0.868, 0.018, 0.014], WALNUT);
    }
    f.block([0., 1.718, 0.007], [0.894, 0.029, 0.506], WALNUT);
}

pub(super) fn books(f: &mut Fixture, variant: u8, quantity: u16) {
    let quantity = usize::from(quantity.min(24));
    let covers = [
        [0.40, 0.236, 0.157],
        [0.258, 0.371, 0.374],
        [0.47, 0.454, 0.307],
        [0.478, 0.259, 0.255],
        [0.217, 0.278, 0.366],
        [0.642, 0.495, 0.319],
    ];
    // The 0.66 m shelf is exclusively for live loan stock and can visibly empty.
    for (tier, base) in [0.193, 1.126, 1.463].into_iter().enumerate() {
        let count = (quantity + 2 - tier) / 3;
        let mut x = -0.376;
        for j in 0..count {
            let k = (usize::from(variant) + j * 7 + tier * 11) % covers.len();
            let w = 0.047 + ((j * 3 + tier) % 5) as f32 * 0.009;
            let h = if tier == 0 {
                0.277 + (j % 3) as f32 * 0.042
            } else if tier == 1 {
                0.221 + (j % 3) as f32 * 0.024
            } else {
                0.156 + (j % 3) as f32 * 0.015
            };
            let z = -0.063 + (j % 2) as f32 * 0.015;
            f.block([x + w * 0.5, base + h / 2., z], [w, h, 0.245], covers[k]);
            f.block(
                [x + w * 0.5, base + h - 0.005, z + 0.002],
                [w - 0.011, 0.008, 0.227],
                PAPER,
            );
            f.block(
                [x + w * 0.5, base + 0.65 * h, z - 0.126],
                [w * 0.78, 0.028, 0.008],
                if j % 3 == 0 { PAPER } else { HONEY },
            );
            x += w + 0.007;
        }
    }
}

fn computer(f: &mut Fixture, variant: u8) {
    let shell = if variant.is_multiple_of(2) {
        [0.81, 0.797, 0.70]
    } else {
        [0.71, 0.742, 0.702]
    };
    f.block([0., 0.020, 0.031], [0.31, 0.036, 0.257], BLACK);
    f.block([0., 0.059, 0.034], [0.171, 0.065, 0.151], shell);
    // The back tapers and the screen is recessed into a thick pale moulded bezel.
    f.block(
        [0., 0.221, 0.097],
        [0.291, 0.247, 0.195],
        [0.525, 0.548, 0.498],
    );
    f.block([0., 0.228, -0.023], [0.39, 0.32, 0.135], shell);
    f.tilt(
        [0., 0.242, -0.097],
        [0.326, 0.229, 0.029],
        Quat::from_rotation_x(-0.042),
        BLACK,
    );
    f.block(
        [0., 0.245, -0.114],
        [0.289, 0.191, 0.012],
        [0.217, 0.414, 0.426],
    );
    for (i, w) in [0.20, 0.119, 0.183].into_iter().enumerate() {
        f.block(
            [-0.105 + w * 0.5, 0.295 - i as f32 * 0.033, -0.122],
            [w, 0.014, 0.005],
            [0.617, 0.756, 0.666],
        );
    }
    f.block(
        [0.129, 0.103, -0.096],
        [0.021, 0.010, 0.009],
        [0.436, 0.775, 0.47],
    );
    f.tilt(
        [0., 0.024, -0.217],
        [0.308, 0.041, 0.132],
        Quat::from_rotation_x(-0.08),
        shell,
    );
    for z in [-0.256, -0.218, -0.18] {
        for x in [-0.112, -0.065, -0.018, 0.029, 0.076, 0.123] {
            f.block([x, 0.046, z], [0.036, 0.014, 0.029], [0.47, 0.483, 0.449]);
        }
    }
}

fn papers(f: &mut Fixture, variant: u8) {
    let r = Quat::from_rotation_y(0.105 * (f32::from(variant % 3) - 1.));
    f.tilt(
        [-0.007, 0.013, -0.045],
        [0.21, 0.024, 0.178],
        r,
        [0.644, 0.429, 0.239],
    );
    for i in 0..3 {
        f.tilt(
            [-0.003 + i as f32 * 0.003, 0.030 + i as f32 * 0.008, -0.05],
            [0.179, 0.007, 0.15],
            r,
            PAPER,
        );
    }
    f.bar(
        [0.016, 0.052, -0.114],
        [0.111, 0.052, 0.006],
        0.015,
        [0.333, 0.343, 0.353],
    );
    f.rings(
        [0.045, 0., 0.101],
        Quat::IDENTITY,
        &[[0., 0.039, 0.037], [0.090, 0.047, 0.044]],
        [0.355, 0.389, 0.38],
    );
    for (x, z, y) in [
        (0.032, 0.091, 0.149),
        (0.057, 0.111, 0.168),
        (0.052, 0.080, 0.144),
    ] {
        f.bar([0.044, 0.056, 0.100], [x, y, z], 0.008, HONEY);
    }
}
