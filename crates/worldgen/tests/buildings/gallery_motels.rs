use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Point, RoomKind, Terrain,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        lodging::{GuestAccess, GuestRoomStyle, GuestTwinFit, guest_rooms},
    },
    motel::GalleryReception,
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};
fn adjacent(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}
fn flood(start: Point, mut allowed: impl FnMut(Point, Point) -> bool) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for q in adjacent(p) {
            if !seen.contains(&q) && allowed(p, q) {
                seen.insert(q);
                queue.push_back(q);
            }
        }
    }
    seen
}
fn open(f: &FloorPlan, p: Point, q: Point) -> bool {
    f.edge_between(p, q)
        .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
}
fn front(s: worldgen::PropSlot) -> Point {
    adjacent(s.point)[usize::from(s.facing)]
}

#[test]
fn ordinary_twin_bays_keep_both_beds_shared_storage_and_the_bath_reachable() {
    for (seed, expected_twins) in [(42, (54, 0)), (191, (58, 7)), (170219, (54, 3))] {
        let world = RegionalWorld::with_version(seed, 59).unwrap();
        let mut drawers = 0;
        let mut writing = 0;
        let mut one_double = 0;
        for motel in world.motels() {
            let old = motel.site.plan_with_version(seed, 58);
            let current = motel.plan();
            let Some(gallery) = motel.gallery() else {
                assert_eq!(current, &old);
                continue;
            };
            let archived = old.resolved_storeys.as_ref().unwrap();
            assert_eq!(motel.floor_on(0), archived.floor(0));
            assert_eq!(guest_rooms(current, 0), guest_rooms(&old, 0));
            let floor = motel.floor_on(1).unwrap();
            let prior = archived.floor(1).unwrap();
            assert_eq!(floor.cells, prior.cells);
            assert_eq!(floor.edges, prior.edges);
            let props: BTreeMap<_, _> = floor.props.iter().map(|p| (p.point, *p)).collect();
            assert_eq!(props.len(), floor.props.len());
            let walk = flood(gallery.stairs[0].upper.point, |p, q| {
                floor.cell(q).is_some_and(|c| c.walkable())
                    && !props.contains_key(&q)
                    && open(floor, p, q)
            });
            let newer = guest_rooms(current, 1);
            let older = guest_rooms(&old, 1);
            assert_eq!(newer.len(), older.len());
            for (room, old_room) in newer.iter().zip(older) {
                assert_eq!(room.entrance, old_room.entrance);
                assert_eq!(old_room.twin_fit, GuestTwinFit::NotRequested);
                assert_eq!(room.bath, old_room.bath);
                assert_eq!(room.service, old_room.service);
                let bedroom = floor.room_region(room.entrance, |_| true);
                let area = bedroom.len();
                if area != 20 && room.style != GuestRoomStyle::GalleryWritingCourt {
                    assert_eq!(room, old_room);
                    continue;
                }
                if room.shared_twin_surface().is_none() {
                    assert_eq!(room.beds.len(), 1);
                    assert!(room.beds[0].companion.is_some());
                    one_double += 1;
                    continue;
                }
                assert!(walk.contains(&room.outside) && walk.contains(&room.entrance));
                assert!(walk.contains(&room.bath_door) && walk.contains(&room.bath_approach));
                assert!(
                    bedroom
                        .iter()
                        .all(|p| props.contains_key(p) || walk.contains(p))
                );
                let surface = room.shared_twin_surface().unwrap();
                let registered = world.motel_building_on(surface.point, 1).unwrap();
                assert_eq!(registered.site.entrance, current.id);
                assert!(guest_rooms(registered.plan(), 1).contains(room));
                if drawers + writing == 0 {
                    assert!(
                        world
                            .buildings_in_chunk(surface.point.chunk())
                            .iter()
                            .any(|b| b == current)
                    );
                }
                assert_eq!(props[&surface.point], surface);
                assert!(walk.contains(&front(surface)));
                let [a, b] = room.beds.as_slice() else {
                    panic!("expected two beds")
                };
                assert_ne!(a.approach, b.approach);
                assert_eq!(a.facing, b.facing);
                assert_eq!(surface.facing, a.facing);
                assert_eq!(a.head.x + b.head.x, 2 * surface.point.x);
                assert_eq!(a.head.y + b.head.y, 2 * surface.point.y);
                for bed in [a, b] {
                    assert!(bed.companion.is_none());
                    assert!(adjacent(bed.head).contains(&surface.point));
                    assert_eq!(adjacent(bed.head)[usize::from(bed.facing)], bed.foot);
                    assert_eq!(props[&bed.head].role, worldgen::PropRole::Cot);
                    assert_eq!(props[&bed.foot].role, worldgen::PropRole::BedFoot);
                    assert_eq!(front(props[&bed.head]), bed.approach);
                    assert!(walk.contains(&bed.approach));
                }
                match room.twin_fit {
                    GuestTwinFit::SharedDrawers => {
                        assert_eq!(area, 20);
                        assert_eq!(room.nightstand, Some(surface));
                        assert!(room.has_lamp);
                        drawers += 1;
                    }
                    GuestTwinFit::SharedWritingTable => {
                        assert_eq!(area, 35);
                        let case = room.nightstand.unwrap();
                        assert_ne!(case.point, surface.point);
                        assert_eq!(props[&case.point], case);
                        assert!(walk.contains(&front(case)));
                        assert_eq!(room.desk, Some(surface));
                        assert!(room.desk_lamp);
                        writing += 1;
                    }
                    _ => unreachable!(),
                }
            }
        }
        assert_eq!((drawers, writing), expected_twins);
        assert!(one_double > 0);
        eprintln!(
            "seed {seed}: {drawers} compact twin, {writing} writing twin, {one_double} single double"
        );
        let hotel = world.first_corridor_hotel().unwrap();
        assert_eq!(hotel.plan(), &hotel.site.plan_with_version(seed, 58));
        for hotel in world.hall_hotels().iter().take(2) {
            assert_eq!(hotel.plan(), &hotel.site.plan_with_version(seed, 58));
        }
    }
}
#[test]
fn registered_galleries_connect_the_street_both_storeys_and_each_furnished_suite() {
    let mut programs = BTreeSet::new();
    let mut footprints = BTreeSet::new();
    let mut symmetric = false;
    for seed in [42, 191, 170219] {
        let world = RegionalWorld::with_version(seed, 58).unwrap();
        let old = RegionalWorld::with_version(seed, 57).unwrap();
        let mut count = 0;
        for m in world.motels() {
            let v57 = old.motel_building_at(m.site.entrance).unwrap();
            assert!(v57.gallery().is_none() && v57.floor_on(1).is_none());
            let Some(g) = m.gallery() else {
                assert_eq!(m.plan(), v57.plan());
                continue;
            };
            count += 1;
            let building = m.plan();
            let lower = m.floor_on(0).unwrap();
            let upper = m.floor_on(1).unwrap();
            assert_eq!(building.storeys, 2);
            assert_eq!(building.resolved_storeys.as_ref().unwrap().stairs, g.stairs);
            assert_eq!(
                guest_rooms(building, 0).len(),
                m.site.guest_rooms(seed).len()
            );
            for c in &v57.floor_on(0).unwrap().cells {
                assert_eq!(lower.cell(c.point), Some(c.kind));
            }
            assert_eq!(lower.edges, v57.floor_on(0).unwrap().edges);
            assert_eq!(
                world
                    .buildings_in_chunk(building.id.chunk())
                    .into_iter()
                    .find(|b| b.id == building.id)
                    .as_ref(),
                Some(building)
            );
            for chunk in upper
                .cells
                .iter()
                .map(|cell| cell.point.chunk())
                .collect::<BTreeSet<_>>()
            {
                assert!(
                    world
                        .buildings_in_chunk(chunk)
                        .iter()
                        .any(|p| p.id == building.id),
                    "missed upper-floor chunk"
                );
            }
            let slots: BTreeSet<_> = upper.props.iter().map(|s| s.point).collect();
            assert_eq!(slots.len(), upper.props.len());
            let deck: BTreeSet<_> = g.deck.iter().copied().collect();
            let seen = flood(g.stairs[0].upper.point, |p, q| {
                deck.contains(&q) && upper.edge_between(p, q).is_none()
            });
            assert_eq!(seen, deck);
            let public = flood(g.stairs[0].upper.point, |p, q| {
                matches!(
                    g.room_at(q),
                    Some(RoomKind::Storage | RoomKind::Circulation)
                ) && !slots.contains(&q)
                    && open(upper, p, q)
            });
            let walk = flood(g.stairs[0].upper.point, |p, q| {
                upper.cell(q).is_some_and(|q| q.walkable())
                    && !slots.contains(&q)
                    && open(upper, p, q)
            });
            let paved = flood(m.sidewalk, |_, q| m.paving_at(q).is_some());
            let rails: BTreeSet<_> = g.rails.iter().map(|e| (e.a, e.b)).collect();
            let mut openings = 0;
            for &p in &deck {
                assert_eq!(
                    world.motel_building_on(p, 1).map(|b| b.site.entrance),
                    Some(building.id)
                );
                for q in adjacent(p) {
                    if g.room_at(q).is_some() {
                        continue;
                    }
                    if let Some(e) = upper.edge_between(p, q) {
                        assert!(rails.contains(&(e.a, e.b)) && e.kind == FloorEdgeKind::Wall);
                    } else {
                        assert!(
                            g.stairs
                                .iter()
                                .any(|s| s.upper.point == p && s.treads[2] == q)
                        );
                        openings += 1;
                    }
                }
            }
            assert_eq!(openings, g.stairs.len());
            for flight in &g.stairs {
                assert!(paved.contains(&flight.lower.point));
                assert_eq!(world.tile(flight.lower.point).terrain, Terrain::Pavement);
                assert_eq!(
                    lower.cell(flight.lower.point),
                    Some(FloorCellKind::Room(RoomKind::Circulation))
                );
                assert_eq!(world.building_id_at(flight.lower.point), Some(building.id));
                for q in flight.treads {
                    assert!(lower.cell(q).unwrap().walkable());
                    assert_eq!(upper.cell(q), Some(FloorCellKind::Opening));
                }
            }
            assert_eq!(
                g.board_species.is_some(),
                g.finish == worldgen::motel::GalleryDeckFinish::Boards
            );
            assert!(g.deck_chairs.iter().all(|s| deck.contains(&s.point)
                && slots.contains(&s.point)
                && walk.contains(&front(*s))));
            assert!(deck.iter().all(|p| slots.contains(p) || walk.contains(p)));
            for mark in &g.wall_lights {
                let wall = adjacent(mark.point)[usize::from((mark.facing + 2) % 4)];
                assert!(deck.contains(&mark.point));
                assert_eq!(
                    upper.edge_between(mark.point, wall).map(|e| e.kind),
                    Some(FloorEdgeKind::Wall)
                );
                assert!(matches!(
                    g.room_at(wall),
                    Some(RoomKind::Rest | RoomKind::Storage)
                ));
            }
            let rooms = guest_rooms(building, 1);
            assert_eq!(rooms.len(), g.guests.len());
            let mut shelves = 0;
            let mut prints = 0;
            let mut lamps = 0;
            let mut desk_lamps = 0;
            let mut tvs = 0;
            let mut widths = BTreeMap::new();
            let upper_marks = room_dressings(seed, 58, building, upper);
            for r in rooms {
                assert_eq!(r.access, GuestAccess::OutdoorGallery);
                assert!(
                    public.contains(&r.outside)
                        && walk.contains(&r.entrance)
                        && walk.contains(&r.bath_door)
                );
                assert_eq!(g.suite_entrance_at(r.bath_door), Some(r.entrance));
                assert!(public.contains(&front(r.service.expect("upper public linen cupboard"))));
                assert_eq!(
                    m.private_side_for_lock(StoreyPosition {
                        point: r.entrance,
                        level: 1
                    }),
                    Some(r.entrance)
                );
                assert_eq!(
                    m.private_side_for_lock(StoreyPosition {
                        point: r.bath_door,
                        level: 1
                    }),
                    None
                );
                assert!(
                    matches!(world.motel_edge_between(r.entrance,r.outside,1).unwrap().kind,FloorEdgeKind::Door{anchor} if anchor==r.entrance)
                );
                assert!(!r.beds.is_empty() && r.bath.len() == 3);
                for b in &r.beds {
                    assert!(walk.contains(&b.approach) && b.occupied().all(|p| slots.contains(&p)));
                    *widths.entry(b.occupied().count()).or_insert(0) += 1;
                }
                for s in [
                    r.bookshelf,
                    r.desk,
                    r.wardrobe,
                    r.chair,
                    r.nightstand,
                    r.television.map(|t| t.slot),
                ]
                .into_iter()
                .flatten()
                {
                    assert!(walk.contains(&front(s)) && slots.contains(&s.point));
                    assert_eq!(g.suite_entrance_at(s.point), Some(r.entrance));
                }
                assert!(r.desk_lamp.then_some(()).is_none_or(
                    |_| r.desk.is_some() && r.adornment.is_none_or(|(s, _)| Some(s) != r.desk)
                ));
                if let Some(shelf) = r.bookshelf {
                    assert!(
                        upper_marks
                            .iter()
                            .any(|m| m.kind == DressingKind::Bookcase && m.anchor == shelf.point)
                    );
                }
                if let Some(print) = r.painting {
                    assert!(
                        r.beds
                            .iter()
                            .flat_map(|b| b.occupied())
                            .all(|p| p != print.point)
                    );
                }
                assert_eq!(g.room_at(r.service.unwrap().point), Some(RoomKind::Storage));
                shelves += usize::from(r.bookshelf.is_some());
                prints += usize::from(r.painting.is_some());
                lamps += usize::from(r.has_lamp);
                desk_lamps += usize::from(r.desk_lamp);
                tvs += usize::from(r.television.is_some());
            }
            let grade_art = room_dressings(seed, 58, building, lower);
            let reception = lower.room_region(building.door, |_| true);
            assert_eq!(g.counter_run.len(), 3);
            let counter_points: BTreeSet<_> = g.counter_run.iter().map(|s| s.point).collect();
            assert_eq!(counter_points.len(), 3);
            assert_eq!(
                flood(g.reception_counter.point, |_, q| counter_points
                    .contains(&q)),
                counter_points
            );
            assert!(g.counter_run.contains(&g.reception_counter));
            assert!(
                g.counter_run
                    .iter()
                    .all(|s| lower.props.contains(s) && world.ground_detail_blocks_at(s.point))
            );
            let checkin = front(g.reception_counter);
            let grade_solid: BTreeSet<_> = lower.props.iter().map(|s| s.point).collect();
            let public_desk = flood(building.door, |p, q| {
                reception.contains(&q)
                    && q != g.clerk
                    && !grade_solid.contains(&q)
                    && open(lower, p, q)
            });
            assert!(public_desk.contains(&checkin));
            let office = lower
                .cells
                .iter()
                .map(|c| c.point)
                .find(|&p| {
                    m.site.space_at(seed, p) == Some(worldgen::motel::MotelSpace::Office)
                        && !grade_solid.contains(&p)
                })
                .unwrap();
            let staff = flood(office, |p, q| {
                lower.cell(q).is_some_and(|c| c.walkable())
                    && q != checkin
                    && q != building.door
                    && !grade_solid.contains(&q)
                    && open(lower, p, q)
            });
            assert!(staff.contains(&g.clerk));
            assert_eq!(
                g.clerk,
                adjacent(g.reception_counter.point)
                    [usize::from((g.reception_counter.facing + 2) % 4)]
            );
            let registers: Vec<_> = grade_art
                .iter()
                .filter(|d| reception.contains(&d.anchor) && d.kind == DressingKind::Register)
                .collect();
            assert_eq!(registers.len(), 1);
            assert_eq!(registers[0].anchor, g.reception_counter.point);
            for d in grade_art
                .iter()
                .filter(|d| reception.contains(&d.anchor) && d.kind == DressingKind::Computer)
            {
                assert!(
                    lower
                        .props
                        .iter()
                        .any(|s| s.point == d.anchor && s.role == worldgen::PropRole::Table)
                );
            }
            let counter = grade_art
                .iter()
                .filter(|a| reception.contains(&a.anchor))
                .map(|a| a.kind)
                .collect::<Vec<_>>();
            assert!(
                counter.contains(&DressingKind::Bookcase)
                    && counter.contains(&DressingKind::Paperwork)
            );
            assert!(counter.contains(&match g.reception {
                GalleryReception::CounterRegister => DressingKind::Register,
                GalleryReception::DeskComputer => DressingKind::Computer,
            }));
            let side = g.guests.iter().filter(|x| x.row == 1).count();
            let frontage = rooms.len() - side;
            symmetric |= rooms.len() == 8 && side == 4 && g.deck.len() == 66;
            programs.insert(format!("{:?}", rooms[0].style));
            footprints.insert((side, frontage));
            if rooms[0].style == GuestRoomStyle::GalleryLampCourt {
                assert_eq!(prints, 0);
            }
            if rooms[0].style == GuestRoomStyle::GalleryPrintCourt {
                assert_eq!(tvs, 0);
            }
            println!(
                "seed={seed} reception={:?} id={:?} ground={} upper={} legs={frontage}+{side} deck={} rails={} stairs={} posts={} program={:?} beds={widths:?} lamps={lamps} desk_lamps={desk_lamps} tvs={tvs} prints={prints} bookshelves={shelves}",
                g.reception,
                building.id,
                guest_rooms(building, 0).len(),
                rooms.len(),
                deck.len(),
                rails.len(),
                g.stairs.len(),
                g.posts.len(),
                rooms[0].style
            );
        }
        assert!(count > 0);
        println!(
            "seed={seed} all_motels={} gallery_properties={count}",
            world.motels().len()
        );
    }
    assert!(symmetric);
    assert_eq!(programs.len(), 3);
    assert!(footprints.len() > 3);
}
