//! Visible fittings for the hotel's signed public and service lighting anchors.
use super::*;
use worldgen::furnishing::lodging::HotelLightKind;

pub(in crate::assembly_view) fn fixture(
    body: &mut Batch,
    diffuser: &mut Batch,
    center: Vec3,
    facing: u8,
    kind: HotelLightKind,
) {
    let turn = orientation(facing);
    match kind {
        HotelLightKind::Reception => reception(body, diffuser, center, turn),
        HotelLightKind::Waiting => waiting(body, diffuser, center),
        HotelLightKind::Service => service(body, diffuser, center, turn),
    }
}

pub(in crate::assembly_view) fn emitter(center: Vec3, facing: u8, kind: HotelLightKind) -> Vec3 {
    center
        + match kind {
            HotelLightKind::Reception => Vec3::Y * 2.65,
            HotelLightKind::Waiting => Vec3::Y * 2.80,
            // The guarded lens sits against the corridor wall. Throw the light into the aisle.
            HotelLightKind::Service => orientation(facing) * Vec3::new(0., 1.68, -0.24),
        }
}

pub(in crate::assembly_view) fn lamp(kind: HotelLightKind) -> PointLight {
    // Match the existing interior exposure while giving the reading area a quieter pool.
    let (tint, intensity, range, radius) = match kind {
        HotelLightKind::Reception => ([1.0, 0.91, 0.76], 105_000., 5.4, 0.34),
        HotelLightKind::Waiting => ([1.0, 0.94, 0.85], 58_000., 4.4, 0.27),
        HotelLightKind::Service => ([0.96, 0.98, 1.], 67_000., 3.9, 0.19),
    };
    PointLight {
        color: Color::srgb(tint[0], tint[1], tint[2]),
        intensity,
        range,
        radius,
        shadow_maps_enabled: false,
        ..default()
    }
}

fn orientation(facing: u8) -> Quat {
    Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing))
}

fn reception(body: &mut Batch, diffuser: &mut Batch, center: Vec3, turn: Quat) {
    let bronze = color([0.21, 0.161, 0.118], 1.);
    let brass = color([0.59, 0.445, 0.266], 1.);
    let opal = color([0.97, 0.92, 0.82], 1.);
    body.oriented_box(
        center + Vec3::Y * 3.77,
        Vec3::new(0.91, 0.060, 0.20),
        turn,
        bronze,
    );
    body.oriented_box(
        center + Vec3::Y * 3.737,
        Vec3::new(0.87, 0.022, 0.172),
        turn,
        brass,
    );
    for across in [-0.245, 0.245] {
        let base = center + turn * Vec3::X * across;
        turned(
            body,
            base,
            &[[2.903, 0.061], [2.952, 0.061], [2.969, 0.019]],
            brass,
        );
        turned(body, base, &[[2.967, 0.015], [3.737, 0.015]], bronze);
        turned(
            diffuser,
            base,
            &[
                [2.739, 0.061],
                [2.766, 0.127],
                [2.805, 0.170],
                [2.858, 0.178],
                [2.894, 0.145],
                [2.925, 0.065],
            ],
            opal,
        );
    }
}

fn waiting(body: &mut Batch, diffuser: &mut Batch, center: Vec3) {
    let enamel = color([0.207, 0.306, 0.275], 1.);
    let brass = color([0.59, 0.479, 0.312], 1.);
    let glass = color([0.94, 0.91, 0.83], 1.);
    turned(body, center, &[[3.748, 0.112], [3.800, 0.112]], enamel);
    turned(body, center, &[[3.114, 0.020], [3.754, 0.020]], brass);
    turned(
        body,
        center,
        &[[3.027, 0.258], [3.073, 0.235], [3.131, 0.073]],
        enamel,
    );
    // Shallow opal drum, below the spun metal hood but set back from the rolled rim.
    turned(
        diffuser,
        center,
        &[[2.886, 0.222], [2.904, 0.244], [3.032, 0.244]],
        glass,
    );
    turned(body, center, &[[3.014, 0.259], [3.033, 0.259]], brass);
}

fn service(body: &mut Batch, diffuser: &mut Batch, center: Vec3, turn: Quat) {
    let enamel = color([0.255, 0.310, 0.306], 1.);
    let galvanised = color([0.50, 0.547, 0.53], 1.);
    let glass = color([0.88, 0.92, 0.90], 1.);
    let at = |x, y, z| center + turn * Vec3::new(x, 1.72_f32 + y, z);
    body.oriented_box(
        at(0., 0., -0.449),
        Vec3::new(0.38, 0.24, 0.054),
        turn,
        enamel,
    );
    body.oriented_box(
        at(0., 0., -0.383),
        Vec3::new(0.342, 0.205, 0.092),
        turn,
        galvanised,
    );
    diffuser.oriented_box(
        at(0., 0., -0.32),
        Vec3::new(0.296, 0.154, 0.078),
        turn,
        glass,
    );
    for y in [-0.082, 0.082] {
        body.oriented_box(
            at(0., y, -0.28),
            Vec3::new(0.322, 0.017, 0.025),
            turn,
            enamel,
        );
    }
    for x in [-0.151, -0.050, 0.050, 0.151] {
        body.oriented_box(
            at(x, 0., -0.278),
            Vec3::new(0.013, 0.166, 0.027),
            turn,
            enamel,
        );
    }
}

fn turned(batch: &mut Batch, center: Vec3, profile: &[[f32; 2]], tint: Tint) {
    const SIDES: usize = 12;
    let ring = |[height, radius]: [f32; 2]| {
        std::array::from_fn::<_, SIDES, _>(|i| {
            let (z, x) = (std::f32::consts::TAU * i as f32 / SIDES as f32).sin_cos();
            center + Vec3::new(x * radius, height, z * radius)
        })
    };
    let mut low = ring(profile[0]);
    for i in (1..SIDES - 2).step_by(2) {
        batch.face([low[0], low[i], low[i + 1], low[i + 2]], tint);
    }
    for &row in &profile[1..] {
        let high = ring(row);
        for i in 0..SIDES {
            let next = (i + 1) % SIDES;
            batch.face([low[i], high[i], high[next], low[next]], tint);
        }
        low = high;
    }
    for i in (1..SIDES - 2).step_by(2) {
        batch.face([low[0], low[i + 2], low[i + 1], low[i]], tint);
    }
}
