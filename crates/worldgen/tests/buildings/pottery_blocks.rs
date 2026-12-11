use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    regional::{
        BankProgram, POCKET_GREEN_REGION_GENERATOR_VERSION, POTTERY_SALES_REGION_GENERATOR_VERSION,
        PotteryProgram, PotteryShop, RegionalWorld, TractParcel, TractParcelKind, TractTile,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

fn neighbors(p: Point) -> [Point; 4] {
    [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(x, y)| Point::new(p.x + x, p.y + y))
}

fn check_shop(w: &RegionalWorld, p: &PotteryShop) {
    let t = w.settlement_tract_at(p.entrance).unwrap();
    let b = t
        .parcels
        .iter()
        .find(|b| b.id == p.entrance)
        .and_then(|b| b.plan())
        .unwrap();
    assert_eq!(w.pottery_shop(b.id), Some(p));
    assert_eq!(
        p.fitted_sales_displays,
        w.version() >= POTTERY_SALES_REGION_GENERATOR_VERSION
    );
    assert!(b.is_pottery_shop());
    assert_eq!(
        w.find_site(b.id, worldgen::regional::SiteKind::Pottery, 1, |q| (q.id
            == b.id)
            .then_some(q.id)),
        Some(b.id)
    );
    assert!(!worldgen::regional::SiteKind::Grocery.matches(w.seed(), &b));
    let floors = b.resolved_storeys.as_ref().unwrap();
    let mut open = BTreeSet::new();
    for floor in &floors.floors {
        let blocked: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
        assert_eq!(
            blocked.len(),
            floor.props.len(),
            "overlapping equipment {:?}",
            b.id
        );
        for c in &floor.cells {
            if c.kind.walkable() && !blocked.contains(&c.point) {
                open.insert(StoreyPosition {
                    point: c.point,
                    level: floor.level,
                });
            }
        }
        for s in &floor.props {
            assert!(matches!(floor.cell(s.point), Some(FloorCellKind::Room(_))));
            if floor.level == 0 {
                assert!(w.ground_detail_blocks_at(s.point));
                assert_eq!(w.building_id_at(s.point), Some(b.id));
            }
        }
    }
    let start = StoreyPosition {
        point: b.id,
        level: 0,
    };
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        let steps = neighbors(p.point).into_iter().map(|point| StoreyPosition {
            point,
            level: p.level,
        });
        let stairs = floors.stairs.iter().filter_map(|s| {
            if s.lower == p {
                Some(s.upper)
            } else if s.upper == p {
                Some(s.lower)
            } else {
                None
            }
        });
        for n in steps.chain(stairs) {
            if open.contains(&n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    let check = |s: PropSlot, z| {
        assert!(floors.floor(z).unwrap().props.contains(&s));
        let side = PotteryShop::working_side(s);
        assert!(
            seen.contains(&StoreyPosition {
                point: side,
                level: z
            }),
            "unreachable {:?} {:?} {s:?} working side {side:?}",
            p.program,
            p.entrance
        );
    };
    for &s in p
        .wheels
        .iter()
        .flatten()
        .chain(&p.sink_run)
        .chain(&p.bench)
        .chain(&p.press)
        .chain([&p.clay, &p.rack])
        .chain(p.kiln.iter().flatten())
    {
        check(s, p.level);
    }
    for &s in p
        .wares
        .iter()
        .chain(p.entrance_tables.iter().flatten())
        .chain(&p.reserve)
        .chain(&p.checkout_run)
        .chain(&p.amphora)
    {
        check(s, 0);
    }
    assert!(p.wares.contains(&p.display) && p.wares.iter().all(|s| s.point != p.checkout.point));
    assert!(p.counter_plants.iter().all(|s| p.checkout_run.contains(s)));
    if let Some((q, _)) = p.sample_board {
        assert_eq!(floors.floor(0).unwrap().cell(q), Some(FloorCellKind::Wall));
    }
    let (area, wheels, has_kiln) = match p.program {
        PotteryProgram::Production => (60, 4, true),
        PotteryProgram::UpperWet => (42, 3, false),
        PotteryProgram::Compact => (20, 1, true),
    };
    assert_eq!(
        floors
            .floor(p.level)
            .unwrap()
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Workshop))
            .count(),
        area
    );
    assert_eq!(p.wheels.len(), wheels);
    assert_eq!(p.kiln.is_some(), has_kiln);
    assert_eq!(floors.stairs.len(), usize::from(p.level == 1));
    if p.program == PotteryProgram::Production {
        assert_eq!(
            (p.wares.len(), p.retail_island.len(), p.checkout_run.len()),
            (10, 4, 4)
        );
        let door = p.work_entrance.unwrap();
        assert!(seen.contains(&StoreyPosition {
            point: door,
            level: 0
        }));
        assert!(
            neighbors(door)
                .into_iter()
                .any(|q| t.tile(q) == Some(TractTile::Path))
        );
    }
    if p.program == PotteryProgram::Production
        && w.version() >= POTTERY_SALES_REGION_GENERATOR_VERSION
    {
        let floor = floors.floor(0).unwrap();
        let public: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Retail))
            .map(|c| c.point)
            .collect();
        assert_eq!(public.len(), 48);
        let mut dimensions = [
            public.iter().map(|p| p.x).max().unwrap() - public.iter().map(|p| p.x).min().unwrap()
                + 1,
            public.iter().map(|p| p.y).max().unwrap() - public.iter().map(|p| p.y).min().unwrap()
                + 1,
        ];
        dimensions.sort();
        assert_eq!(dimensions, [6, 8]);
        assert_eq!(
            floor
                .props
                .iter()
                .filter(|s| public.contains(&s.point))
                .count(),
            19
        );
        assert_eq!(open, seen, "floor pocket isolated by retail fixtures");
        let from = |a: Point, b: Point| (b.x - a.x, b.y - a.y);
        let tall = &p.wares[..6];
        assert_eq!(p.display, tall[0]);
        assert_eq!(&p.wares[6..], p.retail_island);
        let along = from(tall[0].point, tall[1].point);
        let across = from(tall[0].point, PotteryShop::working_side(tall[0]));
        let (ax, ay) = across;
        for line in [tall, &p.retail_island, &p.checkout_run] {
            assert!(
                line.windows(2)
                    .all(|s| from(s[0].point, s[1].point) == along)
            );
        }
        assert_eq!(
            from(tall[0].point, p.retail_island[0].point),
            (ax * 2, ay * 2)
        );
        assert_eq!(
            from(p.retail_island[0].point, p.checkout_run[0].point),
            (ax * 2, ay * 2)
        );
        let bay = w
            .catalogued_parking_bays()
            .find(|b| b.site == p.building)
            .unwrap();
        let [fx, fy] = bay.forward;
        let mut nearest = u32::MAX;
        for across in -1..=1 {
            for along in -4..=2 {
                let q = Point::new(
                    bay.center.x + across * fy + along * fx,
                    bay.center.y - across * fx + along * fy,
                );
                assert_eq!(t.tile(q), Some(TractTile::Path));
                assert!(floor.cell(q).is_none());
                if along >= -2 {
                    for &r in &public {
                        let dx = q.x.abs_diff(r.x).saturating_sub(1);
                        let dy = q.y.abs_diff(r.y).saturating_sub(1);
                        nearest = nearest.min(dx * dx + dy * dy);
                    }
                }
            }
        }
        assert_eq!(
            nearest, 1,
            "unobstructed delivery bay beside the sales wing"
        );
        for s in tall {
            let wall = Point::new(s.point.x - ax, s.point.y - ay);
            assert_eq!(floor.cell(wall), Some(FloorCellKind::Wall));
        }
        for case in &p.checkout_run {
            let side = PotteryShop::working_side(*case);
            let employee = Point::new(2 * case.point.x - side.x, 2 * case.point.y - side.y);
            assert!(seen.contains(&StoreyPosition {
                point: employee,
                level: 0
            }));
        }
        assert_eq!(p.checkout_run[1], p.checkout);
        assert_eq!(p.counter_plants, [p.checkout_run[0], p.checkout_run[3]]);
        assert_eq!(p.entrance_tables.len(), 2);
        for pair in &p.entrance_tables {
            assert!(
                pair.iter()
                    .all(|s| s.role == PropRole::Table && public.contains(&s.point))
            );
            assert!(neighbors(pair[0].point).contains(&pair[1].point));
        }
        let occupied_fronts: BTreeSet<_> = p
            .entrance_tables
            .iter()
            .flatten()
            .map(|s| {
                let (dx, dy) = from(b.supply, s.point);
                assert_eq!(dx * along.0 + dy * along.1, 0);
                dx * ax + dy * ay
            })
            .collect();
        assert_eq!(occupied_fronts.len(), 4);
        assert_eq!(occupied_fronts.iter().filter(|&&x| x < 0).count(), 2);
        assert_eq!(occupied_fronts.iter().filter(|&&x| x > 0).count(), 2);
        assert_eq!(floor.cell(b.door), Some(FloorCellKind::Door));
        assert!(seen.contains(&StoreyPosition {
            point: b.supply,
            level: 0
        }));
    } else {
        assert!(p.entrance_tables.is_empty());
    }
    for pair in p.wheels.iter().chain(&p.kiln) {
        let [a, b] = *pair;
        assert_eq!(a.facing, b.facing);
        assert_eq!(
            a.point.x.abs_diff(b.point.x) + a.point.y.abs_diff(b.point.y),
            1
        );
    }
    let street = p.street_to_door[0];
    assert_eq!(w.tile(street).terrain, Terrain::Road);
    for &p in &p.street_to_door[1..p.street_to_door.len() - 1] {
        assert_eq!(w.tile(p).terrain, Terrain::Pavement);
        assert!(w.tile(p).walkable());
    }
    assert_eq!(p.street_to_door.last(), Some(&b.id));
}

