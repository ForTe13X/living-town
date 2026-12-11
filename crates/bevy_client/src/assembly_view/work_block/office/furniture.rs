use super::*;

pub(super) fn reception(m: &mut Fixture, information: bool, dressed: bool) {
    m.block([0., 0.10, 0.015], [0.84, 0.17, 0.64], GRAPHITE);
    m.block([0., 0.493, 0.015], [0.91, 0.694, 0.68], WALNUT);
    m.block([0., 0.525, -0.333], [0.88, 0.62, 0.044], TEAL);
    for x in [-0.38, -0.19, 0., 0.19, 0.38] {
        m.block([x, 0.524, -0.358], [0.021, 0.55, 0.015], [0.40, 0.56, 0.49]);
    }
    m.block([0., 0.818, 0.019], [0.966, 0.063, 0.80], OAK);
    m.block([0., 0.923, -0.19], [0.92, 0.186, 0.115], TEAL);
    m.block([0., 1.000, -0.232], [0.976, 0.051, 0.374], WALNUT);
    m.block([0., 1.027, -0.232], [0.972, 0.015, 0.371], ALMOND);
    if dressed {
        if information {
            for (sign, z) in [(1.0, -0.369), (-1.0, 0.363)] {
                let rotation = if sign > 0.0 {
                    m.turn
                } else {
                    m.turn * Quat::from_rotation_y(std::f32::consts::PI)
                };
                let face = FacadeFace {
                    base: m.at + m.turn * Vec3::new(0., 0.626, z),
                    rotation,
                };
                face.panel(
                    m.mesh,
                    Vec3::ZERO,
                    Vec2::new(0.69, 0.22),
                    color(GRAPHITE, 1.),
                );
                super::super::lettering::letters(
                    m.mesh,
                    &face,
                    "INFO",
                    Vec3::new(0., 0., -0.004),
                    0.150,
                    CREME,
                );
            }
        }
        return;
    }
    // A single two-sided counter sign distinguishes the information point from its adjoining writing counter.
    if information {
        m.block([0., 1.028, 0.005], [0.112, 0.367, 0.061], STEEL);
        m.block([0., 1.258, 0.005], [0.79, 0.258, 0.065], GRAPHITE);
        for flip in [false, true] {
            let face = FacadeFace {
                base: m.at + m.turn * Vec3::new(0., 1.258, 0.005),
                rotation: if flip {
                    m.turn * Quat::from_rotation_y(std::f32::consts::PI)
                } else {
                    m.turn
                },
            };
            face.panel(
                m.mesh,
                Vec3::new(0., 0., -0.034),
                Vec2::new(0.765, 0.235),
                color(TEAL, 1.),
            );
            super::super::lettering::letters(
                m.mesh,
                &face,
                "INFO",
                Vec3::new(0., 0., -0.037),
                0.166,
                CREME,
            );
        }
    } else {
        m.tilt(
            [0.263, 1.052, -0.251],
            [0.209, 0.024, 0.222],
            Quat::from_rotation_y(0.07),
            OCHRE,
        );
        m.tilt(
            [0.258, 1.070, -0.251],
            [0.192, 0.011, 0.192],
            Quat::from_rotation_y(0.07),
            CREME,
        );
        m.bar(
            [0.274, 1.083, -0.290],
            [0.330, 1.083, -0.179],
            0.011,
            GRAPHITE,
        );
        return;
    }
    // A desk bell beside the visitors' counter and a corded phone behind the raised lip.
    m.rings(
        [0.323, 1.037, -0.231],
        Quat::IDENTITY,
        &[
            [0., 0.068, 0.068],
            [0.013, 0.069, 0.069],
            [0.035, 0.058, 0.058],
            [0.065, 0.024, 0.024],
            [0.071, 0.014, 0.014],
        ],
        STEEL,
    );
    m.block([0.323, 1.113, -0.231], [0.027, 0.012, 0.027], WALNUT);
    m.tilt(
        [0.220, 0.893, 0.20],
        [0.258, 0.077, 0.168],
        Quat::from_rotation_x(-0.156),
        GRAPHITE,
    );
    m.block([0.170, 0.954, 0.21], [0.079, 0.041, 0.18], TEAL);
    m.block([0.280, 0.937, 0.19], [0.085, 0.016, 0.089], ALMOND);
    m.block(
        [-0.248, 0.855, 0.20],
        [0.27, 0.038, 0.198],
        [0.74, 0.62, 0.43],
    );
    m.block([-0.250, 0.881, 0.20], [0.254, 0.014, 0.182], CREME);
}

