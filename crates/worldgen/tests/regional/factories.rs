use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    IndustryKind, Point, PropRole, Terrain,
    regional::{
        FactoryDepartment, FactorySector, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION,
        RegionalWorld, SiteKind, WAREHOUSE_RECEIVING_LAYOUT_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorPlan, plan_building},
};

fn walks(floor: &FloorPlan, root: Point) -> BTreeMap<Point, usize> {
    let solids: BTreeSet<_> = floor.props.iter().map(|p| p.point).collect();
    let mut reached = BTreeMap::from([(root, 0)]);
    let mut queue = VecDeque::from([root]);
    while let Some(p) = queue.pop_front() {
        let depth = reached[&p] + 1;
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if floor.cell(q).is_some_and(|cell| cell.walkable())
                && !solids.contains(&q)
                && floor.edge_between(p, q).is_none()
                && let std::collections::btree_map::Entry::Vacant(entry) = reached.entry(q)
            {
                entry.insert(depth);
                queue.push_back(q);
            }
        }
    }
    reached
}

#[test]
fn factory_supports_fit_both_sides_of_working_lines_and_keep_the_original_operating_distances() {
    let mut open_machine = false;
    let mut total = 0;
    for (seed, ids) in [
        (
            57241,
            &[Point::new(100864, 291527), Point::new(35793, -214991)][..],
        ),
        (170219, &[Point::new(113667, 105496)][..]),
        (21013, &[Point::new(46310, -205280)][..]),
    ] {
        let archive =
            RegionalWorld::with_version(seed, WAREHOUSE_RECEIVING_LAYOUT_REGION_GENERATOR_VERSION)
                .unwrap();
        let world = RegionalWorld::new(seed).unwrap();
        for &id in ids {
            let find = |world: &RegionalWorld| {
                world
                    .industrial_sites()
                    .iter()
                    .copied()
                    .find(|s| s.id == id)
                    .unwrap()
            };
            let old = find(&archive);
            let site = find(&world);
            assert_eq!(
                (
                    site.id,
                    site.loading_door,
                    site.stockroom_door,
                    site.forward
                ),
                (old.id, old.loading_door, old.stockroom_door, old.forward)
            );
            assert!(site.machines().eq(old.machines()));
            assert_eq!(old.workcells().count(), 0);
            let previous = old.plan();
            let current = site.plan();
            let floors = current.resolved_storeys.as_ref().unwrap();
            let old_floors = previous.resolved_storeys.as_ref().unwrap();
            assert_eq!(floors.stairs, old_floors.stairs);
            assert_eq!(floors.floors[1..], old_floors.floors[1..]);
            let a = old_floors.floor(0).unwrap();
            let b = floors.floor(0).unwrap();
            assert_eq!(a.cells, b.cells);
            assert_eq!(a.edges, b.edges);
            let work: Vec<_> = site.workcells().collect();
            assert_eq!(work.len(), 3);
            open_machine |= work
                .iter()
                .any(|cell| cell.supports.iter().all(Option::is_none));
            let supports: BTreeMap<_, _> = work
                .iter()
                .flat_map(|cell| cell.supports.iter().flatten().copied())
                .map(|s| (s.point, s))
                .collect();
            assert!(!supports.is_empty(), "no supports for {seed} {id:?}");
            let actual_props: Vec<_> = b
                .props
                .iter()
                .filter(|p| !supports.contains_key(&p.point))
                .copied()
                .collect();
            if world.corrugated_link(site.id).is_some() {
                assert!(a.props.iter().all(|p| actual_props.contains(p)));
                assert!(
                    actual_props
                        .iter()
                        .filter(|p| !a.props.contains(p))
                        .all(|p| p.role == PropRole::MachineFrame)
                );
            } else {
                assert_eq!(actual_props, a.props);
            }
            for s in supports.values() {
                assert_eq!(site.workcell_support_at(s.point), Some(*s));
                assert!(b.props.iter().any(|p| p.point == s.point
                    && p.role == PropRole::MachineFrame
                    && p.facing == s.facing));
                assert!(world.ground_detail_blocks_at(s.point));
                assert!(!world.ground_detail_blocks_at(s.contact));
                assert_eq!(
                    s.point.x.abs_diff(s.contact.x) + s.point.y.abs_diff(s.contact.y),
                    1
                );
            }
            let roots: Vec<_> = [site.id, site.loading_door, site.stockroom_door]
                .into_iter()
                .chain(site.machines().map(|m| m.operator))
                .collect();
            let shelf_contacts: BTreeSet<_> = a
                .props
                .iter()
                .filter(|p| p.role == PropRole::Shelf)
                .flat_map(|slot| {
                    [(0, -1), (1, 0), (0, 1), (-1, 0)]
                        .map(|(x, y)| Point::new(slot.point.x + x, slot.point.y + y))
                        .into_iter()
                        .filter(|&p| a.cell(p) == a.cell(slot.point))
                })
                .collect();
            let extra_machine_frames: BTreeSet<Point> = if world.corrugated_link(site.id).is_some()
            {
                actual_props
                    .iter()
                    .filter(|p| !a.props.contains(p))
                    .map(|p| p.point)
                    .collect()
            } else {
                BTreeSet::new()
            };
            for &start in &roots {
                let old = walks(a, start);
                let now = walks(b, start);
                assert!(old.keys().all(|p| {
                    now.contains_key(p)
                        || supports.contains_key(p)
                        || extra_machine_frames.contains(p)
                }));
                assert!(
                    roots
                        .iter()
                        .chain(&shelf_contacts)
                        .all(|p| old.get(p) == now.get(p))
                );
            }
            total += supports.len();
            println!(
                "seed {seed} {id:?} {:?}: {} solid supports",
                site.factory,
                supports.len()
            );
        }
    }
    assert!(open_machine && total >= 12);
}
#[test]
fn ordinary_estates_retain_their_addresses_and_reachable_industry_programs() {
    let mut sectors = BTreeMap::<FactorySector, usize>::new();
    let mut orientations = BTreeSet::new();
    let mut originals = 0;
    for seed in [57241, 170219, 47071, 364813, u64::MAX] {
        let world = RegionalWorld::new(seed).unwrap();
        let old =
            RegionalWorld::with_version(seed, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(old.industrial_sites().len(), world.industrial_sites().len());
        let mut per_seed = BTreeMap::<FactorySector, usize>::new();
        for &site in world.industrial_sites() {
            let &archive = old
                .industrial_sites()
                .iter()
                .find(|s| s.access == site.access)
                .expect("preserved road mouth");
            if site.id == archive.id {
                assert_eq!(
                    (site.kind, site.loading_door, site.min, site.max),
                    (archive.kind, archive.loading_door, archive.min, archive.max)
                );
            } else {
                // Only the selected gallery mill can move inland on its original drive.
                assert_eq!(site.factory, Some(FactorySector::WoodProducts));
                assert!(site.mill_gallery().is_some());
                assert_eq!(site.forward, archive.forward);
                let delta = [site.id.x - archive.id.x, site.id.y - archive.id.y];
                assert!(
                    [39, 68]
                        .into_iter()
                        .any(|n| delta == [n * site.forward[0], n * site.forward[1]])
                );
                assert_eq!(
                    [
                        site.loading_door.x - archive.loading_door.x,
                        site.loading_door.y - archive.loading_door.y
                    ],
                    delta
                );
            }
            assert!(archive.factory.is_none());
            let Some(sector) = site.factory else {
                assert_eq!(
                    (
                        site.id,
                        site.access,
                        site.apron,
                        site.loading_door,
                        site.stockroom_door,
                        site.min,
                        site.max,
                        site.forward,
                        site.kind,
                        site.factory,
                        site.mill_gallery(),
                    ),
                    (
                        archive.id,
                        archive.access,
                        archive.apron,
                        archive.loading_door,
                        archive.stockroom_door,
                        archive.min,
                        archive.max,
                        archive.forward,
                        archive.kind,
                        archive.factory,
                        archive.mill_gallery(),
                    )
                );
                if site.kind == IndustryKind::Fabrication {
                    originals += 1
                }
                continue;
            };
            *sectors.entry(sector).or_default() += 1;
            *per_seed.entry(sector).or_default() += 1;
            orientations.insert(site.forward);
            assert_eq!(site.kind, IndustryKind::Fabrication);
            let plan = site.plan();
            assert!(SiteKind::Factory(Some(sector)).matches(seed, &plan));
            let levels = plan_building(&plan);
            assert_eq!(
                plan.storeys,
                archive.plan().storeys + u8::from(site.mill_gallery().is_some())
            );
            let floor = levels.floor(0).unwrap();
            let props: BTreeMap<_, _> = floor.props.iter().map(|s| (s.point, s.role)).collect();
            let open: BTreeSet<_> = floor
                .cells
                .iter()
                .filter(|c| c.kind.walkable() && !props.contains_key(&c.point))
                .map(|c| c.point)
                .collect();
            let mut reached = BTreeSet::from([site.id]);
            let mut pending = VecDeque::from([site.id]);
            while let Some(p) = pending.pop_front() {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = Point::new(p.x + dx, p.y + dy);
                    if open.contains(&n) && reached.insert(n) {
                        pending.push_back(n);
                    }
                }
            }
            assert!(
                reached.contains(&site.stockroom_door) && reached.contains(&site.loading_door),
                "{seed} {sector:?} {site:?}"
            );
            assert_eq!(world.tile(site.access).terrain, Terrain::Road);
            for wanted in [
                FactoryDepartment::FinishedGoods,
                FactoryDepartment::Production,
                FactoryDepartment::Receiving,
                FactoryDepartment::Packing,
                FactoryDepartment::Staff,
            ] {
                assert!(
                    reached
                        .iter()
                        .any(|&p| site.department_at(p) == Some(wanted)),
                    "{sector:?} {wanted:?}"
                );
            }
            assert_eq!(site.machines().count(), 3);
            for m in site.machines() {
                assert!(reached.contains(&m.operator), "{seed} {sector:?} {m:?}");
                assert_eq!(props.get(&m.anchor), Some(&sector.control()));
                let cells: Vec<_> = floor
                    .cells
                    .iter()
                    .filter(|c| m.local_cell(c.point).is_some())
                    .collect();
                assert_eq!(cells.len() as i32, m.width * m.depth);
                for cell in cells {
                    assert_eq!(
                        props.get(&cell.point),
                        Some(&if cell.point == m.anchor {
                            sector.control()
                        } else {
                            PropRole::MachineFrame
                        }),
                        "{seed} {m:?}"
                    );
                    assert!(world.ground_detail_blocks_at(cell.point));
                }
            }
            let m = site.machines().next().unwrap();
            assert_eq!(
                world.chunk(m.anchor.chunk()).tile(m.anchor),
                Some(world.tile(m.anchor))
            );
            assert_eq!(world.building_id_at(m.operator), Some(site.id));
        }
        eprintln!(
            "seed {seed} {per_seed:?} ({} estates)",
            old.industrial_sites().len()
        );
    }
    assert!(originals > 0);
    assert_eq!(orientations.len(), 4);
    assert!(
        [
            FactorySector::TextileMill,
            FactorySector::WoodProducts,
            FactorySector::FoodProcessing,
        ]
        .iter()
        .all(|s| sectors.get(s).is_some_and(|n| *n >= 2)),
        "{sectors:?}"
    );
}
