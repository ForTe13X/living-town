//! Distances use unions of actual indoor grade-room squares.
use super::*;
use worldgen::{ChunkCoord, Terrain, storeys::plan_building};

fn ground(b: &BuildingPlan) -> Vec<Point> {
    let levels = plan_building(b);
    levels
        .floor(0)
        .unwrap()
        .cells
        .iter()
        .filter(|c| matches!(c.kind, Cell::Room(_)))
        .map(|c| c.point)
        .collect()
}
fn property(w: &RegionalWorld, b: &BuildingPlan) -> Point {
    w.attached_homes_at(b.id)
        .filter(|r| r.bays.iter().any(|u| u.door == b.id))
        .and_then(|r| r.bays.iter().map(|u| u.door).min())
        .unwrap_or(b.id)
}
fn bounds(points: &BTreeSet<Point>) -> (Point, Point) {
    (
        Point::new(
            points.iter().map(|q| q.x).min().unwrap(),
            points.iter().map(|q| q.y).min().unwrap(),
        ),
        Point::new(
            points.iter().map(|q| q.x).max().unwrap(),
            points.iter().map(|q| q.y).max().unwrap(),
        ),
    )
}
fn squared(a: Point, b: Point) -> u32 {
    let x = a.x.abs_diff(b.x).saturating_sub(1);
    let y = a.y.abs_diff(b.y).saturating_sub(1);
    x * x + y * y
}
pub(super) fn export(w: &RegionalWorld, door: Point) {
    let b = w
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|b| b.id == door)
        .expect("registered property");
    let id = property(w, &b);
    let mut group = BTreeSet::from([b.id]);
    if let Some(row) = w
        .attached_homes_at(b.id)
        .filter(|r| r.bays.iter().any(|x| x.door == b.id))
    {
        group.extend(row.bays.iter().map(|u| u.door));
    }
    let mut indoor = BTreeSet::new();
    for d in &group {
        let owner = w
            .buildings_in_chunk(d.chunk())
            .into_iter()
            .find(|b| b.id == *d)
            .unwrap();
        indoor.extend(ground(&owner));
    }
    let (lo, hi) = bounds(&indoor);
    let first = Point::new(lo.x - 53, lo.y - 53).chunk();
    let last = Point::new(hi.x + 53, hi.y + 53).chunk();
    let mut seen = group.clone();
    let mut distances = BTreeMap::<Point, u32>::new();
    let mut bays = 0;
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            for candidate in w.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if !seen.insert(candidate.id) {
                    continue;
                }
                let key = property(w, &candidate);
                if key == id {
                    continue;
                }
                let squares = ground(&candidate);
                let best = squares
                    .iter()
                    .map(|q| indoor.iter().map(|p| squared(*p, *q)).min().unwrap())
                    .min()
                    .unwrap_or(u32::MAX);
                if best <= 2500 {
                    bays += 1;
                    let d = distances.entry(key).or_insert(best);
                    *d = (*d).min(best);
                }
            }
        }
    }
    let street = b.storefront.as_ref().map_or(b.door, |s| s.entrance);
    let mut road = f64::INFINITY;
    for y in street.y - 42..=street.y + 42 {
        for x in street.x - 42..=street.x + 42 {
            if matches!(
                w.tile(Point::new(x, y)).terrain,
                Terrain::Road | Terrain::Bridge
            ) {
                let dx = (f64::from(street.x.abs_diff(x)) - 0.5).max(0.0);
                let dy = (f64::from(street.y.abs_diff(y)) - 0.5).max(0.0);
                road = road.min(dx.hypot(dy));
            }
        }
    }
    println!(
        "seed\tdoor\tretail_or_row_entry\trow_bays\tgrade_area\tgrade_width\tgrade_depth\tneighbors50_grouped\tneighbors50_by_door\tnearest_indoor_gap\troad_gap_from_threshold"
    );
    println!(
        "{}\t{},{}\t{},{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{:.2}",
        w.seed(),
        door.x,
        door.y,
        street.x,
        street.y,
        group.len(),
        indoor.len(),
        hi.x - lo.x + 1,
        hi.y - lo.y + 1,
        distances.len(),
        bays,
        distances
            .values()
            .copied()
            .min()
            .map_or(f64::INFINITY, |d| f64::from(d).sqrt()),
        road
    );
}