pub(super) fn clerk(m: &mut Fixture, dressed: bool) {
    m.block([0., 0.759, 0.], [0.967, 0.061, 0.841], [0.54, 0.327, 0.20]);
    m.block([0., 0.718, 0.], [0.935, 0.025, 0.810], WALNUT);
    m.block([0., 0.511, 0.322], [0.862, 0.324, 0.049], TEAL);
    m.block([-0.301, 0.385, 0.04], [0.289, 0.638, 0.627], WALNUT);
    for (y, h) in [(0.291, 0.349), (0.582, 0.191)] {
        m.block([-0.301, y, -0.281], [0.268, h, 0.027], OAK);
        m.block(
            [-0.301, y + h * 0.25, -0.306],
            [0.137, 0.024, 0.031],
            GRAPHITE,
        );
    }
    for z in [-0.301, 0.299] {
        m.block([0.39, 0.385, z], [0.05, 0.704, 0.05], STEEL);
        m.block([0.39, 0.033, z], [0.061, 0.056, 0.061], GRAPHITE);
    }
    // Pinboard dividing the top from the desk behind it. A stitched edge and clipped memo catch the light.
    let panel = [0.48, 0.455, 0.444];
    if dressed {
        // The half-height return gives the seated operator a boundary without hiding the CRT.
        m.block([0., 0.861, 0.401], [0.96, 0.166, 0.052], STEEL);
        m.block([0., 0.861, 0.401], [0.922, 0.122, 0.057], panel);
        m.block([0.461, 0.486, 0.205], [0.049, 0.941, 0.402], STEEL);
        m.block([0.461, 0.485, 0.205], [0.056, 0.878, 0.351], panel);
    } else {
        m.block([0., 1.096, 0.401], [0.96, 0.63, 0.047], STEEL);
        // A short return closes the side of each real writing surface. The front remains clear.
        m.block([0.461, 0.719, 0.161], [0.045, 1.375, 0.517], STEEL);
        m.block([0.457, 0.724, 0.158], [0.053, 1.312, 0.472], panel);
        m.block([0., 1.097, 0.401], [0.921, 0.592, 0.055], panel);
        m.block(
            [-0.292, 1.141, 0.367],
            [0.172, 0.212, 0.009],
            [0.925, 0.827, 0.613],
        );
        m.block([-0.290, 1.231, 0.359], [0.034, 0.024, 0.011], OCHRE);
        // Shallow-front CRT and tapered rear shell on its own swivel foot. Its face points to the working aisle.
        m.block([0.042, 0.818, 0.123], [0.28, 0.051, 0.254], GRAPHITE);
        m.block([0.042, 0.877, 0.132], [0.137, 0.089, 0.139], ALMOND);
        m.block(
            [0.042, 1.060, 0.173],
            [0.343, 0.27, 0.202],
            [0.69, 0.68, 0.59],
        );
        m.tilt(
            [0.042, 1.079, 0.070],
            [0.42, 0.34, 0.148],
            Quat::from_rotation_x(-0.055),
            ALMOND,
        );
        m.tilt(
            [0.042, 1.089, -0.009],
            [0.35, 0.235, 0.031],
            Quat::from_rotation_x(-0.055),
            GRAPHITE,
        );
        m.tilt(
            [0.042, 1.089, -0.029],
            [0.309, 0.202, 0.019],
            Quat::from_rotation_x(-0.055),
            [0.21, 0.357, 0.36],
        );
        for (line, (x, width)) in [(-0.012, 0.133), (0.011, 0.177), (-0.029, 0.099)]
            .into_iter()
            .enumerate()
        {
            m.block(
                [x + 0.028, 1.14 - line as f32 * 0.032, -0.042],
                [width, 0.009, 0.005],
                [0.53, 0.69, 0.59],
            );
        }
        for z in [-0.245, -0.200, -0.155] {
            m.block(
                [0.068, 0.807, z],
                [0.331, 0.019, 0.037],
                [0.60, 0.605, 0.541],
            );
            for x in [-0.067, 0.009, 0.085, 0.161] {
                m.block([x, 0.819, z], [0.060, 0.012, 0.031], ALMOND);
            }
        }
        m.block([0.289, 0.807, -0.202], [0.071, 0.026, 0.109], CREME);
    }
    // A counterbalanced steel task lamp with a warm underside.
    m.rings(
        [0.358, 0.790, 0.189],
        Quat::IDENTITY,
        &[
            [0., 0.078, 0.079],
            [0.026, 0.079, 0.080],
            [0.037, 0.051, 0.055],
        ],
        GRAPHITE,
    );
    m.bar([0.358, 0.82, 0.191], [0.369, 1.132, 0.228], 0.021, STEEL);
    m.bar(
        [0.369, 1.132, 0.228],
        [0.369, 1.235, 0.037],
        0.021,
        GRAPHITE,
    );
    m.rings(
        [0.369, 1.173, 0.018],
        Quat::IDENTITY,
        &[
            [0., 0.088, 0.078],
            [0.024, 0.087, 0.075],
            [0.087, 0.045, 0.042],
        ],
        TEAL,
    );
    m.block(
        [0.369, 1.171, 0.018],
        [0.114, 0.010, 0.095],
        [0.99, 0.83, 0.51],
    );
}

