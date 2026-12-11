//! Shared grade-footprint, road-surface and neighborhood measurements.
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{BuildingKind, ChunkCoord, Point, Terrain, regional::RegionalWorld};
#[derive(Clone, Copy)]
pub(crate) struct Box2 {
    pub(crate) lo: Point,
    pub(crate) hi: Point,
}
impl Box2 {
    fn cell(p: Point) -> Self {
        Self {
            lo: p,
            hi: Point::new(p.x + 1, p.y + 1),
        }
    }
    fn pad(self, r: i32) -> Self {
        Self {
            lo: Point::new(self.lo.x - r, self.lo.y - r),
            hi: Point::new(self.hi.x + r, self.hi.y + r),
        }
    }
    pub(crate) fn distance2(self, b: Self) -> i32 {
        let dx = (self.lo.x - b.hi.x).max(b.lo.x - self.hi.x).max(0);
        let dy = (self.lo.y - b.hi.y).max(b.lo.y - self.hi.y).max(0);
        dx * dx + dy * dy
    }
    fn center_distance2(self, p: Point) -> i32 {
        let x = p.x * 2 + 1;
        let y = p.y * 2 + 1;
        let dx = (self.lo.x * 2 - x).max(x - self.hi.x * 2).max(0);
        let dy = (self.lo.y * 2 - y).max(y - self.hi.y * 2).max(0);
        dx * dx + dy * dy
    }
    fn chunks(self) -> impl Iterator<Item = ChunkCoord> {
        let a = self.lo.chunk();
        let b = Point::new(self.hi.x - 1, self.hi.y - 1).chunk();
        (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| ChunkCoord::new(x, y)))
    }
}
pub(crate) fn strips(points: impl IntoIterator<Item = Point>) -> Vec<Box2> {
    let mut points: Vec<_> = points.into_iter().collect();
    points.sort_unstable_by_key(|p| (p.y, p.x));
    let mut slabs: Vec<Box2> = vec![];
    let mut last = BTreeMap::new();
    let mut i = 0;
    while let Some(&p) = points.get(i) {
        let low = p.x;
        let mut x = low + 1;
        i += 1;
        while points.get(i) == Some(&Point::new(x, p.y)) {
            x += 1;
            i += 1;
        }
        let current = last
            .get(&(low, x))
            .copied()
            .filter(|&k: &usize| slabs[k].hi.y == p.y);
        if let Some(k) = current {
            slabs[k].hi.y += 1;
        } else {
            last.insert((low, x), slabs.len());
            slabs.push(Box2 {
                lo: p,
                hi: Point::new(x, p.y + 1),
            });
        }
    }
    slabs
}
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Nearby {
    pub(crate) kind: BuildingKind,
    pub(crate) units: usize,
    pub(crate) distance2: i32,
}
pub(crate) fn neighbors(
    w: &RegionalWorld,
    subject: Point,
    plate: &[Box2],
    bounds: Box2,
) -> BTreeMap<Point, Nearby> {
    let mut seen = BTreeSet::new();
    let mut result = BTreeMap::new();
    for c in bounds.pad(150).chunks() {
        for p in w.buildings_in_chunk(c) {
            if p.id == subject || !seen.insert(p.id) {
                continue;
            }
            let nearest = p
                .tiles
                .iter()
                .map(|&t| {
                    plate
                        .iter()
                        .map(|&r| r.distance2(Box2::cell(t)))
                        .min()
                        .unwrap()
                })
                .min()
                .unwrap();
            if nearest <= 150 * 150 {
                let units = p
                    .dwellings
                    .len()
                    .max(usize::from(p.kind == BuildingKind::House));
                result.insert(
                    p.id,
                    Nearby {
                        kind: p.kind,
                        units,
                        distance2: nearest,
                    },
                );
            }
        }
    }
    result
}
pub(crate) fn roads(
    w: &RegionalWorld,
    street: Point,
    approaches: &[Point],
    plate: &[Box2],
    bounds: Box2,
) -> (f64, Vec<f64>) {
    road_surfaces(w, street, approaches, plate, bounds, |_| true)
}
pub(crate) fn road_surfaces(
    w: &RegionalWorld,
    street: Point,
    approaches: &[Point],
    plate: &[Box2],
    bounds: Box2,
    include: impl Fn(Point) -> bool,
) -> (f64, Vec<f64>) {
    // Each known original road-center tile supplies a valid finite upper bound.
    let reach = approaches
        .iter()
        .map(|p| (p.x - street.x).abs() + (p.y - street.y).abs())
        .max()
        .unwrap()
        + 2;
    let mut road = vec![];
    for cc in bounds.pad(reach).chunks() {
        let start = cc.origin();
        let chunk = w.chunk(cc);
        road.extend(strips(
            chunk
                .tiles
                .into_iter()
                .enumerate()
                .filter(|(_, t)| matches!(t.terrain, Terrain::Road | Terrain::Bridge))
                .map(|(i, _)| {
                    Point::new(
                        start.x + i as i32 % worldgen::CHUNK_SIZE,
                        start.y + i as i32 / worldgen::CHUNK_SIZE,
                    )
                })
                .filter(|&p| include(p)),
        ));
    }
    let nearest = plate
        .iter()
        .flat_map(|a| road.iter().map(|b| a.distance2(*b)))
        .min()
        .unwrap();
    let mut walks: Vec<_> = approaches
        .iter()
        .map(|&p| f64::from(road.iter().map(|r| r.center_distance2(p)).min().unwrap()).sqrt() / 2.0)
        .collect();
    walks.sort_by(f64::total_cmp);
    (f64::from(nearest).sqrt(), walks)
}
