//! A pull-through loading bay outside the retained town sidewalk.
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use super::super::{BusLoop, RegionalWorld, TractTile, UrbanDistrict, bus::WalkSurvey};
use super::road::{self, RoadFit};
use crate::{ChunkCoord, Point, Terrain};

const CARDINALS: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
const TAPER_START: i32 = 22;
const TAPER_END: i32 = 7;
const STREET_OFFSET: i32 = 2;
const BAY_OFFSET_MM: i32 = 7_300;
const BOARDING_ROW: i32 = 9;
const WALK_LIMIT: usize = 115;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CoachBaySurface {
    Drive,
    Crossing,
    Landing,
    Walk,
    Shelter,
    Marker,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CoachBayShelter {
    pub center_mm: [i32; 2],
    pub anchor: Point,
    /// The open side faces the passenger platform.
    pub forward: [i32; 2],
    pub width: i32,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CoachBay {
    pub bus: Point,
    pub stop: usize,
    /// Retained street contacts in the direction of travel.
    pub joins: [Point; 2],
    /// World millimetres from the first street contact to the second.
    pub lane_mm: Vec<[i32; 2]>,
    pub berth_index: usize,
    pub forward: [i32; 2],
    pub boarding: Point,
    /// From the coach door to the retained local bus boarding contact.
    pub walk: Vec<Point>,
    pub shelter: Option<CoachBayShelter>,
    pub marker: Point,
    pub marker_stand: Point,
    pub marker_facing: [i32; 2],
    pub(super) surfaces: BTreeMap<Point, CoachBaySurface>,
    blockers: BTreeSet<Point>,
}

impl CoachBay {
    /// Swept road options from a street contact to the bay ingress, and from
    /// the bay egress to a street contact. The original bay endpoints remain
    /// exact. The options claim no land and do not change the pedestrian route.
    pub fn street_leads(&self, world: &RegionalWorld) -> [Vec<RoadFit>; 2] {
        self.survey_leads(&mut road::Pavement::new(world))
    }

    pub(super) fn survey_leads(&self, pavement: &mut road::Pavement<'_>) -> [Vec<RoadFit>; 2] {
        let Some(district) = pavement
            .world
            .urban_districts()
            .iter()
            .find(|d| d.id == self.bus)
        else {
            return [Vec::new(), Vec::new()];
        };
        let street: BTreeSet<_> = district.street_centerline().into_iter().collect();
        let inward = [self.forward[1], -self.forward[0]];
        let mut surface = |p| pavement.read(p);
        std::array::from_fn(|index| {
            let entering = index == 0;
            let away = self.forward.map(|axis| if entering { -axis } else { axis });
            let join = self.joins[index];
            let position = |[x, y]: [f64; 2]| {
                [
                    f64::from(join.x) + x * f64::from(away[0]) + y * f64::from(inward[0]),
                    f64::from(join.y) + x * f64::from(away[1]) + y * f64::from(inward[1]),
                ]
            };
            let mut candidates = Vec::new();
            // At a close junction, finish the first turn before handing the
            // vehicle to the road survey, so it cannot cut the outer sidewalk.
            for run in 7..=20 {
                let axis = position([f64::from(run), f64::from(STREET_OFFSET)]);
                let branch = position([f64::from(run), f64::from(STREET_OFFSET + 12)]);
                if ![axis, branch]
                    .iter()
                    .all(|&[x, y]| street.contains(&Point::new(x as i32, y as i32)))
                {
                    continue;
                }
                if let Some(fit) =
                    fit_street_corner(f64::from(run), entering, position, &mut surface)
                {
                    candidates.push(fit);
                    break;
                }
            }
            for run in [12, 8, 4] {
                let mut spine = [position([0., 0.]), position([f64::from(run), 0.])];
                if entering {
                    spine.reverse();
                }
                if let Ok(fit) = road::fit_turn(&spine, &mut surface) {
                    candidates.push(fit);
                    break;
                }
            }
            candidates
        })
    }

    /// Ground surfaces owned by this fit in one chunk.
    pub fn surfaces_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = (Point, CoachBaySurface)> + '_ {
        self.surfaces
            .iter()
            .filter(move |(point, _)| point.chunk() == coord)
            .map(|(&point, &surface)| (point, surface))
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.blockers.contains(&point)
    }
}

type Position = [f64; 2];

fn fit_street_corner(
    reach: f64,
    entering: bool,
    position: impl Fn(Position) -> Position,
    surface: &mut impl FnMut(Point) -> Result<u16, road::RoadFailure>,
) -> Option<RoadFit> {
    // Spread the change in heading while the rear overhang clears the curb.
    // The final three controls lie on the downstream lane. Two forward controls
    // at the bay mouth preserve its tangent and start with zero curvature.
    let edge = reach + 1.75;
    let straight = f64::from(STREET_OFFSET) + 17.;
    let controls = [
        [0., 0.],
        [0.5, 0.],
        [2.25, 0.],
        [reach - 1.375, 1.],
        [reach + 4., -1.],
        [edge, straight - 11.5],
        [edge, straight - 2.5],
        [edge, straight],
    ];
    let velocity = derivative::<8, 7>(controls);
    let acceleration = derivative::<7, 6>(velocity);
    if !within_turn_radius(velocity, acceleration, 0) {
        return None;
    }
    // The derivative hull bounds actual travel, rather than just chord length.
    let steps = (velocity.into_iter().map(norm).fold(0., f64::max) / 0.25).ceil() as u32;
    let mut centerline = Vec::new();
    let mut forwards = Vec::new();
    let origin = position([0., 0.]);
    for step in 0..=steps {
        let t = f64::from(step) / f64::from(steps);
        centerline.push(position(evaluate(controls, t)));
        let tangent = position(evaluate(velocity, t));
        forwards.push([tangent[0] - origin[0], tangent[1] - origin[1]]);
    }
    if entering {
        centerline.reverse();
        forwards.reverse();
        for tangent in &mut forwards {
            *tangent = tangent.map(|axis| -axis);
        }
    }
    road::fit_sampled_turn(&centerline, &forwards, surface).ok()
}

fn derivative<const N: usize, const M: usize>(controls: [Position; N]) -> [Position; M] {
    std::array::from_fn(|i| {
        std::array::from_fn(|axis| M as f64 * (controls[i + 1][axis] - controls[i][axis]))
    })
}

fn evaluate<const N: usize>(mut controls: [Position; N], t: f64) -> Position {
    for remaining in (1..N).rev() {
        for i in 0..remaining {
            controls[i] = std::array::from_fn(|axis| {
                controls[i][axis] + (controls[i + 1][axis] - controls[i][axis]) * t
            });
        }
    }
    controls[0]
}

fn halves<const N: usize>(mut controls: [Position; N]) -> [[Position; N]; 2] {
    let mut left = [controls[0]; N];
    let mut right = [controls[N - 1]; N];
    for remaining in (1..N).rev() {
        for i in 0..remaining {
            controls[i] =
                std::array::from_fn(|axis| (controls[i][axis] + controls[i + 1][axis]) * 0.5);
        }
        left[N - remaining] = controls[0];
        right[remaining - 1] = controls[remaining - 1];
    }
    [left, right]
}

fn norm([x, y]: Position) -> f64 {
    x.hypot(y)
}

fn within_turn_radius(velocity: [Position; 7], acceleration: [Position; 6], depth: u8) -> bool {
    const REQUIRED_RADIUS: f64 = 5.5;
    let tangent = evaluate(velocity, 0.5);
    let speed = norm(tangent);
    if speed == 0. {
        return false;
    }
    let cross = |[x, y]: Position, [a, b]: Position| (x * b - y * a).abs();
    if cross(tangent, evaluate(acceleration, 0.5)) * REQUIRED_RADIUS > speed.powi(3) {
        return false;
    }
    // The derivative curves stay inside their control hulls. Bound curvature
    // over the whole interval by the largest pairwise cross product and a
    // lower bound on speed. Subdivide intervals where the hull is too loose.
    let [x, y] = tangent.map(|axis| axis / speed);
    let low = velocity
        .iter()
        .map(|&[a, b]| x * a + y * b)
        .fold(f64::INFINITY, f64::min);
    let high_cross = velocity
        .iter()
        .flat_map(|&v| acceleration.iter().map(move |&a| cross(v, a)))
        .fold(0., f64::max);
    if low > 0. && high_cross * REQUIRED_RADIUS <= low.powi(3) {
        return true;
    }
    depth < 12
        && halves(velocity)
            .into_iter()
            .zip(halves(acceleration))
            .all(|(v, a)| within_turn_radius(v, a, depth + 1))
}

#[derive(Clone, Copy)]
struct Frame {
    origin: Point,
    forward: [i32; 2],
}

impl Frame {
    fn right(self) -> [i32; 2] {
        [-self.forward[1], self.forward[0]]
    }

    fn point(self, x: i32, z: i32) -> Point {
        let [fx, fy] = self.forward;
        Point::new(
            self.origin.x + x * fx - z * fy,
            self.origin.y + x * fy + z * fx,
        )
    }

    fn mm(self, [x, z]: [i32; 2]) -> [i32; 2] {
        let [fx, fy] = self.forward;
        [
            self.origin.x * 1_000 + x * fx - z * fy,
            self.origin.y * 1_000 + x * fy + z * fx,
        ]
    }
}

struct Drive {
    samples: Vec<[i32; 2]>,
    swept: BTreeSet<[i32; 2]>,
}

impl Drive {
    fn new() -> Self {
        let mut samples = Vec::new();
        let mut swept = BTreeSet::new();
        for step in -TAPER_START * 4..=TAPER_START * 4 {
            let x = f64::from(step) / 4.;
            let length = f64::from(TAPER_START - TAPER_END);
            let t = ((x.abs() - f64::from(TAPER_END)) / length).clamp(0., 1.);
            let width = f64::from(BAY_OFFSET_MM) / 1_000. - f64::from(STREET_OFFSET);
            let z = f64::from(STREET_OFFSET) + width * (1. + (PI * t).cos()) / 2.;
            let slope = -x.signum() * width * PI * (PI * t).sin() / (2. * length);
            let norm = (1. + slope * slope).sqrt();
            let (fx, fz) = (1. / norm, slope / norm);
            samples.push([step * 250, (z * 1_000.).round() as i32]);

            // The measured 6.10 × 2.18 m body, padded for the quarter-metre
            // interpolation between samples. Test on both body and tile axes.
            let (half_length, half_width) = (3.19, 1.13);
            let extent_x = half_length * fx.abs() + half_width * fz.abs() + 0.5;
            let extent_z = half_length * fz.abs() + half_width * fx.abs() + 0.5;
            let half_tile = (fx.abs() + fz.abs()) / 2.;
            for col in (x - extent_x).ceil() as i32..=(x + extent_x).floor() as i32 {
                for row in (z - extent_z).ceil() as i32..=(z + extent_z).floor() as i32 {
                    let a = f64::from(col) - x;
                    let b = f64::from(row) - z;
                    if (a * fx + b * fz).abs() <= half_length + half_tile
                        && (a * fz - b * fx).abs() <= half_width + half_tile
                    {
                        swept.insert([col, row]);
                    }
                }
            }
        }
        Self { samples, swept }
    }
}

pub(super) fn fit(world: &RegionalWorld, bus: &BusLoop) -> Option<CoachBay> {
    let district = world.urban_districts().iter().find(|d| d.id == bus.id)?;
    let perimeter: BTreeSet<_> = district.street_loop().into_iter().collect();
    let drive = Drive::new();
    let rail_stops: BTreeSet<_> = world
        .subway_rail_lines()
        .flat_map(|l| &l.stops)
        .filter_map(|end| world.subway_station(end.station))
        .filter(|s| s.line == bus.id)
        .map(|s| s.stop)
        .collect();
    let mut stops = [0, 1];
    stops.sort_by_key(|s| !rail_stops.contains(s));
    let mut survey = WalkSurvey::new(world, district);
    stops.into_iter().find_map(|stop| {
        let target = bus.stops[stop].boarding;
        let routes = survey.routes(target, WALK_LIMIT);
        let mut frames = perimeter
            .iter()
            .copied()
            .flat_map(|origin| CARDINALS.map(move |forward| Frame { origin, forward }))
            .filter(|frame| {
                let end = TAPER_START + 3;
                distance(frame.origin, target) <= 65
                    && perimeter.contains(&frame.point(-end, 0))
                    && perimeter.contains(&frame.point(end, 0))
                    && district.tile(frame.point(0, 5)) == Some(TractTile::Sidewalk)
            })
            .collect::<Vec<_>>();
        frames.sort_by_key(|frame| (distance(frame.origin, target), frame.origin, frame.forward));
        let site = Site {
            world,
            district,
            bus,
            stop,
            routes: &routes,
        };
        frames
            .into_iter()
            .find_map(|frame| fit_bay(&site, frame, &drive))
    })
}

struct Site<'a> {
    world: &'a RegionalWorld,
    district: &'a UrbanDistrict,
    bus: &'a BusLoop,
    stop: usize,
    routes: &'a BTreeMap<Point, (usize, Point)>,
}

