use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::dressing::{DressingKind as K, DressingMount, RoomDressing, room_dressings},
    regional::{RegionalWorld, WorksTenant, WorksTenantKind},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn neighbor(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn validate(f: &FloorPlan, placed: &[RoomDressing]) {
    let slots: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, s)).collect();
    let mut mounts = BTreeSet::new();
    for d in placed {
        assert!(d.variant < 8);
        assert!(
            mounts.insert((d.anchor, d.mount)),
            "double occupancy: {d:?}"
        );
        let Some(FloorCellKind::Room(room)) = f.cell(d.anchor) else {
            panic!("anchor outside room: {d:?}")
        };
        match d.mount {
            DressingMount::Wall => {
                assert_eq!(d.kind, K::Painting);
                assert!(!slots.contains_key(&d.anchor));
                let wall = neighbor(d.anchor, d.facing);
                let edge = f.edge_between(d.anchor, wall).map(|e| e.kind);
                assert!(
                    edge == Some(FloorEdgeKind::Wall)
                        || edge.is_none() && f.cell(wall) == Some(FloorCellKind::Wall)
                );
            }
            DressingMount::Furniture { lateral, depth } => {
                let s = slots[&d.anchor];
                assert_eq!(s.facing, d.facing);
                assert!((-2..=2).contains(&lateral) && (-1..=0).contains(&depth));
                assert!(matches!(
                    (d.kind, s.role),
                    (K::Bookcase, PropRole::Shelf)
                        | (
                            K::Computer | K::Paperwork | K::Bonsai | K::Earthenware,
                            PropRole::Table | PropRole::Counter
                        )
                ));
                if d.kind == K::Bookcase || (d.kind == K::Earthenware && room != RoomKind::Living) {
                    assert!(worldgen::furnishing::stock_surface(room, s.role).is_some());
                }
                assert!((0..4).any(|dir| {
                    let q = neighbor(d.anchor, dir);
                    f.cell(q).is_some_and(|c| c.walkable())
                        && !slots.contains_key(&q)
                        && f.edge_between(d.anchor, q)
                            .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                }));
            }
        }
    }
}
fn counts(ds: &[RoomDressing]) -> BTreeMap<K, usize> {
    let mut counts = BTreeMap::new();
    for d in ds {
        *counts.entry(d.kind).or_insert(0) += 1;
    }
    counts
}

#[test]
fn fitted_offices_keep_operable_geometry_while_their_banks_reverse() {
    for (width, depth) in [(9, 9), (13, 10), (19, 14), (29, 20), (24, 33)] {
        for inward in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            let t = WorksTenant::new(
                WorksTenantKind::Office,
                Point::new(90, 102),
                inward,
                width,
                depth,
            );
            let old = t.with_region_version(53).plan();
            let new = t.with_region_version(54).plan();
            let original = old.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            let floor = new.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(original.cells, floor.cells);
            assert_eq!(original.edges, floor.edges);
            assert_eq!(
                original.props.iter().map(|s| s.point).collect::<Vec<_>>(),
                floor.props.iter().map(|s| s.point).collect::<Vec<_>>()
            );
            assert!(room_dressings(170219, 53, &old, original).is_empty());
            let dressed = room_dressings(170219, 54, &new, floor);
            validate(floor, &dressed);
            let mut reversed = BTreeSet::new();
            for s in &floor.props {
                if s.role == PropRole::Table
                    && floor.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Reading))
                {
                    let front = neighbor(s.point, s.facing);
                    let back = neighbor(front, s.facing);
                    assert!(!floor.props.iter().any(|s| s.point == front));
                    assert!(floor.props.iter().any(|c| c.point == back
                        && c.role == PropRole::Chair
                        && c.facing == (s.facing + 2) % 4));
                    reversed.insert(s.facing);
                }
            }
            // Compact branch offices can have just one clerk.
            if width >= 19 {
                assert_eq!(reversed.len(), 2, "{width}x{depth} faces {inward:?}");
            }
            let mut shuffled = floor.clone();
            shuffled.props.reverse();
            assert_eq!(dressed, room_dressings(170219, 54, &new, &shuffled));
        }
    }
}