#[test]
fn fitted_shops_connect_every_station_and_sell_from_real_streets() {
    let mut programs = BTreeSet::new();
    let mut junctions = 0;
    for seed in [42, 191, 170219] {
        let w = RegionalWorld::new(seed).unwrap();
        for s in w.pottery_shops() {
            check_shop(&w, s);
            programs.insert(s.program);
        }
        for b in w
            .bank_branches()
            .filter(|b| b.program != BankProgram::Compact)
        {
            let Some(t) = w.settlement_tract_at(b.entrance) else {
                continue;
            };
            let Some(main) = t.commercial_streets.first() else {
                continue;
            };
            assert_eq!(main.start, *t.street_centerline().last().unwrap());
            // Every admitted threshold must open on the public network reached from
            // the existing bank street, including any of the outer return blocks.
            let mut distances = BTreeMap::from([(main.start, 0)]);
            let mut q = VecDeque::from([main.start]);
            while let Some(p) = q.pop_front() {
                for n in neighbors(p) {
                    if !distances.contains_key(&n)
                        && matches!(
                            t.tile(n),
                            Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
                        )
                    {
                        distances.insert(n, distances[&p] + 1);
                        q.push_back(n);
                    }
                }
            }
            for parcel in &t.parcels {
                if !((t.min.x..t.max.x).contains(&parcel.id.x)
                    && (t.min.y..t.max.y).contains(&parcel.id.y))
                {
                    assert!(
                        distances.contains_key(&parcel.approach),
                        "seed {seed} shop {:?}",
                        parcel.id
                    );
                    assert_eq!(w.building_id_at(parcel.id), Some(parcel.id));
                }
            }
            for s in &t.commercial_streets {
                if s.joined_existing_road {
                    junctions += 1;
                    assert_eq!(w.tile(s.end).terrain, Terrain::Road);
                }
            }
        }
    }
    assert_eq!(programs.len(), 3);
    assert!(junctions > 0);
}

