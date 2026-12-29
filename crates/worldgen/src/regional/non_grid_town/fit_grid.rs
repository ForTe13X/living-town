//! Fine spatial index for fitting a single town. The public chunk index
//! serves streaming across the whole region. Here most queries are just
//! one door tile or one facade, repeated for several possible placements.

use super::{
    NonGridBuilding, NonGridRoadEdge, NonGridTypology, OrientedBox, Point, RoadTier,
    contains_padded_obb, find_street_connected_door, obb_overlaps, obb_perimeter_samples,
    obb_to_world, pt_seg_dist_sq_2d, road_tier_walk_width_m,
};
use rustc_hash::FxHashMap;

const STRIDE: i32 = 16;
const DOOR_CLEARANCE: f64 = 0.15;
const WALK_REACH: f64 = 1.65;

fn bin(x: f64, y: f64) -> Point {
    Point::new(
        (x.floor() as i32).div_euclid(STRIDE),
        (y.floor() as i32).div_euclid(STRIDE),
    )
}

fn covering(a: [f64; 2], b: [f64; 2], pad: f64) -> impl Iterator<Item = Point> {
    let lo = bin(a[0].min(b[0]) - pad, a[1].min(b[1]) - pad);
    let hi = bin(a[0].max(b[0]) + pad, a[1].max(b[1]) + pad);
    (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| Point::new(x, y)))
}

fn radius(obb: OrientedBox) -> f64 {
    obb.half_extents[0].hypot(obb.half_extents[1])
}

struct Street {
    a: [f64; 2],
    b: [f64; 2],
    width: f64,
    alley: bool,
}

impl Street {
    fn distance_sq(&self, [x, y]: [f64; 2]) -> f64 {
        pt_seg_dist_sq_2d(x, y, self.a[0], self.a[1], self.b[0], self.b[1])
    }
}

#[derive(Default)]
struct Bin {
    buildings: Vec<usize>,
    streets: Vec<usize>,
}

/// Reused for placement, entrance search and facade culling. Only boolean
/// queries use the index. Hash iteration cannot affect the choice of a lot,
/// an entrance or a direction of travel.
#[derive(Default)]
pub(super) struct FitGrid {
    bins: FxHashMap<Point, Bin>,
    buildings: Vec<OrientedBox>,
    streets: Vec<Street>,
}

