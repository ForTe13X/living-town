//! A rack is part of the building. Merchandise is a replaceable mesh
//! under the same root, laid out on the actual supports in the kit.
use super::*;
use crate::assembly_view::sku_atlas::{SkuAtlasBatch, SkuPlacement, SkuShape};
use sandbox_world::{
    stock::ItemKind,
    town_business::{TownShelf, TownStock},
};
use std::collections::BTreeMap;
use worldgen::{NonGridFixtureKind, storeys::StoreyPosition};

#[derive(Default)]
pub(in crate::assembly_view::non_grid) struct Display {
    inventory: BTreeMap<ItemKind, u16>,
    visible: usize,
    child: Option<Entity>,
}

/// Package silhouettes, nominal dimensions in mm and the corresponding
/// label swatch. No visual random choice can create or remove a unit.
fn package(item: ItemKind) -> (SkuShape, Vec3, u8) {
    use ItemKind::*;
    use SkuShape::*;
    let (shape, [x, y, z], label) = match item {
        CornGrain | SoybeanMeal | PelletedFeed => (JarPouchSack, [159, 226, 155], 36),
        CrudeSoyOil => (CylinderCanTin, [144, 218, 144], 20),
        SteelStock => (ToolHardwarePack, [139, 232, 96], 61),
        BearingSleeve => (CylinderCanTin, [106, 148, 106], 34),
        Fiber => (FoldedTextileStack, [153, 146, 168], 85),
        Milk => (BoxCarton, [99, 224, 99], 10),
        CraftSoda => (TallBottle, [84, 243, 84], 43),
        OliveOil => (TallBottle, [86, 248, 86], 20),
        Antiseptic => (TallBottle, [78, 176, 78], 51),
        Shampoo => (TallBottle, [85, 201, 85], 59),
        Detergent => (TallBottle, [116, 232, 116], 66),
        Bandage => (BoxCarton, [116, 98, 74], 9),
        ColdMedicine => (CylinderCanTin, [75, 124, 75], 34),
        Tea => (CylinderCanTin, [103, 146, 103], 28),
        PastaPack => (JarPouchSack, [124, 237, 101], 36),
        Bread => (JarPouchSack, [138, 195, 122], 17),
        Popcorn => (JarPouchSack, [138, 218, 111], 52),
        Soap => (BoxCarton, [112, 83, 84], 19),
        BlankPaper => (BoxCarton, [136, 199, 93], 33),
        Apple | Orange | SaladGreens | Egg | PastryBox | PreparedBreakfast | FishFillet | Ham
        | Meat | Mushrooms | Bacon | CutFlowers => (ProduceCrateTray, [154, 119, 207], 26),
        ConvenienceSandwich => (BoxCarton, [138, 142, 87], 46),
        Paperback | Notebook | ReferenceBook | PictureBook | ReadingGuide | Magazine => {
            (FlatBookMedia, [89, 232, 145], 38)
        }
        WinterCoat | RainBoots | Cloth | BedLinens | Umbrella | Spool => {
            (FoldedTextileStack, [151, 118, 202], 85)
        }
        LightBulb | BatteryPack | CastIronPan | Wrench | Nails => {
            (ToolHardwarePack, [127, 211, 80], 61)
        }
        _ => (BoxCarton, [133, 194, 105], 8),
    };
    (
        shape,
        Vec3::new(x as f32, y as f32, z as f32) * 0.001,
        label,
    )
}

fn tint(item: ItemKind) -> Tint {
    use ItemKind::*;
    match item {
        Apple | Meat | Ham | Bacon => [0.91, 0.21, 0.15, 1.],
        Orange | PastryBox | Bread => [1., 0.65, 0.29, 1.],
        SaladGreens | OliveOil => [0.37, 0.89, 0.29, 1.],
        CutFlowers => [1., 0.37, 0.6, 1.],
        CornGrain | SoybeanMeal => [1., 0.81, 0.41, 1.],
        PelletedFeed => [0.72, 0.51, 0.36, 1.],
        SteelStock | BearingSleeve => [0.60, 0.69, 0.72, 1.],
        CrudeSoyOil => [0.91, 0.42, 0.21, 1.],
        FishFillet | Milk | Antiseptic => [0.77, 0.96, 1., 1.],
        _ => [1.; 4],
    }
}

