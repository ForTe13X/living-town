use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{
        dressing::{DressingMount, room_dressings},
        seating::{SeatForm, seating_groups},
    },
    regional::{RegionalWorld, SiteKind, TractParcelKind, WorksTenantKind},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, plan_building},
};
fn step(p: Point, d: u8) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(d % 4)];
    Point::new(p.x + x, p.y + y)
}

#[derive(Default, Debug)]
struct Census {
    rooms: usize,
    sofa_rooms: usize,
    cabinet_rooms: usize,
    physical_table_ends: usize,
    tv_rooms: usize,
    low_rooms: usize,
    shared: usize,
    separate: usize,
    combined: usize,
    neither: usize,
    sofa_tv: usize,
    straight: usize,
    diagonal: usize,
    beside_or_behind: usize,
    opposed: usize,
    tv_distance: BTreeMap<u32, usize>,
    sofa_coffee: usize,
    coffee_straight: usize,
    coffee_distance: BTreeMap<u32, usize>,
}

fn access(f: &FloorPlan, p: Point) -> BTreeSet<Point> {
    let props: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
    let mut seen = BTreeSet::from([p]);
    let mut queue = VecDeque::from([p]);
    while let Some(at) = queue.pop_front() {
        for side in 0..4 {
            let q = step(at, side);
            if !props.contains(&q)
                && f.cell(q).is_some_and(FloorCellKind::walkable)
                && f.edge_between(at, q)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                && seen.insert(q)
            {
                queue.push_back(q)
            }
        }
    }
    seen
}

fn audit(world: &RegionalWorld, b: &BuildingPlan, c: &mut Census) {
    let storeys = plan_building(b);
    for f in storeys.floors.iter().filter(|f| f.level >= 0) {
        let groups = seating_groups(world.seed(), 56, b, f);
        let slots: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, s)).collect();
        assert_eq!(slots.len(), f.props.len());
        let marks = room_dressings(world.seed(), 56, b, f);
        let start = if f.level == 0 {
            b.door
        } else {
            storeys
                .stairs
                .iter()
                .find(|s| s.upper.level == f.level)
                .unwrap()
                .upper
                .point
        };
        let reachable = access(f, start);
        let mut seen = BTreeSet::new();
        for cell in &f.cells {
            if cell.kind != FloorCellKind::Room(RoomKind::Living) || seen.contains(&cell.point) {
                continue;
            }
            let room = f.room_region(cell.point, |_| true);
            seen.extend(room.iter().copied());
            c.rooms += 1;
            let rows: Vec<_> = groups
                .iter()
                .filter(|g| room.contains(&g.seats[0]))
                .collect();
            let sofas: Vec<_> = rows.iter().filter(|g| g.form == SeatForm::Sofa).collect();
            for g in &rows {
                if let Some(tv) = g.television {
                    let front = step(tv.point, tv.facing);
                    assert!(
                        g.seats.iter().any(|s| {
                            (s.x - tv.point.x) * (front.x - tv.point.x)
                                + (s.y - tv.point.y) * (front.y - tv.point.y)
                                > 0
                        }),
                        "screen faces away from every cushion at {:?}",
                        tv.point
                    );
                }
                for &p in &g.seats {
                    assert_eq!(slots[&p].role, PropRole::Chair);
                    assert!(
                        reachable.contains(&step(p, g.facing)),
                        "seat approach {p:?} {:?}",
                        b.door
                    );
                }
                for (p, d) in g
                    .television
                    .map(|t| (t.point, t.facing))
                    .into_iter()
                    .chain(g.coffee_table.map(|t| (t.point, t.facing)))
                {
                    assert!(room.contains(&p));
                    assert_eq!(slots[&p].role, PropRole::Table);
                    assert_eq!(slots[&p].facing, d);
                    assert!(
                        f.edge_between(p, step(p, d)).is_none() && reachable.contains(&step(p, d)),
                        "focal approach {p:?} {:?}",
                        b.door
                    );
                    if f.level == 0 {
                        assert!(world.ground_detail_blocks_at(p));
                    }
                    assert!(
                        marks.iter().all(|m| !(m.anchor == p
                            && matches!(m.mount, DressingMount::Furniture { .. })))
                    );
                }
            }
            if sofas.is_empty() {
                continue;
            }
            c.sofa_rooms += 1;
            let end = sofas.iter().any(|s| {
                [
                    step(s.seats[0], s.facing + 3),
                    step(s.seats[1], s.facing + 1),
                ]
                .into_iter()
                .any(|p| slots.get(&p).is_some_and(|s| s.role == PropRole::Table))
            });
            c.physical_table_ends += usize::from(end);
            c.cabinet_rooms += usize::from(rows.iter().any(|g| g.side_table.is_some()));
            let tv = rows.iter().find_map(|s| s.television);
            let coffee = rows.iter().find_map(|s| s.coffee_table);
            let shared = tv.is_some_and(|t| t.low_stand);
            let low = shared || coffee.is_some();
            c.tv_rooms += usize::from(tv.is_some());
            c.low_rooms += usize::from(low);
            c.shared += usize::from(shared);
            c.separate += usize::from(coffee.is_some());
            c.combined += usize::from(tv.is_some() && low);
            c.neither += usize::from(tv.is_none() && !low);
            for sofa in sofas {
                let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(sofa.facing)];
                for (p, is_tv) in tv
                    .map(|t| (t.point, true))
                    .into_iter()
                    .chain(coffee.map(|t| (t.point, false)))
                {
                    let nearest = sofa
                        .seats
                        .iter()
                        .min_by_key(|s| s.x.abs_diff(p.x) + s.y.abs_diff(p.y))
                        .unwrap();
                    let x = p.x - nearest.x;
                    let y = p.y - nearest.y;
                    let distance = x.unsigned_abs() + y.unsigned_abs();
                    let forward = x * dx + y * dy;
                    let straight = forward > 0 && x * dy == y * dx;
                    if is_tv {
                        c.sofa_tv += 1;
                        c.straight += usize::from(straight);
                        c.diagonal += usize::from(forward > 0 && !straight);
                        c.beside_or_behind += usize::from(forward <= 0);
                        c.opposed += usize::from(tv.unwrap().facing == (sofa.facing + 2) % 4);
                        *c.tv_distance.entry(distance).or_default() += 1;
                    } else {
                        c.sofa_coffee += 1;
                        c.coffee_straight += usize::from(straight);
                        *c.coffee_distance.entry(distance).or_default() += 1;
                    }
                }
            }
        }
    }
}

