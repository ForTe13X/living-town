//! Linear references for intersections between stitched highways and
//! county roads. Read the original continuous segments before rounding to
//! tiles. The junction belongs to both routes at one precise chainage.
use super::Leg;
use crate::{
    Point,
    region::{CountyRoadSegment, RegionAtlas},
    regional::RegionalWorld,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountyJunction {
    pub road: CountyRoadSegment,
    /// Index into the cardinal centreline in the requested direction.
    pub station: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighwayAlignment {
    pub tiles: Vec<Point>,
    pub junctions: Vec<CountyJunction>,
}

fn delta(a: Point, b: Point) -> [i64; 2] {
    [
        i64::from(b.x) - i64::from(a.x),
        i64::from(b.y) - i64::from(a.y),
    ]
}

fn length(a: Point, b: Point) -> usize {
    (a.x.abs_diff(b.x) + a.y.abs_diff(b.y)) as usize
}

fn cross(a: [i64; 2], b: [i64; 2]) -> i64 {
    a[0] * b[1] - a[1] * b[0]
}

fn station(leg: Leg, road: CountyRoadSegment) -> Option<usize> {
    let a = delta(leg.from, leg.to);
    let b = delta(road.from, road.to);
    let origin = delta(leg.from, road.from);
    let d = cross(a, b);
    if d == 0 {
        return None;
    }
    let u = cross(origin, b) * d.signum();
    let v = cross(origin, a) * d.signum();
    let d = d.abs();
    if !(0..=d).contains(&u) || !(0..=d).contains(&v) {
        return None;
    }
    Some(((u * length(leg.from, leg.to) as i64 + d / 2) / d) as usize)
}

fn at_grade(atlas: &RegionAtlas, leg: Leg, road: CountyRoadSegment, point: Point) -> bool {
    let county = Leg {
        from: road.from,
        to: road.to,
        half_width: crate::region::RoadClass::Local.half_width_metres(),
    };
    atlas.county_grade(point) && county.covers(point) && leg.covers(point)
}

impl RegionalWorld {
    /// Junctions are ordered along the same cardinal track returned by
    /// road_link_route. End approaches inside a town use its street graph.
    pub fn highway_alignment(&self, from: u32, to: u32) -> Option<HighwayAlignment> {
        let stitched = self.stitched.as_ref()?;
        let tiles = stitched.route(from, to, usize::MAX)?;
        let links = stitched.links.get(&(from.min(to), from.max(to)))?;
        let atlas = self.atlas();
        let mut junctions = Vec::new();
        let mut base = 0;
        for &leg in links {
            for bin in leg.bins() {
                for road in atlas.county_segments_in_road_bin(bin) {
                    let Some(along) = station(leg, road) else {
                        continue;
                    };
                    let offset = base + along;
                    let index = if from < to {
                        offset
                    } else {
                        tiles.len() - 1 - offset
                    };
                    let point = tiles[index];
                    // Long axes can share several bins. Emit from the
                    // junction's home bin only.
                    if super::bin_at(point) == bin && at_grade(atlas, leg, road, point) {
                        junctions.push(CountyJunction {
                            road,
                            station: index,
                        });
                    }
                }
            }
            base += length(leg.from, leg.to);
        }
        junctions.sort_unstable_by_key(|j| (j.station, j.road.from, j.road.to));
        junctions.dedup();
        Some(HighwayAlignment { tiles, junctions })
    }

    /// Reject the coarse continuation of a county road through a lake
    /// or town. Each admitted edge still needs local vehicle routing.
    pub fn county_corridor_available(&self, a: Point, b: Point) -> bool {
        let d = length(a, b);
        if d == 0 {
            return false;
        }
        let pieces = d.div_ceil(64) as i64;
        let [dx, dy] = delta(a, b);
        (0..=pieces).all(|i| {
            let p = Point::new(
                a.x + (dx * i / pieces) as i32,
                a.y + (dy * i / pieces) as i32,
            );
            self.atlas().county_grade(p)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn road_and_county_crossings_belong_to_both_axes_in_both_directions() {
        let mut count = 0;
        for (seed, version) in [(42, 400), (573114, 300), (99173, 400)] {
            let region = RegionalWorld::with_version(seed, version).expect("region");
            let mut seen = 0;
            for road in region.atlas().roads().iter().take(32) {
                let forward = region
                    .highway_alignment(road.from, road.to)
                    .expect("alignment");
                let backward = region
                    .highway_alignment(road.to, road.from)
                    .expect("reverse");
                assert_eq!(forward.tiles.len(), backward.tiles.len());
                assert_eq!(forward.junctions.len(), backward.junctions.len());
                for cut in &forward.junctions {
                    let p = forward.tiles[cut.station];
                    let station = backward.tiles.len() - 1 - cut.station;
                    assert!(backward.junctions.contains(&CountyJunction {
                        road: cut.road,
                        station
                    }));
                    assert!(region.atlas().county_road(p));
                    assert!(region.road_link_covers(road.from, road.to, p));
                    // Either side of an exact half-tile tie is admissible.
                    assert!(length(p, backward.tiles[station]) <= 2);
                    seen += 1;
                }
            }
            assert!(seen > 100, "only {seen} crossings for {seed}");
            count += seen;
        }
        eprintln!("surveyed {count} grade junctions on 96 intercity links");
    }
}
