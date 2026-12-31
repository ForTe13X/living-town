//! Broad phase for passengers on foot. A circuit's neighbourhood is
//! fixed for the lifetime of the world. Its occupants and the actual
//! swept vehicle footprint are evaluated again on every clock step.
use crate::{
    Sandbox,
    agents::{FLAG_ALIVE, FLAG_SEATED, FLAG_SLEEPING},
};
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, Terrain, regional::RegionalWorld};

const _: () = assert!(CHUNK_SIZE < u32::BITS as i32);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Line {
    Bus(Point),
    Link(Point),
    Coach(Point),
}

struct Coverage {
    line: Line,
    rows: [u32; CHUNK_SIZE as usize],
}

#[derive(Default)]
pub(crate) struct RouteMap(FxHashMap<ChunkCoord, SmallVec<[Coverage; 1]>>);

fn coach_bounds(x: f32) -> (i32, i32) {
    // Keep the same f32 comparisons as the vehicle poses, including
    // integer boundary points on either side of the world origin.
    let mut a = x.floor() as i32 - 16;
    let mut b = x.ceil() as i32 + 16;
    if (x - a as f32).abs() > 16. {
        a += 1;
    }
    if (x - b as f32).abs() > 16. {
        b -= 1;
    }
    (a, b)
}

impl RouteMap {
    fn survey(region: &RegionalWorld) -> Self {
        let mut map = Self::default();
        let mut trace = |line, lane: &[Point]| {
            map.trace(
                line,
                lane.iter()
                    .map(|p| (Point::new(p.x - 6, p.y - 6), Point::new(p.x + 6, p.y + 6))),
            );
        };
        for bus in region.bus_loops() {
            trace(Line::Bus(bus.id), &bus.lane);
        }
        for link in region.airport_links() {
            trace(Line::Link(link.id), &link.lane);
        }
        for coach in region.airport_coach_circuits() {
            let neighbourhoods = (0..=coach.length_mm()).step_by(8_000).map(|dist| {
                let [x, y] = coach.pose(dist as f64).position;
                let (a, b) = coach_bounds(x);
                let (c, d) = coach_bounds(y);
                (Point::new(a, c), Point::new(b, d))
            });
            map.trace(Line::Coach(coach.airport), neighbourhoods);
        }
        map
    }

    /// Paint each straight stretch once. Merge only when the union is
    /// itself a filled rectangle, including when the lane doubles back.
    fn trace(&mut self, line: Line, mut boxes: impl Iterator<Item = (Point, Point)>) {
        let Some((mut lo, mut hi)) = boxes.next() else {
            return;
        };
        for (a, b) in boxes {
            if lo.y == a.y && hi.y == b.y && a.x <= hi.x + 1 && lo.x <= b.x + 1 {
                lo.x = lo.x.min(a.x);
                hi.x = hi.x.max(b.x);
            } else if lo.x == a.x && hi.x == b.x && a.y <= hi.y + 1 && lo.y <= b.y + 1 {
                lo.y = lo.y.min(a.y);
                hi.y = hi.y.max(b.y);
            } else {
                self.paint(line, lo, hi);
                (lo, hi) = (a, b);
            }
        }
        self.paint(line, lo, hi);
    }

    fn paint(&mut self, line: Line, min: Point, max: Point) {
        let lo = min.chunk();
        let hi = max.chunk();
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let chunk = ChunkCoord::new(x, y);
                let bands = self.0.entry(chunk).or_default();
                // Each line is traced in full before starting the next.
                if bands.last().is_none_or(|b| b.line != line) {
                    bands.push(Coverage {
                        line,
                        rows: [0; CHUNK_SIZE as usize],
                    });
                }
                let Some(band) = bands.last_mut() else {
                    continue;
                };
                let origin = chunk.origin();
                let x0 = (min.x - origin.x).max(0);
                let x1 = (max.x - origin.x + 1).min(CHUNK_SIZE);
                let mask = (1_u32 << x1) - (1_u32 << x0);
                let y0 = (min.y - origin.y).max(0) as usize;
                let y1 = (max.y - origin.y + 1).min(CHUNK_SIZE) as usize;
                for row in &mut band.rows[y0..y1] {
                    *row |= mask;
                }
            }
        }
    }

    fn near(&self, p: Point) -> impl Iterator<Item = Line> + '_ {
        let chunk = p.chunk();
        let origin = chunk.origin();
        let mask = 1_u32 << (p.x - origin.x);
        let row = (p.y - origin.y) as usize;
        self.0
            .get(&chunk)
            .into_iter()
            .flatten()
            .filter_map(move |band| (band.rows[row] & mask != 0).then_some(band.line))
    }
}

