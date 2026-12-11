use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    IndustryKind, Point, PropRole, Terrain,
    regional::{
        FactoryMachineKind, FactorySector, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION,
        MACHINE_SHOP_REGION_GENERATOR_VERSION, RegionalWorld, SiteKind,
    },
    storeys::FloorPlan,
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn reaches(floor: &FloorPlan, start: Point) -> BTreeSet<Point> {
    let solid: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
    let mut visited = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        for (dx, dy) in DIRECTIONS {
            let near = Point::new(point.x + dx, point.y + dy);
            if floor.cell(near).is_some_and(|kind| kind.walkable())
                && floor.edge_between(point, near).is_none()
                && !solid.contains(&near)
                && visited.insert(near)
            {
                queue.push_back(near);
            }
        }
    }
    visited
}

#[test]
fn machine_shops_pair_reachable_fixtures_without_moving_industrial_sites() {
    let mut orientations = BTreeSet::new();
    for seed in [42, 731] {
        let archived =
            RegionalWorld::with_version(seed, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION)
                .unwrap();
        let current =
            RegionalWorld::with_version(seed, MACHINE_SHOP_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(
            current.industrial_sites().len(),
            archived.industrial_sites().len()
        );
        assert_eq!(archived.machine_shop_freights().count(), 0);
        let mut warehouse_ids = BTreeSet::new();
        let mut count = 0;
        for (&before, &after) in archived
            .industrial_sites()
            .iter()
            .zip(current.industrial_sites())
        {
            let Some(link) = current.machine_shop_freight(after.id) else {
                assert_eq!(before, after);
                continue;
            };
            assert!(warehouse_ids.insert(link.warehouse));
            assert!(before.factory.is_none());
            assert_eq!(before.kind, IndustryKind::Fabrication);
            assert_eq!(after.factory, Some(FactorySector::Metalworking));
            assert_eq!(after.id, before.id);
            assert_eq!((after.min, after.max), (before.min, before.max));
            assert_eq!(after.loading_door, before.loading_door);
            assert_eq!(after.stockroom_door, before.stockroom_door);
            assert_eq!(after.access, before.access);
            assert_eq!(after.forward, before.forward);
            orientations.insert(after.forward);
            count += 1;

            let warehouse = current.industrial_site_at(link.warehouse).unwrap();
            assert_eq!(warehouse.kind, IndustryKind::Warehouse);
            assert_eq!(
                warehouse,
                archived.industrial_site_at(link.warehouse).unwrap()
            );
            assert!(link.road.len() > 1);
            assert!(link.road.iter().all(|&p| {
                matches!(current.tile(p).terrain, Terrain::Road | Terrain::Bridge)
                    && current.tile(p) == archived.tile(p)
            }));
            let metres = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
            assert!(
                link.road
                    .windows(2)
                    .all(|edge| metres(edge[0], edge[1]) == 1)
            );
            assert_eq!(
                link.route_metres,
                link.road.len() as u32 - 1
                    + metres(link.road[0], warehouse.access)
                    + metres(*link.road.last().unwrap(), after.access)
                    + metres(after.access, after.loading_door)
                    + metres(warehouse.access, warehouse.loading_door)
            );

            for (site, [raw, finished]) in [
                (after, [link.receiving, link.dispatch]),
                (warehouse, [link.raw_stock, link.finished_stock]),
            ] {
                assert_ne!(raw, finished);
                let plan = site.plan();
                let archive = archived.industrial_site_at(site.id).unwrap().plan();
                assert_eq!(plan.tiles, archive.tiles);
                assert_eq!(plan.storeys, archive.storeys);
                let plans = plan.resolved_storeys.as_deref().unwrap();
                let floor = plans.floor(0).unwrap();
                let staff = reaches(floor, site.id);
                let freight = reaches(floor, site.loading_door);
                for point in [raw, finished] {
                    let prop = floor.props.iter().find(|prop| prop.point == point).unwrap();
                    assert_eq!(prop.role, PropRole::Shelf);
                    let (dx, dy) = DIRECTIONS[usize::from(prop.facing)];
                    let contact = Point::new(point.x + dx, point.y + dy);
                    assert!(staff.contains(&contact) && freight.contains(&contact));
                }
                if site.id == after.id {
                    assert!(
                        SiteKind::Factory(Some(FactorySector::Metalworking)).matches(seed, &plan)
                    );
                    let machines: Vec<_> = site.machines().collect();
                    assert_eq!(
                        machines.iter().map(|m| m.kind).collect::<Vec<_>>(),
                        [
                            FactoryMachineKind::MetalCutoff,
                            FactoryMachineKind::TurningCenter,
                            FactoryMachineKind::InspectionBench,
                        ]
                    );
                    for machine in machines {
                        assert!(
                            staff.contains(&machine.operator)
                                && freight.contains(&machine.operator)
                        );
                        let cells: Vec<_> = floor
                            .cells
                            .iter()
                            .filter(|cell| machine.local_cell(cell.point).is_some())
                            .collect();
                        assert_eq!(cells.len(), (machine.width * machine.depth) as usize);
                        for cell in cells {
                            assert!(current.ground_detail_blocks_at(cell.point));
                            assert_eq!(current.building_id_at(cell.point), Some(site.id));
                        }
                    }
                }
            }
            println!(
                "seed {seed}: {} m, {:?} to {:?}",
                link.route_metres, link.warehouse, link.shop
            );
        }
        assert!(count > 0, "no paired production halls on seed {seed}");
        println!("seed {seed}: {count} linked machine shops");
    }
    assert!(orientations.len() > 1);
}
