//! Material and wayfinding changes on the signed factory apron.

use super::*;
use crate::assembly_view::{ChunkGeometry, Surface, unit};
use worldgen::regional::{FactorySector, FactoryYard, FactoryYardRole};

struct Finish {
    slab: [f32; 3],
    walk: [f32; 3],
    staging: [f32; 3],
    guide: [f32; 3],
}

impl Finish {
    fn for_site(site: IndustrialSite) -> Self {
        let (slab, walk, staging, guide) = match site.factory {
            Some(FactorySector::TextileMill) => (
                [0.68, 0.64, 0.60],
                [0.68, 0.68, 0.78],
                [0.47, 0.43, 0.51],
                [0.79, 0.70, 0.85],
            ),
            Some(FactorySector::Metalworking) => (
                [0.61, 0.62, 0.60],
                [0.72, 0.73, 0.68],
                [0.47, 0.51, 0.51],
                [0.79, 0.70, 0.44],
            ),
            Some(FactorySector::FoodProcessing) => (
                [0.64, 0.69, 0.71],
                [0.72, 0.82, 0.82],
                [0.43, 0.63, 0.64],
                [0.61, 0.85, 0.88],
            ),
            Some(FactorySector::WoodProducts) | None => (
                [0.67, 0.62, 0.52],
                [0.66, 0.76, 0.69],
                [0.57, 0.49, 0.34],
                [0.63, 0.82, 0.69],
            ),
        };
        Self {
            slab,
            walk,
            staging,
            guide,
        }
    }
}

pub(in crate::assembly_view) fn draw_tile(
    geom: &mut ChunkGeometry,
    yard: &FactoryYard,
    role: FactoryYardRole,
    point: Point,
    origin: Point,
    lod: Lod,
    seed: u64,
) {
    use FactoryYardRole::*;
    let site = yard.site;
    let drives = site.tile(point) == Some(IndustryTile::Drive);
    let at = ground(point) - ground(origin) + Vec3::Y * if drives { 0. } else { PAVEMENT_HEIGHT };
    let finish = Finish::for_site(site);
    let (surface, tint) = match role {
        Loading => (Surface::FarmConcrete, finish.slab),
        Staff => (Surface::FrontageBroomConcrete, finish.walk),
        Staging => (Surface::ShopConcrete, finish.staging),
        Crossing => (Surface::FarmConcrete, finish.slab),
    };
    let surface = if drives { Surface::Asphalt } else { surface };
    let base = if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    };
    let tone = 0.95 + 0.10 * unit(visual_sample(seed, point));
    base.horizontal(at, Vec2::ONE, color(tint, tone));
    if lod == Lod::Far {
        return;
    }

    let [dx, dz] = site.forward;
    let forward = Vec3::new(dx as f32, 0., dz as f32);
    let lateral = Vec3::new(dz as f32, 0., -dx as f32);
    let marks = &mut geom.decor;
    let paint = at + Vec3::Y * 0.006;
    let face = |width, length| {
        if dx == 0 {
            Vec2::new(width, length)
        } else {
            Vec2::new(length, width)
        }
    };
    let neighbour = |across, along| {
        Point::new(
            point.x + dz * across + dx * along,
            point.y - dx * across + dz * along,
        )
    };
    let caution = color([0.95, 0.72, 0.32], 1.0);
    match role {
        Loading => {
            let (across, depth) = parcel_coords(point, site.loading_door, site.forward);
            marks.horizontal(
                paint - forward * 0.489,
                face(0.99, 0.022),
                color(finish.slab, 0.61),
            );
            if across != 0 {
                let side = across.signum() as f32;
                marks.horizontal(
                    paint + lateral * (side * 0.419) + Vec3::Y * 0.001,
                    face(0.085, 0.993),
                    caution,
                );
            }
            if depth == -5 {
                marks.horizontal(paint - forward * 0.32, face(0.92, 0.085), caution);
            }
        }
        Staff => {
            for (side, along) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let next = neighbour(side, along);
                let joins_apron = yard.staff.first() == Some(&point) && side == -1;
                if next == site.id || joins_apron || yard.staff.contains(&next) {
                    continue;
                }
                let shift = lateral * (side as f32 * 0.444) + forward * (along as f32 * 0.444);
                let size = if side == 0 {
                    face(0.994, 0.071)
                } else {
                    face(0.071, 0.994)
                };
                marks.horizontal(paint + shift, size, color(finish.guide, 1.19));
            }
            let (offset, depth) = parcel_coords(point, site.id, site.forward);
            if offset == 0 && depth == -1 {
                // A flush anti-slip edge follows the actual personnel door.
                for strip in [-0.08, 0., 0.08] {
                    marks.horizontal(
                        paint + forward * (0.34 + strip),
                        face(0.71, 0.028),
                        color([0.34, 0.38, 0.37], 0.98),
                    );
                }
            }
        }
        Staging => {
            let pad = yard.staging.as_ref().expect("staging has a signed pad");
            for direction in [-1, 1] {
                let shift = direction as f32 * 0.435;
                if !pad.contains(&neighbour(direction, 0)) {
                    marks.horizontal(paint + lateral * shift, face(0.078, 0.987), caution);
                }
                if !pad.contains(&neighbour(0, direction)) {
                    marks.horizontal(paint + forward * shift, face(0.987, 0.078), caution);
                }
            }
        }
        Crossing => {
            let across =
                yard.staff.contains(&neighbour(-1, 0)) || yard.staff.contains(&neighbour(1, 0));
            let (step, size) = if across {
                (forward, face(0.93, 0.153))
            } else {
                (lateral, face(0.153, 0.93))
            };
            for strip in [-0.33, 0., 0.33] {
                marks.horizontal(paint + step * strip, size, color([0.89, 0.90, 0.84], 1.05));
            }
        }
    }
}