#[derive(Default)]
pub(crate) struct Pedestrians(FxHashMap<Line, SmallVec<[Point; 8]>>);

impl Pedestrians {
    pub(crate) fn take(&mut self, line: Line) -> SmallVec<[Point; 8]> {
        self.0.remove(&line).unwrap_or_default()
    }

    fn insert(&mut self, line: Line, p: Point, road: bool, outside: bool) {
        if match line {
            Line::Bus(_) => road,
            Line::Link(_) | Line::Coach(_) => outside,
        } {
            let list = self.0.entry(line).or_default();
            // Only the protagonist may already be here. An NPC on
            // their tile can still belong to a different traffic class.
            if list.first() != Some(&p) {
                list.push(p);
            }
        }
    }
}

impl Sandbox {
    pub(crate) fn watch_routes(
        &self,
        region: &RegionalWorld,
        player_on_road: bool,
        player_outside: bool,
    ) -> Pedestrians {
        let mut seen = Pedestrians::default();
        let mut checked = FxHashSet::default();
        let map = self
            .terrain_lookup
            .routes
            .get_or_init(|| RouteMap::survey(region));
        if player_on_road || player_outside {
            for line in map.near(self.player) {
                seen.insert(line, self.player, player_on_road, player_outside);
            }
        }
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            if idx == self.active_protagonist_id.0 as usize
                || k.level != 0
                || k.flags & (FLAG_ALIVE | FLAG_SEATED | FLAG_SLEEPING) != FLAG_ALIVE
            {
                continue;
            }
            let p = Point::new(k.pos_x, k.pos_y);
            let mut hits = map.near(p).peekable();
            if hits.peek().is_none() || !checked.insert(p) {
                continue;
            }
            let terrain = self.base_tile(p).terrain;
            let road = matches!(terrain, Terrain::Road | Terrain::Bridge);
            for line in hits {
                seen.insert(line, p, road, terrain != Terrain::Floor);
            }
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentKinematic;

    #[test]
    fn tracing_turns_reversals_and_gaps_preserves_each_signed_mask() {
        let line = Line::Bus(Point::new(-2, -4));
        let mut map = RouteMap::default();
        let lane = [
            (-34, 8),
            (-21, 8),
            (-22, 8),
            (-7, 8),
            (-7, 21),
            (-7, 14),
            (-6, 15),
            (6, 15),
            (6, 15),
            (6, -3),
            (6, -16),
        ];
        map.trace(
            line,
            lane.iter()
                .map(|&(x, y)| (Point::new(x - 6, y - 6), Point::new(x + 6, y + 6))),
        );
        for y in -26i32..=30 {
            for x in -42i32..=16 {
                let covered = lane
                    .iter()
                    .any(|&(a, b)| x.abs_diff(a) <= 6 && y.abs_diff(b) <= 6);
                assert_eq!(
                    map.near(Point::new(x, y)).next().is_some(),
                    covered,
                    "({x},{y})"
                );
            }
        }
    }

    #[test]
    fn masks_match_lane_and_coach_queries_at_chunk_and_rounding_boundaries() {
        let mut totals = [0_usize; 3];
        for seed in [42, 573114, 99173] {
            for version in [215, 400] {
                let world = RegionalWorld::load_or_build_cached(seed, version).expect("region");
                let map = RouteMap::survey(&world);
                let mut checked = [0; 3];
                let mut probe = |line, lane: &[Point], index: usize| {
                    for center in lane.iter().step_by((lane.len() / 8).max(1)) {
                        for (dx, dy) in [(0, 0), (6, 6), (-6, -6), (-7, 6), (7, -7), (0, 7)] {
                            let pt = Point::new(center.x + dx, center.y + dy);
                            let expected = lane
                                .iter()
                                .any(|p| p.x.abs_diff(pt.x) <= 6 && p.y.abs_diff(pt.y) <= 6);
                            assert_eq!(
                                map.near(pt).any(|key| key == line),
                                expected,
                                "{line:?} {pt:?}"
                            );
                            checked[index] += 1;
                        }
                    }
                };
                for route in world.bus_loops() {
                    probe(Line::Bus(route.id), &route.lane, 0);
                }
                for route in world.airport_links() {
                    probe(Line::Link(route.id), &route.lane, 1);
                }
                for route in world.airport_coach_circuits() {
                    let key = Line::Coach(route.airport);
                    let samples: Vec<_> = (0..=route.length_mm())
                        .step_by(8_000)
                        .map(|dist| route.pose(dist as f64).position)
                        .collect();
                    for [x, y] in samples.iter().copied().step_by((samples.len() / 24).max(1)) {
                        for (dx, dy) in [(0, 0), (16, 16), (-16, -16), (16, 17), (-17, 15), (17, 0)]
                        {
                            let p = Point::new(x.round() as i32 + dx, y.round() as i32 + dy);
                            let expected = samples.iter().any(|[u, v]| {
                                (*u - p.x as f32).abs() <= 16. && (*v - p.y as f32).abs() <= 16.
                            });
                            assert_eq!(map.near(p).any(|id| id == key), expected, "{key:?} {p:?}");
                            checked[2] += 1;
                        }
                    }
                }
                eprintln!(
                    "{seed} v{version} bus/link/coach comparisons {checked:?}, {} chunks",
                    map.0.len()
                );
                let expected: FxHashSet<_> = world
                    .bus_loops()
                    .map(|l| Line::Bus(l.id))
                    .chain(world.airport_links().map(|l| Line::Link(l.id)))
                    .chain(
                        world
                            .airport_coach_circuits()
                            .map(|l| Line::Coach(l.airport)),
                    )
                    .collect();
                let installed: FxHashSet<_> = map
                    .0
                    .values()
                    .flatten()
                    .map(|coverage| coverage.line)
                    .collect();
                assert_eq!(installed, expected, "{seed} {version}");
                for (total, n) in totals.iter_mut().zip(checked) {
                    *total += n;
                }
            }
        }
        assert!(totals.into_iter().all(|n| n >= 100));
    }

    #[test]
    fn moving_or_sitting_releases_the_crossing_with_a_warm_route_map() {
        let mut w = Sandbox::new_region(42).expect("real service");
        w.ensure_player_agent();
        let source = w.generator.clone();
        let region = super::super::region(&source).expect("region");
        let (bus, p) = region
            .bus_loops()
            .find_map(|line| {
                line.lane
                    .iter()
                    .copied()
                    .find(|&p| matches!(w.base_tile(p).terrain, Terrain::Road | Terrain::Bridge))
                    .map(|p| (Line::Bus(line.id), p))
            })
            .expect("road");
        let mut ids = Vec::new();
        for _ in 0..2 {
            ids.push(
                w.agents
                    .spawn(
                        AgentKinematic {
                            pos_x: p.x,
                            pos_y: p.y,
                            goal_x: p.x,
                            goal_y: p.y,
                            ..Default::default()
                        },
                        Default::default(),
                    )
                    .expect("walker"),
            );
        }
        let crossing = |w: &Sandbox| w.watch_routes(region, false, false).take(bus);
        assert_eq!(crossing(&w).as_slice(), &[p]);
        w.agents.get_kinematic_mut(ids[0]).expect("walker").flags |= FLAG_SEATED;
        assert_eq!(crossing(&w).as_slice(), &[p]);
        let second = w.agents.get_kinematic_mut(ids[1]).expect("walker");
        second.level = 1;
        assert!(crossing(&w).is_empty());
        let first = w.agents.get_kinematic_mut(ids[0]).expect("walker");
        first.flags &= !FLAG_SEATED;
        first.pos_x += 10_000;
        assert!(crossing(&w).is_empty());
    }
}