fn same_home_with_deeper_rug(before: &TractParcel, after: &TractParcel) {
    assert_eq!(before.kind, TractParcelKind::Home);
    assert_eq!(after.kind, before.kind);
    assert_eq!(
        (
            before.id,
            before.donor,
            before.approach,
            before.forward,
            before.min,
            before.max
        ),
        (
            after.id,
            after.donor,
            after.approach,
            after.forward,
            after.min,
            after.max
        )
    );
    assert_eq!(before.compact_family(), after.compact_family());
    assert!(before.donor_tiles().eq(after.donor_tiles()));
    let previous = before.plan().unwrap();
    let mut fitted = after.plan().unwrap();
    assert_ne!(
        previous, fitted,
        "the only permitted parcel difference is an extended domestic rug"
    );
    for groups in fitted
        .resolved_storeys
        .as_mut()
        .unwrap()
        .seating
        .values_mut()
    {
        for g in groups {
            let Some(rug) = &mut g.rug else { continue };
            if rug.cells.len() == 6 {
                assert_eq!(g.seats.len(), 2);
                let expected: Vec<_> = g
                    .seats
                    .iter()
                    .map(|&seat| {
                        let advance = |p| neighbors(p)[usize::from(g.facing)];
                        advance(advance(seat))
                    })
                    .collect();
                assert_eq!(&rug.cells[4..], &expected);
                rug.cells.truncate(4);
            }
        }
    }
    assert_eq!(previous, fitted);
}

