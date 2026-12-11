use super::*;

pub(super) struct Visit {
    pub access: ShopAccess,
    pub door: At,
    pub gallery: Option<GalleryVisit>,
    pub living: Option<LivingVisit>,
    pub street: Point,
    pub shop_outside: Point,
    pub entry_walk: Vec<Point>,
    pub sales: Vec<Point>,
    pub counter: Point,
    pub to_stair: Vec<Point>,
    pub stairs: StairFlight,
    pub apartment: Vec<Point>,
    pub furnishing: Point,
    pub bed: At,
    pub bounds: [i32; 4],
    pub rear: Option<RearWalk>,
    pub display: Option<assembly_view::shop_service::ShopDisplay>,
    pub service_stop: Option<usize>,
}

pub(super) struct GalleryVisit {
    pub neighbor: At,
    pub side: Point,
    pub neighbor_walk: Vec<Point>,
    pub three: Option<three_homes::ThreeHomes>,
}

pub(super) struct LivingVisit {
    pub table: Point,
    pub aisle: Point,
    pub center: Vec3,
    pub route: Vec<Point>,
}

impl LivingVisit {
    fn plan(floor: &FloorPlan, inside: Point, private: &[Point], bounds: [i32; 4]) -> Option<Self> {
        if floor.cell(inside) != Some(Cell::Room(RoomKind::Living)) {
            return None;
        }
        let cells = floor.room_region(inside, |p| private.binary_search(&p).is_ok());
        let table = floor
            .props
            .iter()
            .find(|s| s.role == PropRole::Table && cells.contains(&s.point))?;
        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(table.facing)];
        let aisle = offset(table.point, dx, dy);
        if !cells.contains(&aisle) {
            return None;
        }
        let route = path(inside, aisle, bounds, |p| {
            cells.contains(&p) && !floor.props.iter().any(|s| s.point == p)
        })?;
        let center = ground(inside)
            + cells
                .iter()
                .map(|&p| ground(p) - ground(inside))
                .sum::<Vec3>()
                / cells.len() as f32;
        Some(Self {
            table: table.point,
            aisle,
            center,
            route,
        })
    }
}

pub(super) struct RearWalk {
    pub lane: usize,
    pub turn: usize,
    pub kitchen: Vec<Point>,
    pub counter: Point,
    pub flank_road: Option<Vec<Point>>,
}

