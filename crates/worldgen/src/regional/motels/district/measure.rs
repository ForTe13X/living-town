use super::*;
use std::collections::BTreeSet;

/// Edge-to-edge distances between unit square footprints; a touching edge has gap zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MotelDistrictMeasurements {
    /// Nearest road or bridge square. Paved motel stalls and walkways are distinct terrain.
    pub road_distance_squared: u32,
    /// Subset of the same road squares belonging to the motel's registered collector link.
    pub access_road_distance_squared: u32,
    pub parking_distance_squared: u32,
    pub neighbors_within_50: usize,
    pub neighbors_within_150: usize,
}

fn square_gap(r: Rect, p: Point) -> u32 {
    fn gap(lo: i32, hi: i32, at: i32) -> u32 {
        (lo - at - 1).max(at - hi).max(0) as u32
    }
    gap(r.min.x, r.max.x, p.x).pow(2) + gap(r.min.y, r.max.y, p.y).pow(2)
}
fn grow(r: Rect, n: i32) -> Rect {
    Rect {
        min: Point::new(r.min.x - n, r.min.y - n),
        max: Point::new(r.max.x + n, r.max.y + n),
    }
}

struct Footprint {
    spans: Vec<Rect>,
    bounds: Rect,
}
impl Footprint {
    fn of(m: &MotelBuilding) -> Self {
        let (lo, hi) = m.site.bounds();
        let mut spans: Vec<Rect> = Vec::new();
        let mut bounds = Rect { min: hi, max: lo };
        for y in lo.y..hi.y {
            let mut x = lo.x;
            while x < hi.x {
                if m.site.space_at(m.seed, Point::new(x, y)).is_none() {
                    x += 1;
                    continue;
                }
                let left = x;
                while x < hi.x && m.site.space_at(m.seed, Point::new(x, y)).is_some() {
                    x += 1;
                }
                if let Some(last) = spans
                    .iter_mut()
                    .rev()
                    .find(|s| s.min.x == left && s.max.x == x && s.max.y == y)
                {
                    last.max.y += 1;
                } else {
                    spans.push(Rect {
                        min: Point::new(left, y),
                        max: Point::new(x, y + 1),
                    });
                }
                bounds.min = Point::new(bounds.min.x.min(left), bounds.min.y.min(y));
                bounds.max = Point::new(bounds.max.x.max(x), bounds.max.y.max(y + 1));
            }
        }
        Self { spans, bounds }
    }
    fn distance2(&self, p: Point) -> u32 {
        self.spans.iter().map(|r| square_gap(*r, p)).min().unwrap()
    }
    fn roads(&self, w: &RegionalWorld, m: &MotelBuilding) -> (u32, u32) {
        // The registered approach supplies an actual upper bound for every motel.
        let mut nearest = self.distance2(m.street);
        let mut serving = nearest;
        let border = (nearest as f64).sqrt().ceil() as i32 + 1;
        for p in points(grow(self.bounds, border)) {
            if self.spans.iter().any(|s| s.contains(p)) {
                continue;
            }
            let gap = self.distance2(p);
            if gap < serving && matches!(w.tile(p).terrain, Terrain::Road | Terrain::Bridge) {
                nearest = nearest.min(gap);
                if w.road_link_covers(m.road[0], m.road[1], p) {
                    serving = gap;
                }
            }
        }
        (nearest, serving)
    }
    fn parking(&self, m: &MotelBuilding) -> u32 {
        m.parking_bays()
            .flat_map(|(min, max)| points(Rect { min, max }))
            .map(|p| self.distance2(p))
            .min()
            .unwrap()
    }
}

/// Adjacent candidate frontages commonly reuse the same chunks during scoring.
#[derive(Default)]
pub(super) struct NeighborSurvey {
    chunks: FxHashMap<ChunkCoord, Vec<Point>>,
    rooms: FxHashMap<Point, Vec<Point>>,
}
impl NeighborSurvey {
    pub(super) fn preload_for_candidates(
        &mut self,
        w: &RegionalWorld,
        candidates: &[&(usize, MotelBuilding)],
    ) {
        let mut needed = BTreeSet::new();
        for (_, m) in candidates {
            let f = Footprint::of(m);
            let r = grow(f.bounds, 151);
            let a = r.min.chunk();
            let b = Point::new(r.max.x - 1, r.max.y - 1).chunk();
            for y in a.y..=b.y {
                for x in a.x..=b.x {
                    let c = ChunkCoord::new(x, y);
                    if !self.chunks.contains_key(&c) {
                        needed.insert(c);
                    }
                }
            }
        }
        type ChunkRoomPlans = (ChunkCoord, Vec<(Point, Vec<Point>)>);
        let needed: Vec<ChunkCoord> = needed.into_iter().collect();
        let fetched: Vec<ChunkRoomPlans> = needed
            .into_par_iter()
            .map(|c| {
                let plans: Vec<(Point, Vec<Point>)> = w
                    .buildings_in_chunk(c)
                    .into_iter()
                    .map(|p| {
                        let pts = p.room_tiles.into_iter().map(|(point, _)| point).collect();
                        (p.id, pts)
                    })
                    .collect();
                (c, plans)
            })
            .collect();
        for (c, plans) in fetched {
            let mut ids = Vec::with_capacity(plans.len());
            for (id, pts) in plans {
                ids.push(id);
                self.rooms.entry(id).or_insert(pts);
            }
            self.chunks.insert(c, ids);
        }
    }