fn fit_bay(site: &Site<'_>, frame: Frame, drive: &Drive) -> Option<CoachBay> {
    use CoachBaySurface::*;
    let world = site.world;
    let boarding = frame.point(1, BOARDING_ROW);
    let datum = elevation(world, boarding)?;
    let mut surfaces = BTreeMap::new();
    for x in -7..=7 {
        for z in BOARDING_ROW..=11 {
            if z == BOARDING_ROW && !(-3..=3).contains(&x) {
                continue;
            }
            let p = frame.point(x, z);
            if !open_ground(site, p, datum) {
                return None;
            }
            surfaces.insert(
                p,
                if z <= 10 && (-3..=3).contains(&x) {
                    Landing
                } else {
                    Walk
                },
            );
        }
    }
    for &[x, z] in &drive.swept {
        let p = frame.point(x, z);
        if surfaces.contains_key(&p) || elevation(world, p)?.abs_diff(datum) > 1 {
            return None;
        }
        let role = match world.tile(p).terrain {
            Terrain::Road if clear(world, p) => continue,
            Terrain::Pavement
                if sidewalk(site, p, datum) && world.urban_crossing_at(p).is_none() =>
            {
                Crossing
            }
            _ if open_ground(site, p, datum) => Drive,
            _ => return None,
        };
        surfaces.insert(p, role);
    }

    let (walk, crossings) = [-7, 6]
        .into_iter()
        .filter_map(|x| transfer(site, frame, x, datum))
        .min_by_key(|(walk, crossings)| (crossings.len(), walk.len()))?;
    for p in crossings {
        surfaces.insert(p, Crossing);
    }
    for &p in &walk {
        if surfaces.get(&p) == Some(&Drive) {
            surfaces.insert(p, Crossing);
        } else if matches!(world.tile(p).terrain, Terrain::Grass | Terrain::Field) {
            if !open_ground(site, p, datum) {
                return None;
            }
            surfaces.entry(p).or_insert(Walk);
        }
    }

    let marker = frame.point(5, 11);
    let marker_stand = frame.point(5, 10);
    let forward = frame.right().map(|axis| -axis);
    surfaces.insert(marker, Marker);
    let mut blockers = BTreeSet::from([marker]);
    let shelter = [8, 6].into_iter().find_map(|width| {
        let left = -(width / 2);
        let footprint: BTreeSet<_> = (left..left + width)
            .flat_map(|x| (12..=14).map(move |z| frame.point(x, z)))
            .collect();
        if footprint.iter().any(|&p| !open_ground(site, p, datum))
            || !world.urban_verges.intersecting(&footprint).is_empty()
        {
            return None;
        }
        blockers.extend((left..left + width).map(|x| frame.point(x, 14)));
        blockers.extend([frame.point(left, 13), frame.point(left + width - 1, 13)]);
        surfaces.extend(footprint.into_iter().map(|p| (p, Shelter)));
        Some(CoachBayShelter {
            center_mm: frame.mm([-500, 13_000]),
            anchor: frame.point(0, 13),
            forward,
            width,
        })
    });
    if !world
        .urban_verges
        .intersecting(&surfaces.keys().copied().collect())
        .is_empty()
    {
        return None;
    }
    Some(CoachBay {
        bus: site.bus.id,
        stop: site.stop,
        joins: [-TAPER_START, TAPER_START].map(|x| frame.point(x, STREET_OFFSET)),
        lane_mm: drive.samples.iter().map(|&p| frame.mm(p)).collect(),
        berth_index: drive.samples.len() / 2,
        forward: frame.forward,
        boarding,
        walk,
        shelter,
        marker,
        marker_stand,
        marker_facing: forward,
        surfaces,
        blockers,
    })
}

