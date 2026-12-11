use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    furnishing::lodging::{
        GuestAccess, GuestBathKind, GuestDecorKind, GuestRoomStyle, GuestTvSupport, GuestZoneKind,
        guest_rooms,
    },
    hall_hotel::HallHotelProgram,
    regional::{LODGING_PORCELAIN_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn step(p: Point, d: u8) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(d % 4)];
    Point::new(p.x + x, p.y + y)
}

#[test]
fn guest_suites_partition_the_signed_floor_and_vary_finish_at_fixed_size() {
    let mut tiers_by_layout = BTreeMap::<_, BTreeSet<_>>::new();
    let mut decor_by_size = BTreeMap::<_, BTreeSet<_>>::new();
    let mut rooms_checked = 0;
    let mut layout_counts = BTreeMap::<_, usize>::new();
    let mut display_counts = BTreeMap::<_, usize>::new();
    for seed in [42, 731, 191] {
        let world = RegionalWorld::new(seed).unwrap();
        let v118 = LODGING_PORCELAIN_REGION_GENERATOR_VERSION;
        let hotel = world.first_corridor_hotel().unwrap();
        let mut pairs = vec![(hotel.plan(), hotel.site.plan_with_version(seed, v118), None)];
        for program in [HallHotelProgram::Compact32, HallHotelProgram::Dining34] {
            let hall = world.first_hall_hotel(program).unwrap();
            pairs.push((
                hall.plan(),
                hall.site.plan_with_version(seed, v118),
                hall.laundry(),
            ));
        }
        for motel in world.motels().iter().take(2) {
            pairs.push((motel.plan(), motel.site.plan_with_version(seed, v118), None));
        }
        for (i, (building, archived, laundry)) in pairs.into_iter().enumerate() {
            let signed = building.resolved_storeys.as_ref().unwrap();
            let baseline = archived.resolved_storeys.as_ref().unwrap();
            let mut normalized_floors = signed.floors.clone();
            if i == 0
                && let Some(machine) = hotel.escalator()
                && let Some(concourse) = normalized_floors.iter_mut().find(|f| f.level == 1)
            {
                for cell in &mut concourse.cells {
                    if machine.opening_at(cell.point) {
                        assert_eq!(cell.kind, FloorCellKind::Opening);
                        cell.kind = FloorCellKind::Room(RoomKind::Circulation);
                    }
                }
            }
            if let Some(laundry) = laundry {
                for (floor, old_floor) in normalized_floors.iter_mut().zip(&baseline.floors) {
                    if floor.level == laundry.entry.level {
                        let keep_outside = |p: &PropSlot| {
                            !laundry.contains(worldgen::storeys::StoreyPosition {
                                point: p.point,
                                level: floor.level,
                            })
                        };
                        floor.props.retain(keep_outside);
                        let old_outside: Vec<_> = old_floor
                            .props
                            .iter()
                            .copied()
                            .filter(keep_outside)
                            .collect();
                        assert_eq!(floor.props, old_outside);
                        floor.props.clone_from(&old_floor.props);
                    }
                }
            }
            assert_eq!(normalized_floors, baseline.floors);
            assert_eq!(signed.stairs, baseline.stairs);
            for floor in &signed.floors {
                let solid: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
                let rooms = guest_rooms(building, floor.level);
                let old = guest_rooms(&archived, floor.level);
                assert_eq!(rooms.len(), old.len());
                for (room, before) in rooms.iter().zip(old) {
                    let suite = room.suite.as_ref().unwrap_or_else(|| {
                        panic!(
                            "missing suite fit {seed} {:?} L{} {:?}",
                            building.id, floor.level, room.entrance
                        )
                    });
                    let mut unchanged = room.clone();
                    unchanged.suite = None;
                    unchanged.painting = before.painting;
                    assert_eq!(&unchanged, before);
                    if let Some(painting) = room.painting {
                        assert_eq!(
                            floor
                                .edge_between(
                                    painting.point,
                                    step(painting.point, painting.facing + 2)
                                )
                                .unwrap()
                                .kind,
                            FloorEdgeKind::Wall
                        );
                    }

                    let guest = floor.room_region(room.entrance, |_| true);
                    let bath = floor.room_region(room.bath_door, |_| true);
                    let mut cells = BTreeSet::new();
                    let mut fixtures = BTreeSet::new();
                    for zone in &suite.zones {
                        assert!(zone.cells.iter().all(|&p| cells.insert(p)));
                        assert!(zone.fixtures.iter().all(|&p| {
                            solid.contains(&p) && zone.cells.contains(&p) && fixtures.insert(p)
                        }));
                        assert!(zone.contacts.iter().all(|p| {
                            !solid.contains(p) && (guest.contains(p) || bath.contains(p))
                        }));
                        if zone.kind == GuestZoneKind::Bathing {
                            assert_eq!(zone.cells, bath.iter().copied().collect::<Vec<_>>());
                        }
                    }
                    assert_eq!(cells, guest.union(&bath).copied().collect());
                    assert_eq!(fixtures, solid.intersection(&cells).copied().collect());
                    assert_eq!(
                        (suite.guest_area, suite.bath_area),
                        (guest.len(), bath.len())
                    );
                    assert_eq!(suite.bath_route.first(), Some(&room.entrance));
                    assert!(
                        suite
                            .bath_route
                            .ends_with(&[room.bath_approach, room.bath_door])
                    );
                    assert!(suite.bath_route.iter().all(|p| !solid.contains(p)));
                    for (i, edge) in suite.bath_route.windows(2).enumerate() {
                        let [a, b] = [edge[0], edge[1]];
                        assert!((0..4).any(|d| step(a, d) == b));
                        let boundary = floor.edge_between(a, b).map(|edge| edge.kind);
                        if i + 2 == suite.bath_route.len() {
                            assert_eq!(boundary, Some(FloorEdgeKind::Door { anchor: b }));
                        } else {
                            assert_eq!(boundary, None);
                        }
                    }

                    let mut supports = BTreeSet::new();
                    for display in room.decorations() {
                        let slot = display.support;
                        assert!(floor.props.contains(&slot) && supports.insert(slot.point));
                        assert_ne!(room.adornment.map(|a| a.0), Some(slot));
                        let spare_desk = room.desk == Some(slot) && !room.desk_lamp;
                        match display.kind {
                            GuestDecorKind::DeskReading | GuestDecorKind::Stationery => {
                                assert!(spare_desk)
                            }
                            GuestDecorKind::CeramicAndTree => assert!(
                                spare_desk
                                    || room.nightstand == Some(slot) && !room.has_lamp
                                    || room.counters.len() >= 3 && room.counters[1] == slot
                            ),
                            GuestDecorKind::ShelfCollection => {
                                assert_eq!(room.bookshelf, Some(slot))
                            }
                        }
                        *display_counts.entry(display.kind).or_default() += 1;
                    }
                    tiers_by_layout
                        .entry(suite.layout)
                        .or_default()
                        .insert(suite.tier);
                    decor_by_size
                        .entry((suite.guest_area, suite.bath_area, suite.tier))
                        .or_default()
                        .insert(
                            room.decorations()
                                .iter()
                                .map(|d| d.kind)
                                .collect::<Vec<_>>(),
                        );
                    *layout_counts.entry(suite.layout).or_default() += 1;
                    rooms_checked += 1;
                }
            }
        }
    }
    assert_eq!(tiers_by_layout.len(), 3);
    assert!(tiers_by_layout.values().all(|tiers| tiers.len() == 3));
    assert!(decor_by_size.values().filter(|sets| sets.len() > 1).count() >= 3);
    assert_eq!(display_counts.len(), 4);
    println!("{rooms_checked} suites, layouts {layout_counts:?}, displays {display_counts:?}");
}
fn reachable(
    f: &FloorPlan,
    start: Point,
    solid: &BTreeSet<Point>,
    outside: &BTreeSet<Point>,
) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for d in 0..4 {
            let q = step(p, d);
            if (f.cell(q).is_some_and(FloorCellKind::walkable) || outside.contains(&q))
                && !solid.contains(&q)
                && f.edge_between(p, q)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                && seen.insert(q)
            {
                queue.push_back(q);
            }
        }
    }
    seen
}
#[derive(Default, Debug)]
struct Counts {
    rooms: usize,
    beds: usize,
    second: usize,
    wide: usize,
    wide_rooms: usize,
    stands: usize,
    lamps: usize,
    wardrobes: usize,
    desks: usize,
    chairs: usize,
    tvs: usize,
    drawers: usize,
    floor_console: usize,
    compact_roadside: usize,
    compact_tower_variant: usize,
    writing_table: usize,
    art: usize,
    art_over_bed: usize,
    mirrors: usize,
    complete_baths: usize,
    service: usize,
    adornments: usize,
    tv_distances: BTreeMap<u32, usize>,
}
fn survey(world: &RegionalWorld, name: &str, p: &BuildingPlan, old: &BuildingPlan) -> Counts {
    let mut c = Counts::default();
    let model = p.resolved_storeys.as_ref().unwrap();
    let legacy = old.resolved_storeys.as_ref().unwrap();
    assert!(legacy.lodging.is_empty());
    assert_eq!(model.stairs, legacy.stairs);
    assert_eq!(p.tiles, old.tiles);
    assert_eq!(p.props, model.floor(0).unwrap().props);
    assert_eq!(
        world
            .buildings_in_chunk(p.id.chunk())
            .into_iter()
            .find(|b| b.id == p.id)
            .as_ref(),
        Some(p)
    );
    for f in &model.floors {
        let before = legacy.floor(f.level).unwrap();
        assert_eq!(f.cells, before.cells);
        assert_eq!(f.edges, before.edges);
        let rooms = guest_rooms(p, f.level);
        let mut outside = BTreeSet::new();
        if name == "motel" {
            let site = world.motel_building_at(p.door).unwrap();
            let (lo, hi) = site.site.bounds();
            for y in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let q = Point::new(x, y);
                    if f.cell(q).is_none() && site.paving_at(q).is_some() {
                        outside.insert(q);
                    }
                }
            }
        }
        let slots: BTreeMap<_, _> = f.props.iter().map(|s| (s.point, s)).collect();
        let solid: BTreeSet<_> = slots.keys().copied().collect();
        let in_suite: BTreeSet<_> = rooms
            .iter()
            .flat_map(|g| {
                f.room_region(g.entrance, |_| true)
                    .into_iter()
                    .chain(f.room_region(g.bath_door, |_| true))
            })
            .collect();
        let private_or_solid = solid.union(&in_suite).copied().collect();
        let public_routes: BTreeMap<_, _> = rooms
            .iter()
            .filter_map(|g| g.service)
            .map(|s| step(s.point, s.facing))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|q| (q, reachable(f, q, &private_or_solid, &outside)))
            .collect();
        assert_eq!(slots.len(), f.props.len());
        for g in rooms {
            c.rooms += 1;
            c.beds += g.beds.len();
            c.second += usize::from(g.beds.len() > 1);
            c.record(g);
            let reachable = reachable(f, g.entrance, &solid, &outside);
            let guest = f.room_region(g.entrance, |_| true);
            let bath = f.room_region(g.bath_door, |_| true);
            assert!(
                !g.beds.is_empty(),
                "{name} missing bed at {:?} {} {:?}",
                p.id,
                f.level,
                g.entrance
            );
            assert!(reachable.contains(&g.bath_door) && reachable.contains(&g.bath_approach));
            assert!(
                guest
                    .iter()
                    .chain(&bath)
                    .all(|p| solid.contains(p) || reachable.contains(p))
            );
            let check = |s: PropSlot| {
                assert_eq!(*slots[&s.point], s);
                let q = step(s.point, s.facing);
                assert!(reachable.contains(&q) && f.edge_between(q, s.point).is_none());
                if f.level == 0 {
                    assert!(world.ground_detail_blocks_at(s.point));
                }
            };
            for bed in &g.beds {
                check(*slots[&bed.head]);
                assert_eq!(slots[&bed.head].role, PropRole::Cot);
                assert_eq!(step(bed.head, bed.facing), bed.foot);
                assert_eq!(slots[&bed.foot].role, PropRole::BedFoot);
                let occupied: BTreeSet<_> = bed.occupied().collect();
                assert_eq!(occupied.len(), if bed.companion.is_some() { 4 } else { 2 });
                assert!(!occupied.contains(&bed.approach));
                if let Some([head, foot]) = bed.companion {
                    assert_eq!(step(head, bed.facing), foot);
                    assert!(
                        [
                            step(bed.head, bed.facing + 1),
                            step(bed.head, bed.facing + 3)
                        ]
                        .contains(&head)
                    );
                    for q in [head, foot] {
                        assert_eq!(slots[&q].role, PropRole::BedFoot);
                        assert!(guest.contains(&q));
                        if f.level == 0 {
                            assert!(world.ground_detail_blocks_at(q));
                        }
                    }
                }
                assert!(reachable.contains(&bed.approach));
            }
            for s in [
                g.nightstand,
                g.wardrobe,
                g.desk,
                g.chair,
                g.television.map(|t| t.slot),
            ]
            .into_iter()
            .flatten()
            {
                check(s);
                assert!(guest.contains(&s.point));
            }
            assert!(
                g.wardrobe.or(g.desk).or(g.nightstand).is_some(),
                "missing stocked guest destination"
            );
            if let Some((s, _)) = g.adornment {
                assert!(Some(s) == g.desk || Some(s) == g.nightstand && !g.has_lamp);
            }
            for sink in &g.bath {
                check(sink.slot);
                assert!(bath.contains(&sink.slot.point));
            }
            if let Some(m) = g.mirror {
                assert!(
                    g.bath
                        .iter()
                        .any(|s| s.kind == GuestBathKind::Sink && s.slot.point == m.point)
                );
            }
            for mark in [g.painting, g.mirror].into_iter().flatten() {
                assert_eq!(
                    f.edge_between(mark.point, step(mark.point, mark.facing + 2))
                        .unwrap()
                        .kind,
                    FloorEdgeKind::Wall
                );
            }
            let service = g.service.expect("same-floor linen service stock");
            assert_eq!(*slots[&service.point], service);
            if g.access == GuestAccess::Corridor || !outside.is_empty() {
                assert!(reachable.contains(&g.outside));
                assert!(
                    public_routes[&step(service.point, service.facing)].contains(&g.outside),
                    "private-room shortcut required for {name} {:?} L{} {:?}",
                    p.id,
                    f.level,
                    g.outside
                );
                assert!(
                    reachable.contains(&step(service.point, service.facing)),
                    "unreachable service {name} {service:?}"
                );
            }
            assert!(g.bath.iter().any(|s| s.kind == GuestBathKind::Sink));
            if let Some(t) = g.television {
                if t.support == GuestTvSupport::WritingTable {
                    assert_eq!(name, "Dining34");
                }
                assert_eq!(
                    t.support == GuestTvSupport::Drawers,
                    g.style == GuestRoomStyle::CompactTowerVariant
                );
                assert_eq!(
                    t.support == GuestTvSupport::FloorConsole,
                    g.style == GuestRoomStyle::CompactRoadside
                );
                let toward = step(t.slot.point, t.slot.facing);
                assert!(g.beds.iter().any(|b| (b.head.x - t.slot.point.x)
                    * (toward.x - t.slot.point.x)
                    + (b.head.y - t.slot.point.y) * (toward.y - t.slot.point.y)
                    > 0));
            }
            if g.style == GuestRoomStyle::CompactRoadside {
                assert!(g.chair.is_none() && g.desk.is_none() && g.adornment.is_none());
                assert!(!g.has_lamp && g.painting.is_none());
            }
            if name == "Dining34" {
                assert!(g.painting.is_none_or(|w| {
                    g.beds.iter().all(|b| !b.occupied().any(|p| p == w.point))
                }));
            }
        }
        for s in &before.props {
            if !in_suite.contains(&s.point) {
                assert_eq!(slots.get(&s.point), Some(&s));
            }
        }
    }
    println!("seed {} {name} {:?} {c:?}", world.seed(), p.id);
    c
}
impl Counts {
    fn record(&mut self, g: &worldgen::furnishing::lodging::GuestRoom) {
        self.wide += g.beds.iter().filter(|b| b.companion.is_some()).count();
        self.wide_rooms += usize::from(g.beds.iter().any(|b| b.companion.is_some()));
        self.compact_roadside += usize::from(g.style == GuestRoomStyle::CompactRoadside);
        self.compact_tower_variant += usize::from(g.style == GuestRoomStyle::CompactTowerVariant);
        self.floor_console += usize::from(
            g.television
                .is_some_and(|t| t.support == GuestTvSupport::FloorConsole),
        );
        self.stands += usize::from(g.nightstand.is_some());
        self.lamps += usize::from(g.has_lamp);
        self.wardrobes += usize::from(g.wardrobe.is_some());
        self.desks += usize::from(g.desk.is_some());
        self.chairs += usize::from(g.chair.is_some());
        self.tvs += usize::from(g.television.is_some());
        self.drawers += usize::from(
            g.television
                .is_some_and(|t| t.support == GuestTvSupport::Drawers),
        );
        self.writing_table += usize::from(
            g.television
                .is_some_and(|t| t.support == GuestTvSupport::WritingTable),
        );
        self.art += usize::from(g.painting.is_some());
        self.art_over_bed += usize::from(
            g.painting
                .is_some_and(|w| g.beds.iter().any(|b| b.occupied().any(|p| p == w.point))),
        );
        if let Some(t) = g.television {
            let p = t.slot.point;
            let d = g
                .beds
                .iter()
                .flat_map(|b| b.occupied())
                .map(|b| p.x.abs_diff(b.x) + p.y.abs_diff(b.y))
                .min()
                .unwrap();
            *self.tv_distances.entry(d).or_default() += 1;
        }
        self.mirrors += usize::from(g.mirror.is_some());
        self.complete_baths += usize::from(g.bath.len() == 3);
        self.service += usize::from(g.service.is_some());
        self.adornments += usize::from(g.adornment.is_some());
    }
}
#[test]
fn registered_overnight_properties_fit_their_actual_units_and_preserve_v56_shells() {
    let mut compact_palettes = BTreeSet::new();
    for seed in [42, 191, 170219] {
        let w = RegionalWorld::with_version(seed, 57).unwrap();
        let old = RegionalWorld::with_version(seed, 56).unwrap();
        assert!(w.motels().len() >= 3);
        for m in w.motels().iter().take(3) {
            let archived = old.motel_building_at(m.site.entrance).unwrap();
            assert_eq!(archived.plan(), &archived.site.plan(seed));
            let counts = survey(&w, "motel", m.plan(), archived.plan());
            assert!(counts.wide * 10 >= counts.beds * 9);
            assert_eq!(counts.art_over_bed, counts.art);
            assert_eq!(
                counts.rooms,
                usize::from(m.site.front_bays + m.site.rear_bays)
            );
        }
        for program in [HallHotelProgram::Compact32, HallHotelProgram::Dining34] {
            let h = w.first_hall_hotel(program).expect("registered hall hotel");
            let archived = old.hall_hotel_building_on(h.site.entrance, 0).unwrap();
            assert_eq!(archived.plan(), &archived.site.plan(seed));
            let name = format!("{program:?}");
            let c = survey(&w, &name, h.plan(), archived.plan());
            match program {
                HallHotelProgram::Dining34 => {
                    assert_eq!(c.wide + c.second, c.rooms);
                    assert!(c.second > 0 && c.wide > 0);
                    assert!(c.writing_table * 10 >= c.tvs * 9);
                }
                HallHotelProgram::Compact32 => {
                    let roadside = c.compact_roadside == c.rooms;
                    compact_palettes.insert(roadside);
                    assert_eq!(c.wide, c.beds);
                    if roadside {
                        assert_eq!(c.wardrobes, c.rooms);
                        assert_eq!(c.floor_console, c.tvs);
                        assert_eq!(c.chairs + c.lamps + c.art, 0);
                    } else {
                        assert_eq!(c.compact_tower_variant, c.rooms);
                        assert_eq!(c.drawers, c.tvs);
                        assert_eq!(c.art_over_bed, c.art);
                        assert_eq!(c.lamps, c.rooms);
                    }
                }
            }
            assert_eq!(
                c.rooms,
                if program == HallHotelProgram::Compact32 {
                    32
                } else {
                    34
                }
            );
        }
        {
            let h = w.first_corridor_hotel().expect("registered mixed hotel");
            let archived = old.hotel_building_at(h.site.entrance).unwrap();
            assert_eq!(archived.plan(), &archived.site.plan(seed));
            let c = survey(&w, "mixed", h.plan(), archived.plan());
            assert!(c.rooms >= 70);
            assert_eq!(c.wide, c.beds);
            assert!(c.second > 0);
        }
    }
    assert_eq!(
        compact_palettes.len(),
        2,
        "both compact furnishing profiles sampled"
    );
}
