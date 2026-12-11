//! Lay finishes and luminaires onto the same cells that govern floor circulation.
use super::{parcel_coords, parcel_rotation};
use crate::assembly_view::{
    BuildingGeometry, ChunkCoord, FLOOR, FRAC_PI_2, FloorPlan, ImportedFixture, Lod, Point, SIDES,
    Surface, color, ground, industrial_racks, unit, visual_sample,
};
use bevy::prelude::*;
use worldgen::{
    IndustrialSite, PropSlot,
    regional::{StockistEquipment, StockistZone},
};

pub(in crate::assembly_view) fn placement(
    site: IndustrialSite,
    prop: &PropSlot,
    origin: Vec3,
) -> Option<ImportedFixture> {
    let path = match site.stockist_equipment(prop.point)? {
        StockistEquipment::HandlingSkid => "kits/models/stockist169-handling-skid.glb",
        StockistEquipment::CasedSkid => "kits/models/stockist169-cased-skid.glb",
        StockistEquipment::PackingBench => "kits/models/stockist169-pack-bench.glb",
    };
    Some(ImportedFixture {
        path,
        pose: Transform::from_translation(
            ground(prop.point) - origin + Vec3::Y * (FLOOR + industrial_racks::PLINTH),
        )
        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing))),
    })
}

pub(in crate::assembly_view) fn floor(
    out: &mut BuildingGeometry,
    site: IndustrialSite,
    floor: &FloorPlan,
    coord: ChunkCoord,
    lod: Lod,
) {
    use StockistZone::*;
    let origin = ground(coord.origin());
    let turn = parcel_rotation(site.forward);
    for cell in floor.cells.iter().filter(|c| c.point.chunk() == coord) {
        let point = cell.point;
        let Some(zone) = site.stockist_zone(point) else {
            continue;
        };
        let [mut r, mut g, mut b] = match zone {
            Freight => [0.64, 0.63, 0.57],
            Staff => [0.46, 0.56, 0.55],
            Receiving => [0.52, 0.48, 0.41],
            Dispatch => [0.49, 0.55, 0.49],
            Bulk => [0.56, 0.56, 0.53],
            Reserve => [0.52, 0.53, 0.51],
        };
        let tone = 0.95 + 0.09 * unit(visual_sample(0x1651_7983, point));
        r *= tone;
        g *= tone;
        b *= tone;
        let slab = ground(point) - origin + Vec3::Y * (FLOOR + industrial_racks::PLINTH);
        out.room_faces.with(Surface::ShopConcrete).horizontal(
            slab,
            Vec2::ONE,
            color([r, g, b], 1.0),
        );
        if lod == Lod::Far {
            continue;
        }
        let (across, depth) = parcel_coords(point, site.loading_door, site.forward);
        if (across.rem_euclid(7) == 0 || depth.rem_euclid(6) == 0) && zone != Reserve {
            let mut joint = Vec2::splat(0.014);
            if across.rem_euclid(7) == 0 {
                joint.y = 1.;
            } else {
                joint.x = 1.;
            }
            let shift = if joint.y == 1. {
                Vec3::NEG_X * 0.49
            } else {
                Vec3::NEG_Z * 0.49
            };
            let patch = slab + turn * shift + Vec3::Y * 0.002;
            paint(out, patch, turn, joint, [0.42, 0.40, 0.36], 0.62);
        }
        if matches!(zone, Freight | Staff) {
            for (dx, dy) in SIDES {
                if !matches!(
                    site.stockist_zone(Point::new(point.x + dx, point.y + dy)),
                    Some(Receiving | Dispatch | Bulk)
                ) {
                    continue;
                }
                let patch = slab + Vec3::new(dx as f32 * 0.43, 0.006, dy as f32 * 0.43);
                let (w, d) = if dx == 0 {
                    (0.99, 0.068)
                } else {
                    (0.068, 0.99)
                };
                out.interior.horizontal(
                    patch,
                    Vec2::new(w, d),
                    color(
                        if zone == Freight {
                            [0.78, 0.58, 0.24]
                        } else {
                            [0.40, 0.64, 0.60]
                        },
                        0.91,
                    ),
                );
            }
        }
        if site.stockist_light(point) {
            out.interior_imports.push(ImportedFixture {
                path: "kits/models/stockist169-batten.glb",
                pose: Transform::from_translation(slab + Vec3::Y * 2.85).with_rotation(turn),
            });
            for end in [-0.32, 0.32] {
                out.interior.oriented_box(
                    slab + Vec3::Y * 3.03 + turn * Vec3::X * end,
                    Vec3::new(0.018, 0.36, 0.023),
                    turn,
                    color([0.33, 0.34, 0.30], 1.0),
                );
            }
        }
    }
}

fn paint(
    out: &mut BuildingGeometry,
    centre: Vec3,
    turn: Quat,
    size: Vec2,
    pigment: [f32; 3],
    alpha: f32,
) {
    let at = |x, z| centre + turn * Vec3::new(x, 0., z);
    let half = size * 0.5;
    out.interior.face(
        [
            at(-half.x, -half.y),
            at(-half.x, half.y),
            at(half.x, half.y),
            at(half.x, -half.y),
        ],
        color(pigment, alpha),
    );
}
