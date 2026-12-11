use std::collections::BTreeSet;
use worldgen::{
    Point, RoomKind, Terrain,
    regional::{
        CIVIC_PLANTING_REGION_GENERATOR_VERSION, HIGHSTREET_COVER_REGION_GENERATOR_VERSION,
        HIGHSTREET_ENTRY_REGION_GENERATOR_VERSION, HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
        HighStreetFacadeOpening as Opening, HighStreetFacadeSide as Side, RegionalWorld,
        ShopDisplayKind, TractCompound,
    },
    storeys::{FloorCellKind as Cell, StoreyPosition},
};

#[test]
fn receiving_kit_keeps_the_signed_threshold_and_both_approaches() {
    let archived =
        RegionalWorld::with_version(42, HIGHSTREET_COVER_REGION_GENERATOR_VERSION).unwrap();
    let current =
        RegionalWorld::with_version(42, HIGHSTREET_ENTRY_REGION_GENERATOR_VERSION).unwrap();
    assert!(
        archived
            .highstreet_compounds()
            .eq(current.highstreet_compounds())
    );

    let mut cohorts = BTreeSet::new();
    for site in current.highstreet_compounds() {
        for shop in [site.produce, site.stationery] {
            let facade = current.highstreet_facade(shop.entrance).unwrap();
            assert_eq!(archived.highstreet_facade(shop.entrance), Some(facade));
            let wall = StoreyPosition {
                point: shop.receiving,
                level: 0,
            };
            let bay = facade.bay(wall, site.forward).unwrap();
            assert_eq!(
                bay.opening,
                Opening::ReceivingEntry {
                    anchor: shop.receiving
                }
            );
            assert_eq!(bay.side, Side::Service);
            let frame = bay.receiving_frame().unwrap();
            assert_eq!(frame.width_mm - 2 * frame.jamb_mm, 784);
            assert_eq!(frame.head_mm - frame.lintel_mm - frame.sill_mm, 2034);
            assert_eq!(frame.hinge_mm, [-389, -316]);
            assert_eq!(frame.leaf_width_mm, 778);
            assert_eq!(
                facade
                    .bays
                    .iter()
                    .filter_map(|bay| bay.receiving_frame())
                    .count(),
                1
            );
            assert!(site.receiving_apron.contains(&bay.outside));
            for point in [bay.wall.point, bay.inside, bay.outside] {
                assert_eq!(archived.tile(point), current.tile(point));
            }
            assert!(current.tile(bay.outside).walkable());
            assert!(current.tile(bay.inside).walkable());
            assert!(!current.tile(wall.point).walkable());
            cohorts.insert((site.is_compact(), site.forward));
        }
    }
    assert_eq!(
        cohorts,
        BTreeSet::from([
            (false, [0, -1]),
            (false, [0, 1]),
            (true, [0, -1]),
            (true, [0, 1]),
        ])
    );
}

#[test]
fn corner_and_midblock_frontages_keep_their_working_apertures_and_real_party_walls() {
    let mut owners_across_a_seam = 0;
    for (seed, host, inward, corner) in [
        (42, Point::new(-112510, 296232), [0, -1], true),
        (99173, Point::new(63581, -209142), [0, 1], true),
        (20261117, Point::new(118817, 87788), [0, -1], false),
    ] {
        let world =
            RegionalWorld::with_version(seed, HIGHSTREET_FACADE_REGION_GENERATOR_VERSION).unwrap();
        let site = world.compound_for_building(host).unwrap();
        assert_eq!(site.forward, inward);
        owners_across_a_seam += assert_site(&world, site);
        assert_eq!(site.side_receiving.is_some(), corner);
    }
    assert!(owners_across_a_seam > 0);
}

#[test]
fn archived_sites_retain_all_buildings_and_access_and_compact_shops_keep_their_unstocked_panes() {
    let old = RegionalWorld::with_version(99173, CIVIC_PLANTING_REGION_GENERATOR_VERSION).unwrap();
    let new =
        RegionalWorld::with_version(99173, HIGHSTREET_FACADE_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(new.version(), HIGHSTREET_FACADE_REGION_GENERATOR_VERSION);
    assert_eq!(new.highstreet_compounds().count(), 58);
    assert!(new.highstreet_compounds().eq(old.highstreet_compounds()));

    for c in new.highstreet_compounds() {
        for id in [c.produce.entrance, c.stationery.entrance, c.lobby] {
            assert!(old.highstreet_facade(id).is_none());
            assert!(
                new.highstreet_facade(id).is_some(),
                "missing v79 profile for {id:?}"
            );
            assert_eq!(
                old.buildings_in_chunk(id.chunk())
                    .iter()
                    .find(|b| b.id == id),
                new.buildings_in_chunk(id.chunk())
                    .iter()
                    .find(|b| b.id == id),
            );
        }
    }
    let control = new
        .compound_for_building(Point::new(63581, -209142))
        .unwrap();
    assert!(
        !control
            .shop_windows
            .iter()
            .any(|w| w.shop == control.stationery.entrance)
    );
    let stationary = new.highstreet_facade(control.stationery.entrance).unwrap();
    assert!(stationary.bays.iter().any(|bay| {
        matches!(
            bay.opening,
            Opening::ShopPane {
                display_depth: None
            }
        )
    }));
    assert!(stationary.bays.iter().all(|bay| {
        !matches!(
            bay.opening,
            Opening::ShopPane {
                display_depth: Some(_)
            }
        )
    }));
    assert!(
        new.highstreet_facade(control.side_receiving.as_ref().unwrap().connector()[0])
            .is_none()
    );
}

fn step(p: Point, [dx, dy]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + dx * n, p.y + dy * n)
}

