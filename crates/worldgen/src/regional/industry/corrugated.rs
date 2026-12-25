//! Local case freight along an existing industrial gateway.

use crate::{IndustryKind, Point, Terrain};

use super::IndustryAtlas;
use crate::regional::{FactorySector, GrainStation, IndustrialSite, IndustryTile, RegionalWorld};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CorrugatedTier {
    Compact,
    Extended,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CorrugatedLink {
    pub converter: Point,
    pub factory: Point,
    pub intake: GrainStation,
    /// Guarded line with a 3 by 6 metre occupied grade footprint.
    pub line: GrainStation,
    pub dispatch: GrainStation,
    pub trim: GrainStation,
    pub receiver: GrainStation,
    pub packing: GrainStation,
    /// The original factory's retained finished-preserves shelf.
    pub preserves: Point,
    /// The line's local positive Z axis. Its positive X axis faces the operator.
    pub line_inward: [i32; 2],
    pub tier: CorrugatedTier,
    /// One-way loaded path from converter parking to the factory loading yard.
    pub truck_route: Vec<Point>,
}

impl RegionalWorld {
    pub fn corrugated_link(&self, id: Point) -> Option<&CorrugatedLink> {
        let origin = self
            .industry
            .carton_customers
            .get(&id)
            .copied()
            .unwrap_or(id);
        self.industry.corrugated.get(&origin)
    }

    pub fn corrugated_links(&self) -> impl Iterator<Item = &CorrugatedLink> {
        self.industry.corrugated.values()
    }
}

impl IndustryAtlas {
    pub(super) fn fit_corrugated_links(
        &mut self,
        world: &RegionalWorld,
        gateway: &[(usize, usize)],
        road: &[Point],
    ) {
        let mut candidates = Vec::new();
        for &(converter, origin_road) in gateway {
            if self.sites[converter].kind != IndustryKind::Warehouse {
                continue;
            }
            for &(factory, receiver_road) in gateway {
                if self.sites[factory].factory == Some(FactorySector::FoodProcessing) {
                    candidates.push((
                        origin_road.abs_diff(receiver_road),
                        converter,
                        origin_road,
                        factory,
                        receiver_road,
                    ));
                }
            }
        }
        candidates.sort_unstable();

        for (_, converter, origin_road, factory, receiver_road) in candidates {
            let (source, customer) = (self.sites[converter], self.sites[factory]);
            if self.corrugated.contains_key(&source.id)
                || self.carton_customers.contains_key(&customer.id)
            {
                continue;
            }
            let Some(truck_route) =
                route(world, road, source, origin_road, customer, receiver_road)
            else {
                continue;
            };
            let Some(converter_fit) = source.fit_corrugated() else {
                continue;
            };
            let Some(packing_fit) = customer.fit_corrugated_packing(converter_fit.tier) else {
                continue;
            };
            self.sites[converter] = converter_fit.site;
            self.sites[factory] = packing_fit.site;
            self.carton_customers.insert(customer.id, source.id);
            self.corrugated.insert(
                source.id,
                CorrugatedLink {
                    converter: source.id,
                    factory: customer.id,
                    intake: converter_fit.intake,
                    line: converter_fit.line,
                    dispatch: converter_fit.dispatch,
                    trim: converter_fit.trim,
                    receiver: packing_fit.receiver,
                    packing: packing_fit.packing,
                    preserves: packing_fit.preserves,
                    line_inward: source.forward,
                    tier: converter_fit.tier,
                    truck_route,
                },
            );
        }
    }
}

fn route(
    world: &RegionalWorld,
    road: &[Point],
    source: IndustrialSite,
    source_road: usize,
    receiver: IndustrialSite,
    receiver_road: usize,
) -> Option<Vec<Point>> {
    let mut road = road[source_road.min(receiver_road)..=source_road.max(receiver_road)].to_vec();
    if source_road > receiver_road {
        road.reverse();
    }
    if !road.iter().all(|&p| world.tile(p).terrain == Terrain::Road) {
        return None;
    }
    let mut start = approach(world, source, *road.first()?)?;
    let end = approach(world, receiver, *road.last()?)?;
    start.reverse();
    start.extend(road.into_iter().skip(1));
    start.extend(end.into_iter().skip(1));
    crate::regional::feed_mills::site::valid_grade(world, &start).then_some(start)
}

fn approach(world: &RegionalWorld, site: IndustrialSite, road: Point) -> Option<Vec<Point>> {
    let route = site.corrugated_drive(road);
    let valid = |p| {
        matches!(site.tile(p), Some(IndustryTile::Drive | IndustryTile::Yard))
            || world.tile(p).terrain == Terrain::Road
    };
    route
        .windows(2)
        .all(|step| {
            let [a, b] = [step[0], step[1]];
            let left = [b.y - a.y, a.x - b.x];
            [a, b].into_iter().all(|p| {
                (-1..=1)
                    .all(|offset| valid(Point::new(p.x + left[0] * offset, p.y + left[1] * offset)))
            })
        })
        .then_some(route)
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests;
