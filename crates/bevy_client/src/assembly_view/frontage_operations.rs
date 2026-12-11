//! Signed commercial hardstands and their off-lane outdoor fixtures.
use super::*;
use worldgen::regional::{FrontageOperation, FrontageOperationKind as Kind};

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    operation: &FrontageOperation,
    point: Point,
    at: Vec3,
    lod: Lod,
) {
    let (slab, paint, path) = match operation.kind {
        Kind::ServiceBench => (
            [0.73, 0.72, 0.69],
            [0.89, 0.69, 0.33],
            "kits/models/frontage139-workbench.glb",
        ),
        Kind::ShopCounter => (
            [0.93, 0.87, 0.78],
            [0.84, 0.80, 0.65],
            "kits/models/frontage139-counter.glb",
        ),
    };
    geom.ground_surfaces
        .with(Surface::FrontageBroomConcrete)
        .horizontal(at, Vec2::ONE, color(slab, 1.));
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(operation.facing));
    if lod != Lod::Far {
        for (side, (dx, dz)) in SIDES.into_iter().enumerate() {
            let next = Point::new(point.x + dx, point.y + dz);
            if operation.apron.contains(&next) && (dx < 0 || dz < 0) {
                continue;
            }
            let edge = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            geom.decor.oriented_box(
                at + edge * Vec3::new(0., 0.003, -0.49),
                Vec3::new(0.99, 0.002, 0.014),
                edge,
                color(slab, 0.77),
            );
        }
        if point == operation.approach {
            working_marks(&mut geom.decor, operation.kind, at, turn, color(paint, 1.));
        }
    }
    if point == operation.fixture {
        if lod == Lod::Far {
            geom.decor.oriented_box(
                at + Vec3::Y * 0.4,
                Vec3::new(0.91, 0.80, 0.71),
                turn,
                color(slab, 0.73),
            );
        } else {
            geom.outdoor_stock.push(outdoor_worktop::Worktop {
                point,
                path,
                pose: Transform::from_translation(at).with_rotation(turn),
                support: outdoor_worktop::FRONTAGE_SUPPORT,
            });
        }
    }
    if operation.auxiliary == Some(point) {
        accessory(&mut geom.decor, operation.kind, at, turn);
    }
}

fn working_marks(mesh: &mut Batch, kind: Kind, at: Vec3, turn: Quat, paint: Tint) {
    let size = match kind {
        Kind::ServiceBench => Vec3::new(0.036, 0.002, 0.74),
        Kind::ShopCounter => Vec3::new(0.055, 0.002, 0.21),
    };
    for side in [-0.41, 0.41] {
        mesh.oriented_box(at + turn * Vec3::new(side, 0.006, 0.), size, turn, paint);
    }
}

fn accessory(mesh: &mut Batch, kind: Kind, at: Vec3, turn: Quat) {
    let mut piece = |x, y, z, w, h, d, rgb| {
        mesh.oriented_box(
            at + turn * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            turn,
            color(rgb, 1.),
        );
    };
    match kind {
        Kind::ServiceBench => {
            let oak = [0.50, 0.36, 0.22];
            let end_grain = [0.39, 0.31, 0.22];
            for y in [0.07, 0.18, 0.29] {
                for side in [-0.30, 0.0, 0.30] {
                    piece(side, y - 0.032, 0., 0.097, 0.073, 0.70, end_grain);
                }
                for depth in [-0.28, -0.14, 0.0, 0.14, 0.28] {
                    piece(0., y + 0.020, depth, 0.86, 0.039, 0.109, oak);
                }
            }
        }
        Kind::ShopCounter => {
            let rail = [0.54, 0.39, 0.24];
            let inside = [0.37, 0.26, 0.16];
            for y in [0.04, 0.31] {
                piece(0., y, 0., 0.82, 0.08, 0.58, inside);
                for x in [-0.38, 0.38] {
                    piece(x, y + 0.087, 0., 0.055, 0.17, 0.58, rail);
                }
                for z in [-0.265, 0.265] {
                    piece(0., y + 0.107, z, 0.74, 0.113, 0.05, rail);
                }
            }
        }
    }
}
