use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    design::DesignSchool,
    furnishing::domestic::{
        BedroomAccent, BedroomAccentRole, BedroomAccentUse, BedroomContactKind, BedroomSize,
        DomesticRole, bedroom_accents,
    },
    regional::{DOMESTIC_ACCENT_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::FloorCellKind,
};

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .expect("regular regional property")
}

fn at(accents: &[BedroomAccent], (x, y): (i32, i32)) -> &BedroomAccent {
    accents
        .iter()
        .find(|accent| accent.point == Point::new(x, y))
        .expect("signed accent")
}

#[test]
fn bedroom_accents_keep_slots_and_contacts_while_their_forms_and_tones_vary() {
    let mut sizes = BTreeSet::new();
    let mut signed_schools = BTreeSet::new();
    let mut roles_by_level = BTreeMap::<_, BTreeSet<_>>::new();
    for (seed, ids) in [
        (
            42,
            &[
                (-116394, -26255),
                (-116458, -26257),
                (63138, -212120),
                (-112600, 294557),
                (63027, -212303),
            ][..],
        ),
        (731, &[(87318, 116363)][..]),
        (20261117, &[(118811, 87787), (-41510, -66975)][..]),
    ] {
        let archive = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        for &(x, y) in ids {
            let id = Point::new(x, y);
            let before = building(&archive, id);
            let after = building(&current, id);
            assert!(before == after, "signed building plan at {id:?}");
            let old = before.resolved_storeys.as_deref().unwrap();
            for floor in &after.resolved_storeys.as_deref().unwrap().floors {
                let accents = bedroom_accents(&current, &after, floor);
                assert!(
                    bedroom_accents(&archive, &before, old.floor(floor.level).unwrap()).is_empty()
                );
                assert_eq!(accents, bedroom_accents(&current, &after, floor));
                for accent in &accents {
                    assert!(accent.form < 2 && accent.tone < 2);
                    assert_eq!(accent.school, current.design_school_at(id));
                    assert_eq!(
                        accent.scene_index(),
                        DesignSchool::ALL
                            .iter()
                            .position(|s| *s == accent.school)
                            .unwrap()
                            * 4
                            + usize::from(accent.form) * 2
                            + usize::from(accent.tone)
                    );
                    assert_eq!(
                        floor.cell(accent.point),
                        Some(FloorCellKind::Room(RoomKind::Rest))
                    );
                    signed_schools.insert(accent.school);
                    roles_by_level
                        .entry(floor.level == 0)
                        .or_default()
                        .insert(accent.role);
                    let room = after
                        .domestic_rooms(floor.level)
                        .iter()
                        .find(|room| {
                            room.bedroom.as_ref().is_some_and(|b| {
                                b.zones.iter().any(|z| z.cells.contains(&accent.point))
                            })
                        })
                        .expect("accent stays in its signed Rest plan");
                    let bedroom = room.bedroom.as_ref().unwrap();
                    sizes.insert(bedroom.size);
                    match accent.role {
                        BedroomAccentRole::FloorLamp => {
                            let original = floor
                                .props
                                .iter()
                                .find(|slot| {
                                    slot.point == accent.point && slot.role == PropRole::Lamp
                                })
                                .expect("Lamp descriptor comes from an existing floor slot");
                            assert_eq!(accent.facing, original.facing);
                            match accent.use_kind {
                                BedroomAccentUse::Bedside => {
                                    assert!(bedroom.contacts.iter().any(|c| {
                                        matches!(
                                            c.kind,
                                            BedroomContactKind::Bed
                                                | BedroomContactKind::Nightstand
                                        ) && Some(c.stand) == accent.contact
                                    }))
                                }
                                BedroomAccentUse::Writing => {
                                    assert!(accent.contact.is_some_and(|p| {
                                        floor.cell(p).is_some_and(FloorCellKind::walkable)
                                    }))
                                }
                                BedroomAccentUse::Ambient => assert!(accent.contact.is_none()),
                            }
                        }
                        BedroomAccentRole::Nightstand => {
                            let original = room
                                .fixtures
                                .iter()
                                .find(|f| {
                                    f.point == accent.point && f.role == DomesticRole::Nightstand
                                })
                                .expect("nightstand geometry comes from the old fixture");
                            assert_eq!(accent.facing, original.facing);
                            assert_eq!(accent.use_kind, BedroomAccentUse::Bedside);
                            assert!(
                                accent
                                    .contact
                                    .is_some_and(|p| original.working.contains(&p))
                            );
                        }
                    }
                }

                if (x, y, floor.level) == (-116394, -26255, 0) {
                    let bedside = at(&accents, (-116400, -26269));
                    let writing = at(&accents, (-116397, -26269));
                    let ambient = at(&accents, (-116399, -26263));
                    assert_eq!(
                        (bedside.use_kind, bedside.form),
                        (BedroomAccentUse::Bedside, 0)
                    );
                    assert_eq!(
                        (writing.use_kind, writing.form),
                        (BedroomAccentUse::Writing, 1)
                    );
                    assert_eq!(writing.contact, Some(Point::new(-116396, -26268)));
                    assert_eq!(ambient.use_kind, BedroomAccentUse::Ambient);
                    let room = floor.room_region(bedside.point, |_| true);
                    assert!(room.contains(&writing.point) && room.contains(&ambient.point));
                }
                if (x, y, floor.level) == (87318, 116363, 0) {
                    let upright = at(&accents, (87317, 116379));
                    let reading = at(&accents, (87317, 116382));
                    let alternate = at(&accents, (87317, 116383));
                    assert_eq!(upright.contact, reading.contact);
                    assert_eq!(reading.contact, alternate.contact);
                    assert_eq!((upright.form, upright.tone), (0, 1));
                    assert_eq!((reading.form, reading.tone), (1, 1));
                    assert_eq!((alternate.form, alternate.tone), (1, 0));
                }
                if (x, y) == (-116458, -26257) && [0, 1].contains(&floor.level) {
                    let stand = at(&accents, (-116462, -26275));
                    assert_eq!(stand.school, DesignSchool::ArtDeco);
                    assert_eq!(stand.contact, Some(Point::new(-116462, -26274)));
                    assert_eq!(stand.form, floor.level as u8);
                }
            }
        }
    }
    assert_eq!(signed_schools, BTreeSet::from(DesignSchool::ALL));
    assert!(sizes.contains(&BedroomSize::Compact) && sizes.contains(&BedroomSize::Generous));
    let both_roles = BTreeSet::from([BedroomAccentRole::FloorLamp, BedroomAccentRole::Nightstand]);
    assert_eq!(roles_by_level.get(&true), Some(&both_roles));
    assert_eq!(roles_by_level.get(&false), Some(&both_roles));
}
