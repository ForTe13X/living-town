//! An exterior goods door assembled in the frame of its admitted façade bay.

use super::*;
use crate::scene_kit::FixtureTier;

const HALF_DEPTH: f32 = 0.038;

pub(super) fn receiving(
    batch: &mut Batch,
    face: &FacadeFace,
    facade: &RegionalFacade,
    open: bool,
    entry: highstreet_facade::ReceivingEntry,
    tier: FixtureTier,
    lod: Lod,
) {
    let produce = entry.produce;
    let metres = |mm: u16| f32::from(mm) / 1000.0;
    let width = metres(entry.frame.width_mm);
    let jamb = metres(entry.frame.jamb_mm);
    let clear_width = width - 2. * jamb;
    let lintel = metres(entry.frame.lintel_mm);
    let sill = metres(entry.frame.sill_mm);
    let leaf_width = metres(entry.frame.leaf_width_mm);
    let [hinge_x, hinge_z] = entry.frame.hinge_mm.map(|mm| f32::from(mm) / 1000.0);
    let [skin, edge, lining] = if produce {
        [[0.31, 0.39, 0.39], [0.43, 0.50, 0.49], [0.22, 0.28, 0.27]]
    } else {
        [[0.39, 0.32, 0.25], [0.50, 0.41, 0.30], [0.27, 0.24, 0.20]]
    };
    let head = metres(entry.frame.head_mm).min(facade.storey_height - 0.08);
    let reveal = color(lining, 0.79);
    let frame = |batch: &mut Batch, at: Vec3, size: Vec3, tint| {
        batch.surface_oriented_box(
            face.base + face.rotation * at,
            size,
            face.rotation,
            tint,
            Surface::Concrete,
        );
    };
    for sign in [-1.0, 1.0] {
        let x = sign * (width * 0.5 - jamb * 0.5);
        frame(
            batch,
            Vec3::new(x, head * 0.5, -0.418),
            Vec3::new(jamb, head, 0.182),
            reveal,
        );
        frame(
            batch,
            Vec3::new(x, head * 0.5, -0.511),
            Vec3::new(0.080, head, 0.020),
            color(edge, 0.84),
        );
    }
    frame(
        batch,
        Vec3::new(0., head - lintel * 0.5, -0.418),
        Vec3::new(clear_width, lintel, 0.182),
        reveal,
    );
    frame(
        batch,
        Vec3::new(0., sill * 0.5, -0.426),
        Vec3::new(clear_width, sill, 0.233),
        color([0.42, 0.43, 0.40], 0.85),
    );
    face.wall_finish(
        batch,
        head,
        facade.storey_height,
        color(facade.skin, 0.98),
        facade.finish,
    );

    let hinge = face.base + face.rotation * Vec3::new(hinge_x, 0.0, hinge_z);
    let swing = face.rotation * Quat::from_rotation_y(if open { -FRAC_PI_2 } else { 0.0 });
    let leaf_height = head - lintel - sill - 0.010;
    let leaf_center = sill + leaf_height * 0.5;
    let block = |batch: &mut Batch, at: Vec3, size: Vec3, tint| {
        batch.surface_oriented_box(hinge + swing * at, size, swing, tint, Surface::Concrete);
    };
    block(
        batch,
        Vec3::new(leaf_width * 0.5, leaf_center, 0.0),
        Vec3::new(leaf_width, leaf_height, 2. * HALF_DEPTH),
        color(skin, 0.96),
    );
    if lod == Lod::Far {
        return;
    }

    let detail = tier == FixtureTier::Detailed;
    let skin_surface = if produce {
        Surface::ClinicalSheet
    } else {
        Surface::Siding
    };
    for side in [-1.0, 1.0] {
        let plane = side * HALF_DEPTH;
        let face_z = plane + side * 0.002;
        let lower = sill + 0.057;
        let upper = head - lintel - 0.070;
        if detail {
            let point = |x, y| hinge + swing * Vec3::new(x, y, face_z);
            let mut panel = [
                point(0.057, lower),
                point(0.057, upper),
                point(0.717, upper),
                point(0.717, lower),
            ];
            if side > 0.0 {
                panel.reverse();
            }
            batch.surface_face(
                panel,
                color(skin, if produce { 0.91 } else { 0.84 }),
                skin_surface,
            );
        }
        let metal = color([0.49, 0.52, 0.50], 0.90);
        let kick = color([0.42, 0.44, 0.40], if produce { 0.82 } else { 0.64 });
        block(
            batch,
            Vec3::new(
                leaf_width * 0.5,
                if produce { 0.214 } else { 0.145 },
                plane + side * 0.007,
            ),
            Vec3::new(0.694, if produce { 0.27 } else { 0.13 }, 0.012),
            kick,
        );
        block(
            batch,
            Vec3::new(0.686, 1.046, plane + side * 0.009),
            Vec3::new(0.088, 0.190, 0.016),
            color(lining, 0.82),
        );
        block(
            batch,
            Vec3::new(0.640, 1.070, plane + side * 0.031),
            Vec3::new(0.126, 0.027, 0.055),
            metal,
        );
        if detail {
            let trim = color(edge, 0.98);
            for x in [0.061, 0.717] {
                block(
                    batch,
                    Vec3::new(x, (upper + lower) * 0.5, plane + side * 0.006),
                    Vec3::new(0.022, upper - lower, 0.010),
                    trim,
                );
            }
            let rails: &[f32] = if produce {
                &[upper]
            } else {
                &[upper, 0.895, 0.975]
            };
            for &y in rails {
                block(
                    batch,
                    Vec3::new(0.389, y, plane + side * 0.006),
                    Vec3::new(0.634, 0.021, 0.010),
                    trim,
                );
            }
        }
    }
    let hinge_finish = color([0.41, 0.44, 0.41], 0.77);
    for y in [0.36, 1.10, head - 0.34] {
        frame(
            batch,
            Vec3::new(hinge_x - 0.027, y, hinge_z),
            Vec3::new(0.054, 0.071, 0.044),
            reveal,
        );
        block(
            batch,
            Vec3::new(0.019, y, 0.),
            Vec3::new(0.040, 0.065, 0.044),
            hinge_finish,
        );
    }
}
