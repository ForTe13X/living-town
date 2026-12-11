//! The same signed rack fit drives permanent frames and loose stock.
use super::*;
use std::collections::BTreeMap;
use worldgen::regional::{IndustrialRackKind, IndustrialStockRack};

/// Factory and warehouse finished floors both sit above the structural slab.
pub(super) const PLINTH: f32 = 0.024;

pub(super) fn fit(
    world: &Sandbox,
    plan: &BuildingPlan,
    grade: &FloorPlan,
) -> BTreeMap<Point, IndustrialStockRack> {
    match world.worldgen() {
        WorldSource::Region(region) => region
            .industrial_stock_racks(plan, grade)
            .into_iter()
            .map(|rack| (rack.slot.point, rack))
            .collect(),
        WorldSource::Expedition(_) => BTreeMap::new(),
    }
}

pub(super) fn place(out: &mut BuildingGeometry, rack: IndustrialStockRack, chunk_origin: Vec3) {
    use IndustrialRackKind::*;
    let path = match rack.kind {
        Receiving => "kits/models/industrial123-rack-receiving.glb",
        Bulk => "kits/models/industrial123-rack-bulk.glb",
        Timber => "kits/models/industrial123-rack-timber.glb",
        Textile => "kits/models/industrial123-rack-textile.glb",
        Food => "kits/models/industrial123-rack-food.glb",
        SteelCradle => "kits/models/stockist169-steel-cradle.glb",
        SleeveDispatch => "kits/models/stockist169-dispatch.glb",
    };
    let at = ground(rack.slot.point) - chunk_origin + Vec3::Y * (FLOOR + PLINTH);
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(rack.slot.facing));
    out.interior_imports.push(ImportedFixture {
        path,
        pose: Transform::from_translation(at).with_rotation(turn),
    });
    if rack.kind == Bulk {
        for (side, joined) in [-1., 1.].into_iter().zip(rack.joins) {
            if !joined {
                out.interior.oriented_box(
                    at + turn * Vec3::new(side * 0.417, 0.438, -0.294),
                    Vec3::new(0.034, 0.084, 0.012),
                    turn,
                    color([0.93, 0.66, 0.22], 1.),
                );
            }
        }
    }
}
