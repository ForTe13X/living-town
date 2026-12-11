//! Census the actual regional studio catalogue. Assign equal IDs only to equal geometry.
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    io::{self, Write},
};
use worldgen::{
    Point, RoomKind,
    regional::{RegionalWorld, STUDIO_REGION_GENERATOR_VERSION},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
    studio::StudioSite,
};

type Signature = Vec<(i16, i16, u8)>;
type Registry = BTreeMap<Signature, usize>;

// Doubled coordinates put edges midway between cell centers in the same representation.
fn project(site: StudioSite, p: Point) -> (i16, i16) {
    let x = p.x - site.entrance.x;
    let y = p.y - site.entrance.y;
    let across = if site.inward.x == 0 { x } else { y };
    (
        (across * 2) as i16,
        ((x * site.inward.x + y * site.inward.y) * 2) as i16,
    )
}

fn identify(registry: &mut Registry, mut value: Signature, directional: bool) -> usize {
    value.sort_unstable();
    // The centered 28-cell frontage runs from -14 through 13.
    let mut mirror: Signature = value
        .iter()
        .map(|&(x, y, c)| {
            let code = if directional {
                (c & !3) | ((4 - (c & 3)) % 4)
            } else {
                c
            };
            (-2 - x, y, code)
        })
        .collect();
    mirror.sort_unstable();
    let id = registry.len();
    *registry.entry(value.min(mirror)).or_insert(id)
}

fn signatures(site: StudioSite, floor: &FloorPlan) -> (Signature, Signature, Signature) {
    let mut shell = Vec::new();
    let mut rooms = Vec::new();
    for cell in &floor.cells {
        let (x, y) = project(site, cell.point);
        let role = match cell.kind {
            FloorCellKind::Room(r) => r as u8,
            FloorCellKind::Wall => 40,
            FloorCellKind::Door => 41,
            FloorCellKind::Opening => 42,
        };
        if cell.kind.walkable() {
            shell.push((x, y, 0));
        }
        rooms.push((x, y, role));
    }
    for edge in &floor.edges {
        let (x, y) = project(site, edge.a);
        let (a, b) = project(site, edge.b);
        let role = match edge.kind {
            FloorEdgeKind::Wall => 50,
            FloorEdgeKind::Window => 51,
            FloorEdgeKind::Door { .. } => 52,
        };
        rooms.push(((x + a) / 2, (y + b) / 2, role));
    }
    let mut fixtures = Vec::new();
    for prop in &floor.props {
        let (x, y) = project(site, prop.point);
        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(prop.facing % 4)];
        let (a, b) = project(site, Point::new(prop.point.x + dx, prop.point.y + dy));
        let facing = match (a - x, b - y) {
            (0, -2) => 0,
            (2, 0) => 1,
            (0, 2) => 2,
            (-2, 0) => 3,
            _ => unreachable!(),
        };
        fixtures.push((x, y, 4 * (prop.role as u8) + facing));
    }
    (shell, rooms, fixtures)
}

// Supported private cells plus their internal ownership boundaries determine the suite
// footprints even when an exterior recess cuts into a suite. Owner indices are only
// used for equality: relabelling or reordering dwellings cannot change the result.
fn private_geometry(
    site: StudioSite,
    floor: &FloorPlan,
    owners: &BTreeMap<Point, usize>,
) -> (Signature, Signature) {
    let mut divisions = Vec::new();
    let mut typed = Vec::new();
    for (&p, &owner) in owners {
        let (x, y) = project(site, p);
        let Some(FloorCellKind::Room(role)) = floor.cell(p) else {
            panic!("private cell must be a room")
        };
        divisions.push((x, y, 0));
        typed.push((x, y, role as u8));
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            let code = match owners.get(&q) {
                Some(&other) if other != owner && p < q => 80, // private suite to another suite
                None if floor.cell(q).is_some() => 81,         // private suite to public space
                _ => continue,
            };
            let (a, b) = project(site, q);
            let boundary = ((x + a) / 2, (y + b) / 2, code);
            divisions.push(boundary);
            typed.push(boundary);
        }
    }
    (divisions, typed)
}

