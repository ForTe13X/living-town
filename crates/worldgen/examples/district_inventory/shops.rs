//! Paired natural parcels with the frontage, fixture-aware routes and resolved partitions.

use super::{Tier, Window, geometry};
use std::{
    collections::BTreeMap,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, RoomKind, Terrain,
    regional::{
        COMPACT_REGION_GENERATOR_VERSION, RegionalWorld, SHOP_ACCESS_REGION_GENERATOR_VERSION,
        ShopGoods,
    },
    storeys::{BuildingStoreys, FloorCellKind, RoomNodeKind, StoreyPosition},
};

pub(super) fn shops_in(world: &RegionalWorld, window: Window) -> BTreeMap<Point, BuildingPlan> {
    shops_in_window(world, window, false)
}

pub(super) fn shops_in_window(
    world: &RegionalWorld,
    window: Window,
    by_supply: bool,
) -> BTreeMap<Point, BuildingPlan> {
    let mut plans = BTreeMap::new();
    let first = window.min().chunk();
    let last = window.end().chunk();
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            for plan in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                let anchor = if by_supply { plan.supply } else { plan.door };
                if plan.kind != BuildingKind::Shop || !window.contains(anchor) {
                    continue;
                }
                match plans.entry(anchor) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(plan);
                    }
                    std::collections::btree_map::Entry::Occupied(entry) => {
                        assert_eq!(entry.get(), &plan)
                    }
                }
            }
        }
    }
    plans
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

