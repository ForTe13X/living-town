//! Project the fitted ward's working areas and supported equipment.
use super::*;
use worldgen::regional::{WardObservation, WardObservationLayout, WardObservationZone};

pub(in crate::assembly_view) fn rooms<'a>(
    world: &'a Sandbox,
    plan: &BuildingPlan,
) -> &'a [WardObservation] {
    match world.worldgen() {
        WorldSource::Region(region) if plan.kind == BuildingKind::Hospital => {
            region.ward_observations(plan.id)
        }
        _ => &[],
    }
}

pub(in crate::assembly_view) fn floor(
    mesh: &mut Batch,
    at: Vec3,
    ward: &WardObservation,
    zone: WardObservationZone,
    point: Point,
) {
    use WardObservationZone::*;
    let tint = match (ward.layout, zone) {
        (_, Entry) => [0.80, 0.81, 0.74],
        (_, Circulation) => [0.83, 0.85, 0.80],
        (WardObservationLayout::Open, Bedside) => [0.65, 0.76, 0.72],
        (_, Bedside) => [0.72, 0.80, 0.77],
        (_, Supply) => [0.76, 0.76, 0.67],
        (_, Observation) => [0.60, 0.71, 0.71],
    };
    mesh.horizontal(at, Vec2::ONE, color(tint, 1.));
    if !matches!(zone, Observation | Supply) {
        return;
    }
    for (dx, dy) in SIDES {
        let next = Point::new(point.x + dx, point.y + dy);
        if !matches!(ward.zone_at(next), Some(Circulation | Bedside)) {
            continue;
        }
        let at = at + Vec3::new(dx as f32 * 0.46, 0.002, dy as f32 * 0.46);
        let size = if dx == 0 {
            Vec2::new(0.94, 0.045)
        } else {
            Vec2::new(0.045, 0.94)
        };
        mesh.horizontal(at, size, color([0.36, 0.55, 0.54], 1.));
    }
}

pub(in crate::assembly_view) struct Models {
    stand: Handle<WorldAsset>,
    tray: Handle<WorldAsset>,
}

impl Models {
    pub(in crate::assembly_view) fn load(server: &AssetServer) -> Self {
        let get = |name: &str| {
            server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/clinical127-{name}.glb")),
            )
        };
        Self {
            stand: get("observation-stand"),
            tray: get("bedside-tray"),
        }
    }

    pub(in crate::assembly_view) fn place(
        &self,
        commands: &mut Commands,
        (root, section): (Entity, inhabited::Section),
        ward: &WardObservation,
        floor: &FloorPlan,
        mut table_clear: impl FnMut(Point) -> bool,
        items: &mut Vec<(Point, Entity)>,
    ) {
        let mut mount = |slot: worldgen::PropSlot, height, asset: &Handle<WorldAsset>| {
            let base = section.base(
                StoreyPosition {
                    point: slot.point,
                    level: floor.level,
                },
                BuildingKind::Hospital,
            );
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
            let entity = commands
                .spawn((
                    Transform::from_translation(base + Vec3::Y * height).with_rotation(rotation),
                    Visibility::Hidden,
                    WorldAssetRoot(asset.clone()),
                    ChildOf(root),
                ))
                .id();
            items.push((slot.point, entity));
        };
        if let Some(station) = &ward.station {
            mount(station.slot, 0., &self.stand);
        }
        if let Some(table) = floor.props.iter().find(|slot| {
            slot.role == PropRole::Table
                && ward.zone_at(slot.point).is_some()
                && ward
                    .station
                    .as_ref()
                    .is_none_or(|station| station.slot.point != slot.point)
                && table_clear(slot.point)
        }) {
            mount(*table, 0.881, &self.tray);
        }
    }
}
