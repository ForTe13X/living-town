use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    CivicSite, CivicTile, Feature, Point, PropRole, Terrain,
    regional::{
        RECREATION_CENTER_REGION_GENERATOR_VERSION, RecreationFacility, RecreationFixture,
        RecreationTier, RecreationZone, RegionalWorld, STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn offset(point: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

fn neighbors(point: Point) -> impl Iterator<Item = Point> {
    CARDINAL.into_iter().map(move |delta| offset(point, delta))
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn local(site: CivicSite, point: Point) -> (i32, i32) {
    let [fx, fy] = site.forward;
    let dx = point.x - site.id.x;
    let dy = point.y - site.id.y;
    (dx * fy - dy * fx, dx * fx + dy * fy)
}

fn exterior_walk(site: CivicSite, world: &RegionalWorld) -> BTreeSet<Point> {
    let mut queue = VecDeque::from([site.access]);
    let mut reached = BTreeSet::from([site.access]);
    while let Some(point) = queue.pop_front() {
        for next in neighbors(point) {
            if site.tile(next) == Some(CivicTile::Path)
                && world.tile(next).walkable()
                && !world.ground_detail_blocks_at(next)
                && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn assert_frontages(archived: &RegionalWorld, world: &RegionalWorld, site: CivicSite) {
    assert_eq!(world.tile(site.access), archived.tile(site.access));
    assert_eq!(world.tile(site.access).terrain, Terrain::Road);
    let [dx, dy] = site.forward;
    let public = offset(site.id, (-dx, -dy));
    let staff = offset(site.staff_entrance, (dx, dy));
    assert_ne!(public, staff);
    let walk = exterior_walk(site, world);
    assert!(
        walk.contains(&public),
        "public frontage missing at {:?}",
        site.id
    );
    assert!(
        walk.contains(&staff),
        "staff frontage missing at {:?}",
        site.id
    );
    for door in [site.id, site.staff_entrance]
        .into_iter()
        .chain(site.meeting_entrance)
    {
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
        assert_eq!(world.tile(door), archived.tile(door));
        assert!(neighbors(door).any(|point| walk.contains(&point)));
        assert!(!walk.contains(&door), "exterior route entered the building");
    }
    for point in walk {
        assert_eq!(
            world.tile(point),
            archived.tile(point),
            "changed civic approach at {point:?}"
        );
    }
}

fn assert_interior(world: &RegionalWorld, site: CivicSite, facility: RecreationFacility) {
    use RecreationZone::{Access, Changing, Clubroom, Court, Equipment, Lobby, Staff};

    let building = site.plan();
    let plan = building.resolved_storeys.as_deref().unwrap();
    let floor = plan.floor(0).unwrap();
    let solid: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let all_public = plan.reachable_cells(at(site.id), |_| true);
    let all_staff = plan.reachable_cells(at(site.staff_entrance), |_| true);
    for door in [
        site.id,
        site.staff_entrance,
        facility.gym_door,
        facility.clubroom_door,
        site.washroom_door,
        facility.equipment_door,
        site.service_door,
    ] {
        assert_eq!(
            floor.cell(door),
            Some(FloorCellKind::Door),
            "signed door absent at {door:?}"
        );
        assert!(
            !solid.contains(&door),
            "door blocked by fixture at {door:?}"
        );
        assert!(all_public.contains(&at(door)) && all_staff.contains(&at(door)));
    }

    let public = |entry| {
        plan.reachable_cells(at(entry), |door| {
            door.level == 0
                && ![
                    site.staff_entrance,
                    facility.equipment_door,
                    site.service_door,
                ]
                .contains(&door.point)
        })
    };
    let side = site.meeting_entrance.map(public);
    let public = public(site.id);
    let staff = plan.reachable_cells(at(site.staff_entrance), |door| {
        door.level == 0 && door.point == site.staff_entrance
    });
    assert!(staff.contains(&at(facility.cart_contact)));
    assert!(!staff.contains(&at(facility.gym_door)));
    assert!(!staff.contains(&at(site.id)));
    assert!(all_public.contains(&at(facility.cart_contact)));
    assert!(all_staff.contains(&at(facility.cart_contact)));

    let mut zones = BTreeSet::new();
    let mut court = Vec::new();
    for cell in &floor.cells {
        if !cell.kind.walkable() || solid.contains(&cell.point) {
            continue;
        }
        let point = cell.point;
        let pos = at(point);
        assert!(
            all_public.contains(&pos) && all_staff.contains(&pos),
            "disconnected floor {point:?} in fieldhouse {:?}",
            site.id
        );
        let Some(zone) = site.recreation_zone_at(point) else {
            continue;
        };
        zones.insert(zone as u8);
        if zone == Court {
            court.push(point);
        }
        if matches!(zone, Lobby | Access | Court | Clubroom | Changing) {
            assert!(
                public.contains(&pos),
                "unreachable public zone {zone:?} at {point:?}"
            );
            assert!(side.as_ref().is_none_or(|walk| walk.contains(&pos)));
            assert!(
                !staff.contains(&pos),
                "rear access bypasses a signed door at {point:?}"
            );
        } else if zone == Equipment {
            assert!(
                staff.contains(&pos),
                "rear route cannot serve equipment at {point:?}"
            );
            assert!(
                !public.contains(&pos),
                "public route bypasses equipment lock at {point:?}"
            );
            assert!(side.as_ref().is_none_or(|walk| !walk.contains(&pos)));
        } else if zone == Staff {
            assert!(
                !public.contains(&pos),
                "public route bypasses staff lock at {point:?}"
            );
            assert!(side.as_ref().is_none_or(|walk| !walk.contains(&pos)));
        }
    }
    assert_eq!(zones.len(), 7, "incomplete room program at {:?}", site.id);

    let [width, depth] = facility.room_size;
    if facility.tier == RecreationTier::Deep {
        assert!(width >= 11 && depth >= 11);
    } else {
        assert!(width >= 10 && depth >= 8);
    }
    assert_eq!(court.len(), (width * depth) as usize);
    let coordinates: Vec<_> = court.iter().map(|&p| local(site, p)).collect();
    let span = |dimension: fn((i32, i32)) -> i32| {
        coordinates.iter().copied().map(dimension).max().unwrap()
            - coordinates.iter().copied().map(dimension).min().unwrap()
            + 1
    };
    assert_eq!([span(|(x, _)| x), span(|(_, y)| y)], facility.room_size);
    assert!(court.iter().all(|&point| {
        site.recreation_high_bay(point) && !world.ground_detail_blocks_at(point)
    }));
    assert!(
        plan.floors
            .iter()
            .filter(|floor| floor.level > 0)
            .all(|floor| {
                floor
                    .cells
                    .iter()
                    .all(|cell| !site.recreation_high_bay(cell.point))
            }),
        "an upper plate occludes the court"
    );

    let [dx, dy] = facility.forward;
    let face = offset(facility.backstop_wall, (-dx, -dy));
    assert_eq!(facility.forward, site.forward);
    assert_eq!(
        floor.cell(facility.backstop_wall),
        Some(FloorCellKind::Wall)
    );
    assert_eq!(
        world.tile(facility.backstop_wall).feature,
        Some(Feature::Wall)
    );
    assert!(site.recreation_high_bay(facility.backstop_wall));
    assert_eq!(site.recreation_zone_at(face), Some(Court));
    assert!(public.contains(&at(face)) && !world.ground_detail_blocks_at(face));
    let (wall_x, wall_y) = local(site, facility.backstop_wall);
    let min_x = coordinates.iter().map(|&(x, _)| x).min().unwrap();
    let max_x = coordinates.iter().map(|&(x, _)| x).max().unwrap();
    let max_y = coordinates.iter().map(|&(_, y)| y).max().unwrap();
    assert_eq!(wall_y, max_y + 1);
    assert!((2 * wall_x - min_x - max_x).abs() <= 1);

    for slot in &floor.props {
        assert_ne!(site.recreation_zone_at(slot.point), Some(Court));
        assert!(
            world.ground_detail_blocks_at(slot.point),
            "non-solid fixture {slot:?}"
        );
        if slot.role == PropRole::Chair {
            assert!(neighbors(slot.point).any(|p| all_public.contains(&at(p))));
        } else {
            let stand = offset(slot.point, CARDINAL[usize::from(slot.facing)]);
            assert!(
                all_public.contains(&at(stand)) && all_staff.contains(&at(stand)),
                "blocked working face of {slot:?}"
            );
        }
    }
    let cart = floor
        .props
        .iter()
        .find(|slot| slot.point == facility.ball_cart)
        .unwrap();
    assert_eq!(cart.role, PropRole::Shelf);
    assert_eq!(
        offset(cart.point, CARDINAL[usize::from(cart.facing)]),
        facility.cart_contact
    );
    assert_eq!(
        site.recreation_fixture_at(cart.point),
        Some(RecreationFixture::BallCart)
    );
    assert_eq!(
        site.recreation_fixture_at(facility.check_in),
        Some(RecreationFixture::CheckIn)
    );
    assert_eq!(building.supply, facility.cart_contact);
}

#[test]
fn fieldhouses_keep_signed_civic_ground_with_separate_recreation_and_service_paths() {
    let mut facings = BTreeSet::new();
    let mut mirrored = BTreeSet::new();
    for seed in [42, 731] {
        let archived =
            RegionalWorld::with_version(seed, STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, RECREATION_CENTER_REGION_GENERATOR_VERSION).unwrap();
        let old_sites = archived.civic_sites();
        let live_sites = current.civic_sites();
        assert_eq!(live_sites.len(), old_sites.len());
        let mut compact = 0;
        let mut deep = 0;
        let mut libraries = 0;
        for (&before, &site) in old_sites.iter().zip(live_sites) {
            assert!(before.recreation().is_none());
            assert_eq!(
                (before.id, before.min, before.max),
                (site.id, site.min, site.max)
            );
            assert_eq!(
                (
                    before.access,
                    before.forward,
                    before.staff_entrance,
                    before.meeting_entrance
                ),
                (
                    site.access,
                    site.forward,
                    site.staff_entrance,
                    site.meeting_entrance
                )
            );
            let Some(facility) = site.recreation() else {
                assert_eq!(before, site);
                assert_eq!(before.plan(), site.plan());
                libraries += 1;
                continue;
            };
            assert_eq!(before.plan().tiles, site.plan().tiles);
            let exterior = |site: CivicSite| {
                site.tiles()
                    .filter(|(_, role)| !role.is_building())
                    .collect::<Vec<_>>()
            };
            assert_eq!(exterior(before), exterior(site));
            assert_frontages(&archived, &current, site);
            assert_interior(&current, site, facility);
            facings.insert(site.forward);
            mirrored.insert(local(site, facility.check_in).0.signum());
            match facility.tier {
                RecreationTier::Compact => compact += 1,
                RecreationTier::Deep => deep += 1,
            }
            println!(
                "seed {seed}: {:?} {:?} {:?}",
                facility.tier, site.id, site.forward
            );
        }
        assert!(compact > 0 && deep > 0 && libraries > 0);
        println!("seed {seed}: {compact} compact, {deep} deep, {libraries} retained libraries");
    }
    assert_eq!(mirrored, BTreeSet::from([-1, 1]));
    assert!(facings.iter().any(|[x, y]| facings.contains(&[-x, -y])));
}
