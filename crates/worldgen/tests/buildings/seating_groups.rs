use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        seating::{SeatForm, seating_groups},
    },
    regional::{RegionalWorld, TractParcelKind, WorksTenantKind},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, plan_building},
};
fn step(p: Point, f: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(f % 4)];
    Point::new(p.x + dx, p.y + dy)
}
fn reached(f: &FloorPlan, start: Point) -> BTreeSet<Point> {
    let solid: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
    let mut q = VecDeque::from([start]);
    let mut seen = BTreeSet::from([start]);
    while let Some(p) = q.pop_front() {
        for d in 0..4 {
            let n = step(p, d);
            if !solid.contains(&n)
                && f.cell(n).is_some_and(FloorCellKind::walkable)
                && f.edge_between(p, n)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                && seen.insert(n)
            {
                q.push_back(n);
            }
        }
    }
    seen
}

#[derive(Default, Debug)]
struct Census {
    rooms: usize,
    sofa_rooms: usize,
    sofa_and_chair_rooms: usize,
    perpendicular_sofa_rooms: usize,
    sofa_end_cabinet_rooms: usize,
    lit_sofa_end_cabinet_rooms: usize,
    rug_rooms: usize,
    sofa_near_rug_rooms: usize,
    rug_and_painting_rooms: usize,
    groups: usize,
    primaries: usize,
    lamps: usize,
    companion_sofas: usize,
    sofas: usize,
    pairs: usize,
    singles: usize,
    backs: usize,
}
fn audit(seed: u64, old: &BuildingPlan, new: &BuildingPlan, c: &mut Census) {
    let before = plan_building(old);
    let after = plan_building(new);
    assert_eq!(before.stairs, after.stairs);
    assert_eq!(before.floors.len(), after.floors.len());
    assert_eq!(old.door, new.door);
    assert_eq!(old.supply, new.supply);
    assert_eq!(old.dwellings, new.dwellings);
    for (f, g) in before.floors.iter().zip(&after.floors) {
        assert_eq!(f.level, g.level);
        assert_eq!(f.cells, g.cells);
        assert_eq!(f.edges, g.edges);
        assert!(seating_groups(seed, 54, old, f).is_empty());
        let slots: BTreeMap<_, _> = g.props.iter().map(|s| (s.point, s)).collect();
        assert_eq!(slots.len(), g.props.len());
        for existing in &f.props {
            assert_eq!(slots[&existing.point].role, existing.role);
        }
        let start = if g.level == 0 {
            new.door
        } else if let Some(s) = after.stairs.iter().find(|s| s.upper.level == g.level) {
            s.upper.point
        } else {
            continue;
        };
        let reach = reached(g, start);
        let old_reach = reached(f, start);
        for p in old_reach.iter().filter(|p| !slots.contains_key(p)) {
            assert!(
                reach.contains(p),
                "disconnected {p:?} at {start:?} floor {}",
                g.level
            );
        }
        let decor = room_dressings(seed, 55, new, g);
        let groups = seating_groups(seed, 55, new, g);
        let taken: BTreeSet<_> = groups
            .iter()
            .flat_map(|row| row.seats.iter().copied())
            .collect();
        assert_eq!(taken.len(), groups.iter().map(|x| x.seats.len()).sum());
        for slot in g.props.iter().filter(|s| {
            s.role == PropRole::Chair && !f.props.iter().any(|old| old.point == s.point)
        }) {
            assert!(
                taken.contains(&slot.point),
                "new seat {:?} lacks a furnished group in {start:?}",
                slot.point
            );
        }
        let mut flipped = g.clone();
        flipped.props.reverse();
        assert_eq!(groups, seating_groups(seed, 55, new, &flipped));
        let mut seen = BTreeSet::new();
        for tile in &g.cells {
            if tile.kind == FloorCellKind::Room(RoomKind::Living) && !seen.contains(&tile.point) {
                let room = g.room_region(tile.point, |_| true);
                seen.extend(room.iter().copied());
                c.rooms += 1;
                let cabinets: BTreeSet<_> = groups
                    .iter()
                    .filter_map(|s| s.side_table)
                    .filter(|p| room.contains(p))
                    .collect();
                if !cabinets.is_empty() {
                    assert!(decor.iter().any(|m| m.kind == DressingKind::Bonsai && cabinets.contains(&m.anchor)));
                }
                let sofas: Vec<_> = groups
                    .iter()
                    .filter(|s| s.form == SeatForm::Sofa && room.contains(&s.seats[0]))
                    .collect();
                c.sofa_rooms += usize::from(!sofas.is_empty());
                c.sofa_and_chair_rooms += usize::from(
                    !sofas.is_empty()
                        && g.props.iter().any(|s| {
                            s.role == PropRole::Chair
                                && room.contains(&s.point)
                                && sofas.iter().all(|sofa| !sofa.seats.contains(&s.point))
                        }),
                );
                c.perpendicular_sofa_rooms += usize::from(
                    sofas
                        .iter()
                        .any(|a| sofas.iter().any(|b| a.facing % 2 != b.facing % 2)),
                );
                let end_cabinets = sofas
                    .iter()
                    .flat_map(|s| {
                        [
                            step(s.seats[0], s.facing + 3),
                            step(s.seats[1], s.facing + 1),
                        ]
                    })
                    .filter_map(|p| {
                        groups
                            .iter()
                            .find(|row| row.side_table == Some(p) && room.contains(&p))
                    });
                c.sofa_end_cabinet_rooms += usize::from(end_cabinets.clone().next().is_some());
                c.lit_sofa_end_cabinet_rooms +=
                    usize::from(end_cabinets.into_iter().any(|group| group.has_lamp()));
                let mut rugs = groups
                    .iter()
                    .filter(|s| room.contains(&s.seats[0]))
                    .filter_map(|s| s.rug.as_ref());
                let rug = rugs.next();
                assert!(
                    rugs.next().is_none(),
                    "a domestic room has at most one seating rug"
                );
                c.rug_rooms += usize::from(rug.is_some());
                c.sofa_near_rug_rooms += usize::from(rug.is_some_and(|r| {
                    sofas.iter().any(|s| {
                        s.seats.iter().any(|p| {
                            r.cells
                                .iter()
                                .any(|q| p.x.abs_diff(q.x) + p.y.abs_diff(q.y) <= 1)
                        })
                    })
                }));
                let has_painting = decor
                    .iter()
                    .any(|s| s.kind == DressingKind::Painting && room.contains(&s.anchor));
                c.rug_and_painting_rooms += usize::from(rug.is_some() && has_painting);
            }
        }
        for a in groups {
            c.groups += 1;
            c.primaries += usize::from(a.side_table.is_some());
            c.lamps += usize::from(a.has_lamp());
            c.companion_sofas += usize::from(a.side_table.is_none() && a.form == SeatForm::Sofa);
            match a.form {
                SeatForm::Sofa => c.sofas += 1,
                SeatForm::PairedChairs => c.pairs += 1,
                SeatForm::Armchair => c.singles += 1,
            }
            for &p in &a.seats {
                assert_eq!(slots[&p].role, PropRole::Chair);
                assert_eq!(slots[&p].facing, a.facing);
                assert!(
                    reach.contains(&step(p, a.facing)),
                    "blocked seating {p:?} in {start:?}"
                );
            }
            if a.seats.len() == 2 {
                assert_eq!(step(a.seats[0], a.facing + 1), a.seats[1]);
            }
            if let Some(p) = a.side_table {
                assert_eq!(slots[&p].role, PropRole::Table);
                assert!(reach.contains(&step(p, a.facing)));
            }
            if let Some(rug) = a.rug {
                assert_eq!(rug.cells.len(), a.seats.len() * 2);
                for p in &rug.cells {
                    assert!(a.seats.contains(p) || reach.contains(p));
                }
            }
            if decor.iter().any(|m| {
                m.kind == DressingKind::Painting
                    && a.seats.contains(&m.anchor)
                    && m.facing == (a.facing + 2) % 4
            }) {
                c.backs += 1;
            }
        }
    }
}

