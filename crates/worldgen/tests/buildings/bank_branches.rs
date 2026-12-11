use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot, Terrain,
    furnishing::dressing::{DressingKind, room_dressings},
    regional::{BankBranch, BankProgram, CivicVenue, RegionalWorld, SiteKind},
    storeys::FloorCellKind,
};

fn step(p: Point, dir: u8) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(dir % 4)];
    Point::new(p.x + x, p.y + y)
}
fn front(s: PropSlot) -> Point {
    step(s.point, s.facing)
}

fn check_shops(w: &RegionalWorld, b: &BankBranch) -> usize {
    use worldgen::{BuildingKind, RoomKind, regional::TractTile};
    let Some(d) = w.settlement_tract_at(b.entrance) else {
        return 0;
    };
    let start = b.street_to_door[0];
    let mut seen = BTreeSet::from([start]);
    let mut todo = VecDeque::from([start]);
    while let Some(p) = todo.pop_front() {
        for dir in 0..4 {
            let q = step(p, dir);
            if matches!(
                d.tile(q),
                Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
            ) && !seen.contains(&q)
                && w.tile(q).walkable()
            {
                seen.insert(q);
                todo.push_back(q);
            }
        }
    }
    let mut total = 0;
    if let Some(park) = &d.park {
        for &door in &park.frontages {
            if w.building_id_at(door) == Some(b.building) {
                assert_eq!(w.tile(door).feature, Some(worldgen::Feature::Door));
                assert!((0..4).any(|side| seen.contains(&step(door, side))));
            }
        }
    }
    for parcel in &d.parcels {
        let Some(shop) = parcel.plan().filter(|p| p.kind == BuildingKind::Shop) else {
            continue;
        };
        total += 1;
        assert!(
            seen.contains(&parcel.approach),
            "unserved shop {:?}",
            shop.id
        );
        assert_eq!(w.tile(shop.door).feature, Some(worldgen::Feature::Door));
        let f = shop.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let mut inside = BTreeSet::from([shop.door]);
        let mut queue = VecDeque::from([shop.door]);
        while let Some(p) = queue.pop_front() {
            for dir in 0..4 {
                let q = step(p, dir);
                if f.cell(q).is_some_and(|c| c.walkable())
                    && !w.ground_detail_blocks_at(q)
                    && inside.insert(q)
                {
                    queue.push_back(q);
                }
            }
        }
        for (room, role) in [
            (RoomKind::Retail, PropRole::Counter),
            (RoomKind::Retail, PropRole::Shelf),
            (RoomKind::Storage, PropRole::Shelf),
        ] {
            assert!(
                f.props.iter().any(|s| s.role == role
                    && f.cell(s.point) == Some(FloorCellKind::Room(room))
                    && inside.contains(&front(*s))),
                "missing accessible {room:?} {role:?} at {:?}",
                shop.id
            );
        }
        for s in &f.props {
            assert!(w.ground_detail_blocks_at(s.point));
            assert_eq!(w.building_id_at(s.point), Some(shop.id));
        }
    }
    total
}
fn reach(plan: &BuildingPlan, branch: &BankBranch) {
    let floor = plan
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(branch.level)
        .unwrap();
    let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    assert_eq!(
        occupied.len(),
        floor.props.len(),
        "two cases occupy one square"
    );
    let public: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|c| c.kind.walkable() && !occupied.contains(&c.point))
        .map(|c| c.point)
        .collect();
    let mut seen = BTreeSet::from([plan.door]);
    let mut queue = VecDeque::from([plan.door]);
    while let Some(p) = queue.pop_front() {
        for dir in 0..4 {
            let q = step(p, dir);
            if public.contains(&q) && !branch.queue_blocks(p, q) && seen.insert(q) {
                queue.push_back(q);
            }
        }
    }
    assert_eq!(public, seen, "disconnected floor in {:?}", branch.program);
    assert!(
        branch
            .counter_run
            .windows(2)
            .all(
                |w| w[0].point.x.abs_diff(w[1].point.x) + w[0].point.y.abs_diff(w[1].point.y) == 1
                    && w[0].facing == w[1].facing
            )
    );
    for case in &branch.counter_run {
        assert!(floor.props.contains(case) && case.role == PropRole::Counter);
        assert!(seen.contains(&front(*case)) && seen.contains(&step(case.point, case.facing + 2)));
    }
    assert_eq!(branch.customer, front(branch.teller));
    assert_eq!(
        branch.clerk,
        step(branch.teller.point, branch.teller.facing + 2)
    );
    for chair in &branch.waiting {
        assert!(seen.contains(&front(*chair)));
    }
    for art in &branch.wall_art {
        assert_eq!(floor.cell(art.wall), Some(FloorCellKind::Wall));
        assert!(seen.contains(&step(art.wall, art.facing)));
    }
    if let Some(d) = &branch.office {
        assert_eq!(branch.program, BankProgram::OfficeBonsai);
        for s in d
            .secondary_desk
            .iter()
            .chain(&d.visitor_table)
            .chain(&d.records)
            .chain([&d.visitor_chair, &d.secondary_chair])
        {
            assert!(floor.props.contains(s) && seen.contains(&front(*s)));
        }
        assert_eq!(
            step(front(d.secondary_chair), d.secondary_chair.facing),
            d.secondary_desk[0].point
        );
        assert_eq!(
            step(front(d.visitor_chair), d.visitor_chair.facing),
            d.secondary_desk[0].point
        );
        assert_eq!(d.visitor_chair.facing, (d.secondary_chair.facing + 2) % 4);
        for shelf in &d.records {
            assert_eq!(
                floor.cell(step(shelf.point, shelf.facing + 2)),
                Some(FloorCellKind::Wall)
            );
        }
        assert_eq!(d.partitions.len(), 8);
        for run in d.partitions.chunks_exact(4) {
            assert!(run.windows(2).all(|p| {
                p[0].facing == p[1].facing
                    && [1, 3]
                        .into_iter()
                        .any(|side| step(p[0].point, p[0].facing + side) == p[1].point)
            }));
        }
        assert_ne!(d.partitions[0].facing % 2, d.partitions[4].facing % 2);
        assert!(
            d.desk
                .iter()
                .all(|s| floor.props.contains(s) && seen.contains(&front(*s)))
        );
        assert_eq!(
            d.desk[0].point.x.abs_diff(d.desk[1].point.x)
                + d.desk[0].point.y.abs_diff(d.desk[1].point.y),
            1
        );
        assert_eq!(step(front(d.chair), d.chair.facing), d.desk[1].point);
        assert!(
            seen.contains(&front(d.chair))
                && seen.contains(&front(d.shelf))
                && seen.contains(&d.door)
        );
    }
    if let Some(s) = branch.terminal {
        assert_eq!(branch.program, BankProgram::TellerTerminal);
        assert_eq!(branch.public_counter.len(), 8);
        assert_eq!(branch.public_counter[0], s);
        for pair in branch.public_counter.chunks_exact(2) {
            assert_eq!(pair[0].facing, pair[1].facing);
            assert!(
                [1, 3]
                    .into_iter()
                    .any(|side| step(pair[0].point, pair[0].facing + side) == pair[1].point)
            );
        }
        let plant = branch.terminal_plant.unwrap();
        assert!(branch.plants.contains(&plant));
        assert!((0..4).any(|d| step(s.point, d) == plant.point));
        assert!((0..4).any(|d| step(branch.public_counter[3].point, d) == plant.point));
        for c in &branch.public_counter {
            assert!(!branch.counter_run.contains(c) && seen.contains(&front(*c)));
        }
        for c in &branch.public_counter[..4] {
            assert!(seen.contains(&step(c.point, c.facing + 2)));
        }
        let sofa = branch.waiting_sofa.as_ref().unwrap();
        assert_eq!(sofa.seats.len(), 2);
        assert!(
            sofa.seats
                .iter()
                .all(|&p| seen.contains(&step(p, sofa.facing)))
        );
        assert!(seen.contains(&front(sofa.coffee_table.unwrap())));
        assert_eq!(branch.terminal_files.len(), 2);
        assert_eq!(branch.waste_bins.len(), 2);
        assert_eq!(branch.queue_rails.len(), 13);
        assert_eq!(branch.queue_boundaries().count(), 8);
        assert_eq!(
            branch
                .queue_rails
                .iter()
                .filter(|s| occupied.contains(&s.point))
                .count(),
            4
        );
        for run in branch.queue_rails.chunks_exact(3) {
            assert!(run.windows(2).all(|p| {
                p[0].facing == p[1].facing
                    && [1, 3]
                        .into_iter()
                        .any(|d| step(p[0].point, p[0].facing + d) == p[1].point)
            }));
            for s in &run[..2] {
                assert!(
                    branch.queue_blocks(s.point, front(*s))
                        && branch.queue_blocks(front(*s), s.point)
                );
                assert!(!branch.queue_blocks(s.point, step(s.point, s.facing + 1)));
            }
            assert!(!branch.queue_blocks(run[2].point, front(run[2])));
        }
        assert!(!branch.counter_run.contains(&s));
        assert!(
            floor.props.contains(&s)
                && seen.contains(&front(s))
                && seen.contains(&step(s.point, s.facing + 2))
        );
    }
}