impl RearWalk {
    fn plan(
        to_stair: &[Point],
        shop: Point,
        outside: Point,
        bed: Point,
        upper: &FloorPlan,
        bounds: [i32; 4],
        allowed: impl Fn(Point) -> bool,
    ) -> Option<Self> {
        let inward = Point::new(shop.x - outside.x, shop.y - outside.y);
        let depth = |p: Point| (p.x - shop.x) * inward.x + (p.y - shop.y) * inward.y;
        // The yard-side return is the first deepest square. After it the actor
        // turns across the grade to the foot and ascends toward the street.
        let far = to_stair.iter().copied().map(depth).max()?;
        let turn = to_stair
            .iter()
            .position(|&p| depth(p) == far)?
            .min(to_stair.len().checked_sub(2)?);
        let lane = to_stair[..turn].iter().position(|&p| depth(p) >= far / 2)?;
        if lane == 0 || turn + 1 >= to_stair.len() || far < 4 {
            return None;
        }
        let (kitchen, counter) = upper
            .props
            .iter()
            .filter(|s| {
                s.role == PropRole::Counter
                    && upper.cell(s.point) == Some(Cell::Room(RoomKind::Kitchen))
            })
            .flat_map(|s| {
                [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .map(|(dx, dy)| (offset(s.point, dx, dy), s.point))
            })
            .filter(|(p, _)| upper.cell(*p) == Some(Cell::Room(RoomKind::Kitchen)) && allowed(*p))
            .filter_map(|(p, fixture)| path(bed, p, bounds, &allowed).map(|route| (route, fixture)))
            .min_by_key(|(route, fixture)| (route.len(), *fixture))?;
        Some(Self {
            lane,
            turn,
            kitchen,
            counter,
            flank_road: None,
        })
    }
}

pub(super) fn path(
    from: Point,
    to: Point,
    bounds: [i32; 4],
    allowed: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    let leg = route_in_rectangle(from, to, false, bounds, |_, p| allowed(p))?;
    Some(std::iter::once(from).chain(leg).collect())
}

pub(super) fn select(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    program: Program,
) -> Option<Visit> {
    let access = world.shop_access_at(plan.id)?;
    if !program.matches(&access) {
        return None;
    }
    let stack = plan.resolved_storeys.as_deref()?;
    let grade = stack.floor(0)?;
    let upper = stack.floor(1)?;
    let stairs = *stack
        .stairs
        .iter()
        .find(|s| s.lower.level == 0 && s.upper.level == 1)?;
    let shop = access.shop_entrance;
    let door = if program == Program::GalleryOther {
        access.second_dwelling_door?
    } else if program.three_homes() {
        access.third_dwelling_door?
    } else {
        access.dwelling_door
    };
    let display = assembly_view::shop_service::ShopDisplay::at(world.version(), &access, grade);
    let bounds = [
        grade.cells.iter().map(|c| c.point.x).min()? - 15,
        grade.cells.iter().map(|c| c.point.x).max()? + 15,
        grade.cells.iter().map(|c| c.point.y).min()? - 18,
        grade.cells.iter().map(|c| c.point.y).max()? + 18,
    ];
    let shop_outside = [offset(shop, 0, 1), offset(shop, 0, -1)]
        .into_iter()
        .find(|&p| grade.cell(p).is_none() && world.tile(p).walkable())?;
    let dy = shop_outside.y - shop.y;
    let street = (1..=16)
        .map(|n| offset(shop, 0, dy * n))
        .take_while(|&p| grade.cell(p).is_none() && world.tile(p).walkable())
        .find(|&p| world.tile(p).terrain == Terrain::Road)?;
    let outdoor = |p| grade.cell(p).is_none() && world.tile(p).walkable();
    let entry_walk = path(street, shop_outside, bounds, outdoor)?;
    let furniture = |floor: &FloorPlan, p| floor.props.iter().any(|s| s.point == p);
    let grade_clear = |p| {
        grade.cell(p).is_some_and(|c| c.walkable())
            && !furniture(grade, p)
            && p != access.stockroom_door
            && p != plan.supply
    };
    let sales_props = grade
        .props
        .iter()
        .filter(|s| grade.cell(s.point) == Some(Cell::Room(RoomKind::Retail)))
        .filter(|s| display.is_none_or(|d| d.goods == s.point))
        .filter(|s| {
            matches!(
                s.role,
                PropRole::Counter | PropRole::Shelf | PropRole::Table
            )
        });
    let (sales, counter) = sales_props
        .flat_map(|s| {
            [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(x, y)| (offset(s.point, x, y), s.point))
        })
        .filter(|&(p, _)| grade.cell(p) == Some(Cell::Room(RoomKind::Retail)) && grade_clear(p))
        .find_map(|(p, f)| {
            Some((
                path(shop, p, bounds, |q| {
                    grade_clear(q)
                        && matches!(
                            grade.cell(q),
                            Some(Cell::Room(RoomKind::Retail) | Cell::Door)
                        )
                })?,
                f,
            ))
        })?;
    let to_stair = if access.kind == ShopAccessKind::ExteriorStair {
        let approach = access.resident_approach.first().copied()?;
        let mut leg = path(shop_outside, approach, bounds, outdoor)?;
        leg.extend(access.resident_approach.iter().copied().skip(1));
        leg.push(stairs.lower.point);
        if stairs.lower.point != access.resident_entrance
            || !leg.windows(2).all(|t| manhattan(t[0], t[1]) == 1)
        {
            return None;
        }
        leg
    } else {
        let mut leg = vec![shop_outside];
        leg.extend(path(shop, stairs.lower.point, bounds, grade_clear)?);
        if !leg.contains(&access.sales_stair_door()?) {
            return None;
        }
        leg
    };
    let allowed = |p| upper.cell(p).is_some_and(|c| c.walkable()) && !furniture(upper, p);
    let unit = plan.dwellings.iter().find(|d| d.entrance == door);
    let living = if program == Program::GalleryLiving {
        Some(LivingVisit::plan(
            upper,
            access.gallery_latch_side(door)?,
            &unit?.cells,
            bounds,
        )?)
    } else {
        None
    };
    let mut props: Vec<_> = upper
        .props
        .iter()
        .filter(|s| unit.is_none_or(|u| u.cells.binary_search(&s.point).is_ok()))
        .filter(|s| {
            matches!(
                upper.cell(s.point),
                Some(Cell::Room(RoomKind::Rest | RoomKind::Living))
            )
        })
        .collect();
    props.sort_by_key(|s| (s.role != PropRole::Cot, s.point));
    let (apartment, furnishing) = props
        .into_iter()
        .flat_map(|s| {
            [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(x, y)| (offset(s.point, x, y), s.point))
        })
        .filter(|&(p, _)| {
            allowed(p)
                && matches!(
                    upper.cell(p),
                    Some(Cell::Room(RoomKind::Rest | RoomKind::Living))
                )
        })
        .find_map(|(p, f)| {
            let leg = path(stairs.upper.point, p, bounds, allowed)?;
            leg.contains(&door.point).then_some((leg, f))
        })?;
    let bed = at(*apartment.last()?, 1);
    let gallery = if program.three_homes() {
        let three = three_homes::ThreeHomes::from_floor(
            &access,
            stairs.upper.point,
            upper,
            &apartment,
            &unit?.cells,
            bounds,
        )?;
        Some(GalleryVisit {
            neighbor: three.doors[0],
            side: access.gallery_latch_side(door)?,
            neighbor_walk: three.route_to_first(),
            three: Some(three),
        })
    } else if matches!(program, Program::Gallery | Program::GalleryOther) {
        let neighbor = if door == access.dwelling_door {
            access.second_dwelling_door?
        } else {
            access.dwelling_door
        };
        let side = access.gallery_latch_side(door)?;
        let n = access.gallery_latch_side(neighbor)?;
        let outside = offset(
            neighbor.point,
            neighbor.point.x - n.x,
            neighbor.point.y - n.y,
        );
        let neighbor_walk = path(stairs.upper.point, outside, bounds, |p| {
            upper.cell(p) == Some(Cell::Room(RoomKind::Circulation))
                && access.is_exterior_stair_cell(p, 1)
        })?;
        if !apartment.contains(&side) {
            return None;
        }
        Some(GalleryVisit {
            neighbor,
            side,
            neighbor_walk,
            three: None,
        })
    } else {
        None
    };
    let rear = if matches!(
        program,
        Program::Rear
            | Program::Transverse
            | Program::Gallery
            | Program::GalleryOther
            | Program::GalleryThree
            | Program::GalleryHall
            | Program::GalleryLiving
    ) {
        let mut rear = RearWalk::plan(
            &to_stair,
            shop,
            shop_outside,
            bed.point,
            upper,
            bounds,
            |p| {
                allowed(p)
                    && unit.is_none_or(|u| u.cells.binary_search(&p).is_ok() || p == door.point)
            },
        )?;
        // At a corner parcel the other road sometimes reaches the rear approach
        // across a short outdoor apron. Other parcels have buildings in its place.
        let outward = (stairs.lower.point.x - shop.x).signum();
        let mut flank = vec![stairs.lower.point];
        for distance in 1..=12 {
            let p = offset(stairs.lower.point, outward * distance, 0);
            let tile = world.tile(p);
            if !tile.walkable()
                || (!access.is_exterior_stair_cell(p, 0)
                    && (grade.cell(p).is_some() || tile.terrain == Terrain::Floor))
            {
                break;
            }
            flank.push(p);
            if tile.terrain == Terrain::Road {
                rear.flank_road = Some(flank);
                break;
            }
        }
        Some(rear)
    } else {
        None
    };
    let service_stop = display.and_then(|d| {
        to_stair
            .iter()
            .enumerate()
            .skip(1)
            .min_by_key(|(_, p)| manhattan(**p, d.wall))
            .map(|(i, _)| i)
    });
    Some(Visit {
        access,
        door,
        gallery,
        living,
        street,
        shop_outside,
        entry_walk,
        sales,
        counter,
        to_stair,
        stairs,
        apartment,
        furnishing,
        bed,
        bounds,
        rear,
        display,
        service_stop,
    })
}

pub(super) fn choose(
    world: &RegionalWorld,
    kind: Program,
    address: Option<Point>,
) -> Option<Visit> {
    // The two filmed galleries sit outside the spawn search window. Resolve the actual
    // catalogue entrance so a visit launched with either study seed begins immediately.
    let address = address.or_else(|| match (kind, world.seed()) {
        (Program::GalleryLiving, 31122026) => Some(Point::new(-52345, 100151)),
        (Program::GalleryThree | Program::GalleryLiving, 42) => Some(Point::new(45284, -39208)),
        (Program::GalleryHall, 42) => Some(Point::new(80105, -99107)),
        (Program::GalleryThree, 31122026) => Some(Point::new(-85892, -164025)),
        (Program::GalleryHall, 31122026) => Some(Point::new(20233, -110742)),
        (Program::Gallery | Program::GalleryOther, 42) => Some(Point::new(73491, -187595)),
        (Program::Gallery | Program::GalleryOther, 31122026) => Some(Point::new(43922, -271075)),
        _ => None,
    });
    if let Some(id) = address {
        return world
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .filter(|p| p.id == id)
            .find_map(|p| select(world, &p, kind));
    }
    let center = world.spawn().chunk();
    let mut seen = BTreeSet::new();
    for radius in 0i32..=40 {
        for (x, y) in (-radius..=radius)
            .flat_map(|y| (-radius..=radius).map(move |x| (x, y)))
            .filter(|&(x, y)| x.abs().max(y.abs()) == radius)
        {
            for p in world.buildings_in_chunk(ChunkCoord::new(center.x + x, center.y + y)) {
                if p.kind == BuildingKind::Shop
                    && seen.insert(p.id)
                    && let Some(v) = select(world, &p, kind)
                {
                    return Some(v);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_normal_program_uses_its_intended_street_and_flat_entrances() {
        let w = RegionalWorld::with_version(
            42,
            worldgen::regional::AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        for (program, id) in [
            (Program::Exterior, Point::new(63069, -212537)),
            (Program::Business, Point::new(63013, -212215)),
        ] {
            let v = choose(&w, program, Some(id)).unwrap();
            assert_eq!(w.tile(v.street).terrain, Terrain::Road);
            assert_eq!(v.entry_walk.last(), Some(&v.shop_outside));
            assert_eq!(v.to_stair.last(), Some(&v.stairs.lower.point));
            assert_eq!(v.apartment.first(), Some(&v.stairs.upper.point));
            assert!(v.apartment.contains(&v.access.dwelling_door.point));
            assert_eq!(v.to_stair.contains(&id), program == Program::Business);
            assert_eq!(
                v.access.is_exterior_stair_cell(v.stairs.lower.point, 0),
                program == Program::Exterior
            );
        }
    }

    #[test]
    fn each_shared_gallery_entrance_routes_to_its_own_bed_and_kitchen() {
        let region = RegionalWorld::with_version(
            42,
            worldgen::regional::SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let id = Point::new(73491, -187595);
        let a = choose(&region, Program::Gallery, None).unwrap();
        assert_eq!(a.access.shop_entrance, id);
        let b = choose(&region, Program::GalleryOther, Some(id)).unwrap();
        assert_eq!(a.stairs, b.stairs);
        assert_ne!(a.bed, b.bed);
        let plan = region
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        for v in [a, b] {
            let gallery = v.gallery.as_ref().unwrap();
            let unit = plan
                .dwellings
                .iter()
                .find(|u| u.entrance == v.door)
                .unwrap();
            let route = &v.apartment;
            assert!(
                gallery
                    .neighbor_walk
                    .iter()
                    .all(|&point| v.access.is_exterior_stair_cell(point, 1))
            );
            assert_eq!(
                manhattan(
                    *gallery.neighbor_walk.last().unwrap(),
                    gallery.neighbor.point
                ),
                1
            );
            assert!(!route.contains(&gallery.neighbor.point));
            let entry = route.iter().position(|&p| p == v.door.point).unwrap();
            assert_eq!(route[entry + 1], gallery.side);
            assert!(
                route[entry + 1..]
                    .iter()
                    .all(|p| unit.cells.binary_search(p).is_ok())
            );
            assert!(
                v.rear
                    .unwrap()
                    .kitchen
                    .iter()
                    .all(|p| unit.cells.binary_search(p).is_ok())
            );
        }
    }

    #[test]
    fn transverse_court_mounting_and_stock_use_the_real_shop_plan() {
        for (seed, id) in [
            (42, Point::new(63069, -212381)),
            (31122026, Point::new(63606, -209830)),
        ] {
            let w = RegionalWorld::with_version(
                seed,
                worldgen::regional::TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
            )
            .unwrap();
            let v = choose(&w, Program::Transverse, Some(id)).unwrap();
            let d = v.display.unwrap();
            assert_eq!(v.stairs.lower.point.y, v.stairs.upper.point.y);
            assert_eq!(v.stairs.lower.point.x.abs_diff(v.stairs.upper.point.x), 4);
            assert!(v.stairs.lower.point.y.abs_diff(id.y) >= 10);
            let grade = w
                .buildings_in_chunk(id.chunk())
                .into_iter()
                .find(|b| b.id == id)
                .unwrap();
            let floor = grade.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(floor.cell(d.wall), Some(Cell::Wall));
            let approach = offset(d.wall, d.outward.x, d.outward.y);
            assert!(
                v.access.is_exterior_stair_cell(approach, 0)
                    || (v.access.resident_approach.contains(&approach)
                        && floor.cell(approach).is_none())
            );
            assert_eq!(floor.cell(d.goods), Some(Cell::Room(RoomKind::Retail)));
            assert!(floor.props.iter().any(|p| p.point == d.goods));
            assert_eq!(manhattan(*v.sales.last().unwrap(), d.goods), 1);
            assert!(v.service_stop.is_some());
            assert!(!v.to_stair.contains(&id));
        }
    }

    #[test]
    fn rear_lane_reaches_the_return_before_the_flight_and_visits_the_kitchen() {
        for (seed, id) in [
            (42, Point::new(63069, -212537)),
            (31122026, Point::new(63606, -209833)),
        ] {
            let w = RegionalWorld::with_version(
                seed,
                worldgen::regional::REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
            )
            .unwrap();
            let v = choose(&w, Program::Rear, Some(id)).unwrap();
            let rear = v.rear.as_ref().unwrap();
            assert!(rear.lane < rear.turn && rear.turn + 1 < v.to_stair.len());
            assert!(v.to_stair[rear.lane].y.abs_diff(id.y) >= 5);
            let foot_depth = v.stairs.lower.point.y.abs_diff(id.y);
            assert!(foot_depth >= 10 && v.stairs.upper.point.y.abs_diff(id.y) == foot_depth - 4);
            assert!(!v.to_stair.contains(&id));
            assert_eq!(rear.kitchen.first(), Some(&v.bed.point));
            assert_eq!(manhattan(*rear.kitchen.last().unwrap(), rear.counter), 1);
        }
    }
}