fn assert_site(world: &RegionalWorld, c: &TractCompound) -> usize {
    let parcels = c.highstreet_frontage.unwrap().parcels.unwrap();
    let mut party_count = 0;
    let mut seam_count = 0;
    let mut curtains = 0;
    let mut stock_panes = 0;
    for id in [c.produce.entrance, c.lobby, c.stationery.entrance] {
        let face = world.highstreet_facade(id).unwrap();
        let address = parcels.addresses.iter().find(|a| a.entrance == id).unwrap();
        assert_eq!(face.building, id);
        let plan = world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
            .unwrap();
        let storeys = plan.resolved_storeys.as_ref().unwrap();
        let mut chunks = BTreeSet::new();
        let mut entries = 0;
        let mut regular = 0;
        let mut receiving = 0;
        for bay in &face.bays {
            assert_eq!(face.bay(bay.wall, bay.outward), Some(bay));
            assert!(
                parcels
                    .sources
                    .iter()
                    .any(|a| (a.left..a.right).contains(&bay.wall.point.x))
            );
            assert_eq!(step(bay.wall.point, bay.outward, 1), bay.outside);
            assert_eq!(step(bay.wall.point, bay.outward, -1), bay.inside);
            assert_eq!(
                world.tract_compound_owner_on(bay.wall.point, bay.wall.level),
                Some(id)
            );
            let floor = storeys.floor(bay.wall.level).unwrap();
            assert!(floor.cell(bay.inside).is_some());
            assert!(floor.cell(bay.outside).is_none());
            assert!(matches!(
                floor.cell(bay.wall.point),
                Some(Cell::Door | Cell::Wall)
            ));
            if chunks.insert(bay.wall.point.chunk()) {
                assert_eq!(
                    world
                        .buildings_in_chunk(bay.wall.point.chunk())
                        .iter()
                        .find(|b| b.id == id),
                    Some(&plan),
                );
            }

            if bay.side == Side::Party {
                assert_eq!(bay.opening, Opening::Blank);
                let other = world.tract_compound_owner_on(bay.outside, bay.wall.level);
                if let Some(other) = other {
                    assert_ne!(other, id);
                    party_count += 1;
                }
            }
            match bay.opening {
                Opening::Blank => {}
                Opening::PublicEntry { anchor } => {
                    assert_eq!(
                        bay.wall,
                        StoreyPosition {
                            point: id,
                            level: 0
                        }
                    );
                    assert_eq!(anchor, address.entrance);
                    assert_eq!(bay.outside, address.outside);
                    assert_eq!(bay.side, Side::Public);
                    assert!(world.tile(bay.outside).walkable());
                    entries += 1;
                }
                Opening::ReceivingEntry { anchor } => {
                    assert_eq!(bay.side, Side::Service);
                    assert_eq!(
                        bay.wall,
                        StoreyPosition {
                            point: anchor,
                            level: 0
                        }
                    );
                    assert!(c.receiving_apron.contains(&bay.outside));
                    receiving += 1;
                }
                Opening::ShopPane { display_depth } => {
                    assert_eq!(bay.wall.level, 0);
                    assert_eq!(bay.side, Side::Public);
                    assert_eq!(bay.shop_dimensions_mm(), Some([900, 490, 2050]));
                    assert_eq!(floor.cell(bay.inside), Some(Cell::Room(RoomKind::Retail)));
                    let ground = world.tile(bay.outside);
                    assert!(matches!(ground.terrain, Terrain::Grass | Terrain::Pavement));
                    assert!(ground.walkable());
                    if let Some(d) = display_depth {
                        assert!(
                            c.shop_windows
                                .iter()
                                .any(|w| w.shop == id && w.wall == bay.wall.point)
                        );
                        assert!(c.displays.iter().any(|display| {
                            matches!(
                                display.kind,
                                ShopDisplayKind::MarketStall | ShopDisplayKind::WritingCabinet
                            ) && display.shop == id
                                && display.point == step(bay.wall.point, bay.outward, -i32::from(d))
                        }));
                        stock_panes += 1;
                    } else {
                        regular += 1;
                    }
                }
                Opening::Curtain(curtain) => {
                    assert_eq!(bay.curtain_dimensions_mm(), Some([890, 770, 1870]));
                    assert_eq!(curtain.wall, bay.wall);
                    assert_eq!(curtain.inside, bay.inside);
                    assert!(
                        worldgen::windows::upper_window_face(
                            &plan,
                            bay.wall.level,
                            bay.inside,
                            curtain.outward
                        )
                        .is_some_and(|inside| inside == Some(curtain))
                    );
                    curtains += 1;
                }
            }
        }
        assert_eq!(entries, 1);
        assert_eq!(receiving, usize::from(id != c.lobby));
        if id != c.lobby {
            assert!(regular > 0);
        }
        seam_count += usize::from(chunks.len() > 1);
    }
    assert!(party_count > 0);
    assert!(curtains > 0);
    assert_eq!(stock_panes, c.shop_windows.len());
    seam_count
}