    pub(super) fn measure_preloaded(
        &self,
        w: &RegionalWorld,
        m: &MotelBuilding,
        fitting_catalogue: &[MotelBuilding],
    ) -> MotelDistrictMeasurements {
        let f = Footprint::of(m);
        let r = grow(f.bounds, 151);
        let a = r.min.chunk();
        let b = Point::new(r.max.x - 1, r.max.y - 1).chunk();
        let mut seen = BTreeSet::new();
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let c = ChunkCoord::new(x, y);
                if let Some(ids) = self.chunks.get(&c) {
                    seen.extend(ids.iter().copied());
                }
            }
        }
        seen.remove(&m.site.entrance);
        let (mut near, mut far) = (0, 0);
        for other in fitting_catalogue {
            if seen.contains(&other.site.entrance) || !other.bounds.intersects(r.min, r.max) {
                continue;
            }
            let gap = Footprint::of(other)
                .spans
                .into_iter()
                .flat_map(points)
                .map(|p| f.distance2(p))
                .min()
                .unwrap();
            near += usize::from(gap <= 50 * 50);
            far += usize::from(gap <= 150 * 150);
        }
        for id in seen {
            let gap = self.rooms[&id]
                .iter()
                .map(|&p| f.distance2(p))
                .min()
                .unwrap_or(u32::MAX);
            near += usize::from(gap <= 50 * 50);
            far += usize::from(gap <= 150 * 150);
        }
        let (road_distance_squared, access_road_distance_squared) = f.roads(w, m);
        MotelDistrictMeasurements {
            road_distance_squared,
            access_road_distance_squared,
            parking_distance_squared: f.parking(m),
            neighbors_within_50: near,
            neighbors_within_150: far,
        }
    }

    pub(super) fn measure(
        &mut self,
        w: &RegionalWorld,
        m: &MotelBuilding,
        fitting_catalogue: &[MotelBuilding],
    ) -> MotelDistrictMeasurements {
        let f = Footprint::of(m);
        let r = grow(f.bounds, 151);
        let a = r.min.chunk();
        let b = Point::new(r.max.x - 1, r.max.y - 1).chunk();
        let mut seen = BTreeSet::new();
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let c = ChunkCoord::new(x, y);
                let ids = self.chunks.entry(c).or_insert_with(|| {
                    let mut ids = Vec::new();
                    for p in w.buildings_in_chunk(c) {
                        ids.push(p.id);
                        self.rooms.entry(p.id).or_insert_with(|| {
                            p.room_tiles.into_iter().map(|(point, _)| point).collect()
                        });
                    }
                    ids
                });
                seen.extend(ids.iter().copied());
            }
        }
        seen.remove(&m.site.entrance);
        let (mut near, mut far) = (0, 0);
        // The catalogue under construction has not yet been installed in this
        // world. Previously accepted roadside parcels are neighbors too.
        for other in fitting_catalogue {
            if seen.contains(&other.site.entrance) || !other.bounds.intersects(r.min, r.max) {
                continue;
            }
            let gap = Footprint::of(other)
                .spans
                .into_iter()
                .flat_map(points)
                .map(|p| f.distance2(p))
                .min()
                .unwrap();
            near += usize::from(gap <= 50 * 50);
            far += usize::from(gap <= 150 * 150);
        }
        for id in seen {
            let gap = self.rooms[&id]
                .iter()
                .map(|&p| f.distance2(p))
                .min()
                .unwrap_or(u32::MAX);
            near += usize::from(gap <= 50 * 50);
            far += usize::from(gap <= 150 * 150);
        }
        let (road_distance_squared, access_road_distance_squared) = f.roads(w, m);
        MotelDistrictMeasurements {
            road_distance_squared,
            access_road_distance_squared,
            parking_distance_squared: f.parking(m),
            neighbors_within_50: near,
            neighbors_within_150: far,
        }
    }
}
impl RegionalWorld {
    /// Measure against the current complete registry. During siting the same
    /// calculation sees the buildings already registered before the motel.
    pub fn motel_district_measurements(&self, motel: &MotelBuilding) -> MotelDistrictMeasurements {
        NeighborSurvey::default().measure(self, motel, &[])
    }
}
