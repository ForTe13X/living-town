//! Longitudinal grade of complete retained county axes near the lake.

use std::collections::BTreeMap;

use crate::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    region::{CountyRoadSegment, RoadClass},
};

use super::RegionalWorld;

const MAX_GRADE: f64 = 0.05;
const GRADE_HALF_WIDTH: f64 = RoadClass::Local.half_width_metres() as f64 + 0.24 + 0.71;
const PROTECTED_EDGE: f64 = GRADE_HALF_WIDTH + 1.5;
const JOIN_MARGIN: i32 = 12;
const RETAINED_AXES: usize = 96;

type AxisKey = (Point, Point);

#[derive(Default)]
pub(super) struct Profiles(BTreeMap<AxisKey, Option<Profile>>);

impl Profiles {
    pub(super) fn for_chunk(
        &mut self,
        world: &RegionalWorld,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &Profile> {
        let near = world.atlas().county_segments_in_chunk(coord);
        if self.0.len() >= RETAINED_AXES {
            let p = coord.origin();
            let radius = 8 * CHUNK_SIZE;
            self.0.retain(|&(from, to), _| {
                from.x.min(to.x) <= p.x + radius
                    && from.x.max(to.x) >= p.x - radius
                    && from.y.min(to.y) <= p.y + radius
                    && from.y.max(to.y) >= p.y - radius
            });
        }
        for &segment in &near {
            self.0
                .entry(key(segment))
                .or_insert_with(|| Profile::fit(world, segment));
        }
        let cached = &self.0;
        near.into_iter()
            .filter_map(move |segment| cached.get(&key(segment)).and_then(Option::as_ref))
    }
}

fn key(segment: CountyRoadSegment) -> AxisKey {
    (segment.from, segment.to)
}

#[derive(Clone)]
pub(super) struct Profile {
    axis: Axis,
    heights_cm: Box<[u16]>,
}

impl Profile {
    fn fit(world: &RegionalWorld, segment: CountyRoadSegment) -> Option<Self> {
        let axis = Axis::new(segment);
        let mut heights_cm = vec![0; axis.steps as usize + 1];
        let last = axis.steps - JOIN_MARGIN;
        let atlas = world.atlas();
        for step in JOIN_MARGIN..=last {
            let center = axis.cell(step, 0);
            let Some(bank) = atlas.coastal_bank_metres(center) else {
                continue;
            };
            if !clear_grade_strip(world, center, true) {
                continue;
            }

            let clear = (-6..=6)
                .filter(|&across| across != 0)
                .map(|across| axis.cell(step, across))
                .filter(|&p| axis.cross_distance(p) <= PROTECTED_EDGE)
                .all(|p| clear_grade_strip(world, p, false));
            if clear {
                heights_cm[step as usize] = (bank.min(super::MAX_METRES) * 100.0).round() as u16;
            }
        }

        // The two passes give the greatest sampled profile beneath the bank
        // targets with a grade bound. A zero (junction, drainage, occupation or
        // apron boundary) constrains the whole neighboring transition.
        let rise = (100.0 * MAX_GRADE * axis.length() / f64::from(axis.steps)).floor() as u16;
        limit_rises(&mut heights_cm, rise);
        heights_cm.iter().any(|&h| h != 0).then_some(Self {
            axis,
            heights_cm: heights_cm.into_boxed_slice(),
        })
    }

    pub(super) fn grade(&self, point: Point) -> Option<u16> {
        let (along, across) = self.axis.coordinates(point);
        if across > GRADE_HALF_WIDTH || !(0.0..=f64::from(self.axis.steps)).contains(&along) {
            return None;
        }
        let left = along.floor() as usize;
        let right = (left + 1).min(self.heights_cm.len() - 1);
        let low = self.heights_cm[left];
        let high = self.heights_cm[right];
        if low == 0 && high == 0 {
            return None;
        }
        Some((f64::from(low) + (f64::from(high) - f64::from(low)) * along.fract()).round() as u16)
    }
}

fn limit_rises(heights_cm: &mut [u16], rise: u16) {
    for i in 1..heights_cm.len() {
        heights_cm[i] = heights_cm[i].min(heights_cm[i - 1].saturating_add(rise));
    }
    for i in (0..heights_cm.len() - 1).rev() {
        heights_cm[i] = heights_cm[i].min(heights_cm[i + 1].saturating_add(rise));
    }
}

fn clear_grade_strip(world: &RegionalWorld, p: Point, on_axis: bool) -> bool {
    if !world.atlas().is_dry_ground(p) {
        return false;
    }
    let Some((tile, _)) = world.county_edge_tiles(p) else {
        return false;
    };
    tile.feature.is_none()
        && match tile.terrain {
            Terrain::Road => world.atlas().county_road(p),
            Terrain::Grass | Terrain::Sand | Terrain::Forest => !on_axis,
            _ => false,
        }
}

#[derive(Clone, Copy)]
struct Axis {
    from: Point,
    dx: f64,
    dy: f64,
    length_sq: f64,
    steps: i32,
    horizontal: bool,
}

impl Axis {
    fn new(segment: CountyRoadSegment) -> Self {
        let dx = f64::from(segment.to.x - segment.from.x);
        let dy = f64::from(segment.to.y - segment.from.y);
        Self {
            from: segment.from,
            dx,
            dy,
            length_sq: dx * dx + dy * dy,
            steps: dx.abs().max(dy.abs()) as i32,
            horizontal: dx.abs() >= dy.abs(),
        }
    }

    fn length(&self) -> f64 {
        self.length_sq.sqrt()
    }

    fn cell(&self, step: i32, across: i32) -> Point {
        let t = f64::from(step) / f64::from(self.steps);
        let x = self.from.x + (self.dx * t).round() as i32;
        let y = self.from.y + (self.dy * t).round() as i32;
        if self.horizontal {
            Point::new(x, y + across)
        } else {
            Point::new(x + across, y)
        }
    }

    fn coordinates(&self, point: Point) -> (f64, f64) {
        let x = f64::from(point.x - self.from.x);
        let y = f64::from(point.y - self.from.y);
        let along = (x * self.dx + y * self.dy) / self.length_sq;
        (
            along * f64::from(self.steps),
            (x * self.dy - y * self.dx).abs() / self.length(),
        )
    }

    fn cross_distance(&self, point: Point) -> f64 {
        self.coordinates(point).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rise_limit_pins_dry_contact_and_junction_breaks() {
        let mut heights = [0, 80, 80, 80, 80, 0, 200, 200, 200, 0];
        limit_rises(&mut heights, 5);
        assert_eq!(heights, [0, 5, 10, 10, 5, 0, 5, 10, 5, 0]);
    }
}