#[test]
fn regional_focal_furniture_tracks_registered_living_rooms_and_working_approaches() {
    // The last region was held out while calibrating the two housing programs.
    for seed in [170219, 191, 80483] {
        let world = RegionalWorld::with_version(seed, 56).unwrap();
        let mut houses = Census::default();
        let mut studios = Census::default();
        let mut checked_curtains = 0;
        for home in world.fringe_sites().iter().take(32) {
            let plan = world.fringe_house_plan(home.id).unwrap();
            let original = home.plan();
            let shell = plan_building(&original);
            let furnished = plan.resolved_storeys.as_ref().unwrap();
            assert_eq!(shell.stairs, furnished.stairs);
            assert_eq!(original.dwellings, plan.dwellings);
            let bare = shell.floor(0).unwrap();
            let grade = furnished.floor(0).unwrap();
            assert_eq!(bare.cells, grade.cells);
            assert_eq!(bare.edges, grade.edges);
            for fixture in &bare.props {
                assert!(
                    grade
                        .props
                        .iter()
                        .any(|p| p.point == fixture.point && p.role == fixture.role)
                );
            }
            for wall in &bare.cells {
                if let Some(curtain) = original.curtain_bay(seed, bare, wall.point) {
                    assert_eq!(plan.curtain_bay(seed, grade, wall.point), Some(curtain));
                    checked_curtains += 1;
                }
            }
            let allowed = access(grade, plan.door);
            let solids: BTreeSet<_> = grade.props.iter().map(|s| s.point).collect();
            assert!(
                access(bare, original.door)
                    .iter()
                    .all(|p| solids.contains(p) || allowed.contains(p))
            );
            assert_eq!(
                world
                    .buildings_in_chunk(home.id.chunk())
                    .into_iter()
                    .find(|p| p.id == home.id),
                Some(plan.clone())
            );
            audit(&world, &plan, &mut houses);
        }
        assert!(checked_curtains > 0);
        for transfer in world.studio_transfers().take(2) {
            let plan = transfer.receiver.build_plan(seed);
            audit(&world, &plan, &mut studios);
        }
        if seed == 170219 {
            for kind in [SiteKind::Apartment, SiteKind::Shop] {
                let plan = world
                    .find_site(world.spawn(), kind, 256, |b| {
                        let floors = b.resolved_storeys.as_ref()?;
                        (world.studio_building_at(b.door).is_none()
                            && floors
                                .seating
                                .values()
                                .flatten()
                                .any(|g| g.television.is_some()))
                        .then(|| b.clone())
                    })
                    .expect("a streamed district flat with a working screen");
                let mut census = Census::default();
                audit(&world, &plan, &mut census);
                println!("district {kind:?} {:?}: {census:?}", plan.door);
                if kind == SiteKind::Shop {
                    assert!(
                        plan.resolved_storeys
                            .as_ref()
                            .unwrap()
                            .seating
                            .keys()
                            .all(|&level| level > 0)
                    );
                }
            }
        }
        for (label, parcels) in [
            (
                "tract",
                world
                    .settlement_tracts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect::<Vec<_>>(),
            ),
            (
                "urban",
                world
                    .urban_districts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect(),
            ),
        ] {
            let mut c = Census::default();
            for p in parcels
                .into_iter()
                .filter(|p| p.kind == TractParcelKind::Home)
                .take(8)
            {
                audit(&world, &p.plan().unwrap(), &mut c)
            }
            println!("{seed} {label} {c:?}");
        }
        for address in world
            .works_districts()
            .iter()
            .flat_map(|d| &d.tenants)
            .filter(|t| t.tenant.kind == WorksTenantKind::Office)
        {
            let p = address.plan();
            let floor = p.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(
                seating_groups(seed, 55, p, floor),
                seating_groups(seed, 56, p, floor)
            );
        }
        for (label, c) in [("fringe", houses), ("studio", studios)] {
            println!("{seed} {label} {c:?}");
            assert!(c.sofa_rooms > 0 && c.cabinet_rooms * 2 < c.sofa_rooms);
            assert!(c.tv_rooms > c.sofa_rooms / 2 && c.separate > 0);
            assert!(c.straight > c.diagonal && c.opposed > c.sofa_tv / 2);
        }
    }
}
