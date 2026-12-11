use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::{Houseplant, PlantMount, PlantSpecies, houseplants, placement},
        seating::seating_groups,
    },
    regional::{HOUSEPLANT_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, plan_building},
};

fn front(p: Point, side: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(side)];
    Point::new(p.x + dx, p.y + dy)
}

fn verify(seed: u64, b: &BuildingPlan, f: &FloorPlan, plants: &[Houseplant]) {
    let mut anchors = BTreeSet::new();
    let marks = room_dressings(seed, VERSION, b, f);
    let seats = seating_groups(seed, VERSION, b, f);
    for pot in plants {
        assert!(anchors.insert(pot.anchor));
        assert_eq!((pot.building, pot.level), (b.id, f.level));
        assert_eq!(
            f.cell(pot.anchor),
            Some(FloorCellKind::Room(RoomKind::Living))
        );
        assert!(f.room_region(pot.anchor, |_| true).contains(&pot.approach));
        assert_eq!(
            pot.anchor.x.abs_diff(pot.approach.x) + pot.anchor.y.abs_diff(pot.approach.y),
            1
        );
        assert!(f.edge_between(pot.anchor, pot.approach).is_none());
        assert!(!f.props.iter().any(|s| s.point == pot.approach));
        assert_eq!(placement(seed, VERSION, b, f, pot, pot.anchor), Some(*pot));
        assert_eq!(pot.species.floor_standing(), pot.mount == PlantMount::Floor);
        match pot.mount {
            PlantMount::Floor => {
                assert!(
                    !f.props
                        .iter()
                        .any(|s| s.point == pot.anchor || front(s.point, s.facing) == pot.anchor)
                );
            }
            PlantMount::Surface(s) => {
                assert!(f.props.contains(&s));
                assert_eq!(s.point, pot.anchor);
                assert!(matches!(s.role, PropRole::Table | PropRole::Counter));
                assert!(
                    !seats
                        .iter()
                        .any(|g| g.television.is_some_and(|t| t.point == s.point)
                            || g.coffee_table == Some(s))
                );
                assert!(!marks.iter().any(|m| m.anchor == s.point
                    && !matches!(m.kind, DressingKind::Bonsai | DressingKind::Painting)));
            }
        }
    }
    let bonsai: Vec<_> = plants
        .iter()
        .filter(|p| p.species == PlantSpecies::Bonsai)
        .map(|p| p.anchor)
        .collect();
    let mark_anchors: Vec<_> = marks
        .iter()
        .filter(|m| {
            m.kind == DressingKind::Bonsai
                && f.cell(m.anchor) == Some(FloorCellKind::Room(RoomKind::Living))
        })
        .map(|m| m.anchor)
        .collect();
    assert_eq!(mark_anchors, bonsai);
}

#[test]
fn counties_keep_plants_and_art_occasional_and_older_rooms_unchanged() {
    let mut directions = BTreeSet::new();
    let mut species = BTreeSet::new();
    let mut arrangements = BTreeSet::new();
    for seed in [42, 99173] {
        let w = RegionalWorld::with_version(seed, VERSION).unwrap();
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        for site in w.fringe_sites().iter().take(64) {
            let building = w.fringe_house_plan(site.id).unwrap();
            let archived = old.fringe_house_plan(site.id).unwrap();
            let storeys = plan_building(&building);
            let f = storeys.floor(0).unwrap();
            let previous = plan_building(&archived);
            let old_f = previous.floor(0).unwrap();
            assert_eq!(f, old_f);
            let mut groups = seating_groups(seed, VERSION, &building, f);
            for g in &mut groups {
                if let Some(rug) = &mut g.rug {
                    let previous_depth = g.seats.len() * 2;
                    assert!(rug.cells.len() == previous_depth || rug.cells.len() == 6);
                    rug.cells.truncate(previous_depth);
                }
            }
            assert_eq!(groups, seating_groups(seed, VERSION - 1, &archived, old_f));
            assert!(houseplants(seed, VERSION - 1, &archived, old_f).is_empty());
            let plants = houseplants(seed, VERSION, &building, f);
            verify(seed, &building, f, &plants);
            directions.extend(plants.iter().filter_map(|p| p.window_facing));
            species.extend(plants.iter().map(|p| p.species));
            let marks = room_dressings(seed, VERSION, &building, f);
            let old_marks = room_dressings(seed, VERSION - 1, &archived, old_f);
            assert!(old_marks.iter().any(|m| m.kind == DressingKind::Painting));
            let retained = |marks: Vec<worldgen::furnishing::dressing::RoomDressing>| {
                marks
                    .into_iter()
                    .filter(|m| !matches!(m.kind, DressingKind::Painting | DressingKind::Bonsai))
                    .collect::<Vec<_>>()
            };
            arrangements.insert((
                !plants.is_empty(),
                marks.iter().any(|d| d.kind == DressingKind::Painting),
            ));
            assert_eq!(retained(marks), retained(old_marks));
        }
    }
    assert!(species.len() >= 8);
    assert_eq!(directions.len(), 4);
    assert_eq!(arrangements.len(), 4);
}

#[test]
fn carried_pots_accept_clear_floor_and_other_households_without_crossing_storeys() {
    let seed = 42;
    let w = RegionalWorld::with_version(seed, VERSION).unwrap();
    let homes: Vec<_> = w
        .fringe_sites()
        .iter()
        .take(64)
        .map(|s| w.fringe_house_plan(s.id).unwrap())
        .collect();
    let mounted = homes
        .iter()
        .find_map(|b| {
            let levels = plan_building(b);
            houseplants(seed, VERSION, b, levels.floor(0)?)
                .into_iter()
                .find(|p| matches!(p.mount, PlantMount::Surface(_)))
        })
        .unwrap();
    let mut rug = false;
    for other in homes.iter().filter(|b| b.id != mounted.building) {
        let levels = plan_building(other);
        let f = levels.floor(0).unwrap();
        for group in seating_groups(seed, VERSION, other, f) {
            if let Some(r) = group.rug {
                for cell in r.cells {
                    if let Some(moved) = placement(seed, VERSION, other, f, &mounted, cell) {
                        assert_eq!(moved.mount, PlantMount::Floor);
                        assert_eq!(
                            (moved.building, moved.level, moved.species, moved.variant),
                            (other.id, f.level, mounted.species, mounted.variant)
                        );
                        rug = true;
                        break;
                    }
                }
            }
        }
        if rug {
            break;
        }
    }
    assert!(rug);
    let transfer = w.studio_transfers().next().unwrap();
    let b = transfer.receiver.build_plan(seed);
    assert_eq!(b.kind, BuildingKind::Apartment);
    let levels = plan_building(&b);
    let other = homes.iter().find(|b| b.id != mounted.building).unwrap();
    let outsider = plan_building(other);
    let mut found_level = false;
    for f in levels.floors.iter().filter(|f| f.level > 0) {
        let plants = houseplants(seed, VERSION, &b, f);
        verify(seed, &b, f, &plants);
        assert!(houseplants(seed, VERSION, other, f).is_empty());
        for pot in &plants {
            assert!(placement(seed, VERSION, other, f, pot, pot.anchor).is_none());
            assert!(
                placement(
                    seed,
                    VERSION,
                    &b,
                    outsider.floor(0).unwrap(),
                    pot,
                    pot.anchor
                )
                .is_none()
            );
            if let Some(moved) = placement(seed, VERSION, &b, f, &mounted, pot.anchor) {
                assert_eq!((moved.building, moved.level), (b.id, f.level));
                found_level = true;
            }
        }
        if found_level {
            break;
        }
    }
    assert!(found_level);
}
