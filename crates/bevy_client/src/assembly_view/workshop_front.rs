//! A projecting pottery sign at the actual public door and a flue over its kiln.
use super::*;
use worldgen::regional::PotteryShop;

pub(super) fn fit(
    levels: &mut ExteriorLevels,
    shop: &PotteryShop,
    chunk: ChunkCoord,
    roof: f32,
    storeys: u8,
    style: &Style,
) {
    let origin = ground(chunk.origin());
    if let Some(kiln) = shop.kiln
        && kiln[1].point.chunk() == chunk
    {
        let deck = ground(kiln[1].point) - origin + Vec3::Y * (FLOOR + roof);
        chimney_stack(levels.at(storeys), deck, 0.);
    }
    if shop.entrance.chunk() != chunk {
        return;
    }
    let Some(p) = shop
        .street_to_door
        .iter()
        .rev()
        .find(|p| p.x.abs_diff(shop.entrance.x) + p.y.abs_diff(shop.entrance.y) == 1)
    else {
        return;
    };
    let outward = Vec3::new(
        (p.x - shop.entrance.x) as f32,
        0.,
        (p.y - shop.entrance.y) as f32,
    );
    let rot = Quat::from_rotation_y((-outward.x).atan2(-outward.z));
    let wall = ground(shop.entrance) - origin + Vec3::Y * FLOOR;
    let pos = |x, y, z| wall + rot * Vec3::new(x, y, z);
    let b = &mut levels.ground;
    let copper = mix_color(style.color, [0.38, 0.27, 0.18], 0.90);
    let glazed = color([0.16, 0.31, 0.28], 1.);
    let cream = color([0.97, 0.83, 0.64], 1.);
    b.oriented_box(
        pos(0.70, 2.68, -0.52),
        Vec3::new(0.13, 0.31, 0.07),
        rot,
        copper,
    );
    b.oriented_box(
        pos(0.70, 2.77, -0.99),
        Vec3::new(0.058, 0.055, 1.02),
        rot,
        copper,
    );
    for z in [-0.78, -1.31] {
        b.oriented_box(
            pos(0.70, 2.65, z),
            Vec3::new(0.033, 0.21, 0.033),
            rot,
            copper,
        );
    }
    b.oriented_box(
        pos(0.70, 2.28, -1.045),
        Vec3::new(0.093, 0.62, 0.81),
        rot,
        copper,
    );
    b.oriented_box(
        pos(0.70, 2.28, -1.045),
        Vec3::new(0.10, 0.55, 0.74),
        rot,
        glazed,
    );
    // The mark appears on both enamel faces of the blade.
    let profile = [
        (2.10, 0.07),
        (2.14, 0.13),
        (2.25, 0.19),
        (2.32, 0.16),
        (2.37, 0.085),
        (2.41, 0.085),
        (2.43, 0.11),
    ];
    for side in [-1., 1.] {
        for rows in profile.windows(2) {
            let x = 0.70 + side * 0.051;
            let [(lo, a), (hi, c)] = [rows[0], rows[1]];
            let mut face = [
                pos(x, lo, -1.045 - a),
                pos(x, lo, -1.045 + a),
                pos(x, hi, -1.045 + c),
                pos(x, hi, -1.045 - c),
            ];
            if side > 0. {
                face.reverse();
            }
            b.face(face, cream);
        }
    }
}
