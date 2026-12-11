//! Furniture and loose goods share the same signed workshop fixture.
use super::{BuildingKind, BuildingPlan, ImportedFixture, PropRole, Quat, RoomKind, Sandbox};
use super::{FRAC_PI_2, Transform, Vec2, Vec3, WorldSource, inhabited::stock};
use worldgen::{PropSlot, storeys::FloorCellKind};

const BENCH: &str = "kits/models/workshop157-repair-bench.glb";
const TROLLEY: &str = "kits/models/workshop157-parts-trolley.glb";
const RACK: &str = "kits/models/industrial123-rack-bulk.glb";

pub(super) fn enabled(world: &Sandbox, building: &BuildingPlan) -> bool {
    building.kind == BuildingKind::Workshop
        && matches!(world.worldgen(), WorldSource::Region(region)
            if region.has_fitted_workshop_at(building.id))
}

pub(super) fn placement(
    slot: &PropSlot,
    floor: Option<FloorCellKind>,
    origin: Vec3,
) -> Option<ImportedFixture> {
    let path = match (floor, slot.role) {
        (Some(FloorCellKind::Room(RoomKind::Workshop)), PropRole::Table | PropRole::Counter) => {
            BENCH
        }
        (Some(FloorCellKind::Room(RoomKind::Workshop)), PropRole::MachineFrame) => TROLLEY,
        (Some(FloorCellKind::Room(RoomKind::Storage)), PropRole::MachineFrame) => RACK,
        _ => return None,
    };
    Some(ImportedFixture {
        path,
        pose: Transform::from_translation(origin)
            .with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing))),
    })
}

pub(super) fn stock_top(room: RoomKind, role: PropRole) -> Option<stock::FittedTop> {
    (room == RoomKind::Workshop && matches!(role, PropRole::Table | PropRole::Counter)).then_some(
        stock::FittedTop::Furniture((Vec3::new(0., 0.800, -0.120), Vec2::new(0.620, 0.320))),
    )
}