fn rack_goods(rack: &TownShelf, fit: &kit::Fitted, batch: &mut SkuAtlasBatch) {
    let rows = fit.trays();
    let forward = fit.frame.rot * Vec3::Z;
    let yaw = forward.x.atan2(forward.z);
    let layers = if rack.public { 1 } else { 3 };
    let count = 6 * rows.len();
    for (slot, item) in rack.facings() {
        let slot = usize::from(slot);
        let layer = slot / count;
        // Put the first cases within easy reach. A four-deck reserve
        // rack fills from waist height outwards, then the lowest shelf.
        let deck = (slot % count) / 6;
        let row = &rows[if rows.len() == 4 {
            [2, 1, 3, 0][deck]
        } else {
            deck
        }];
        let pitch = row.width * fit.scale.x / 6.;
        let depth = row.depth * fit.scale.z / layers as f32;
        let (shape, nominal, atlas_slot) = package(item);
        let s = row.unit_scale(nominal, pitch, depth);
        let size = nominal * s;
        let x = ((slot % 6) as f32 - 2.5) * pitch;
        let z = row.front * fit.scale.z - layer as f32 * depth - size.z * 0.5 - 0.006;
        let base_center = fit.frame.point(Vec3::new(x, row.y, z));
        batch.push_tinted(
            SkuPlacement {
                base_center,
                size,
                yaw,
                atlas_slot,
                shape,
            },
            tint(item),
        );
    }
}

fn arrange(
    frame: Frame,
    floor: &TownFloor,
    level: i8,
    role: NonGridBuildingRole,
    stock: &TownStock,
) -> SkuAtlasBatch {
    let mut batch = SkuAtlasBatch::default();
    for &f in floor.fixtures.iter().filter(|f| {
        matches!(
            f.kind,
            NonGridFixtureKind::RetailShelf | NonGridFixtureKind::Workstation
        )
    }) {
        let Some(rack) = stock.shelf_at(StoreyPosition {
            point: f.point,
            level,
        }) else {
            continue;
        };
        let fit = kit::Fitted::installed(frame, f, floor, role, rack.public, stock.tenant);
        rack_goods(rack, &fit, &mut batch);
    }
    batch
}

impl Display {
    pub(in crate::assembly_view::non_grid) fn count(&self) -> usize {
        self.visible
    }

    pub(in crate::assembly_view::non_grid) fn changed(&self, world: &Sandbox) -> bool {
        let Some(fx) = world.active_non_grid_fixtures() else {
            return false;
        };
        !fx.retail_shelves.is_empty()
            && world
                .economy()
                .spoilage
                .site_stocks
                .get(&fx.door)
                .map_or_else(|| !self.inventory.is_empty(), |m| *m != self.inventory)
    }