#[test]
fn versioned_home_and_studio_seating_preserves_registered_routes_and_fixtures() {
    for seed in [170219, 191] {
        let a = RegionalWorld::with_version(seed, 54).unwrap();
        let b = RegionalWorld::with_version(seed, 55).unwrap();
        let mut houses = Census::default();
        let mut apartments = Census::default();
        for home in b.fringe_sites().iter().take(32) {
            let old = a.fringe_house_plan(home.id).unwrap();
            assert_eq!(old, home.plan());
            let new = b.fringe_house_plan(home.id).unwrap();
            audit(seed, &old, &new, &mut houses);
            assert_eq!(
                b.buildings_in_chunk(home.id.chunk())
                    .into_iter()
                    .find(|s| s.id == home.id)
                    .unwrap(),
                new
            );
            for prop in &new.props {
                assert!(b.ground_detail_blocks_at(prop.point));
            }
        }
        for (cohort, before, after) in [
            (
                "tract",
                a.settlement_tracts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect::<Vec<_>>(),
                b.settlement_tracts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect::<Vec<_>>(),
            ),
            (
                "urban",
                a.urban_districts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect(),
                b.urban_districts()
                    .iter()
                    .flat_map(|t| &t.parcels)
                    .collect(),
            ),
        ] {
            let mut census = Census::default();
            let mut added_seating = false;
            for parcel in after
                .into_iter()
                .filter(|p| p.kind == TractParcelKind::Home)
                .take(8)
            {
                let old = before
                    .iter()
                    .find(|p| p.id == parcel.id)
                    .unwrap()
                    .plan()
                    .unwrap();
                let new = parcel.plan().unwrap();
                audit(seed, &old, &new, &mut census);
                added_seating |= new.props.iter().any(|p| {
                    p.role == PropRole::Chair && !old.props.iter().any(|s| s.point == p.point)
                });
                assert_eq!(
                    b.buildings_in_chunk(new.id.chunk())
                        .into_iter()
                        .find(|s| s.id == new.id)
                        .as_ref(),
                    Some(&new)
                );
                assert!(new.props.iter().all(|s| b.ground_detail_blocks_at(s.point)));
            }
            println!("seed {seed} {cohort} {census:?}");
            assert!(
                added_seating && census.sofa_rooms > 0,
                "{cohort} fitted homes"
            );
        }
        for studio in b.studio_transfers().take(2).map(|t| &t.receiver) {
            let old = a
                .studio_building_at(studio.site.entrance)
                .unwrap()
                .build_plan(seed);
            let archived = if studio.branched {
                studio.site.branched_plan(seed)
            } else {
                studio.site.plan(seed)
            };
            assert_eq!(old, archived);
            let new = studio.build_plan(seed);
            audit(seed, &old, &new, &mut apartments);
            for p in &new.props {
                assert!(b.ground_detail_blocks_at(p.point));
            }
        }
        for district in b.works_districts() {
            for addr in &district.tenants {
                if addr.tenant.kind != WorksTenantKind::Office {
                    continue;
                }
                let original = a.works_tenant_at(addr.tenant.door).unwrap();
                assert_eq!(original.plan(), addr.plan());
                let f = addr
                    .plan()
                    .resolved_storeys
                    .as_ref()
                    .unwrap()
                    .floor(0)
                    .unwrap();
                assert!(
                    seating_groups(seed, 55, addr.plan(), f)
                        .iter()
                        .all(|s| s.side_table.is_none() && s.form == SeatForm::PairedChairs)
                );
            }
        }
        println!("seed {seed} detached {houses:?}, apartments {apartments:?}");
        assert_eq!(houses.rooms, 32);
        assert!(apartments.rooms > 0 && apartments.sofa_rooms > 0);
        assert!(houses.sofa_rooms * apartments.rooms > apartments.sofa_rooms * houses.rooms);
        assert!(houses.rug_rooms > 0 && houses.rug_rooms < houses.rooms);
        assert!(apartments.rug_rooms > 0 && apartments.rug_rooms * 2 < apartments.sofa_rooms);
        assert!(houses.rug_rooms * apartments.rooms > apartments.rug_rooms * houses.rooms);
        assert!(houses.sofas > 0 && houses.singles > 0 && houses.backs > 0 && houses.lamps > 0);
        assert!(
            apartments.groups > 0
                && apartments.primaries * 2 < apartments.rooms
                && apartments.backs > 0
        );
    }
}