fn main() -> Result<(), Box<dyn Error>> {
    let seeds = env::args()
        .skip(1)
        .map(|a| a.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    if seeds.is_empty() {
        return Err("supply regional seeds to survey".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,door_x,door_y,units,level,suites,supported,private,living,kitchen,bath,props,shell,partition,furnishings,suite_divisions,private_room_plan"
    )?;
    let (mut shells, mut partitions, mut furnishings) =
        (Registry::new(), Registry::new(), Registry::new());
    let mut divisions_registry = Registry::new();
    let mut private_room_registry = Registry::new();
    for seed in seeds {
        let world = RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION)
            .ok_or("unsupported region")?;
        for building in world.studio_buildings() {
            let site = building.site;
            let plan = site.plan(seed);
            let stack = plan
                .resolved_storeys
                .as_deref()
                .ok_or("missing studio stack")?;
            for floor in &stack.floors {
                let units: Vec<_> = plan
                    .dwellings
                    .iter()
                    .filter(|u| u.entrance.level == floor.level)
                    .collect();
                let mut counts = BTreeMap::new();
                let mut owners = BTreeMap::new();
                for (i, unit) in units.iter().enumerate() {
                    for &p in unit
                        .cells
                        .iter()
                        .chain(std::iter::once(&unit.entrance.point))
                    {
                        let Some(FloorCellKind::Room(kind)) = floor.cell(p) else {
                            return Err(format!(
                                "Unsupported private cell {p:?} on floor {}",
                                floor.level
                            )
                            .into());
                        };
                        assert!(
                            owners.insert(p, i).is_none(),
                            "two suites share a private cell"
                        );
                        *counts.entry(kind as u8).or_insert(0) += 1;
                    }
                }
                let count = |k: RoomKind| counts.get(&(k as u8)).copied().unwrap_or(0);
                let (shape, layout, furniture) = signatures(site, floor);
                let private = owners.len();
                let (divisions, private_rooms) = private_geometry(site, floor, &owners);
                writeln!(
                    out,
                    "{seed},{},{},{},{},{},{},{private},{},{},{},{},{},{},{},{},{}",
                    site.entrance.x,
                    site.entrance.y,
                    site.units,
                    floor.level,
                    units.len(),
                    shape.len(),
                    count(RoomKind::Living),
                    count(RoomKind::Kitchen),
                    count(RoomKind::Bath),
                    floor.props.len(),
                    identify(&mut shells, shape, false),
                    identify(&mut partitions, layout, false),
                    identify(&mut furnishings, furniture, true),
                    identify(&mut divisions_registry, divisions, false),
                    identify(&mut private_room_registry, private_rooms, false)
                )?;
            }
        }
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::FloorCell;

    #[test]
    fn private_signatures_ignore_labels_and_reflection_and_retain_room_roles() {
        let site = StudioSite {
            entrance: Point::new(0, 0),
            inward: Point::new(0, 1),
            units: 52,
        };
        let shape = |owners: &[Option<usize>], rooms: &[RoomKind], mirror: bool| {
            let mut cells = vec![];
            let mut ids = BTreeMap::new();
            for (i, (&room, &owner)) in rooms.iter().zip(owners).enumerate() {
                let x = if mirror { -1 - i as i32 } else { i as i32 };
                let p = Point::new(x, 0);
                cells.push(FloorCell {
                    point: p,
                    kind: FloorCellKind::Room(room),
                });
                if let Some(id) = owner {
                    ids.insert(p, id);
                }
            }
            cells.sort_unstable_by_key(|c| c.point);
            private_geometry(
                site,
                &FloorPlan {
                    level: 0,
                    cells,
                    props: vec![],
                    edges: vec![],
                },
                &ids,
            )
        };
        use RoomKind::{Bath, Circulation, Kitchen, Living, Staff};
        let mut div = Registry::new();
        let mut typed = Registry::new();
        let mut ids = |owners: &[Option<usize>], rooms: &[RoomKind], mirror| {
            let (d, t) = shape(owners, rooms, mirror);
            (identify(&mut div, d, false), identify(&mut typed, t, false))
        };
        let owners = [Some(0), Some(0), Some(1), None];
        let rooms = [Living, Kitchen, Bath, Circulation];
        let a = ids(&owners, &rooms, false);
        assert_eq!(
            a,
            ids(
                &[Some(9), Some(9), Some(4), None],
                &[Living, Kitchen, Bath, Staff],
                true
            )
        );
        let b = ids(&owners, &[Kitchen, Living, Bath, Circulation], false);
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
        let c = ids(&[Some(0), Some(1), Some(1), None], &rooms, false);
        assert_ne!(a.0, c.0);
        assert_ne!(a.1, c.1);
    }
}