fn transfer(site: &Site<'_>, frame: Frame, x: i32, datum: u16) -> Option<(Vec<Point>, Vec<Point>)> {
    let goal = site.bus.stops[site.stop].boarding;
    let apron = BOARDING_ROW + 1;
    let across: Vec<_> = if x < 1 {
        (x..=1).rev().map(|n| frame.point(n, apron)).collect()
    } else {
        (1..=x).map(|n| frame.point(n, apron)).collect()
    };
    let mut walk = vec![frame.point(1, BOARDING_ROW)];
    walk.extend(across);
    walk.extend((5..apron).rev().map(|row| frame.point(x, row)));
    let mut next = *walk.last()?;
    let mut crossing = Vec::new();
    if !site.routes.contains_key(&next) {
        // These two straight road rows already have opposing sidewalks. Keep
        // the bus stops clear and mark vehicular cells as a shared crossing.
        let opposite = frame.point(x, -4);
        if !site.routes.contains_key(&opposite) {
            return None;
        }
        let verge = if x < 0 { x - 1 } else { x + 1 };
        let bus_dwells: BTreeSet<_> = site
            .bus
            .stops
            .iter()
            .flat_map(|stop| site.bus.road_footprint(stop.lane_index))
            .copied()
            .collect();
        for col in [x, verge] {
            for row in [-4, 4, 5] {
                let p = frame.point(col, row);
                if !sidewalk(site, p, datum) {
                    return None;
                }
            }
            for row in -3..=3 {
                let p = frame.point(col, row);
                if site.world.tile(p).terrain != Terrain::Road
                    || !clear(site.world, p)
                    || site.world.urban_crossing_at(p).is_some()
                    || bus_dwells.contains(&p)
                    || elevation(site.world, p)?.abs_diff(datum) > 1
                {
                    return None;
                }
                crossing.push(p);
            }
        }
        next = opposite;
        walk.extend((-4..=4).rev().map(|row| frame.point(x, row)));
    }
    for col in [x, if x < 0 { x - 1 } else { x + 1 }] {
        for row in 6..=BOARDING_ROW {
            let p = frame.point(col, row);
            if !clear(site.world, p) || elevation(site.world, p)?.abs_diff(datum) > 1 {
                return None;
            }
            crossing.push(p);
        }
    }
    while next != goal {
        next = site.routes.get(&next)?.1;
        walk.push(next);
    }
    (walk.len() <= WALK_LIMIT).then_some((walk, crossing))
}

