#[path = "../../examples/shop_gallery_pairs/proof.rs"]
mod proof;
use worldgen::{
    BuildingKind, Point,
    regional::{
        RegionalWorld, SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
        TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn complete_flats_share_a_real_gallery_while_stock_and_older_homes_remain_separate() {
    for (seed, door) in [
        (42, Point::new(73491, -187595)),
        (31122026, Point::new(43922, -271075)),
    ] {
        let v36 = RegionalWorld::with_version(seed, SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION)
            .unwrap();
        let v35 = RegionalWorld::with_version(seed, TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION)
            .unwrap();
        let shop = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|b| b.kind == BuildingKind::Shop && b.door == door)
                .unwrap()
        };
        let plan = shop(&v36);
        let archived = shop(&v35);
        assert_eq!(plan.dwellings.len(), 2);
        assert_eq!(archived.dwellings.len(), 1);
        let access = v36.shop_access_at(door).unwrap();
        let prior = v35.shop_access_at(door).unwrap();
        assert!(prior.is_transverse_rear_court() && !prior.has_shared_gallery());
        assert_eq!(access.dwelling_door, prior.dwelling_door);
        assert_eq!(plan.supply, archived.supply);
        assert_eq!(plan.room_tiles, archived.room_tiles);
        let old = archived.resolved_storeys.as_ref().unwrap();
        let new = plan.resolved_storeys.as_ref().unwrap();
        assert_eq!(old.floor(0), new.floor(0));
        assert_eq!(old.stairs, new.stairs);
        let measured = proof::verify(&plan, &access);
        assert_eq!(
            measured.door_walks,
            if seed == 42 { [1, 12, 0] } else { [1, 9, 0] }
        );
        let other = access.second_dwelling_door.unwrap();
        let approach = Point::new(other.point.x, access.resident_entrance.y);
        assert!(access.is_exterior_stair_cell(approach, 1));
        assert!(!access.is_exterior_stair_cell(approach, 0));
        let old_world = RegionalWorld::with_version(seed, v35.version()).unwrap();
        assert_eq!(shop(&old_world), archived);
    }
}
