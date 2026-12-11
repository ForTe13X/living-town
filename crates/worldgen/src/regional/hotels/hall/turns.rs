use super::*;
use crate::district::Ground;
use std::collections::BTreeSet;

const RUN: i32 = 24;
const SECTION: i32 = 12;
const MAX_HALF_WIDTH: i32 = 12;
const DIRECTIONS: [Point; 4] = [
    Point::new(-1, 0),
    Point::new(1, 0),
    Point::new(0, -1),
    Point::new(0, 1),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HallHotelTurn {
    /// First real drivable tile beyond the nominated highway, after a cardinal shared edge.
    pub branch: Point,
    pub direction: Point,
    /// Contiguous old drivable width outside the highway twelve tiles down the arm.
    pub width_metres: u8,
    pub run_metres: u8,
    pub municipal_street: bool,
    pub other_incident_link: Option<RoadClass>,
    /// Separation from the occupied grade to the first arm tile and to its verified lane.
    pub junction_distance2: i32,
    pub lane_distance2: i32,
}

#[derive(Clone, Copy)]
pub(super) struct Arm {
    first: Point,
    direction: Point,
    width: u8,
}
impl Arm {
    fn bounds(self) -> Rect {
        geometry::enclosing(self.first, slide(self.first, self.direction, RUN - 1))
    }
    fn geometry(self, grade: Rect) -> (i32, i32) {
        let contact = geometry::enclosing(self.first, self.first);
        (distance(grade, contact), distance(grade, self.bounds()))
    }
}
fn distance(a: Rect, b: Rect) -> i32 {
    let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x).max(0);
    let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y).max(0);
    dx * dx + dy * dy
}
fn trace(
    w: &RegionalWorld,
    link: [u32; 2],
    first: Point,
    d: Point,
    drivable: &mut impl FnMut(Point) -> bool,
) -> Option<Arm> {
    let named = |p| w.road_link_covers(link[0], link[1], p);
    let old_named = slide(first, d, -1);
    if !named(old_named) || !drivable(old_named) {
        return None;
    }
    let mut off_link = |p| !named(p) && drivable(p);
    if !(0..RUN).all(|i| off_link(slide(first, d, i))) {
        return None;
    }
    let station = slide(first, d, SECTION - 1);
    let across = Point::new(d.y, d.x);
    let mut width = 1;
    for sign in [-1, 1] {
        let edge =
            (1..=MAX_HALF_WIDTH + 1).find(|&i| !off_link(slide(station, across, i * sign)))?;
        width += edge - 1;
    }
    (3..=17).contains(&width).then_some(Arm {
        first,
        direction: d,
        width: width as u8,
    })
}
pub(super) fn along_market(
    w: &RegionalWorld,
    m: &Market,
    scan: &mut super::super::corridors::Search<'_>,
) -> Vec<Arm> {
    let mut edges = BTreeSet::new();
    let link = m.corridor.link;
    for sample in &m.corridor.samples {
        let normal = sample.normal;
        let tangent = Point::new(normal.y, normal.x);
        for off in -7..=7 {
            let axis = slide(sample.axis, tangent, off);
            if !w.road_link_covers(link[0], link[1], axis) {
                continue;
            }
            for direction in [normal, Point::new(-normal.x, -normal.y)] {
                if let Some(i) = (1..=32)
                    .find(|&i| !w.road_link_covers(link[0], link[1], slide(axis, direction, i)))
                {
                    edges.insert((slide(axis, direction, i), direction));
                }
            }
        }
    }
    edges
        .into_iter()
        .filter_map(|(p, d)| {
            trace(w, link, p, d, &mut |q| {
                scan.surface(q)
                    .is_some_and(|(t, _)| matches!(t, Terrain::Road | Terrain::Bridge))
            })
        })
        .collect()
}
/// A candidate has a same-side turn within 32 metres and a drivable new arm beside the property.
pub(super) fn corner(arms: &[Arm], grade: Rect, inward: Point) -> Option<(i32, i32)> {
    arms.iter()
        .filter(|a| a.direction == inward)
        .map(|a| a.geometry(grade))
        .filter(|&(junction, lane)| junction <= 32 * 32 && lane <= 12 * 12)
        .min_by_key(|&(junction, lane)| (lane.isqrt().abs_diff(5), junction))
}

impl RegionalWorld {
    /// Find actual drivable connections from the indicated link in this world version.
    /// Returns the nearest unrestricted turn and the nearest turn onto the hotel's side.
    /// Distances use exact occupied grade tile unions, independently of site-ranking bounds.
    pub fn hall_hotel_road_turns(
        &self,
        site: HallHotelSite,
        link: [u32; 2],
        radius: i32,
    ) -> [Option<HallHotelTurn>; 2] {
        if !(1..=500).contains(&radius) {
            return [None, None];
        }
        let Some(place) = self.atlas.settlements().iter().find(|s| s.id == link[0]) else {
            return [None, None];
        };
        let district = self.district(*place);
        let (lo, hi) = site.bounds();
        let bounds = geometry::expand(Rect { min: lo, max: hi }, radius + 2);
        let mut road = FxHashMap::default();
        let mut drivable = |p| {
            *road
                .entry(p)
                .or_insert_with(|| matches!(self.tile(p).terrain, Terrain::Road | Terrain::Bridge))
        };
        let plate = site.plan(self.seed()).tiles;
        let mut nearest = [None, None];
        let mut ranks = [None, None];
        for p in points(bounds) {
            if !self.road_link_covers(link[0], link[1], p) {
                continue;
            }
            for direction in DIRECTIONS {
                let first = slide(p, direction, 1);
                if self.road_link_covers(link[0], link[1], first) {
                    continue;
                }
                let Some(arm) = trace(self, link, first, direction, &mut drivable) else {
                    continue;
                };
                let (mut junction, mut lane) = (i32::MAX, i32::MAX);
                for &q in &plate {
                    let (j, l) = arm.geometry(geometry::enclosing(q, q));
                    junction = junction.min(j);
                    lane = lane.min(l);
                }
                if junction > radius * radius {
                    continue;
                }
                let station = slide(first, direction, SECTION - 1);
                let mut result = None;
                for index in 0..2 {
                    if index == 1 && site.inward != direction {
                        continue;
                    }
                    let rank = (junction, lane, first, direction);
                    if ranks[index].is_some_and(|v| v <= rank) {
                        continue;
                    }
                    let found = *result.get_or_insert_with(|| {
                        let other = self
                            .atlas
                            .roads()
                            .iter()
                            .filter(|r| {
                                (r.from == link[0] || r.to == link[0])
                                    && r.from != link[1]
                                    && r.to != link[1]
                                    && self.road_link_covers(r.from, r.to, station)
                            })
                            .map(|r| r.class)
                            .max();
                        HallHotelTurn {
                            branch: first,
                            direction,
                            width_metres: arm.width,
                            run_metres: RUN as u8,
                            municipal_street: self
                                .atlas
                                .sample(station)
                                .and_then(|s| s.settlement)
                                .is_some_and(|s| s.id == place.id)
                                && district.ground(district.block_at(station), station)
                                    == Ground::Street,
                            other_incident_link: other,
                            junction_distance2: junction,
                            lane_distance2: lane,
                        }
                    });
                    nearest[index] = Some(found);
                    ranks[index] = Some(rank);
                }
            }
        }
        nearest
    }
}