fn assert_park_geometry_and_public_frontages(old: &RegionalWorld, new: &RegionalWorld) {
    if new.version() < POCKET_GREEN_REGION_GENERATOR_VERSION {
        assert_eq!(
            old.neighborhood_parks().count(),
            new.neighborhood_parks().count()
        );
    } else {
        assert!(new.neighborhood_parks().count() >= old.neighborhood_parks().count());
    }
    for before in old.neighborhood_parks() {
        let after = new
            .neighborhood_parks()
            .find(|park| park.center == before.center)
            .unwrap_or_else(|| panic!("missing park at {:?}", before.center));
        assert_eq!(before.frontages.len(), after.frontages.len());
        if new.version() < worldgen::regional::PARK_PLANTING_FIT_REGION_GENERATOR_VERSION {
            let mut without_rebinding = after.clone();
            without_rebinding.frontages.clone_from(&before.frontages);
            assert_eq!(
                *before, without_rebinding,
                "park geometry at {:?}",
                before.center
            );
        } else {
            assert_eq!(
                (
                    before.kind,
                    before.center,
                    before.entrances,
                    before.pavilion,
                    before.min,
                    before.max,
                ),
                (
                    after.kind,
                    after.center,
                    after.entrances,
                    after.pavilion,
                    after.min,
                    after.max,
                ),
                "park geometry at {:?}",
                before.center
            );
            assert!(before.tiles().all(|(p, tile)| {
                if matches!(tile, TractTile::Path | TractTile::Sidewalk) {
                    after.tile(p) == Some(tile)
                } else {
                    after.tile(p).is_some()
                }
            }));
        }

        for (&former, &door) in before.frontages.iter().zip(&after.frontages) {
            let refit = new.tract_compounds().find(|site| site.id == former);
            if former == door && refit.is_none() {
                continue;
            }
            if new.version() < worldgen::regional::PARK_PLANTING_FIT_REGION_GENERATOR_VERSION {
                // A tract compound can replace its former shop only with a real
                // public threshold connected to the existing park gates.
                let compound =
                    refit.expect("only a parcel refit can move a park's registered frontage");
                assert!([compound.produce.entrance, compound.stationery.entrance].contains(&door));
            }
            assert_eq!(new.building_id_at(door), Some(door));
            assert_eq!(new.tile(door).feature, Some(Feature::Door));
            let tile_at = |p: Point| {
                new.settlement_tract_at(door)
                    .and_then(|tract| tract.tile(p))
                    .or_else(|| {
                        new.urban_districts()
                            .iter()
                            .find(|d| d.parks().any(|park| park.center == after.center))
                            .and_then(|d| d.tile(p))
                    })
            };
            for gate in after.entrances {
                assert_eq!(tile_at(gate), Some(TractTile::Sidewalk));
            }
            let mut reached = BTreeSet::from(after.entrances);
            let mut pending = VecDeque::from(after.entrances);
            while let Some(p) = pending.pop_front() {
                for next in neighbors(p) {
                    if matches!(tile_at(next), Some(TractTile::Path | TractTile::Sidewalk))
                        && reached.insert(next)
                    {
                        pending.push_back(next);
                    }
                }
            }
            assert!(neighbors(door).iter().any(|p| reached.contains(p)));
        }
    }
}