pub(super) fn chair(m: &mut Fixture, station: OfficeStation) {
    let rolling = station == OfficeStation::DeskChair;
    let cloth = match station {
        OfficeStation::DeskChair => TEAL,
        OfficeStation::VisitorSeat => [0.51, 0.342, 0.212],
        _ => [0.53, 0.58, 0.48],
    };
    if rolling {
        m.rings(
            [0., 0., 0.],
            Quat::IDENTITY,
            &[
                [0.105, 0.064, 0.064],
                [0.330, 0.052, 0.052],
                [0.389, 0.106, 0.106],
            ],
            GRAPHITE,
        );
        for i in 0..5 {
            let a = std::f32::consts::TAU * i as f32 / 5.;
            let (x, z) = (a.cos() * 0.286, a.sin() * 0.286);
            m.bar([0., 0.161, 0.], [x, 0.073, z], 0.044, STEEL);
            m.block([x, 0.050, z], [0.068, 0.087, 0.075], GRAPHITE);
        }
    } else {
        for x in [-0.228, 0.228] {
            m.bar([x, 0.057, -0.245], [x, 0.434, -0.177], 0.036, STEEL);
            m.bar([x, 0.058, 0.251], [x, 0.432, 0.199], 0.036, STEEL);
        }
    }
    m.rings(
        [0., 0.359, 0.],
        Quat::IDENTITY,
        &[
            [0., 0.243, 0.235],
            [0.025, 0.268, 0.260],
            [0.123, 0.279, 0.270],
            [0.156, 0.247, 0.239],
        ],
        cloth,
    );
    for x in [-0.155, 0.155] {
        m.bar([x, 0.397, 0.203], [x, 0.811, 0.248], 0.034, GRAPHITE);
    }
    let back_height = if rolling { 0.464 } else { 0.347 };
    m.rings(
        [0., 0.754, 0.236],
        Quat::from_rotation_x(FRAC_PI_2 - 0.077),
        &[
            [-0.063, 0.227, back_height * 0.434],
            [-0.018, 0.268, back_height * 0.5],
            [0.043, 0.269, back_height * 0.5],
            [0.068, 0.238, back_height * 0.429],
        ],
        cloth,
    );
    if rolling {
        for x in [-0.278, 0.278] {
            m.block([x, 0.485, 0.045], [0.033, 0.216, 0.040], STEEL);
            m.block([x, 0.605, 0.011], [0.077, 0.049, 0.243], GRAPHITE);
        }
    }
}
