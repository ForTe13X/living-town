//! Finite preserves freight between a fitted packer and a working grocer.

mod fit;
mod road;

use rustc_hash::FxHashSet;
use std::collections::{BTreeMap, BTreeSet};

use crate::{BuildingPlan, Point, PropRole, PropSlot};

use super::{
    CompoundGroceryDelivery, CompoundGroceryFixture, IndustrialSite, RegionalWorld,
    compound_grocery::distance,
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PreservesMarket {
    pub converter: Point,
    pub factory: Point,
    pub grocer: Point,
    /// Signed player dispatch contact inside the factory's existing loading door.
    pub dispatch: Point,
    pub receiver: CompoundGroceryFixture,
    pub sales: CompoundGroceryFixture,
    /// From the existing factory parking head to the grocery's certified road pose.
    pub road: Vec<Point>,
    pub delivery: CompoundGroceryDelivery,
    /// Van cargo contact to the dry receiving stand through the existing rear door.
    pub receiving: Vec<Point>,
    /// Dry receiving stand to the sales stand via the existing stockroom door.
    pub replenishment: Vec<Point>,
    /// Existing public door to the new shelf's customer stand.
    pub public: Vec<Point>,
}

impl PreservesMarket {
    pub const CASE_CAPACITY: u16 = 2;
    pub const SHELF_CAPACITY: u16 = 6;
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct PreservesMarketAtlas {
    by_factory: BTreeMap<Point, PreservesMarket>,
    by_address: BTreeMap<Point, Point>,
    fixtures: FxHashSet<Point>,
}

impl RegionalWorld {
    pub fn preserves_market(&self, id: Point) -> Option<&PreservesMarket> {
        self.preserves_markets
            .by_address
            .get(&id)
            .and_then(|factory| self.preserves_markets.by_factory.get(factory))
    }

    pub fn preserves_markets(&self) -> impl Iterator<Item = &PreservesMarket> {
        self.preserves_markets.by_factory.values()
    }
}

impl PreservesMarketAtlas {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let plants: Vec<_> = world.corrugated_links().collect();
        if plants.is_empty() {
            return atlas;
        }

        let grocers: BTreeSet<_> = world
            .highstreet_compounds()
            .chain(world.tract_compounds())
            .map(|site| site.produce.entrance)
            .collect();
        use rayon::prelude::*;
        let eligible_plans: Vec<_> = world
            .freight_customers()
            .filter(|plan| grocers.contains(&plan.id))
            .filter(|plan| {
                plants
                    .iter()
                    .any(|plant| distance(plant.factory, plan.id) <= road::MAX_METRES)
            })
            .collect();
        let candidates: Vec<_> = eligible_plans
            .par_iter()
            .filter_map(|&plan| Some((plan.id, fit::grocery(world, plan)?)))
            .collect();
        let industry: BTreeMap<_, _> = world
            .industrial_sites()
            .iter()
            .map(|site| (site.id, site))
            .collect();

        for plant in plants {
            let Some(&factory) = industry.get(&plant.factory) else {
                continue;
            };
            let Some(dispatch) = factory_dispatch(world, factory, plant.packing.stand) else {
                continue;
            };
            let Some(exit) = road::factory_exit(world, factory, &plant.truck_route) else {
                continue;
            };
            let Some(&gateway) = exit.last() else {
                continue;
            };
            let mut eligible: Vec<_> = candidates
                .iter()
                .filter(|(grocer, _)| !atlas.by_address.contains_key(grocer))
                .filter_map(|(grocer, fit)| {
                    let inlet = fit.delivery.route.first()?.point;
                    let separation = distance(gateway, inlet);
                    (separation <= road::MAX_METRES).then_some((separation, *grocer, inlet, fit))
                })
                .collect();
            eligible.sort_unstable_by_key(|&(separation, grocer, _, _)| (separation, grocer));
            for (_, grocer, inlet, fit) in eligible {
                let Some(route) = road::connect(world, &exit, inlet) else {
                    continue;
                };
                let market = PreservesMarket {
                    converter: plant.converter,
                    factory: plant.factory,
                    grocer,
                    dispatch,
                    receiver: fit.receiver,
                    sales: fit.sales,
                    road: route,
                    delivery: fit.delivery.clone(),
                    receiving: fit.receiving.clone(),
                    replenishment: fit.replenishment.clone(),
                    public: fit.public.clone(),
                };
                for address in [market.converter, market.factory, market.grocer] {
                    atlas.by_address.insert(address, market.factory);
                }
                atlas
                    .fixtures
                    .extend([market.receiver.point, market.sales.point]);
                atlas.by_factory.insert(market.factory, market);
                break;
            }
        }
        atlas
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        self.fixtures.contains(&point)
    }

    pub(super) fn furnish(&self, plan: &mut BuildingPlan) {
        let Some(market) = self
            .by_address
            .get(&plan.id)
            .and_then(|factory| self.by_factory.get(factory))
            .filter(|market| market.grocer == plan.id)
        else {
            return;
        };
        let Some(grade) = plan
            .resolved_storeys
            .as_mut()
            .and_then(|interior| interior.floors.iter_mut().find(|floor| floor.level == 0))
        else {
            return;
        };
        let slots = [
            PropSlot {
                point: market.receiver.point,
                facing: market.receiver.facing,
                role: PropRole::MachineFrame,
            },
            PropSlot {
                point: market.sales.point,
                facing: market.sales.facing,
                role: PropRole::Shelf,
            },
        ];
        plan.props.extend(slots);
        grade.props.extend(slots);
    }
}

fn factory_dispatch(world: &RegionalWorld, site: &IndustrialSite, packing: Point) -> Option<Point> {
    let building = world
        .buildings_in_chunk(site.id.chunk())
        .into_iter()
        .find(|plan| plan.id == site.id)?;
    let grade = building.resolved_storeys.as_ref()?.floor(0)?;
    fit::dispatch(grade, site.loading_door, site.forward, packing)
}
