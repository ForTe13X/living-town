use std::collections::BTreeMap;
use worldgen::{BuildingPlan, Point, storeys::FloorCellKind};
pub fn indoor(plan: &BuildingPlan) -> Vec<Point> {
    if let Some(f) = plan.resolved_storeys.as_ref().and_then(|s| s.floor(0)) {
        f.cells
            .iter()
            .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
            .map(|c| c.point)
            .collect()
    } else {
        plan.room_tiles
            .iter()
            .map(|(p, _)| *p)
            .filter(|p| *p != plan.door)
            .collect()
    }
}
pub struct Shape {
    pub min: Point,
    pub max: Point,
    rows: Vec<(i32, i32, i32)>,
}
impl Shape {
    pub fn of(points: &[Point]) -> Self {
        let mut rows = BTreeMap::<i32, Vec<i32>>::new();
        for p in points {
            rows.entry(p.y).or_default().push(p.x);
        }
        let mut spans = Vec::new();
        for (y, mut xs) in rows {
            xs.sort_unstable();
            let mut lo = xs[0];
            let mut hi = lo;
            for x in xs.into_iter().skip(1) {
                if x > hi + 1 {
                    spans.push((y, lo, hi));
                    lo = x;
                }
                hi = x;
            }
            spans.push((y, lo, hi));
        }
        Self {
            min: Point::new(spans.iter().map(|r| r.1).min().unwrap(), spans[0].0),
            max: Point::new(
                spans.iter().map(|r| r.2).max().unwrap(),
                spans.last().unwrap().0,
            ),
            rows: spans,
        }
    }
    pub fn gap(&self, p: Point) -> u32 {
        self.rows
            .iter()
            .map(|&(y, l, r)| {
                p.y.abs_diff(y).saturating_sub(1).pow(2)
                    + (l - p.x - 1).max(p.x - r - 1).max(0).unsigned_abs().pow(2)
            })
            .min()
            .unwrap()
    }
}
