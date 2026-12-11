use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot,
    furnishing::{
        domestic::DomesticRole,
        wall_groups::{WallBay, WallBayRole, WallGroupKind, WallPlane, fit},
    },
    regional::{MEASURED_WALL_GROUP_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorEdge, FloorEdgeKind, FloorPlan},
};

fn plan(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .expect("generated building")
}

fn floor(plan: &BuildingPlan, level: i8) -> &FloorPlan {
    plan.resolved_storeys
        .as_deref()
        .and_then(|storeys| storeys.floor(level))
        .expect("generated floor")
}

#[test]
fn opposite_hardware_piers_fit_three_bays_over_unchanged_stock() {
    for (seed, id, anchor, working, facing, control) in [
        (
            731,
            Point::new(54068, -206318),
            Point::new(54070, -206314),
            Point::new(54069, -206314),
            3,
            Point::new(117906, 295597),
        ),
        (
            99173,
            Point::new(15644, 54712),
            Point::new(15642, 54708),
            Point::new(15643, 54708),
            1,
            Point::new(118224, 92364),
        ),
    ] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let archived = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let shop = plan(&world, id);
        let compound = world.compound_for_building(id);
        let sales = floor(&shop, 0);
        let groups = fit(VERSION, seed, &shop, sales, compound);
        let [group] = groups.as_slice() else {
            panic!("seed {seed}, {id:?}: {groups:?}");
        };
        assert_eq!(group.kind, WallGroupKind::HardwarePier);
        assert_eq!(
            (group.anchor, group.working, group.facing),
            (anchor, working, facing)
        );
        assert_eq!(group.lower_dm, 16);
        let right = i32::from(facing / 2) * 2 - 1;
        assert_eq!(
            group.bays,
            [
                WallBay {
                    point: Point::new(anchor.x, anchor.y - right),
                    plane: WallPlane::Tile,
                    role: WallBayRole::Left
                },
                WallBay {
                    point: anchor,
                    plane: WallPlane::Tile,
                    role: WallBayRole::Center
                },
                WallBay {
                    point: Point::new(anchor.x, anchor.y + right),
                    plane: WallPlane::Tile,
                    role: WallBayRole::Right
                },
            ]
        );
        assert_eq!(groups, fit(VERSION, seed, &shop, sales, compound));
        assert_eq!(shop, plan(&archived, id));
        assert_eq!(compound, archived.compound_for_building(id));
        assert!(fit(VERSION - 1, seed, &shop, sales, compound).is_empty());
        let low = plan(&world, control);
        assert!(
            fit(
                VERSION,
                seed,
                &low,
                floor(&low, 0),
                world.compound_for_building(control)
            )
            .is_empty()
        );

        if seed == 731 {
            let mut obstructed = sales.clone();
            let right_bay = group.bays[2].point;
            obstructed.edges.push(FloorEdge {
                a: right_bay,
                b: Point::new(right_bay.x + 1, right_bay.y),
                kind: FloorEdgeKind::Window,
            });
            obstructed.edges.sort_unstable_by_key(|e| (e.a, e.b));
            obstructed.props.push(PropSlot {
                point: group.bays[0].point,
                role: PropRole::Shelf,
                facing,
            });
            let reduced = fit(VERSION, seed, &shop, &obstructed, compound);
            assert_eq!(reduced.len(), 1);
            assert_eq!(reduced[0].bays, [group.bays[1]]);

            obstructed.props.push(PropSlot {
                point: working,
                role: PropRole::Chair,
                facing,
            });
            assert!(fit(VERSION, seed, &shop, &obstructed, compound).is_empty());
        }
    }
}

#[test]
fn detached_group_keeps_the_nightstand_and_shared_bed_contact() {
    let seed = 42;
    let id = Point::new(63138, -212120);
    let anchor = Point::new(63137, -212110);
    let working = Point::new(63137, -212109);
    let current = RegionalWorld::with_version(seed, VERSION).unwrap();
    let archived = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
    let house = plan(&current, id);
    assert_eq!(house, plan(&archived, id));
    let upper = floor(&house, 1);
    let groups = fit(VERSION, seed, &house, upper, None);
    println!("Detached seed {seed}, {id:?}: {groups:?}");
    let group = groups
        .iter()
        .find(|group| group.anchor == anchor)
        .expect("signed bedside group");
    assert_eq!(group.kind, WallGroupKind::Bedside);
    assert_eq!(
        (group.working, group.facing, group.lower_dm),
        (working, 2, 11)
    );
    assert!(
        group
            .bays
            .iter()
            .any(|bay| bay.point == anchor && bay.role == WallBayRole::Center)
    );
    for role in [DomesticRole::Bed, DomesticRole::Nightstand] {
        assert!(
            house
                .domestic_rooms(1)
                .iter()
                .flat_map(|room| &room.fixtures)
                .any(|fixture| fixture.role == role && fixture.working.contains(&working))
        );
    }
    assert!(fit(VERSION, seed, &house, floor(&house, 0), None).is_empty());
    assert!(fit(VERSION - 1, seed, &house, upper, None).is_empty());
}
