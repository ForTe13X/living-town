//! Geometry of map room rectangles. Coordinates are tile centers and the east
//! and south bounds are exclusive. Areas are independent of render geometry.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub struct RoomRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl RoomRect {
    pub fn bounds(self) -> [i64; 4] {
        let (x, y) = (i64::from(self.x), i64::from(self.y));
        [x, y, x + i64::from(self.width), y + i64::from(self.height)]
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        let [left, top, right, bottom] = self.bounds();
        (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y))
    }

    pub fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub fn intersection_area(self, other: Self) -> u64 {
        let [a, b, c, d] = self.bounds();
        let [x, y, r, s] = other.bounds();
        let width = (c.min(r) - a.max(x)).max(0) as u64;
        let height = (d.min(s) - b.max(y)).max(0) as u64;
        width * height
    }

    /// Includes overlap, a shared edge and a single shared corner.
    pub fn touches(self, other: Self) -> bool {
        let [a, b, c, d] = self.bounds();
        let [x, y, r, s] = other.bounds();
        self.area() > 0 && other.area() > 0 && a <= r && c >= x && b <= s && d >= y
    }
}

/// The listed area counts a square once for each record that covers it.
pub fn listed_area(rectangles: &[RoomRect]) -> u128 {
    rectangles.iter().map(|r| u128::from(r.area())).sum()
}

/// Number of distinct tiles covered by the rectangles. Sweep rectangle
/// edges so the cost depends on the number of records, not the map area.
pub fn union_area(rectangles: &[RoomRect]) -> u128 {
    let bounds: Vec<_> = rectangles
        .iter()
        .filter(|r| r.area() > 0)
        .map(|r| r.bounds())
        .collect();
    let mut cuts: Vec<_> = bounds.iter().flat_map(|b| [b[0], b[2]]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut area = 0;
    let mut intervals = Vec::new();
    for span in cuts.windows(2) {
        intervals.clear();
        intervals.extend(
            bounds
                .iter()
                .filter(|b| b[0] <= span[0] && span[0] < b[2])
                .map(|b| (b[1], b[3])),
        );
        intervals.sort_unstable();
        let mut end = i64::MIN;
        for &(low, high) in &intervals {
            let length = (high - low.max(end)).max(0) as u128;
            area += length * (span[1] - span[0]) as u128;
            end = end.max(high);
        }
    }
    area
}

/// Fraction of a room's listed area inside a query, including duplicate records.
pub fn overlap_fraction(rectangles: &[RoomRect], query: RoomRect) -> f32 {
    let area = listed_area(rectangles);
    if area == 0 {
        return 0.;
    }
    let covered: u128 = rectangles
        .iter()
        .map(|r| u128::from(r.intersection_area(query)))
        .sum();
    covered as f32 / area as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicated_wings_touching_edges_and_empty_courtyards() {
        let a = RoomRect {
            x: -2,
            y: 0,
            width: 3,
            height: 3,
        };
        let b = RoomRect {
            x: 0,
            y: 0,
            width: 4,
            height: 3,
        };
        let edge = RoomRect {
            x: 4,
            y: 0,
            width: 2,
            height: 3,
        };
        assert!(!b.contains(4, 0) && edge.contains(4, 0));
        assert!(b.touches(edge));
        assert_eq!(b.intersection_area(edge), 0);
        assert_eq!(listed_area(&[a, b, b]), 33);
        assert_eq!(union_area(&[a, b, b]), 18);
        assert_eq!(overlap_fraction(&[a, b, b], a), 15. / 33.);
        let far = RoomRect { x: 8, ..edge };
        assert_eq!(union_area(&[b, far]), 18);
        assert_eq!(union_area(&[]), 0);
    }
}
