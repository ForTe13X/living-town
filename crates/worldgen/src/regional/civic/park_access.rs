//! Reserve both approaches to a fieldhouse on an already fitted neighborhood network.
mod rear;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use super::{CivicSite, RecreationTier};
use crate::{
    Point, Terrain,
    region::LandUse,
    regional::{NeighborhoodPark, RegionalWorld, TractParcel, TractParcelKind, TractTile},
};
use rear::{RearAccess, Surface};

const CARDINAL: [[i32; 2]; 4] = [[0, 1], [1, 0], [0, -1], [-1, 0]];
const WALK_LIMIT: u16 = 110;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParkFieldhouseSurface {
    Walk,
    Terrace,
    Service,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParkFieldhouseAccess {
    pub building: Point,
    pub district: Point,
    pub park: Point,
    pub park_gate: Point,
    pub sidewalk_mouth: Point,
    /// From the park gate through retained pavement to the public door.
    pub public_walk: Vec<Point>,
    /// From an inhabited frontage to one of the same park's gates.
    pub neighborhood_walk: Vec<Point>,
    /// From the rear door across the retained sidewalk to the street edge.
    pub rear_walk: Vec<Point>,
    pub service_paving: Vec<Point>,
    pub retained_crossing: Vec<Point>,
    pub street_edge: Point,
    /// Decorative verge plants removed where the fitted building or walks occupy their envelope.
    pub cleared_verges: Vec<Point>,
}

impl RegionalWorld {
    pub fn park_fieldhouse_access(&self, building: Point) -> Option<&ParkFieldhouseAccess> {
        self.civic.park_fieldhouses.get(&building)
    }

    pub fn park_fieldhouses(&self) -> impl Iterator<Item = &ParkFieldhouseAccess> {
        self.civic.park_fieldhouses.values()
    }

    pub fn park_fieldhouse_surface_at(&self, point: Point) -> Option<ParkFieldhouseSurface> {
        self.civic.park_surfaces.get(&point).copied()
    }

    pub(in crate::regional) fn fit_park_fieldhouses(&mut self) {
        for index in 0..self.settlement_tracts().len() {
            let tract = &self.settlement_tracts()[index];
            let fit = tract.park.as_ref().and_then(|park| {
                fit_park(self, tract.id, park, &tract.parcels, tract.road, |p| {
                    tract.tile(p)
                })
            });
            if let Some(fit) = fit {
                self.insert_park_fieldhouse(fit);
            }
        }
        for index in 0..self.urban_districts().len() {
            let district = &self.urban_districts()[index];
            let fit = district
                .parks()
                .filter_map(|park| {
                    fit_park(
                        self,
                        district.id,
                        park,
                        &district.parcels,
                        district.road,
                        |p| district.tile(p),
                    )
                })
                .min_by_key(Candidate::cost);
            if let Some(fit) = fit {
                self.insert_park_fieldhouse(fit);
            }
        }
    }

    fn insert_park_fieldhouse(&mut self, fit: Candidate) {
        self.urban_verges.clear_at(&fit.access.cleared_verges);
        for (p, _) in fit.site.tiles() {
            if let Some(surface) = fit.site.park_surface_at(p) {
                self.civic.park_surfaces.insert(p, surface);
            }
        }
        for &point in &fit.access.service_paving {
            self.civic
                .park_surfaces
                .insert(point, ParkFieldhouseSurface::Service);
        }
        self.civic.insert(fit.site);
        self.civic.park_fieldhouses.insert(fit.site.id, fit.access);
    }
}

struct Candidate {
    site: CivicSite,
    access: ParkFieldhouseAccess,
    trees: usize,
}

impl Candidate {
    fn cost(&self) -> (usize, usize, usize, usize, Point) {
        (
            self.trees,
            self.access.service_paving.len(),
            self.access.retained_crossing.len(),
            self.access.public_walk.len(),
            self.site.id,
        )
    }
}

fn fit_park(
    world: &RegionalWorld,
    district: Point,
    park: &NeighborhoodPark,
    parcels: &[TractParcel],
    road: [u32; 2],
    tile: impl Fn(Point) -> Option<TractTile>,
) -> Option<Candidate> {
    if park.frontages.len() < 3 {
        return None;
    }
    let pedestrian = |p| {
        matches!(tile(p), Some(TractTile::Sidewalk | TractTile::Path))
            && world.tile(p).terrain == Terrain::Pavement
            && !world.ground_detail_blocks_at(p)
    };
    let routes = walk_graph(park.entrances, pedestrian, |a, b| {
        grade(world, a)
            .zip(grade(world, b))
            .is_some_and(|(a, b)| a.abs_diff(b) <= 1)
    });
    let home = parcels
        .iter()
        .filter(|p| p.kind == TractParcelKind::Home && park.frontages.contains(&p.id))
        .filter(|p| p.approach.x.abs_diff(p.id.x) + p.approach.y.abs_diff(p.id.y) == 1)
        .filter_map(|p| {
            routes
                .get(&p.approach)
                .map(|&(length, _)| (length, p.id, p.approach))
        })
        .min()?;
    let mut neighborhood_walk = vec![home.1];
    neighborhood_walk.extend(to_gate(home.2, &routes));
    let mut sampled = HashMap::new();
    let mut ground = |p| {
        *sampled
            .entry(p)
            .or_insert_with(|| classify(world, p, road, parcels, &tile))
    };
    let mut best = None;
    for (&mouth, &(steps, _)) in &routes {
        if tile(mouth) != Some(TractTile::Sidewalk) {
            continue;
        }
        let mouth_grade = grade(world, mouth)?;
        for forward in CARDINAL {
            for front in 3..=6 {
                let lead = shift(mouth, forward, 1);
                if ground(lead).is_none_or(|(surface, z)| {
                    surface != Surface::Turf || z.abs_diff(mouth_grade) > 1
                }) {
                    continue;
                }
                // Try the larger court first. The compact floor fills shorter clear pads.
                for tier in [RecreationTier::Deep, RecreationTier::Compact] {
                    let site =
                        CivicSite::park_candidate(world.seed(), mouth, forward, front, tier, 1)?;
                    if !fits_pad(site, forward, front, mouth_grade, &mut ground) {
                        continue;
                    }
                    for mirror in [1, -1] {
                        let site = if mirror == 1 {
                            site
                        } else {
                            CivicSite::park_candidate(
                                world.seed(),
                                mouth,
                                forward,
                                front,
                                tier,
                                mirror,
                            )?
                        };
                        let Some(rear) = fit_rear(world, site, forward, &mut ground) else {
                            continue;
                        };
                        let footprint: BTreeSet<_> = site
                            .tiles()
                            .map(|(p, _)| p)
                            .chain(rear.paving.iter().copied())
                            .collect();
                        let foliage = world.urban_verges.intersecting(&footprint);
                        let trees = foliage.iter().filter(|p| p.kind.is_tree()).count();
                        let cost = (
                            trees,
                            rear.paving.len(),
                            rear.crossing.len(),
                            usize::from(steps) + front as usize + 1,
                            site.id,
                        );
                        if best.as_ref().is_some_and(|a: &Candidate| a.cost() <= cost) {
                            continue;
                        }
                        let mut public_walk = to_gate(mouth, &routes);
                        public_walk.reverse();
                        let park_gate = public_walk[0];
                        public_walk.extend((1..=front).map(|i| shift(mouth, forward, i)));
                        best = Some(Candidate {
                            site,
                            trees,
                            access: ParkFieldhouseAccess {
                                building: site.id,
                                district,
                                park: park.center,
                                park_gate,
                                sidewalk_mouth: mouth,
                                public_walk,
                                neighborhood_walk: neighborhood_walk.clone(),
                                rear_walk: rear.walk,
                                service_paving: rear.paving,
                                retained_crossing: rear.crossing,
                                street_edge: rear.street,
                                cleared_verges: foliage.into_iter().map(|p| p.at).collect(),
                            },
                        });
                    }
                }
            }
        }
    }
    best
}

fn fits_pad(
    site: CivicSite,
    forward: [i32; 2],
    depth: i32,
    mouth_grade: u16,
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) -> bool {
    let mut min = mouth_grade;
    let mut max = mouth_grade;
    if !site.park_reservation().all(|p| {
        let Some((Surface::Turf, elevation)) = ground(p) else {
            return false;
        };
        min = min.min(elevation);
        max = max.max(elevation);
        max - min <= 2
    }) {
        return false;
    }
    let mut previous = mouth_grade;
    for n in 1..=depth {
        let Some((_, elevation)) = ground(shift(site.access, forward, n)) else {
            return false;
        };
        if previous.abs_diff(elevation) > 1 {
            return false;
        }
        previous = elevation;
    }
    true
}

fn fit_rear(
    world: &RegionalWorld,
    site: CivicSite,
    forward: [i32; 2],
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) -> Option<RearAccess> {
    rear::fit(
        site.staff_entrance,
        forward,
        grade(world, site.staff_entrance)?,
        |p| {
            if site.tile(p).is_some() {
                None
            } else {
                ground(p)
            }
        },
    )
}

fn grade(world: &RegionalWorld, p: Point) -> Option<u16> {
    world.atlas().sample(p).map(|sample| sample.elevation_m)
}

fn classify(
    world: &RegionalWorld,
    p: Point,
    road: [u32; 2],
    parcels: &[TractParcel],
    tile: &impl Fn(Point) -> Option<TractTile>,
) -> Option<(Surface, u16)> {
    let sample = world.atlas().sample(p)?;
    if sample.water
        || world.neighborhood_park_at(p).is_some()
        || world.civic_site_at(p).is_some()
        || world.park_fieldhouse_surface_at(p).is_some()
        || world.parking_pavement_at(p)
        || world.urban_crossing_at(p).is_some()
        || world.ground_detail_blocks_at(p)
    {
        return None;
    }
    let ground = world.tile(p);
    if ground.feature.is_some() {
        return None;
    }
    let role = tile(p);
    let surface = match (ground.terrain, role) {
        (Terrain::Road, Some(TractTile::Street)) => Surface::Street,
        (Terrain::Road, _) if world.road_link_covers(road[0], road[1], p) => Surface::Street,
        (Terrain::Pavement, Some(TractTile::Sidewalk)) => Surface::Sidewalk,
        (Terrain::Grass, None | Some(TractTile::Lawn | TractTile::Meadow))
            if !matches!(
                sample.land_use,
                LandUse::Cropland | LandUse::Wetland | LandUse::Water
            ) && !parcels
                .iter()
                .any(|a| crate::regional::tract::site::within(p, a.min, a.max))
                && world.building_id_at(p).is_none() =>
        {
            Surface::Turf
        }
        _ => return None,
    };
    Some((surface, sample.elevation_m))
}

fn walk_graph(
    gates: [Point; 2],
    pedestrian: impl Fn(Point) -> bool,
    connected: impl Fn(Point, Point) -> bool,
) -> BTreeMap<Point, (u16, Point)> {
    let mut routes = BTreeMap::new();
    let mut queue = VecDeque::new();
    for gate in gates.into_iter().filter(|&p| pedestrian(p)) {
        routes.insert(gate, (0, gate));
        queue.push_back(gate);
    }
    while let Some(point) = queue.pop_front() {
        let distance = routes[&point].0 + 1;
        if distance > WALK_LIMIT {
            continue;
        }
        for next in CARDINAL.map(|axis| shift(point, axis, 1)) {
            if let std::collections::btree_map::Entry::Vacant(entry) = routes.entry(next)
                && pedestrian(next)
                && connected(point, next)
            {
                entry.insert((distance, point));
                queue.push_back(next);
            }
        }
    }
    routes
}

fn to_gate(mut point: Point, routes: &BTreeMap<Point, (u16, Point)>) -> Vec<Point> {
    let mut path = vec![point];
    while let Some(&(steps, prior)) = routes.get(&point) {
        if steps == 0 {
            break;
        }
        point = prior;
        path.push(point);
    }
    path
}

fn shift(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}
