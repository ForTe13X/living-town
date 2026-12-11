use super::*;
use sandbox_world::stock::ItemStack;

#[test]
fn removable_goods_stand_on_the_folded_decks_in_either_kit() {
    for name in ["coastal", "survey"] {
        let kit = Kit::builtin(name).unwrap();
        for (rack, item_kind) in [
            (ReserveRack::Medical, ItemKind::Bandage),
            (ReserveRack::Medical, ItemKind::Antiseptic),
            (ReserveRack::Linen, ItemKind::Cloth),
        ] {
            for facing in 0..4 {
                let mut carrier = Batch::default();
                rack.draw(&mut carrier, &kit, facing, Vec3::ZERO, Lod::Near);
                let mut distant = Batch::default();
                rack.draw(&mut distant, &kit, facing, Vec3::ZERO, Lod::Mid);
                assert!(distant.positions.len() < carrier.positions.len());
                for y in rack.decks() {
                    for mesh in [&carrier, &distant] {
                        assert!(mesh.positions.chunks_exact(4).any(|face| {
                            face.iter().all(|p| (p[1] - y).abs() < 0.00001)
                                && (Vec3::from_array(face[0]) - Vec3::from_array(face[2])).length()
                                    > 0.9
                        }));
                    }
                }
            }
            let mut bin = StockContainer {
                at: StoreyPosition {
                    level: 1,
                    point: Point::new(1, 0),
                },
                role: PropRole::Shelf,
                room: RoomKind::Storage,
                facing: 1,
                wall_mounted: false,
                display_capacity: None,
                weight_limit: None,
                stacks: vec![ItemStack {
                    item: item_kind,
                    quantity: 3,
                }],
            };
            for remaining in (0..=3).rev() {
                if remaining > 0 {
                    bin.stacks[0].quantity = remaining;
                } else {
                    bin.stacks.clear();
                }
                let (goods, linen, _) =
                    display_with_tray(&bin, &kit, None, false, false, Some(rack), None);
                let object_count = goods.positions.len() + linen.positions.len();
                assert_eq!(object_count == 0, remaining == 0);
                for (index, y) in rack.decks().into_iter().enumerate() {
                    let on_tier = goods
                        .positions
                        .iter()
                        .chain(&linen.positions)
                        .filter(|p| p[1] >= y && p[1] < y + 0.34)
                        .count();
                    assert_eq!(on_tier > 0, index < usize::from(remaining));
                }
            }
        }
    }
}

#[test]
fn fitted_reserve_use_and_signed_storey_select_the_carrier() {
    use worldgen::regional::{RegionalWorld, SiteKind};
    let world = Sandbox::new_site_visit(13781, SiteKind::Hospital).unwrap();
    let plan = world.active_building_plan().unwrap();
    let storeys = plan.resolved_storeys.as_ref().unwrap();
    let archived = WorldSource::Region(Box::new(RegionalWorld::with_version(13781, 47).unwrap()));
    let kit = Kit::default();
    let mut found = [false; 3];
    for floor in &storeys.floors {
        let furnishings = Furnishings {
            kit: &kit,
            live: true,
            venue: None,
            school: None,
            clinical: ReserveFloor::grade(&world, plan),
            dressing: None,
            workshop: false,
        }
        .at_floor(floor.level, Lod::Near);
        for slot in &floor.props {
            let at = StoreyPosition {
                point: slot.point,
                level: floor.level,
            };
            assert!(ReserveRack::at(&archived, at, slot.role).is_none());
            if let Some(rack) = ReserveRack::at(world.worldgen(), at, slot.role) {
                assert!(ReserveRack::at(world.worldgen(), at, PropRole::Table).is_none());
                let mut actual = Batch::default();
                let mut models = vec![];
                assert!(furnishings.place(
                    &mut actual,
                    &mut models,
                    floor.cell(slot.point),
                    slot,
                    Vec3::ZERO
                ));
                assert!(models.is_empty());
                let mut expected = Batch::default();
                rack.draw(&mut expected, &kit, slot.facing, Vec3::ZERO, Lod::Near);
                assert_eq!(expected.positions, actual.positions);
                found[0] |= floor.level == 0 && rack == ReserveRack::Medical;
                found[1] |= floor.level > 0 && rack == ReserveRack::Linen;
            } else if slot.role == PropRole::Shelf {
                found[2] = true;
            }
        }
    }
    assert_eq!(found, [true; 3]);
}
