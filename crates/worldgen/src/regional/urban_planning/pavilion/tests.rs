use super::*;

#[test]
fn the_promenade_stays_open_and_the_service_door_has_its_own_address() {
    for min in [
        Point::new(0, 0),
        Point::new(-3, -1),
        Point::new(CHUNK_SIZE - 9, CHUNK_SIZE + 1),
    ] {
        let site = build_third_place_site(7, ThirdPlaceKind::CivicPlaza, min);
        let mut atlas = UrbanPlanAtlas::default();
        atlas.insert_third_place(site.clone());
        let door = site.plan.door;
        assert_ne!(door, site.id);
        assert!(!site.contains(door));
        assert_eq!(atlas.building_at(door), Some(site.plan.id));
        assert_eq!(atlas.tile_at(door, 0).unwrap().feature, Some(Feature::Door));
        assert_eq!(atlas.building_at(site.id), None);
        assert_eq!(atlas.building_at(site.spawn_point), None);
        for y in min.y..site.max.y {
            for x in min.x..site.max.x {
                let p = Point::new(x, y);
                let t = atlas.tile_at(p, 10).expect("outdoor surface");
                assert!(t.terrain == Terrain::Pavement && t.feature.is_none());
                assert!(atlas.building_at(p).is_none());
            }
        }
        let fittings = site.plan.fitted_services(0, 42, 400);
        assert_eq!(fittings.washing.len(), 2);
        let mut sides = BTreeSet::new();
        let mut chunks = BTreeSet::new();
        for &p in &site.plan.tiles {
            assert!(!site.contains(p));
            assert_eq!(atlas.building_at(p), Some(site.plan.id));
            if chunks.insert(p.chunk()) {
                let mut buildings = Vec::new();
                atlas.append_buildings_in_chunk(p.chunk(), &mut buildings);
                assert_eq!(buildings.len(), 1);
                assert_eq!(buildings[0].door, door);
            }
        }
        for slot in &fittings.slots {
            let (side, _) = fittings.installation_for(slot).expect("fitted plumbing");
            assert!(sides.insert(side.approach));
            assert!(
                site.fixtures
                    .iter()
                    .any(|f| f.point == slot.point && f.kind == slot.kind)
            );
            assert!(atlas.tile_at(side.approach, 0).unwrap().feature.is_none());
            assert_eq!(atlas.building_at(side.approach), Some(site.plan.id));
        }
    }
}

#[test]
fn a_floor_plan_cannot_offer_a_wall_as_a_working_side() {
    for kind in ThirdPlaceKind::ALL {
        let site = build_third_place_site(1, kind, Point::new(-42, 37));
        let floor = site
            .plan
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        for c in &floor.cells {
            let t = site.building_tile(c.point, 0);
            assert_eq!(c.kind.walkable(), t.feature != Some(Feature::Wall));
        }
        let fitted = site.plan.declared_services(&site.fixtures);
        assert_eq!(fitted.washing.len(), 2);
        for wash in &fitted.washing {
            assert_eq!(site.building_tile(wash.side.approach, 0).feature, None);
        }
    }
}