#[test]
fn natural_offices_and_showrooms_in_two_counties_fit_to_their_actual_surfaces() {
    for seed in [170219, 191] {
        let r = RegionalWorld::with_version(seed, 54).unwrap();
        let mut domestic = BTreeSet::new();
        for site in r.fringe_sites().iter().take(16) {
            let home = site.plan();
            for f in &worldgen::storeys::plan_building(&home).floors {
                let fitted = room_dressings(seed, 54, &home, f);
                validate(f, &fitted);
                for d in fitted {
                    assert!(!matches!(d.kind, K::Computer));
                    if d.kind == K::Painting {
                        assert!(
                            home.domestic_window_side(seed, f, neighbor(d.anchor, d.facing))
                                .is_none()
                        );
                    }
                    domestic.insert(d.kind);
                }
            }
        }
        assert!(
            domestic.contains(&K::Painting)
                && domestic.contains(&K::Bonsai)
                && domestic.contains(&K::Earthenware),
            "household palette {domestic:?}"
        );
        let mut found = BTreeSet::new();
        for district in r.works_districts() {
            for address in &district.tenants {
                let t = address.tenant;
                if !matches!(t.kind, WorksTenantKind::Office | WorksTenantKind::Retail) {
                    continue;
                }
                let b = address.plan();
                let floor = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
                let ds = room_dressings(seed, 54, b, floor);
                validate(floor, &ds);
                let n = counts(&ds);
                let actual = ds.iter().find(|d| d.kind == K::Painting);
                println!(
                    "seed {seed} {:?} {}x{} door {:?} {n:?}, painting {actual:?}",
                    t.kind, t.width, t.depth, b.door
                );
                if t.kind == WorksTenantKind::Office {
                    found.insert(0);
                    for key in [K::Computer, K::Paperwork, K::Bookcase, K::Painting] {
                        assert!(n.contains_key(&key), "{t:?} {n:?}");
                    }
                    assert_eq!(n[&K::Painting], 1);
                    if t.width >= 15 {
                        assert!(n.contains_key(&K::Bonsai));
                    }
                    if t.width >= 13 && t.depth >= 12 {
                        assert!(n.contains_key(&K::Earthenware));
                    }
                    if let Some(d) = actual {
                        let wall = neighbor(d.anchor, d.facing);
                        if floor.cell(neighbor(wall, d.facing)).is_none() {
                            let (dx, dy) = (wall.x - t.door.x, wall.y - t.door.y);
                            let [fx, fy] = t.inward;
                            let (qx, qy) = (wall.x - d.anchor.x, wall.y - d.anchor.y);
                            let side = qx * fx + qy * fy;
                            let along = if side == 0 {
                                dx * fx + dy * fy
                            } else {
                                dx * fy - dy * fx
                            };
                            let phase = (worldgen::windows::facade_sample(seed, t.door) % 3) as i32;
                            assert!(!(side == -1 && (dx * fy - dy * fx).abs() <= 3));
                            assert!(side == 1 || (along + phase).rem_euclid(4) >= 2);
                        }
                    }
                } else {
                    found.insert(1);
                    assert!(n.contains_key(&K::Earthenware) && n.contains_key(&K::Bonsai));
                    assert!(!n.contains_key(&K::Computer));
                }
            }
        }
        assert_eq!(found.len(), 2);
    }
}
#[test]
fn domestic_art_uses_retained_exterior_or_a_continuous_partition() {
    let seed = 170219;
    let r = RegionalWorld::with_version(seed, 54).unwrap();
    let home = r
        .fringe_sites()
        .iter()
        .find(|s| s.id == Point::new(-113670, 289699))
        .unwrap()
        .plan();
    let site = r
        .studio_transfers()
        .map(|t| &t.receiver)
        .find(|s| s.site.entrance == Point::new(55069, -224684))
        .unwrap();
    let site_plan = site.build_plan(seed);
    for (b, level, anchor, exterior, span) in [
        (&home, 0, Point::new(-113674, 289701), false, 2),
        (&site_plan, 1, Point::new(55055, -224687), true, 3),
    ] {
        let storeys = worldgen::storeys::plan_building(b);
        let f = storeys.floor(level).unwrap();
        let marks = room_dressings(seed, 54, b, f);
        let pic = marks
            .iter()
            .find(|m| m.kind == K::Painting && m.anchor == anchor)
            .unwrap();
        let edge = f.edge_between(anchor, neighbor(anchor, pic.facing));
        let wall = neighbor(anchor, pic.facing);
        assert_eq!(pic.facing, 3);
        let is_exterior = if let Some(e) = edge {
            assert_eq!(e.kind, FloorEdgeKind::Wall);
            f.cell(wall).is_none()
        } else {
            assert_eq!(f.cell(wall), Some(FloorCellKind::Wall));
            f.cell(neighbor(wall, pic.facing)).is_none()
        };
        assert_eq!(is_exterior, exterior);
        let run = |tangent: u8| {
            let mut p = anchor;
            (1..)
                .take_while(|_| {
                    p = neighbor(p, tangent);
                    if f.cell(p) != f.cell(anchor) {
                        return false;
                    }
                    let wall = neighbor(p, pic.facing);
                    if let Some(edge) = f.edge_between(p, wall) {
                        return edge.kind == FloorEdgeKind::Wall
                            && f.cell(wall).is_none() == exterior;
                    }
                    f.cell(wall) == Some(FloorCellKind::Wall)
                        && f.cell(neighbor(wall, pic.facing)).is_none() == exterior
                        && (!exterior
                            || worldgen::windows::compact_window_bay(
                                f,
                                wall,
                                usize::from(pic.facing),
                            )
                            .is_none())
                })
                .count()
        };
        let (left, right) = (run((pic.facing + 3) % 4), run((pic.facing + 1) % 4));
        println!(
            "wall at {anchor:?} level {level}, facing {}, exterior {exterior}, contiguous solid run {} + 1 + {}",
            pic.facing, left, right
        );
        assert_eq!(left + 1 + right, span);
    }
}
