//! Count versioned room furnishings and verify added fixtures from the actual entrance.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

fn sites(w: &RegionalWorld) -> BTreeMap<Point, BuildingPlan> {
    w.settlement_tracts()
        .iter()
        .map(|s| &s.parcels)
        .chain(w.urban_districts().iter().map(|s| &s.parcels))
        .flatten()
        .filter_map(|p| p.plan())
        .map(|b| (b.id, b))
        .collect()
}

fn neighbor(p: Point, dir: usize) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][dir];
    Point::new(p.x + x, p.y + y)
}

fn reachable(building: &BuildingPlan) -> BTreeSet<StoreyPosition> {
    let storeys = building.resolved_storeys.as_ref().unwrap();
    let mut aisle = BTreeSet::new();
    for f in &storeys.floors {
        let occupied: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
        for c in &f.cells {
            if c.kind.walkable() && !occupied.contains(&c.point) {
                aisle.insert(StoreyPosition {
                    point: c.point,
                    level: f.level,
                });
            }
        }
    }
    let start = StoreyPosition {
        point: building.door,
        level: 0,
    };
    let mut visited = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let f = storeys.floor(at.level).unwrap();
        let mut out: Vec<_> = (0..4)
            .filter_map(|dir| {
                let n = neighbor(at.point, dir);
                f.edge_between(at.point, n)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                    .then_some(StoreyPosition { point: n, ..at })
            })
            .collect();
        for st in &storeys.stairs {
            if at == st.lower {
                out.push(st.upper);
            }
            if at == st.upper {
                out.push(st.lower);
            }
        }
        for n in out {
            if aisle.contains(&n) && visited.insert(n) {
                queue.push_back(n);
            }
        }
    }
    visited
}

fn main() {
    println!(
        "seed,building,x,y,level,room,area,prior_fixtures,fixtures,new_working_sides,reachable_new_sides,added_closet_doors"
    );
    for seed in std::env::args()
        .skip(1)
        .map(|a| a.parse::<u64>().expect("unsigned seed"))
    {
        let previous = sites(&RegionalWorld::with_version(seed, 42).unwrap());
        for (id, b) in sites(&RegionalWorld::with_version(seed, 43).unwrap()) {
            let Some(old) = previous.get(&id).filter(|p| p.kind == b.kind) else {
                continue;
            };
            let (Some(floors), Some(old_floors)) = (&b.resolved_storeys, &old.resolved_storeys)
            else {
                continue;
            };
            let reached = reachable(&b);
            let old_reached = reachable(old);
            for floor in &floors.floors {
                let old_floor = old_floors.floor(floor.level).unwrap();
                let closets = floor
                    .cells
                    .iter()
                    .filter(|c| {
                        c.kind == FloorCellKind::Door
                            && matches!(old_floor.cell(c.point), Some(FloorCellKind::Room(_)))
                    })
                    .count();
                let old_props: BTreeSet<_> = old_floor.props.iter().map(|s| s.point).collect();
                let mut groups = BTreeMap::<String, [usize; 5]>::new();
                for c in &floor.cells {
                    if let FloorCellKind::Room(k) = c.kind {
                        groups.entry(format!("{k:?}")).or_default()[0] += 1;
                    }
                }
                for prop in &old_floor.props {
                    if let Some(FloorCellKind::Room(k)) = old_floor.cell(prop.point) {
                        groups.entry(format!("{k:?}")).or_default()[1] += 1;
                    }
                }
                for prop in &floor.props {
                    let Some(FloorCellKind::Room(k)) = floor.cell(prop.point) else {
                        continue;
                    };
                    let row = groups.entry(format!("{k:?}")).or_default();
                    row[2] += 1;
                    let stand = StoreyPosition {
                        point: neighbor(prop.point, usize::from(prop.facing)),
                        level: floor.level,
                    };
                    if old_props.contains(&prop.point) {
                        assert!(
                            !old_reached.contains(&stand) || reached.contains(&stand),
                            "lost previous working side {seed} {b:?} {stand:?}"
                        );
                    } else {
                        row[3] += 1;
                        row[4] += usize::from(reached.contains(&stand));
                    }
                }
                for (room, [area, prev, now, added, ok]) in groups {
                    let doors = if room == format!("{:?}", RoomKind::Storage) {
                        closets
                    } else {
                        0
                    };
                    println!(
                        "{seed},{:?},{},{},{},{room},{area},{prev},{now},{added},{ok},{doors}",
                        b.kind, id.x, id.y, floor.level
                    );
                }
            }
        }
    }
}