#[test]
fn every_registered_bank_keeps_a_complete_street_and_both_operating_sides() {
    let mut total = BTreeSet::new();
    let mut shops = 0;
    for seed in [42, 191, 170219] {
        let w = RegionalWorld::new(seed).unwrap();
        assert_eq!(
            w.public_venues()
                .filter(|p| p.civic_venue() == Some(CivicVenue::Bank))
                .count(),
            w.bank_branches().count()
        );
        for b in w.bank_branches() {
            shops += check_shops(&w, b);
            total.insert(b.program);
            let p = w
                .find_site(b.entrance, SiteKind::Bank, 1, |p| {
                    (p.id == b.building).then(|| p.clone())
                })
                .unwrap();
            assert_eq!(Some(b), w.bank_branch(p.id));
            assert_eq!(b.level, 0);
            assert_eq!(b.street_to_door.last(), Some(&p.door));
            assert_eq!(w.tile(b.street_to_door[0]).terrain, Terrain::Road);
            for &q in &b.street_to_door[1..b.street_to_door.len() - 1] {
                assert_eq!(w.tile(q).terrain, Terrain::Pavement, "public walk at {q:?}");
                assert!(w.tile(q).walkable());
            }
            for s in &p.props {
                assert_eq!(w.building_id_at(s.point), Some(p.id));
                assert!(w.ground_detail_blocks_at(s.point));
            }
            assert!(!w.ground_detail_blocks_at(b.customer) && !w.ground_detail_blocks_at(b.clerk));
            let f = p.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            if b.program != BankProgram::Compact {
                let bays: Vec<_> = w
                    .catalogued_parking_bays()
                    .filter(|bay| bay.site == p.id)
                    .collect();
                assert_eq!(bays.len(), 2, "two accessible stalls for {:?}", p.id);
                let mut gap = u32::MAX;
                for bay in bays {
                    assert!(w.parking_pavement_at(bay.aisle_point()));
                    assert!(w.tile(bay.aisle_point()).walkable());
                    let [dx, dy] = bay.forward;
                    for a in -2..=2 {
                        for s in -1..=1 {
                            let q = Point::new(
                                bay.center.x + a * dx + s * dy,
                                bay.center.y + a * dy - s * dx,
                            );
                            assert!(w.parking_pavement_at(q));
                            for c in &f.cells {
                                if matches!(c.kind, FloorCellKind::Room(_)) {
                                    gap = gap.min(
                                        c.point.x.abs_diff(q.x).saturating_sub(1).pow(2)
                                            + c.point.y.abs_diff(q.y).saturating_sub(1).pow(2),
                                    );
                                }
                            }
                        }
                    }
                }
                assert_eq!(
                    gap,
                    if b.program == BankProgram::OfficeBonsai {
                        9
                    } else {
                        16
                    }
                );
            }
            let marks = room_dressings(seed, 62, &p, f);
            let booked: BTreeSet<_> = marks
                .iter()
                .map(|m| {
                    assert_eq!(m.kind, DressingKind::Bookcase);
                    m.anchor
                })
                .collect();
            let shelves: BTreeSet<_> = b
                .office
                .iter()
                .flat_map(|o| std::iter::once(&o.shelf).chain(&o.records))
                .map(|s| s.point)
                .collect();
            assert_eq!(booked, shelves);
            assert_eq!(
                b.counter_run.len(),
                if b.program == BankProgram::Compact {
                    3
                } else {
                    8
                }
            );
            reach(&p, b);
        }
    }
    assert_eq!(
        total,
        BTreeSet::from([
            BankProgram::OfficeBonsai,
            BankProgram::TellerTerminal,
            BankProgram::Compact
        ])
    );
    assert!(shops > 0);
}

#[test]
fn archived_branches_keep_their_door_and_divided_counter() {
    let w = RegionalWorld::with_version(42, 61).unwrap();
    assert_eq!(w.bank_branches().count(), 0);
    for (id, area) in [
        (Point::new(-29543, -168658), 168),
        (Point::new(-106357, -31036), 126),
    ] {
        let p = w
            .find_site(id, SiteKind::Bank, 1, |p| (p.id == id).then(|| p.clone()))
            .unwrap();
        assert_eq!(p.tiles.len(), area);
        assert_eq!(
            p.props
                .iter()
                .filter(|s| s.role == PropRole::Counter)
                .count(),
            4
        );
    }
}
