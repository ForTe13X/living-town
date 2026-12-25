//! Bounded civic demand along the public roads that serve real venue entrances.
use crate::{Point, Terrain, district::Ground};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
};

use super::super::{
    RegionalWorld, TractParcel, TractTile, distance, distance_squared, uses_regional_corridor,
};

pub(in crate::regional) const CIVIC_WALK_LIMIT: u16 = 150;
const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CivicRoadConnection {
    pub entrance: Point,
    /// Signed road centreline on the frontage side of the queried parcel.
    pub street: Point,
    /// From the institution's public door to the frontage road, including its approach.
    pub metres: u16,
    /// From the frontage road to the institution's road curb, inclusive.
    pub road_route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Contact {
    pub(super) entrance: Point,
    pub(super) curb: Point,
    pub(super) approach: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Reach {
    pub(super) metres: u16,
    pub(super) entrance: Point,
    pub(super) toward: Point,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct CivicRoads(BTreeMap<u32, FxHashMap<Point, Reach>>);

impl CivicRoads {
    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let mut sources = BTreeMap::<u32, Vec<Contact>>::new();
        for site in world.civic_sites() {
            if let Some(town) = civic_owner(world, site.access) {
                let approach = distance(site.id, site.access) as u16;
                sources.entry(town.id).or_default().push(Contact {
                    entrance: site.id,
                    curb: site.access,
                    approach,
                });
            }
        }
        for campus in world.medical_campuses() {
            for approach in campus
                .approaches
                .iter()
                .filter(|a| !a.receiving && a.door == campus.entrance)
            {
                if let Some(contact) = signed(campus.entrance, &approach.points) {
                    sources
                        .entry(campus.serving_settlement)
                        .or_default()
                        .push(contact);
                }
            }
        }
        let hospitals: BTreeSet<_> = world.hospitals().map(|p| p.id).collect();
        let mut add_parcels =
            |town, parcels: &[TractParcel], tile: &dyn Fn(Point) -> Option<TractTile>| {
                for parcel in parcels {
                    let Some(plan) = parcel.plan_ref() else {
                        continue;
                    };
                    if plan.civic_venue().is_none() && !hospitals.contains(&plan.id) {
                        continue;
                    }
                    let door = plan.door;
                    let recorded = world
                        .bank_branch(door)
                        .map(|a| a.street_to_door.as_slice())
                        .or_else(|| {
                            world
                                .urban_cinema_access(door)
                                .map(|a| a.street_to_door.as_slice())
                        })
                        .or_else(|| {
                            world
                                .twin_cinema_access()
                                .filter(|a| a.entrance == door)
                                .map(|a| a.street_to_door.as_slice())
                        });
                    let contact = match recorded {
                        Some(path) => signed(door, path),
                        None => straight(door, parcel.forward, tile),
                    };
                    if let Some(contact) = contact {
                        sources.entry(town).or_default().push(contact);
                    }
                }
            };
        for tract in world.settlement_tracts() {
            add_parcels(tract.settlement, &tract.parcels, &|p| tract.tile(p));
        }
        for district in world.urban_districts() {
            add_parcels(district.settlement, &district.parcels, &|p| {
                district.tile(p)
            });
        }

        // Capture the road surface before land uses and frontage services are fitted.
        // No subsequent zoning query depends on an evolving overlay or its cache.
        Self(
            sources
                .into_par_iter()
                .map(|(town, contacts)| {
                    let reached = propagate(&contacts, CIVIC_WALK_LIMIT, |p| road_grade(world, p));
                    (town, reached)
                })
                .collect(),
        )
    }

    pub(super) fn reaches(&self, settlement: u32, street: Point) -> bool {
        self.0
            .get(&settlement)
            .is_some_and(|nodes| nodes.contains_key(&street))
    }

    pub(super) fn connection(&self, settlement: u32, street: Point) -> Option<CivicRoadConnection> {
        let nodes = self.0.get(&settlement)?;
        let mark = nodes.get(&street)?;
        let mut road_route = vec![street];
        let mut here = street;
        while nodes[&here].toward != here {
            here = nodes[&here].toward;
            road_route.push(here);
        }
        Some(CivicRoadConnection {
            entrance: mark.entrance,
            street,
            metres: mark.metres,
            road_route,
        })
    }
}

pub(in crate::regional) fn civic_owner(
    world: &RegionalWorld,
    access: Point,
) -> Option<crate::region::Settlement> {
    world
        .atlas
        .settlements()
        .iter()
        .copied()
        .min_by_key(|site| (distance_squared(site.center, access), site.id))
}

fn signed(door: Point, path: &[Point]) -> Option<Contact> {
    let curb = *path.first()?;
    let approach = u16::try_from(path.len().checked_sub(1)?).ok()?;
    (*path.last()? == door && path.windows(2).all(|p| distance(p[0], p[1]) == 1)).then_some(
        Contact {
            entrance: door,
            curb,
            approach,
        },
    )
}

fn straight(
    door: Point,
    [dx, dy]: [i32; 2],
    tile: impl Fn(Point) -> Option<TractTile>,
) -> Option<Contact> {
    for step in 1..=48 {
        let curb = Point::new(door.x - dx * step, door.y - dy * step);
        match tile(curb)? {
            TractTile::Sidewalk | TractTile::Path => (),
            TractTile::Street => {
                return Some(Contact {
                    entrance: door,
                    curb,
                    approach: step as u16,
                });
            }
            _ => return None,
        }
    }
    None
}

pub(super) fn road_grade(world: &RegionalWorld, point: Point) -> Option<u16> {
    let sample = world.atlas.sample(point)?;
    let level = sample.elevation_m;
    let painted = world
        .site_tile(point, level)
        .unwrap_or_else(|| world.compose(point, sample, None));
    if painted.feature.is_some() || !matches!(painted.terrain, Terrain::Road | Terrain::Bridge) {
        return None;
    }
    let public = uses_regional_corridor(world.stitched.as_ref(), point, sample)
        || sample.settlement.is_none() && world.atlas.county_road(point)
        || world
            .county_joins
            .as_ref()
            .is_some_and(|joins| joins.covers(point))
        || sample.settlement.is_some_and(|town| {
            let district = world.district(town);
            district.ground(district.block_at(point), point) == Ground::Street
        })
        || [
            world.tracts.tile(point, level),
            world.urban.tile(point, level),
        ]
        .into_iter()
        .flatten()
        .any(|tile| tile.terrain == Terrain::Road);
    public.then_some(level)
}

pub(super) fn propagate(
    contacts: &[Contact],
    limit: u16,
    road: impl Fn(Point) -> Option<u16>,
) -> FxHashMap<Point, Reach> {
    let mut grades = FxHashMap::default();
    let mut height = |p| *grades.entry(p).or_insert_with(|| road(p));
    let mut pending = BinaryHeap::new();
    let mut reached = FxHashMap::default();
    for contact in contacts {
        if contact.approach <= limit
            && let Some(grade) = height(contact.curb)
        {
            pending.push(Reverse((
                contact.approach,
                contact.entrance,
                contact.curb,
                contact.curb,
                grade,
            )));
        }
    }
    while let Some(Reverse((metres, entrance, point, toward, grade))) = pending.pop() {
        if let std::collections::hash_map::Entry::Vacant(entry) = reached.entry(point) {
            entry.insert(Reach {
                metres,
                entrance,
                toward,
            });
        } else {
            continue;
        }
        if metres == limit {
            continue;
        }
        for (dx, dy) in DIRECTIONS {
            let next = Point::new(point.x + dx, point.y + dy);
            if !reached.contains_key(&next)
                && let Some(next_grade) = height(next)
                && next_grade.abs_diff(grade) <= 1
            {
                pending.push(Reverse((metres + 1, entrance, next, point, next_grade)));
            }
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_parallel_frontages_only_through_the_junction_within_the_walk_budget() {
        let contact = Contact {
            entrance: Point::new(0, -2),
            curb: Point::new(0, 0),
            approach: 2,
        };
        let road = |p: Point| match (p.x, p.y) {
            (0..=12, 0) | (0..=12, 3) | (8, 1..=2) => Some(40),
            (9, 1..=2) => Some(45),
            _ => None,
        };
        let reach = propagate(&[contact], 14, road);
        assert_eq!(reach[&Point::new(7, 3)].metres, 14);
        assert!(!reach.contains_key(&Point::new(0, 3)));
        assert!(!reach.contains_key(&Point::new(9, 1)));
        assert_eq!(reach[&Point::new(6, 0)].metres, 8);
        let other = Contact {
            entrance: Point::new(12, -2),
            curb: Point::new(12, 0),
            approach: 2,
        };
        assert_eq!(
            propagate(&[contact, other], 14, road),
            propagate(&[other, contact], 14, road)
        );
    }
}