    pub(in crate::assembly_view::non_grid) fn sync(
        &mut self,
        world: &Sandbox,
        key: NonGridInteriorKey,
        anchor: (Entity, Point),
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
    ) {
        let Some(fx) = world.active_non_grid_fixtures() else {
            return;
        };
        if fx.retail_shelves.is_empty() {
            return;
        }
        let Some(floor) = fx.floor(key.level) else {
            return;
        };
        let Some(b) = world.active_non_grid_building() else {
            return;
        };
        let (parent, origin) = anchor;
        let frame = Frame::storey(&b, section(world, &b).finish(key.level), origin);
        let batch = arrange(frame, floor, key.level, fx.role, &world.town_stock(fx));
        self.visible = batch.sku_count();
        if let Some(prev) = self.child.take() {
            commands.entity(prev).despawn();
        }
        if let Some(mesh) = batch.build_mesh() {
            self.child = Some(
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(assets.sku_atlas_material.clone()),
                        ChildOf(parent),
                    ))
                    .id(),
            );
        }
        self.inventory = world
            .economy()
            .spoilage
            .site_stocks
            .get(&fx.door)
            .cloned()
            .unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::town_business::ShelfLine;
    use worldgen::regional::town_interior::{FixturePlacement, TownDepartment as D};

    #[test]
    fn every_package_is_grounded_in_its_authored_slot_after_the_rack_is_fitted() {
        use ItemKind::*;
        use NonGridBuildingRole::*;
        let samples = [
            Milk, CraftSoda, Tea, Bread, Apple, Paperback, WinterCoat, Wrench,
        ];
        let frame = Frame {
            origin: Vec3::new(-27., 13., 39.),
            rot: Quat::from_rotation_y(1.145),
        };
        let mut checked = 0;
        for (role, dept, layers, decks) in [
            (GroceryShop, D::Market, 1, 5),
            (ClinicApothecary, D::Dispensary, 1, 5),
            (WarehouseDepot, D::Stores, 3, 4),
            (WorkshopIndustrial, D::Receiving, 3, 1),
            (WorkshopIndustrial, D::Dispatch, 3, 1),
        ] {
            for compact in [false, true] {
                for quarter_turns in 0..4 {
                    let kind = if role == WorkshopIndustrial {
                        NonGridFixtureKind::Workstation
                    } else {
                        NonGridFixtureKind::RetailShelf
                    };
                    let mut size = FixturePlacement::size_mm(kind, role, compact);
                    if quarter_turns % 2 == 1 {
                        size.swap(0, 1);
                    }
                    let bounds = FloorRect {
                        min: [71, -455],
                        max: [71 + size[0], size[1] - 455],
                    };
                    let f = FixturePlacement {
                        kind,
                        point: Point::new(11, -26),
                        bounds,
                        room: 0,
                        quarter_turns,
                        compact,
                    };
                    let public = layers == 1;
                    let fit = if role == WorkshopIndustrial {
                        use worldgen::regional::town_interior::BenchUse;
                        let usage = if dept == D::Receiving {
                            BenchUse::Intake
                        } else {
                            BenchUse::Packing
                        };
                        kit::Fitted::handling(frame, f, Some(usage)).unwrap()
                    } else {
                        kit::Fitted::at(frame, f, Some(dept), public)
                    };
                    assert_eq!(fit.trays().len(), decks);
                    let mut rack = TownShelf {
                        at: StoreyPosition {
                            point: f.point,
                            level: 1,
                        },
                        public,
                        goods: Vec::new(),
                    };
                    for slot in 0..6 * layers * decks {
                        let n = slot / 6 % decks;
                        let tray = &fit.trays()[if decks == 4 { [2, 1, 3, 0][n] } else { n }];
                        let pitch = tray.width / 6.;
                        let left = pitch * ((slot % 6) as f32 - 3.);
                        let depth = tray.depth / layers as f32;
                        let front = tray.front - (slot / (6 * decks)) as f32 * depth;
                        let item = samples[(slot + usize::from(quarter_turns)) % samples.len()];
                        rack.goods.clear();
                        rack.goods.push(ShelfLine {
                            item,
                            quantity: 1,
                            unit_price_cents: 100,
                            first_slot: Some(slot as u8),
                        });
                        let mut batch = SkuAtlasBatch::default();
                        rack_goods(&rack, &fit, &mut batch);
                        assert_eq!(batch.sku_count(), 1);
                        let mesh = batch.build_mesh().unwrap();
                        let Some(bevy::mesh::VertexAttributeValues::Float32x3(points)) =
                            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                        else {
                            panic!("missing vertices")
                        };
                        let mut grounded = false;
                        let eps = 0.0001;
                        for &vertex in points {
                            let p = (fit.frame.rot.inverse()
                                * (Vec3::from_array(vertex) - fit.frame.origin))
                                / fit.scale;
                            grounded |= (p.y - tray.y).abs() < eps;
                            assert!(
                                (left - eps..=left + pitch + eps).contains(&p.x)
                                    && (tray.y - eps..=tray.y + tray.room + eps).contains(&p.y)
                                    && (front - depth - eps..=front + eps).contains(&p.z),
                                "{item:?}/{role:?} compact={compact} slot={slot} at {p:?}"
                            );
                        }
                        assert!(grounded, "floating {item:?} at {slot}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 1344);
    }
}
