use worldgen::{
    Point, PropRole,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::{houseplants, placement},
        seating::seating_groups,
        upper_home::{UpperProgram, upper_rooms},
    },
    regional::{RegionalWorld, UPPER_FRONTAGE_REGION_GENERATOR_VERSION as VERSION},
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

const NORMAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[test]
fn private_sitting_rooms_keep_window_handles_clear_and_group_art_on_the_screen_wall() {
    let mut grouped = 0;
    let mut separate_wall = 0;
    let mut movable_pot_checks = 0;
    let mut window_chairs = 0;
    for (seed, id) in [
        (42, Point::new(62890, -212215)),
        (42, Point::new(62819, -212302)),
        (191, Point::new(56756, -205378)),
        (99173, Point::new(63473, -209052)),
    ] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let building = world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)
            .unwrap();
        for floor in &building.resolved_storeys.as_ref().unwrap().floors {
            let rooms = upper_rooms(seed, VERSION, &building, floor);
            for room in rooms
                .iter()
                .filter(|r| r.program == UpperProgram::ShopSitting)
            {
                let plants = houseplants(seed, VERSION, &building, floor);
                let windows = room.frontage.as_ref().unwrap();
                let reached = building
                    .resolved_storeys
                    .as_ref()
                    .unwrap()
                    .reachable_cells(room.entrance, |_| true);
                for bay in windows {
                    let at = |point| StoreyPosition {
                        point,
                        level: floor.level,
                    };
                    if let Some(chair) = floor.props.iter().find(|s| s.point == bay.inside) {
                        assert_eq!(chair.role, PropRole::Chair);
                        let (dx, dy) = bay.outward;
                        assert!(windows.iter().any(|other| other.outward == bay.outward
                            && other.inside.x.abs_diff(bay.inside.x) == dy.unsigned_abs()
                            && other.inside.y.abs_diff(bay.inside.y) == dx.unsigned_abs()
                            && floor.edge_between(other.inside, bay.inside).is_none()
                            && reached.contains(&at(other.inside))));
                        window_chairs += 1;
                    } else {
                        assert!(reached.contains(&at(bay.inside)));
                    }
                    assert!(plants.iter().all(|p| p.anchor != bay.inside));
                    if let Some(pot) = plants.iter().find(|p| room.cells.contains(&p.anchor)) {
                        assert!(
                            placement(seed, VERSION, &building, floor, pot, bay.inside).is_none()
                        );
                        movable_pot_checks += 1;
                    }
                }
                let screens = seating_groups(seed, VERSION, &building, floor);
                let pictures = room_dressings(seed, VERSION, &building, floor);
                let mut same_wall = false;
                for art in pictures
                    .iter()
                    .filter(|a| a.kind == DressingKind::Painting && room.cells.contains(&a.anchor))
                {
                    let (dx, dy) = NORMAL[usize::from(art.facing)];
                    let backing = Point::new(art.anchor.x + dx, art.anchor.y + dy);
                    assert!(
                        floor.edge_between(art.anchor, backing).map(|e| e.kind)
                            == Some(FloorEdgeKind::Wall)
                            || floor.cell(backing) == Some(FloorCellKind::Wall)
                    );
                    assert!(
                        !windows
                            .iter()
                            .any(|b| b.inside == art.anchor && b.outward == (dx, dy))
                    );
                    same_wall |= screens
                        .iter()
                        .filter(|g| room.cells.contains(&g.seats[0]))
                        .filter_map(|g| g.television)
                        .any(|tv| {
                            (tv.facing + 2) % 4 == art.facing
                                && (art.anchor.x - tv.point.x) * dx
                                    + (art.anchor.y - tv.point.y) * dy
                                    == 0
                        });
                }
                grouped += usize::from(same_wall);
                separate_wall += usize::from(
                    !same_wall
                        && screens
                            .iter()
                            .any(|g| room.cells.contains(&g.seats[0]) && g.television.is_some())
                        && pictures.iter().any(|a| {
                            room.cells.contains(&a.anchor) && a.kind == DressingKind::Painting
                        }),
                );
            }
        }
    }
    assert!(
        grouped > 0 && separate_wall > 0,
        "found {grouped} painted TV walls among the private flats"
    );
    assert!(movable_pot_checks >= 2);
    assert!(
        window_chairs > 0,
        "expected an armchair below a paired curtain"
    );
}
