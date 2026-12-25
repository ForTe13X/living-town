//! Works demand follows the public streets that reach a retained freight gateway.

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use crate::Point;

use super::{
    RegionalWorld,
    civic_access::{Contact, Reach, propagate, road_grade},
};
use crate::regional::industry::FreightApproach;

const LOCAL_LIMIT: u16 = 142;
const MAX_CURB_OFFSET: i32 = 24;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorksRoadConnection {
    pub industry_access: Point,
    pub gateway_contact: Point,
    pub street: Point,
    /// Length of the full route to the retained industrial access.
    pub metres: u16,
    /// Length of the local street trip, which controls zoning admission.
    pub local_metres: u16,
    /// From the frontage street to the industrial road access, inclusive.
    pub road_route: Vec<Point>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct WorksRoads(BTreeMap<u32, TownRoads>);

impl WorksRoads {
    pub(super) fn plan(world: &RegionalWorld) -> Self {
        Self::from_approaches(&world.industry.freight_approaches, |point| {
            road_grade(world, point)
        })
    }

    fn from_approaches(
        approaches: &[FreightApproach],
        road: impl Fn(Point) -> Option<u16> + Sync,
    ) -> Self {
        let mut towns = BTreeMap::<_, Vec<_>>::new();
        for approach in approaches {
            if let Some(route) = GatewayRoute::new(approach, &road) {
                towns.entry(approach.settlement).or_default().push(route);
            }
        }
        Self(
            towns
                .into_par_iter()
                .map(|(settlement, routes)| (settlement, TownRoads::new(routes, &road)))
                .collect(),
        )
    }

    pub(super) fn reaches(&self, settlement: u32, street: Point) -> bool {
        self.0
            .get(&settlement)
            .is_some_and(|town| town.reached.contains_key(&street))
    }

    pub(super) fn connection(&self, settlement: u32, street: Point) -> Option<WorksRoadConnection> {
        self.0.get(&settlement)?.connection(street)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TownRoads {
    reached: FxHashMap<Point, Reach>,
    routes: Vec<GatewayRoute>,
    /// Each source provides the rest of the route from its gateway contact.
    sources: BTreeMap<(Point, Point), (usize, usize)>,
}

impl TownRoads {
    fn new(mut routes: Vec<GatewayRoute>, road: impl Fn(Point) -> Option<u16>) -> Self {
        routes.sort_unstable_by(|a, b| a.points.cmp(&b.points));
        let mut sources = BTreeMap::<_, (usize, usize)>::new();
        for (index, route) in routes.iter().enumerate() {
            for offset in route.first_contact..route.end_contacts {
                let key = (route.industry_access(), route.points[offset]);
                let source = sources.entry(key).or_insert((index, offset));
                let remaining = route.points.len() - offset;
                let current_remaining = routes[source.0].points.len() - source.1;
                if remaining < current_remaining {
                    *source = (index, offset);
                }
            }
        }
        let contacts: Vec<_> = sources
            .keys()
            .map(|&(entrance, curb)| Contact {
                entrance,
                curb,
                approach: 0,
            })
            .collect();
        Self {
            reached: propagate(&contacts, LOCAL_LIMIT, road),
            routes,
            sources,
        }
    }

    fn connection(&self, street: Point) -> Option<WorksRoadConnection> {
        let mark = self.reached.get(&street)?;
        let mut contact = street;
        let mut road_route = vec![street];
        while self.reached[&contact].toward != contact {
            contact = self.reached[&contact].toward;
            road_route.push(contact);
        }
        let (route, offset) = self.sources[&(mark.entrance, contact)];
        road_route.extend_from_slice(&self.routes[route].points[offset + 1..]);
        Some(WorksRoadConnection {
            industry_access: mark.entrance,
            gateway_contact: contact,
            street,
            metres: u16::try_from(road_route.len() - 1).ok()?,
            local_metres: mark.metres,
            road_route,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct GatewayRoute {
    points: Vec<Point>,
    first_contact: usize,
    end_contacts: usize,
}

impl GatewayRoute {
    fn new(approach: &FreightApproach, road: impl Fn(Point) -> Option<u16>) -> Option<Self> {
        let end_contacts = approach.town_contacts;
        if end_contacts == 0 || end_contacts > approach.centerline.len() {
            return None;
        }
        let mut points = approach.centerline.clone();
        let last = *points.last()?;
        let access = approach.industry_access;
        let dx = access.x - last.x;
        let dy = access.y - last.y;
        let offset = dx.abs() + dy.abs();
        if (dx != 0 && dy != 0) || offset > MAX_CURB_OFFSET {
            return None;
        }
        points.extend(
            (1..=offset).map(|n| Point::new(last.x + dx.signum() * n, last.y + dy.signum() * n)),
        );

        // A break in the retained route cuts off earlier town sources. Only a
        // continuous suffix can spread demand from the real industrial access.
        let mut previous = road(access)?;
        let mut first_contact = points.len() - 1;
        for (index, pair) in points.windows(2).enumerate().rev() {
            let a = pair[0];
            let b = pair[1];
            if a.x.abs_diff(b.x) + a.y.abs_diff(b.y) != 1 {
                break;
            }
            let Some(grade) = road(a) else { break };
            if grade.abs_diff(previous) > 1 {
                break;
            }
            previous = grade;
            first_contact = index;
        }
        (first_contact < end_contacts).then_some(Self {
            points,
            first_contact,
            end_contacts,
        })
    }

    fn industry_access(&self) -> Point {
        self.points[self.points.len() - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approach(settlement: u32, end: i32, town_contacts: usize) -> FreightApproach {
        FreightApproach {
            settlement,
            industry_access: Point::new(end, -1),
            centerline: (0..=end).map(|x| Point::new(x, 0)).collect(),
            town_contacts,
        }
    }

    #[test]
    fn gateway_reach_follows_the_junction_and_reconstructs_the_industrial_curb() {
        let contact = Point::new(12, 0);
        let street = Point::new(28, 2);
        let roads = WorksRoads::from_approaches(&[approach(1, 30, 13)], |p| match (p.x, p.y) {
            (0..=30, 0) | (16, 1) | (0..=32, 2) | (30, -1) => Some(30),
            (4, 1) => Some(34),
            _ => None,
        });
        let route = roads.connection(1, street).unwrap();
        assert_eq!(route.street, street);
        assert_eq!(route.gateway_contact, contact);
        assert_eq!(route.industry_access, Point::new(30, -1));
        assert_eq!(route.local_metres, 18);
        assert_eq!(route.metres, 37);
        assert_eq!(route.road_route[usize::from(route.local_metres)], contact);
        assert_eq!(route.road_route.last(), Some(&route.industry_access));
        assert!(!roads.reaches(2, street));
        assert!(!roads.reaches(1, Point::new(4, 1)));
    }

    #[test]
    fn disconnected_or_steep_corridor_cannot_admit_town_frontage() {
        let street = Point::new(8, 0);
        for broken in [None, Some(34)] {
            let roads = WorksRoads::from_approaches(&[approach(1, 30, 13)], |p| match (p.x, p.y) {
                (18, 0) => broken,
                (0..=30, 0) | (30, -1) => Some(30),
                _ => None,
            });
            assert!(!roads.reaches(1, street));
        }
        let mut jumped = approach(1, 30, 13);
        jumped.centerline.remove(18);
        let roads = WorksRoads::from_approaches(&[jumped], |_| Some(30));
        assert!(!roads.reaches(1, street));
    }

    #[test]
    fn local_budget_ignores_freight_leg_and_equal_sites_have_stable_priority() {
        let a = approach(1, 40, 1);
        let b = approach(1, 30, 1);
        let road = |p: Point| match (p.x, p.y) {
            (0..=40, 0) | (0, 1..=143) | (30 | 40, -1) => Some(30),
            _ => None,
        };
        let street = Point::new(0, 142);
        let forwards = WorksRoads::from_approaches(&[a, b], road);
        let reverse = WorksRoads::from_approaches(&[approach(1, 30, 1), approach(1, 40, 1)], road);
        let connection = forwards.connection(1, street).unwrap();
        assert_eq!(connection.industry_access, Point::new(30, -1));
        assert_eq!(connection.local_metres, 142);
        assert_eq!(connection.metres, 173);
        assert_eq!(reverse.connection(1, street), Some(connection));
        assert!(!forwards.reaches(1, Point::new(0, 143)));
    }
}
