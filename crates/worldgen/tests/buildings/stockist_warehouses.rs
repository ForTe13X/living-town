use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Feature, Point, PropRole,
    regional::{
        IndustrialRackKind, IndustrialSite, IndustryKind, MACHINE_SHOP_REGION_GENERATOR_VERSION,
        RegionalWorld, STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION, StockistEquipment,
        StockistZone,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const DOCK_COLUMN: i32 = -5;

fn offset(point: Point, (x, y): (i32, i32)) -> Point {
    Point::new(point.x + x, point.y + y)
}

fn at(site: IndustrialSite, column: i32, row: i32) -> Point {
    let [fx, fy] = site.forward;
    let across = column - DOCK_COLUMN;
    offset(
        site.loading_door,
        (across * fy + row * fx, -across * fx + row * fy),
    )
}

fn local(site: IndustrialSite, point: Point) -> (i32, i32) {
    let [fx, fy] = site.forward;
    let (dx, dy) = (point.x - site.loading_door.x, point.y - site.loading_door.y);
    (dx * fy - dy * fx + DOCK_COLUMN, dx * fx + dy * fy)
}

fn connected(floor: &FloorPlan, start: Point, free: &BTreeSet<Point>) -> BTreeSet<Point> {
    assert!(
        free.contains(&start),
        "blocked starting threshold {start:?}"
    );
    let mut queue = VecDeque::from([start]);
    let mut visited = BTreeSet::from([start]);
    while let Some(point) = queue.pop_front() {
        for delta in CARDINAL {
            let next = offset(point, delta);
            if free.contains(&next)
                && !matches!(
                    floor.edge_between(point, next).map(|edge| edge.kind),
                    Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
                )
                && visited.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    visited
}

fn assert_lanes(site: IndustrialSite, reserve_row: i32, last_row: i32, free: &BTreeSet<Point>) {
    let staff = local(site, site.id).0;
    // The original single loading leaf opens into a three-metre aisle.
    // Stop at the retained rear partition rather than claiming its wall or reserve.
    for row in 1..reserve_row {
        for column in DOCK_COLUMN - 1..=DOCK_COLUMN + 1 {
            let point = at(site, column, row);
            assert_eq!(site.stockist_zone(point), Some(StockistZone::Freight));
            assert!(free.contains(&point), "freight aisle blocked at {point:?}");
        }
    }
    for row in 1..last_row {
        for column in staff - 1..=staff {
            let point = at(site, column, row);
            assert_eq!(site.stockist_zone(point), Some(StockistZone::Staff));
            assert!(free.contains(&point), "staff aisle blocked at {point:?}");
        }
    }
}

fn assert_warehouse(
    archived: &RegionalWorld,
    current: &RegionalWorld,
    before: IndustrialSite,
    site: IndustrialSite,
) -> bool {
    use IndustrialRackKind::{Bulk, Receiving, SleeveDispatch, SteelCradle};

    assert!(!before.has_stockist_floor());
    assert!(site.has_stockist_floor());
    let old_building = before.plan();
    let building = site.plan();
    assert_eq!(old_building.tiles, building.tiles);
    assert_eq!(old_building.storeys, building.storeys);
    let old = old_building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let floor = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    assert_eq!(old.edges, floor.edges);
    assert_eq!(
        old.cells
            .iter()
            .filter(|cell| !matches!(cell.kind, FloorCellKind::Room(_)))
            .collect::<Vec<_>>(),
        floor
            .cells
            .iter()
            .filter(|cell| !matches!(cell.kind, FloorCellKind::Room(_)))
            .collect::<Vec<_>>()
    );
    assert!(
        archived
            .industrial_stock_racks(&old_building, old)
            .is_empty(),
        "v168 stockist unexpectedly gained v169 rack carriers"
    );

    let solid: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let free: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind.walkable() && !solid.contains(&cell.point))
        .map(|cell| cell.point)
        .collect();
    let loading = connected(floor, site.loading_door, &free);
    let staff = connected(floor, site.id, &free);
    for door in [site.id, site.loading_door, site.stockroom_door] {
        assert_eq!(floor.cell(door), Some(FloorCellKind::Door));
        assert_eq!(archived.tile(door).feature, Some(Feature::Door));
        assert_eq!(current.tile(door).feature, Some(Feature::Door));
        assert!(
            loading.contains(&door) && staff.contains(&door),
            "isolated door {door:?}"
        );
    }
    assert_eq!(
        loading.len(),
        free.len(),
        "disconnected floor reached from {:?}",
        site.loading_door
    );
    assert_eq!(
        staff.len(),
        free.len(),
        "disconnected floor reached from {:?}",
        site.id
    );
    let (reserve_col, reserve_row) = local(site, site.stockroom_door);
    let reserve_entry = at(site, reserve_col, reserve_row + 1);
    assert_eq!(
        site.stockist_zone(reserve_entry),
        Some(StockistZone::Reserve)
    );
    assert!(free.contains(&reserve_entry));
    for slot in &old.props {
        if site.stockist_zone(slot.point) == Some(StockistZone::Reserve) {
            assert!(
                floor.props.contains(slot),
                "changed reserve fixture {slot:?}"
            );
        }
    }
    let last_row = floor
        .cells
        .iter()
        .map(|cell| local(site, cell.point).1)
        .max()
        .unwrap();
    assert_lanes(site, reserve_row, last_row, &free);

    let racks = current.industrial_stock_racks(&building, floor);
    let by_position: BTreeMap<_, _> = racks.iter().map(|rack| (rack.slot.point, rack)).collect();
    let shelves: BTreeSet<_> = floor
        .props
        .iter()
        .filter(|slot| slot.role == PropRole::Shelf)
        .map(|slot| slot.point)
        .collect();
    assert_eq!(
        by_position.keys().copied().collect::<BTreeSet<_>>(),
        shelves
    );
    for rack in &racks {
        let slot = rack.slot;
        let (dx, dy) = CARDINAL[usize::from(slot.facing)];
        assert_eq!(rack.stand, offset(slot.point, (dx, dy)));
        assert!(loading.contains(&rack.stand) && staff.contains(&rack.stand));
        assert!(current.ground_detail_blocks_at(slot.point));
        assert!(!current.ground_detail_blocks_at(rack.stand));
        assert!(floor.edge_between(slot.point, rack.stand).is_none());
        let zone = site.stockist_zone(slot.point);
        match rack.kind {
            Bulk => assert!(matches!(
                zone,
                Some(StockistZone::Bulk | StockistZone::Reserve)
            )),
            Receiving | SteelCradle | SleeveDispatch => assert!(matches!(
                zone,
                Some(StockistZone::Receiving | StockistZone::Dispatch)
            )),
            kind => panic!("unexpected stockist rack kind {kind:?} at {:?}", slot.point),
        }
        for (side, tangent) in [(dy, -dx), (-dy, dx)].into_iter().enumerate() {
            if rack.joins[side] {
                let neighbor = by_position[&offset(slot.point, tangent)];
                assert!(neighbor.joins[1 - side]);
                assert_eq!(neighbor.slot.facing, slot.facing);
                assert_eq!(neighbor.kind, rack.kind);
            }
        }
    }

    let reserve = racks
        .iter()
        .any(|rack| site.stockist_zone(rack.slot.point) == Some(StockistZone::Reserve));
    assert!(reserve, "no retained reserve racks at {:?}", site.id);
    for (column, row, zone, equipment, role) in [
        (
            -11,
            6,
            StockistZone::Receiving,
            StockistEquipment::HandlingSkid,
            PropRole::MachineFrame,
        ),
        (
            -9,
            6,
            StockistZone::Receiving,
            StockistEquipment::CasedSkid,
            PropRole::MachineFrame,
        ),
        (
            5,
            6,
            StockistZone::Dispatch,
            StockistEquipment::CasedSkid,
            PropRole::MachineFrame,
        ),
        (
            5,
            4,
            StockistZone::Dispatch,
            StockistEquipment::PackingBench,
            PropRole::Table,
        ),
    ] {
        let point = at(site, column, row);
        assert_eq!(site.stockist_equipment(point), Some(equipment));
        assert_eq!(site.stockist_zone(point), Some(zone));
        let staging = floor
            .props
            .iter()
            .find(|slot| slot.role == role && slot.point == point)
            .expect("separate receiving and dispatch equipment");
        let stand = offset(staging.point, CARDINAL[usize::from(staging.facing)]);
        assert!(loading.contains(&stand) && staff.contains(&stand));
    }

    for row in 8..=12 {
        for (column, stand) in [(-1, 0), (3, 2)] {
            let rack = by_position[&at(site, column, row)];
            assert_eq!(rack.kind, Bulk);
            assert_eq!(rack.stand, at(site, stand, row));
            assert_eq!(
                rack.joins.iter().filter(|&&joined| joined).count(),
                if row == 8 || row == 12 { 1 } else { 2 }
            );
        }
        for column in 0..=2 {
            assert!(free.contains(&at(site, column, row)));
        }
    }
    for row in [7, 14] {
        for column in -1..=7 {
            let point = at(site, column, row);
            assert_eq!(site.stockist_zone(point), Some(StockistZone::Freight));
            assert!(free.contains(&point), "blocked cross aisle at {point:?}");
        }
    }
    let deep = last_row >= 21;
    for row in 15..=17 {
        assert_eq!(by_position.contains_key(&at(site, 3, row)), deep);
    }
    for row in 11..=13 {
        assert_eq!(by_position.contains_key(&at(site, 7, row)), deep);
    }

    let links: Vec<_> = current
        .machine_shop_freights()
        .filter(|link| link.warehouse == site.id)
        .collect();
    assert!(links.len() <= 1);
    let typed: BTreeSet<_> = racks
        .iter()
        .filter(|rack| matches!(rack.kind, SteelCradle | SleeveDispatch))
        .map(|rack| rack.slot.point)
        .collect();
    assert_eq!(typed.len(), links.len() * 2);
    if let Some(link) = links.first() {
        for (point, kind, position) in [
            (link.raw_stock, SteelCradle, (-10, 4)),
            (link.finished_stock, SleeveDispatch, (7, 6)),
        ] {
            let signed = old.props.iter().find(|slot| slot.point == point).unwrap();
            let rack = by_position[&point];
            assert_eq!(rack.slot, *signed);
            assert_eq!(rack.kind, kind);
            assert_eq!(local(site, point), position);
            assert_eq!(local(site, rack.stand), (position.0, position.1 - 1));
            assert_eq!(rack.kind.deck_heights_mm(), &[235, 770]);
        }
    }

    deep
}

#[test]
fn ordinary_stockists_preserve_gateways_and_provide_clear_two_sided_rack_rows() {
    let mut north_south = 0;
    let mut east_west = 0;
    let mut oriented = BTreeSet::new();
    for seed in [42, 731] {
        let archived =
            RegionalWorld::with_version(seed, MACHINE_SHOP_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION).unwrap();
        let old_links: Vec<_> = archived.machine_shop_freights().collect();
        let links: Vec<_> = current.machine_shop_freights().collect();
        assert!(
            !old_links.is_empty(),
            "missing native stockist fixtures on seed {seed}"
        );
        assert_eq!(
            old_links, links,
            "changed freight or shelf identity on seed {seed}"
        );
        let prior = archived.industrial_sites();
        let sites = current.industrial_sites();
        assert_eq!(prior.len(), sites.len());
        let mut compact = 0;
        let mut deep = 0;
        for (&before, &site) in prior.iter().zip(sites) {
            assert_eq!(before.id, site.id);
            assert_eq!(before.kind, site.kind);
            assert_eq!((before.min, before.max), (site.min, site.max));
            assert_eq!(
                (before.access, before.apron, before.forward),
                (site.access, site.apron, site.forward)
            );
            assert_eq!(before.loading_door, site.loading_door);
            assert_eq!(before.stockroom_door, site.stockroom_door);
            if site.kind != IndustryKind::Warehouse {
                assert_eq!(
                    before, site,
                    "warehouse fitting changed a fabrication parcel"
                );
                continue;
            }
            oriented.insert(site.forward);
            north_south += usize::from(site.forward[1] != 0);
            east_west += usize::from(site.forward[0] != 0);
            if assert_warehouse(&archived, &current, before, site) {
                deep += 1;
            } else {
                compact += 1;
            }
        }
        assert!(compact > 0 && deep > 0);
        println!(
            "Seed {seed}: {compact} compact, {deep} deeper, {} linked stockists",
            links.len()
        );
    }
    assert!(north_south > 0 && east_west > 0);
    assert!(oriented.iter().any(|[x, y]| oriented.contains(&[-x, -y])));
}
