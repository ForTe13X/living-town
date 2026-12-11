//! Fit an actual vehicle centerline across the joint between two road owners.
use rustc_hash::FxHashMap;

use crate::Point;

use super::{
    super::{RegionalWorld, UrbanDistrict},
    road::{self, RoadFit},
};

/// Fit the seam with both ends on their existing road centerlines.
pub(super) fn fit(world: &RegionalWorld, district: &UrbanDistrict, tap: usize) -> Option<RoadFit> {
    let stitched = district.road_approach(tap)?;
    let street = district.road_connection(tap)?;
    let mouth = *stitched.last()?;
    let forward = delta(mouth, *street.first()?);
    if forward[0].abs() + forward[1].abs() != 1 {
        return None;
    }
    let straight = street
        .iter()
        .enumerate()
        .take_while(|&(index, &point)| offset(mouth, forward, index as i32 + 1) == point)
        .count();
    if straight < 5 {
        return None;
    }
    let incoming = stitched
        .windows(2)
        .rposition(|pair| delta(pair[0], pair[1]) != forward)?;
    if stitched.len() - incoming < 4 {
        return None;
    }
    let elbow = stitched[incoming + 1];
    let end = street[straight.min(18) - 1];
    let mut surface = FxHashMap::default();
    [20, 26, 34, 42, 52]
        .into_iter()
        .filter_map(|lead| stitched.get(incoming.checked_sub(lead)?).copied())
        .find_map(|start| {
            // The raster elbow may be one tile either side of the metric intersection.
            // The full clearance check decides if its correction remains on the roadway.
            [0, -1, 1, -2, 2].into_iter().find_map(|shift| {
                let corner = offset(elbow, forward, shift);
                let spine =
                    [start, corner, end].map(|point| [f64::from(point.x), f64::from(point.y)]);
                road::fit_turn(&spine, |point| {
                    road::read_surface(world, &mut surface, point)
                })
                .ok()
            })
        })
}

fn delta(a: Point, b: Point) -> [i32; 2] {
    [b.x - a.x, b.y - a.y]
}

fn offset(point: Point, forward: [i32; 2], metres: i32) -> Point {
    Point::new(point.x + forward[0] * metres, point.y + forward[1] * metres)
}
