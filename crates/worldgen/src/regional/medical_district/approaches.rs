use super::{MedicalApproach, MedicalCampus, Point, RegionalWorld, Site, buildable};
use crate::{
    RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn adjacent(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}

/// Keep agricultural rows back from the pedestrian walks and vehicle entrances.
/// Grow from the actual hardstand so the verge stops at existing roads, water and buildings.
pub(super) fn lawn(world: &RegionalWorld, site: &MedicalCampus) -> BTreeSet<Point> {
    const WIDTH: u8 = 12;
    let [min, max] = site.bounds;
    let mut queue = VecDeque::new();
    let mut reached = site.paved.clone();
    let mut lawn = BTreeSet::new();
    for &p in &site.paved {
        if let Some(s) = world.atlas.sample(p) {
            queue.push_back((p, s.elevation_m, 0));
        }
    }
    while let Some((p, elevation, distance)) = queue.pop_front() {
        if distance == WIDTH {
            continue;
        }
        for q in adjacent(p) {
            if reached.contains(&q) || site.grade_cell(q).is_some() {
                continue;
            }
            let Some(height) = buildable(world, q) else {
                continue;
            };
            if elevation.abs_diff(height) > 1 {
                continue;
            }
            reached.insert(q);
            queue.push_back((q, height, distance + 1));
            if q.x < min.x || q.x > max.x || q.y < min.y || q.y > max.y {
                lawn.insert(q);
            }
        }
    }
    lawn
}

pub(super) fn fit(
    site: Site,
    grade: &FloorPlan,
    entries: &[Vec<Point>],
) -> Option<(Vec<MedicalApproach>, BTreeSet<Point>)> {
    let mut outdoors: BTreeSet<_> = site.area().filter(|&p| grade.cell(p).is_none()).collect();
    outdoors.extend(entries.iter().flatten().copied());
    let mut previous = BTreeMap::new();
    let mut queue = VecDeque::new();
    for strip in entries {
        let road = strip[0];
        previous.insert(road, road);
        queue.push_back(road);
    }
    while let Some(p) = queue.pop_front() {
        for q in adjacent(p) {
            if outdoors.contains(&q)
                && let std::collections::btree_map::Entry::Vacant(e) = previous.entry(q)
            {
                e.insert(p);
                queue.push_back(q);
            }
        }
    }
    let curbs: BTreeSet<_> = entries.iter().map(|s| s[0]).collect();
    let mut approaches = Vec::new();
    let mut paved = BTreeSet::new();
    for cell in grade.cells.iter().filter(|c| c.kind == FloorCellKind::Door) {
        let neighbors = adjacent(cell.point);
        // An interior threshold has a grade floor on both sides. Empty outdoor
        // space must also belong to the component reached from a classified road.
        let outside: Vec<_> = neighbors
            .iter()
            .copied()
            .filter(|&p| grade.cell(p).is_none())
            .collect();
        if outside.is_empty() {
            continue;
        }
        let start = outside.into_iter().find(|p| previous.contains_key(p))?;
        let mut path = vec![cell.point, start];
        let mut p = start;
        while previous[&p] != p {
            p = previous[&p];
            path.push(p);
        }
        path.reverse();
        // Preserve the road surface where the path meets its curb.
        paved.extend(
            path.iter()
                .copied()
                .filter(|q| *q != cell.point && !curbs.contains(q)),
        );
        let receiving = neighbors
            .iter()
            .any(|p| grade.cell(*p) == Some(FloorCellKind::Room(RoomKind::Storage)));
        approaches.push(MedicalApproach {
            door: cell.point,
            points: path,
            receiving,
        });
    }
    approaches
        .iter()
        .any(|a| a.door == site.entrance)
        .then_some((approaches, paved))
}