#[test]
fn old_bank_surfaces_parks_and_signed_addresses_survive_the_outer_block() {
    let old = RegionalWorld::with_version(42, 62).unwrap();
    assert_eq!(old.pottery_shops().count(), 0);
    assert!(
        old.settlement_tracts()
            .iter()
            .all(|t| t.commercial_streets.is_empty())
    );
    for new in [
        RegionalWorld::with_version(42, 63).unwrap(),
        RegionalWorld::new(42).unwrap(),
    ] {
        assert_park_geometry_and_public_frontages(&old, &new);
        assert!(old.bank_branches().eq(new.bank_branches()));
        for bank in old.bank_branches() {
            let Some(t) = old.settlement_tract_at(bank.entrance) else {
                continue;
            };
            let n = new.settlement_tract_at(bank.entrance).unwrap();
            for (q, role) in t.tiles() {
                if new.version() < worldgen::regional::HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION
                    || role == TractTile::Street
                {
                    assert_eq!(n.tile(q), Some(role));
                } else {
                    assert!(n.tile(q).is_some());
                }
            }
            for p in &t.parcels {
                let Some(current) = n.parcels.iter().find(|q| q.id == p.id) else {
                    assert!(
                        new.version()
                            >= worldgen::regional::HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION
                    );
                    continue;
                };
                if current != p
                    && new.version() >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION
                {
                    if new.version()
                        < worldgen::regional::HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION
                    {
                        same_home_with_deeper_rug(p, current);
                    } else {
                        assert_eq!(
                            (p.id, p.kind, p.donor),
                            (current.id, current.kind, current.donor)
                        );
                    }
                } else {
                    assert_eq!(p, current);
                }
            }
        }
    }
}

#[test]
fn archived_v63_grade_sales_and_signed_delivery_stations_are_stable() {
    let w = RegionalWorld::with_version(42, 63).unwrap();
    let shop = w.pottery_shop(Point::new(-29450, -168682)).unwrap();
    check_shop(&w, shop);
    let tract = w.settlement_tract_at(shop.entrance).unwrap();
    let b = tract
        .parcels
        .iter()
        .find(|p| p.id == shop.entrance)
        .unwrap()
        .plan()
        .unwrap();
    let floor = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    assert_eq!(
        floor
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Retail))
            .count(),
        40
    );
    assert_eq!(floor.cells.len(), 12 * 16);
    assert_eq!(shop.display.point, Point::new(-29455, -168681));
    assert_eq!(shop.wares[4].point, Point::new(-29446, -168680));
    assert_eq!(shop.checkout.point, Point::new(-29452, -168681));
    assert_eq!(shop.wheels[0][0].point, Point::new(-29454, -168676));
    assert_eq!(shop.clay.point, Point::new(-29450, -168671));
    assert_eq!(shop.kiln.unwrap()[0].point, Point::new(-29455, -168671));
    assert_eq!(shop.reserve[0].point, Point::new(-29455, -168668));
    assert_eq!(
        shop.retail_island
            .iter()
            .map(|s| s.point)
            .collect::<Vec<_>>(),
        [
            Point::new(-29449, -168680),
            Point::new(-29448, -168680),
            Point::new(-29449, -168679),
            Point::new(-29448, -168679)
        ]
    );
    assert!(
        w.pottery_shop(Point::new(-29465, -168682))
            .unwrap()
            .entrance_tables
            .is_empty()
    );
}