impl FitGrid {
    pub(super) fn new(edges: &[NonGridRoadEdge]) -> Self {
        let mut grid = Self::default();
        for edge in edges {
            let width = f64::from(edge.tier.half_width_m()) + road_tier_walk_width_m(edge.tier);
            for pair in edge.points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for cell in covering(a, b, width + WALK_REACH) {
                    grid.bins
                        .entry(cell)
                        .or_default()
                        .streets
                        .push(grid.streets.len());
                }
                grid.streets.push(Street {
                    a,
                    b,
                    width,
                    alley: edge.tier == RoadTier::Alley,
                });
            }
        }
        grid
    }

    pub(super) fn clears_streets(&self, candidate: OrientedBox, extra: f64) -> bool {
        debug_assert!(extra <= WALK_REACH);
        let r = radius(candidate);
        let samples = obb_perimeter_samples(candidate);
        let cells = covering(candidate.center, candidate.center, r);
        for cell in cells {
            let Some(bin) = self.bins.get(&cell) else {
                continue;
            };
            for &index in &bin.streets {
                let street = &self.streets[index];
                let clearance = street.width + if street.alley { 0.55 } else { extra };
                if street.distance_sq(candidate.center) <= (clearance + r).powi(2)
                    && samples
                        .iter()
                        .any(|&p| street.distance_sq(p) < clearance * clearance)
                {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn insert(&mut self, obb: OrientedBox) {
        // Include the largest padded footprint used by door and party-wall
        // probes, even at the diagonal of a rotated corner.
        for cell in covering(obb.center, obb.center, radius(obb) + 1.0) {
            self.bins
                .entry(cell)
                .or_default()
                .buildings
                .push(self.buildings.len());
        }
        self.buildings.push(obb);
    }

    pub(super) fn collides(&self, candidate: OrientedBox, pad: f64) -> bool {
        covering(candidate.center, candidate.center, radius(candidate) + pad).any(|cell| {
            self.bins.get(&cell).is_some_and(|bin| {
                bin.buildings
                    .iter()
                    .any(|&i| obb_overlaps(candidate, self.buildings[i], pad))
            })
        })
    }

    pub(super) fn blocked(&self, p: Point, skip: Option<usize>) -> bool {
        let key = Point::new(p.x.div_euclid(STRIDE), p.y.div_euclid(STRIDE));
        self.bins.get(&key).is_some_and(|bin| {
            bin.buildings.iter().any(|&i| {
                Some(i) != skip
                    && contains_padded_obb(
                        self.buildings[i],
                        f64::from(p.x),
                        f64::from(p.y),
                        DOOR_CLEARANCE,
                    )
            })
        })
    }

    fn sidewalk(&self, p: Point) -> bool {
        let key = Point::new(p.x.div_euclid(STRIDE), p.y.div_euclid(STRIDE));
        self.bins.get(&key).is_some_and(|bin| {
            bin.streets.iter().any(|&i| {
                let street = &self.streets[i];
                let reach = street.width + WALK_REACH;
                street.distance_sq([f64::from(p.x), f64::from(p.y)]) <= reach * reach
            })
        })
    }

    fn reaches_street(&self, start: Point) -> bool {
        if self.blocked(start, None) {
            return false;
        }
        // The v400 rule is a 24 m diamond and at most 36 dequeues. Preserve
        // the traversal order at that cutoff. Four pushes per expansion
        // bound the queue, and each row of the diamond fits one u64.
        const LIMIT: usize = 36;
        const R: i32 = 24;
        let mut visited = [0u64; (2 * R + 1) as usize];
        visited[R as usize] = 1 << R;
        let mut queue = [start; 1 + 4 * LIMIT];
        let mut tail = 1;
        for head in 0..LIMIT {
            if head == tail {
                break;
            }
            let p = queue[head];
            if self.sidewalk(p) {
                return true;
            }
            if head + 1 == LIMIT {
                break;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = Point::new(p.x + dx, p.y + dy);
                let (x, y) = (next.x - start.x, next.y - start.y);
                if x.abs() + y.abs() > R {
                    continue;
                }
                let row = &mut visited[(y + R) as usize];
                let bit = 1u64 << (x + R);
                if *row & bit != 0 {
                    continue;
                }
                *row |= bit;
                if !self.blocked(next, None) {
                    queue[tail] = next;
                    tail += 1;
                }
            }
        }
        false
    }

    /// Test all entrances against the same candidates before removing any
    /// trapped buildings. A rejected neighbor stops hiding party walls.
    pub(super) fn finish(self, out: &mut Vec<NonGridBuilding>) {
        debug_assert_eq!(self.buildings.len(), out.len());
        let mut keep = vec![true; out.len()];
        for (i, b) in out.iter_mut().enumerate() {
            let other = |p| self.blocked(p, Some(i));
            if !other(b.door_world) && self.reaches_street(b.approach_world) {
                continue;
            }
            keep[i] = false;
            for rot in 0..4 {
                let side = (b.front_side + rot) % 4;
                if let Some((door, approach)) =
                    find_street_connected_door(b.obb, side, &other, &|p| self.reaches_street(p))
                {
                    b.front_side = side;
                    b.door_world = door;
                    b.approach_world = approach;
                    keep[i] = true;
                    break;
                }
            }
        }
        for i in 0..out.len() {
            let b = out[i];
            if !keep[i] || b.typology == NonGridTypology::DetachedLCottage {
                continue;
            }
            let abuts = |x, z| {
                let [px, pz] = obb_to_world(b.obb, x, z);
                self.bins.get(&bin(px, pz)).is_some_and(|bucket| {
                    bucket.buildings.iter().any(|&j| {
                        j != i
                            && keep[j]
                            && out[j].storeys >= b.storeys
                            && contains_padded_obb(self.buildings[j], px, pz, 0.28)
                    })
                })
            };
            let mut mask = 0;
            for (bit, sign) in [(1, 1.0), (2, -1.0)] {
                let x = sign * (b.obb.half_extents[0] + 0.36);
                if abuts(x, 0.0) && abuts(x, -b.obb.half_extents[1] * 0.52) {
                    mask |= bit;
                }
            }
            out[i].party_sides = mask;
        }
        let mut live = keep.into_iter();
        out.retain(|_| live.next().expect("one decision per building"));
    }
}

#[cfg(test)]
mod tests;