fn elevation(world: &RegionalWorld, p: Point) -> Option<u16> {
    world.atlas().sample(p).map(|sample| sample.elevation_m)
}

fn clear(world: &RegionalWorld, p: Point) -> bool {
    world.tile(p).feature.is_none() && !world.ground_detail_blocks_at(p)
}

fn sidewalk(site: &Site<'_>, p: Point, datum: u16) -> bool {
    site.district.tile(p) == Some(TractTile::Sidewalk)
        && site.world.tile(p).terrain == Terrain::Pavement
        && clear(site.world, p)
        && elevation(site.world, p).is_some_and(|height| height.abs_diff(datum) <= 1)
}

fn open_ground(site: &Site<'_>, p: Point, datum: u16) -> bool {
    let world = site.world;
    matches!(
        site.district.tile(p),
        None | Some(TractTile::Lawn | TractTile::Meadow)
    ) && matches!(world.tile(p).terrain, Terrain::Grass | Terrain::Field)
        && elevation(world, p) == Some(datum)
        && clear(world, p)
        && site
            .district
            .parcels
            .iter()
            .all(|parcel| !super::super::tract::site::within(p, parcel.min, parcel.max))
        && world.building_id_at(p).is_none()
        && world.neighborhood_park_at(p).is_none()
        && world.park_fieldhouse_surface_at(p).is_none()
        && world.civic_site_at(p).is_none()
        && world.industrial_site_at(p).is_none()
        && world.employment_estate_at(p).is_none()
        && world.farm_work_court_at(p).is_none()
        && world.farm_garden_cell(p).is_none()
        && !world.parking_pavement_at(p)
        && !world.bus_shelter_pad_at(p)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