#[test]
fn modest_potters_keep_their_original_storeys_and_receiving_stations() {
    let v63 = RegionalWorld::with_version(191, 63).unwrap();
    let v64 = RegionalWorld::with_version(191, 64).unwrap();
    for (program, address) in [
        (PotteryProgram::Compact, Point::new(52975, -65430)),
        (PotteryProgram::UpperWet, Point::new(85096, 42986)),
    ] {
        let mut old = v63.pottery_shop(address).unwrap().clone();
        let new = v64.pottery_shop(address).unwrap();
        assert_eq!(old.program, program);
        assert!(!old.fitted_sales_displays && new.fitted_sales_displays);
        old.fitted_sales_displays = true;
        assert_eq!(&old, new);
        let plan = |world: &RegionalWorld| {
            world
                .settlement_tract_at(address)
                .unwrap()
                .parcels
                .iter()
                .find(|p| p.id == address)
                .unwrap()
                .plan()
                .unwrap()
        };
        assert_eq!(plan(&v63), plan(&v64));
    }
}

#[test]
fn the_production_frontage_is_maintained_inside_its_cropland_parcel() {
    let seed = 170219;
    let w = RegionalWorld::with_version(seed, 64).unwrap();
    let door = Point::new(107301, 179100);
    let t = w.settlement_tract_at(door).unwrap();
    let parcel = t.parcels.iter().find(|r| r.id == door).unwrap();
    let plan = parcel.plan().unwrap();
    let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let mut surfaces = BTreeMap::new();
    for x in parcel.min.x..parcel.max.x {
        for y in parcel.min.y..parcel.max.y {
            let q = Point::new(x, y);
            if floor.cell(q).is_some() {
                assert_eq!(w.tile(q).terrain, Terrain::Floor);
                continue;
            }
            assert_eq!(w.building_id_at(q), None);
            match t.tile(q) {
                Some(TractTile::Lawn) => *surfaces.entry("grass").or_insert(0) += 1,
                Some(TractTile::Path) => *surfaces.entry("pavement").or_insert(0) += 1,
                other => panic!("unfitted shoulder {q:?} {other:?}"),
            }
        }
    }
    assert_eq!(surfaces, BTreeMap::from([("grass", 13), ("pavement", 23)]));
    let historical = RegionalWorld::with_version(seed, 63).unwrap();
    let farm = w
        .farmsteads()
        .iter()
        .find(|s| s.shed == Point::new(107865, 179096))
        .unwrap();
    let crop = worldgen::regional::PrimaryCrop::FiberField;
    let plot = w.primary_plot(*farm, crop).unwrap();
    assert_eq!(plot.anchor, Point::new(107865, 179072));
    assert_eq!(historical.primary_plot(*farm, crop), Some(plot));
    assert!(plot.cells().all(|q| w.tile(q).terrain == Terrain::Field));
    // The unchanged field just beyond the new legal frontage remains agricultural ground.
    for x in 107309..=107318 {
        let q = Point::new(x, 179093);
        assert_eq!(w.tile(q).terrain, Terrain::Field);
        assert!(t.tile(q).is_none());
    }
    // This margin lies beyond the former shallower shop; the archived scene still has crop rows.
    assert_eq!(
        historical.tile(Point::new(107318, 179095)).terrain,
        Terrain::Field
    );
}
