use sandbox_world::{Sandbox, inhabitants::Activity, stock::ItemKind};
use worldgen::{
    Point,
    furnishing::InteriorUse,
    regional::{FactorySector, SiteKind},
};

#[test]
fn normal_factory_visits_stock_the_controls_and_staff_real_machines() {
    let base = Sandbox::new_region(57241).unwrap();
    let farm_supplied: [(FactorySector, InteriorUse, &[ItemKind]); 3] = [
        (
            FactorySector::TextileMill,
            InteriorUse::Weaving,
            &[ItemKind::Cloth, ItemKind::Spool],
        ),
        (
            FactorySector::WoodProducts,
            InteriorUse::Woodworking,
            &[
                ItemKind::Wrench,
                ItemKind::Nails,
                ItemKind::Timber,
                ItemKind::Pencil,
            ],
        ),
        (
            FactorySector::FoodProcessing,
            InteriorUse::FoodProcessing,
            &[
                ItemKind::Bread,
                ItemKind::Beans,
                ItemKind::Apple,
                ItemKind::Tea,
            ],
        ),
    ];
    for (sector, use_, expected) in farm_supplied {
        let selector = SiteKind::Factory(Some(sector));
        let mut world = base
            .fresh_site_visit(selector)
            .unwrap_or_else(|| panic!("missing {sector:?}"));
        let id = world.active_building_plan().unwrap().id;
        let stations: Vec<_> = world
            .active_stock()
            .into_iter()
            .filter(|s| s.role == sector.control())
            .collect();
        assert_eq!(stations.len(), 3);
        assert!(
            world
                .stock_within_reach()
                .iter()
                .any(|s| s.role == sector.control())
        );
        for s in &stations {
            assert!(!s.stacks.is_empty() && s.stacks.iter().all(|k| expected.contains(&k.item)));
        }
        let mut worked = false;
        let mut carried = false;
        world.advance_inhabitants();
        let due = world.produce_in_transit()[0].due;
        for _ in 1..due + 180 {
            world.advance_inhabitants();
            let people = world.inhabitants();
            for r in people {
                if r.activity == Activity::Working && r.interior_use == use_ && r.jobs > 0 {
                    let d = [(0, -1), (1, 0), (0, 1), (-1, 0)][r.facing as usize];
                    let face = Point::new(r.at.point.x + d.0, r.at.point.y + d.1);
                    worked |= stations.iter().any(|s| s.at.point == face);
                }
                carried |= r.carrying.is_some() || r.deliveries > 0;
            }
            if worked && carried {
                break;
            }
        }
        assert!(
            worked && carried,
            "{sector:?}, working at control {worked}, supply transfer {carried}, {:?}",
            world.inhabitants()
        );
        let loaded = world.restore_json(&world.to_json().unwrap()).unwrap();
        assert_eq!(loaded.active_building_plan().unwrap().id, id);
        assert_eq!(loaded.inhabitants(), world.inhabitants());
        assert_eq!(loaded.active_stock(), world.active_stock());
    }
}