pub(super) fn entrances(layout: &BuildingStoreys) -> Vec<Point> {
    let floor = layout.floor(0).expect("grade");
    floor
        .cells
        .iter()
        .filter_map(|cell| {
            let p = cell.point;
            let exterior = [(0, 1), (1, 0), (0, -1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| floor.cell(Point::new(p.x + dx, p.y + dy)).is_none());
            (cell.kind == FloorCellKind::Door && exterior).then_some(p)
        })
        .collect()
}

fn verify_routes(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    layout: &BuildingStoreys,
    access: &worldgen::regional::ShopAccess,
) {
    let path = &access.resident_approach;
    let distance = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
    assert!(!path.is_empty());
    assert_eq!(world.tile(path[0]).terrain, Terrain::Pavement);
    assert!(path.windows(2).all(|p| distance(p[0], p[1]) == 1));
    assert_eq!(distance(*path.last().unwrap(), access.resident_entrance), 1);
    assert!(
        path.iter()
            .all(|&p| world.tile(p).walkable() && world.building_id_at(p).is_none())
    );
    assert_eq!(access.shop_entrance, plan.door);
    for door in [
        access.shop_entrance,
        access.stockroom_door,
        access.resident_entrance,
    ] {
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
    }
    let public = layout.reachable_cells(grade(plan.door), |_| true);
    let residents = layout.reachable_cells(grade(access.resident_entrance), |_| true);
    assert!(
        public.is_disjoint(&residents),
        "public/resident bypass at {:?}",
        plan.id
    );
    assert!(public.contains(&grade(plan.supply)));
    let customers = layout.reachable_cells(grade(plan.door), |d| d != grade(access.stockroom_door));
    assert!(!customers.contains(&grade(plan.supply)));
    if world.version() >= SHOP_ACCESS_REGION_GENERATOR_VERSION {
        let floor = layout.floor(0).unwrap();
        for cell in &floor.cells {
            if cell.kind.walkable() && !floor.props.iter().any(|p| p.point == cell.point) {
                let at = grade(cell.point);
                assert!(
                    public.contains(&at) || residents.contains(&at),
                    "unreachable ground cell at {at:?} in {:?}",
                    plan.id
                );
                match cell.kind {
                    FloorCellKind::Room(RoomKind::Retail) => assert!(customers.contains(&at)),
                    FloorCellKind::Room(RoomKind::Storage) => assert!(!customers.contains(&at)),
                    _ => {}
                }
            }
        }
    }
    assert!(
        residents.contains(&layout.stairs[0].lower) && residents.contains(&layout.stairs[0].upper)
    );
    let [unit] = plan.dwellings.as_slice() else {
        panic!("expected one dwelling")
    };
    assert_eq!(access.dwelling_door, unit.entrance);
    let closed = layout.reachable_cells(grade(access.resident_entrance), |d| d != unit.entrance);
    let upper = layout.floor(1).unwrap();
    for &p in &unit.cells {
        let at = StoreyPosition { point: p, level: 1 };
        assert!(!closed.contains(&at));
        if !upper.props.iter().any(|prop| prop.point == p) {
            assert!(
                residents.contains(&at),
                "inaccessible dwelling cell at {at:?} in {:?}",
                plan.id
            );
        }
    }
    for required in [
        RoomKind::Living,
        RoomKind::Kitchen,
        RoomKind::Bath,
        RoomKind::Rest,
    ] {
        assert!(
            unit.cells
                .iter()
                .any(|p| upper.cell(*p) == Some(FloorCellKind::Room(required)))
        );
    }
}

fn record(
    out: &mut impl Write,
    world: &RegionalWorld,
    seed: u64,
    tier: Tier,
    window: Window,
    plan: &BuildingPlan,
) -> Result<(), Box<dyn Error>> {
    let width = plan.tiles.iter().filter(|p| p.y == plan.door.y).count();
    let facing = if plan.tiles.iter().any(|p| p.y < plan.door.y) {
        -1
    } else {
        1
    };
    write!(
        out,
        "{seed},{},{},{},{},{},{},{},{},{},{}",
        world.version(),
        tier.name(),
        window.min().x,
        window.min().y,
        plan.id.x,
        plan.id.y,
        facing,
        width,
        plan.tiles.len(),
        plan.dwellings.len()
    )?;
    let Some(layout) = plan
        .resolved_storeys
        .as_deref()
        .filter(|_| !plan.dwellings.is_empty())
    else {
        writeln!(out, ",unfitted,,,,,,,,,,,,,")?;
        return Ok(());
    };
    let doors = entrances(layout);
    assert_eq!(doors.len(), 2);
    let signatures = geometry::signatures(layout, &doors, true);
    let floor = layout.floor(0).unwrap();
    let area = |r| {
        floor
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(r))
            .count()
    };
    let fixture_count = |r| {
        floor
            .props
            .iter()
            .filter(|p| floor.cell(p.point) == Some(FloorCellKind::Room(r)))
            .count()
    };
    let topology = layout.room_topology();
    let mut sales_rooms: Vec<_> = topology
        .nodes()
        .iter()
        .filter(|n| n.anchor.level == 0 && n.kind == RoomNodeKind::Room(RoomKind::Retail))
        .map(|n| {
            (
                n.cells.len(),
                n.anchor,
                floor
                    .props
                    .iter()
                    .filter(|p| n.cells.binary_search(&p.point).is_ok())
                    .count(),
            )
        })
        .collect();
    sales_rooms.sort_unstable();
    let room_sizes = sales_rooms
        .iter()
        .map(|(area, _, _)| area.to_string())
        .collect::<Vec<_>>()
        .join("|");
    let room_fixtures = sales_rooms
        .iter()
        .map(|(_, _, count)| count.to_string())
        .collect::<Vec<_>>()
        .join("|");
    let goods = if world.version() >= SHOP_ACCESS_REGION_GENERATOR_VERSION {
        format!("{:?}", ShopGoods::at(seed, plan.id))
    } else {
        String::new()
    };
    let selected = world
        .shop_side_passage_selected_at(plan.door)
        .map_or(String::new(), |s| u8::from(s).to_string());
    let (family, approach) = match world.shop_access_at(plan.door) {
        Some(access) => {
            verify_routes(world, plan, layout, &access);
            (
                format!("{:?}", access.kind),
                access.resident_approach.len().to_string(),
            )
        }
        None => ("unresolved".to_owned(), String::new()),
    };
    writeln!(
        out,
        ",{family},{selected},{approach},{},{},{:032x},{:032x},{:032x},{},{room_sizes},{},{},{goods},{room_fixtures}",
        area(RoomKind::Retail),
        area(RoomKind::Storage),
        signatures.occupied,
        signatures.partition,
        signatures.portal_graph,
        layout.stairs.len(),
        fixture_count(RoomKind::Retail),
        fixture_count(RoomKind::Storage)
    )?;
    Ok(())
}

pub(super) fn run(seeds: &[u64], tiers: &[Tier]) -> Result<(), Box<dyn Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,version,tier,window_x,window_y,door_x,door_y,facing,facade_m,footprint_m2,units,access,side_selected,approach_tiles,sales_m2,stock_m2,shell,partition,portal_graph,stair_flights,sales_room_areas,sales_fixture_cells,stock_fixture_cells,goods,sales_room_fixture_counts"
    )?;
    for &seed in seeds {
        let old = RegionalWorld::with_version(seed, COMPACT_REGION_GENERATOR_VERSION)
            .ok_or("v18 region")?;
        let new = RegionalWorld::with_version(seed, SHOP_ACCESS_REGION_GENERATOR_VERSION)
            .ok_or("v19 region")?;
        for &tier in tiers {
            for window in tier.windows(old.atlas()) {
                let original = shops_in(&old, window);
                let revised = shops_in(&new, window);
                assert!(original.keys().eq(revised.keys()));
                for (id, a) in original {
                    let b = &revised[&id];
                    assert_eq!(
                        (a.door, a.supply, a.storeys, a.dwellings.len()),
                        (b.door, b.supply, b.storeys, b.dwellings.len())
                    );
                    assert_eq!(a.tiles, b.tiles);
                    record(&mut out, &old, seed, tier, window, &a)?;
                    record(&mut out, &new, seed, tier, window, b)?;
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
