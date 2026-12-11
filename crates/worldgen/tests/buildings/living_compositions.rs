use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingPlan, Point, PropRole,
    design::DesignSchool,
    furnishing::{
        dressing::{DressingMount, room_dressings},
        houseplants::houseplants,
        living::{LivingCompositionKind, LivingDecorKind, LivingDecorMount, LivingLayout},
        seating::seating_groups,
    },
    regional::{LIVING_COMPOSITION_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .expect("ordinary matched dwelling")
}

#[test]
fn living_compositions_preserve_archive_geometry_and_fit_the_signed_cabinets() {
    let mut schools = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    let mut facings = BTreeSet::new();
    let mut tones: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    let mut storeys = BTreeSet::new();
    let mut placed_by_school = BTreeMap::new();
    let mut residences = 0;
    let mut rooms = 0;
    for (seed, witnesses) in [
        (
            42,
            &[
                (55821, -192356),
                (52015, -212955),
                (52092, -212896),
                (63124, -212034),
            ][..],
        ),
        (731, &[(54118, -206424), (54157, -206228)][..]),
        (99173, &[(63500, -209146), (63500, -208908)][..]),
    ] {
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let mut admitted = 0;
        for &(x, y) in witnesses {
            let id = Point::new(x, y);
            let plan = building(&current, id);
            let resolved = plan.resolved_storeys.as_deref().unwrap();
            let before = building(&old, id);
            assert!(
                before == plan,
                "signed building changed for seed {seed}, {id:?}"
            );
            residences += 1;
            for floor in &resolved.floors {
                let mut after = current.domestic_living(&plan, floor);
                let old_floor = before
                    .resolved_storeys
                    .as_deref()
                    .unwrap()
                    .floor(floor.level)
                    .unwrap();
                let mut prior = old.domestic_living(&before, old_floor);
                assert_eq!(after, current.domestic_living(&plan, floor));
                assert_eq!(after.len(), prior.len());
                rooms += after.len();
                let seats = seating_groups(seed, VERSION, &plan, floor);
                let plants = houseplants(seed, VERSION, &plan, floor);
                let marks = room_dressings(seed, VERSION, &plan, floor);
                for (room, old_room) in after.iter_mut().zip(&mut prior) {
                    assert!(
                        old_room
                            .decorations
                            .iter()
                            .all(|d| !matches!(d.kind, LivingDecorKind::Composition(_)))
                    );
                    let mut per_room = 0;
                    for decor in &room.decorations {
                        let LivingDecorKind::Composition(comp) = decor.kind else {
                            continue;
                        };
                        let LivingDecorMount::Surface { support, offset_mm } = decor.mount else {
                            panic!("cabinet arrangement without a surface");
                        };
                        admitted += 1;
                        per_room += 1;
                        *placed_by_school.entry(comp.school).or_insert(0) += 1;
                        schools.insert(comp.school);
                        kinds.insert(comp.kind);
                        facings.insert(support.facing);
                        storeys.insert(floor.level == 0);
                        tones
                            .entry((comp.school, comp.kind))
                            .or_default()
                            .insert(comp.tone);
                        assert_eq!(comp.school, current.design_school_at(id));
                        assert!(comp.tone < 2 && comp.scene_index() < 18);
                        assert_eq!(
                            comp.scene_index(),
                            comp.school as usize * 6
                                + comp.kind as usize * 2
                                + usize::from(comp.tone)
                        );
                        match room.layout {
                            LivingLayout::Reading => {
                                assert_eq!(comp.kind, LivingCompositionKind::Reading)
                            }
                            LivingLayout::Dining => {
                                assert_eq!(comp.kind, LivingCompositionKind::Stoneware)
                            }
                            _ => {}
                        }
                        assert_eq!(offset_mm, [-205, 120]);
                        assert_eq!(support.role, PropRole::Table);
                        assert!(floor.props.contains(&support));
                        assert!(seats.iter().any(|seat| {
                            seat.side_table == Some(support.point)
                                && seat.facing == support.facing
                                && seat.seats.iter().any(|p| {
                                    room.contacts.iter().any(|c| {
                                        c.fixture.point == *p && c.fixture.role == PropRole::Chair
                                    })
                                })
                        }));
                        let (dx, dy) = SIDES[usize::from(support.facing)];
                        let stand = Point::new(support.point.x + dx, support.point.y + dy);
                        let contact = room.contacts.iter().find(|c| c.fixture == support).unwrap();
                        assert_eq!(contact.stand, stand);
                        assert_eq!(contact.route.first(), Some(&room.threshold));
                        assert_eq!(contact.route.last(), Some(&stand));
                        assert!(!plants.iter().any(|plant| plant.anchor == support.point));
                        assert!(!marks.iter().any(|mark| mark.anchor == support.point
                            && matches!(mark.mount, DressingMount::Furniture { .. })));
                    }
                    assert!(per_room <= 1);
                    room.decorations
                        .retain(|d| matches!(d.mount, LivingDecorMount::Wall { .. }));
                    old_room
                        .decorations
                        .retain(|d| matches!(d.mount, LivingDecorMount::Wall { .. }));
                }
                assert_eq!(
                    after, prior,
                    "v137 changed an existing zone, route, contact, or wall at {id:?}"
                );
            }
        }
        assert!(admitted > 0, "no arrangements in seed {seed}");
    }
    assert_eq!(schools, BTreeSet::from(DesignSchool::ALL));
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    assert_eq!(facings, BTreeSet::from([0, 1, 2, 3]));
    assert_eq!(storeys, BTreeSet::from([false, true]));
    assert!(tones.values().any(|colors| colors.len() == 2), "{tones:?}");
    println!(
        "Targeted cases: {residences} residences, {rooms} fitted rooms, {} arrangements, by school {placed_by_school:?}",
        placed_by_school.values().sum::<usize>()
    );
}
