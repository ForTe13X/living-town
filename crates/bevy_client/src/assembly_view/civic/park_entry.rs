//! Public and staff paving follows only the new fieldhouse's signed surfaces.

use super::*;
use crate::assembly_view::{ChunkGeometry, ImportedFixture};
use worldgen::regional::{ParkFieldhouseSurface, RegionalWorld};

pub(super) fn porch(site: CivicSite, chunk_origin: Vec3) -> ImportedFixture {
    let [dx, dz] = site.forward;
    ImportedFixture {
        path: "kits/models/fieldhouse171-entry.glb",
        pose: Transform::from_translation(
            ground(site.id) - chunk_origin + Vec3::Y * PAVEMENT_HEIGHT,
        )
        .with_rotation(Quat::from_rotation_y((dx as f32).atan2(dz as f32))),
    }
}

pub(in crate::assembly_view) fn paving(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    surface: ParkFieldhouseSurface,
    point: Point,
    origin: Point,
    lod: Lod,
) {
    use ParkFieldhouseSurface::{Service, Terrace, Walk};
    let at = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let (material, tone) = match surface {
        Walk => (Surface::FrontageBroomConcrete, [0.75, 0.74, 0.68]),
        Terrace => (Surface::ParkSetts, [0.78, 0.75, 0.66]),
        Service => (Surface::FarmConcrete, [0.61, 0.63, 0.60]),
    };
    let paving = if geom.habitat_trees {
        geom.ground_surfaces.with(material)
    } else {
        &mut geom.ground
    };
    paving.horizontal(at, Vec2::ONE, color(tone, 1.0));
    if lod == Lod::Far {
        return;
    }
    let top = at + Vec3::Y * 0.002;
    if surface == Terrace {
        // A flush edging course follows the actual perimeter, returning at the
        // ends of the terrace without putting a kerb across the walking route.
        for (dx, dz) in SIDES {
            let next = Point::new(point.x + dx, point.y + dz);
            if region.park_fieldhouse_surface_at(next) != Some(Terrace) {
                let size = if dx == 0 {
                    Vec2::new(1., 0.105)
                } else {
                    Vec2::new(0.105, 1.)
                };
                let offset = Vec3::new(dx as f32, 0., dz as f32) * 0.4475;
                geom.decor
                    .horizontal(top + offset, size, color([0.62, 0.63, 0.55], 1.0));
            }
        }
        return;
    }

    // Tool the walk in metre squares and give the thicker rear hardstand
    // larger poured panels. These joints stop at the signed paving boundary.
    let spacing = if surface == Service { 3 } else { 1 };
    let width = if surface == Service { 0.023 } else { 0.015 };
    let inset = (1.0 - width) * 0.5;
    let mortar = color(tone, 0.74);
    if point.x.rem_euclid(spacing) == 0 {
        geom.decor
            .horizontal(top + Vec3::X * inset, Vec2::new(width, 1.), mortar);
    }
    if point.y.rem_euclid(spacing) == 0 {
        geom.decor
            .horizontal(top + Vec3::Z * inset, Vec2::new(1., width), mortar);
    }
}
