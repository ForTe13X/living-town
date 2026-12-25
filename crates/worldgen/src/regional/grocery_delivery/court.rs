//! Plan a turning court on retained paving, then record its shared sidewalk.
use super::{
    BETWEEN_SAMPLES, CLEARANCE, CompoundGroceryDelivery, GroceryDeliveryKind, RegionalWorld,
    fit_access, project, segment_poses, side_access,
};
use crate::{Point, Terrain};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GroceryCourtSurface {
    /// Private hardstand at the signed cargo contact and path to the rear door.
    Apron,
    /// Retained private pavement used to reach the hardstand.
    Drive,
    /// Shared pavement on the existing public sidewalk.
    Crossing,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GroceryServiceCourt {
    pub shop: Point,
    pub delivery: CompoundGroceryDelivery,
    pub sidewalk: Point,
    /// Direction from the rear yard toward the side street.
    pub outward: [i32; 2],
    pub surfaces: Vec<(Point, GroceryCourtSurface)>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(in crate::regional) struct GroceryCourtAtlas {
    sites: BTreeMap<Point, GroceryServiceCourt>,
    surfaces: BTreeMap<Point, (Point, GroceryCourtSurface)>,
}

impl RegionalWorld {
    pub fn grocery_service_court(&self, shop: Point) -> Option<&GroceryServiceCourt> {
        self.grocery_service_courts.sites.get(&shop)
    }

    pub fn grocery_service_courts(&self) -> impl Iterator<Item = &GroceryServiceCourt> {
        self.grocery_service_courts.sites.values()
    }

    pub fn grocery_service_court_at(
        &self,
        point: Point,
    ) -> Option<(&GroceryServiceCourt, GroceryCourtSurface)> {
        let &(shop, surface) = self.grocery_service_courts.surfaces.get(&point)?;
        Some((self.grocery_service_court(shop)?, surface))
    }
}

impl GroceryCourtAtlas {
    pub(in crate::regional) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let compounds: Vec<_> = world.highstreet_compounds().collect();
        let candidates: Vec<GroceryServiceCourt> = compounds
            .into_par_iter()
            .filter_map(|compound| {
                let shop = compound.produce.entrance;
                let side = compound
                    .side_receiving
                    .as_ref()
                    .filter(|side| side.receiving_door == compound.produce.receiving)?;
                let plan = world
                    .buildings_in_chunk(shop.chunk())
                    .into_iter()
                    .find(|plan| plan.id == shop)?;
                let grocery = plan
                    .resolved_storeys
                    .as_deref()
                    .and_then(|stack| stack.floor(0))
                    .and_then(|floor| world.compound_grocery(&plan, floor))?;
                // A previously usable bay keeps the same route.
                if world.compound_grocery_delivery(&plan, &grocery).is_some() {
                    return None;
                }
                let mut access = side_access(compound, grocery.rear_door)?;
                let datum = world.atlas().sample(grocery.receiving_route[0])?;
                access.kind = GroceryDeliveryKind::ServiceCourt;
                let mut delivery =
                    fit_access(world, compound, &grocery, datum.elevation_m, access)?;
                let apron: BTreeSet<_> = delivery
                    .bay_cells
                    .iter()
                    .copied()
                    .chain(
                        delivery
                            .unload_route
                            .iter()
                            .copied()
                            .take_while(|&p| p != grocery.rear_door),
                    )
                    .collect();
                let drive: BTreeSet<_> = delivery.route[..=delivery.bay_index]
                    .windows(2)
                    .flat_map(|edge| segment_poses(edge[0], edge[1]))
                    .flat_map(|pose| pose.tiles(CLEARANCE + BETWEEN_SAMPLES))
                    .filter(|&p| world.tile(p).terrain == Terrain::Pavement)
                    .chain(apron.iter().copied())
                    .collect();
                let surfaces: Vec<_> = drive
                    .into_iter()
                    .map(|point| {
                        let surface = match project(side.sidewalk, point, access.outward) {
                            0 | 1 => GroceryCourtSurface::Crossing,
                            _ if apron.contains(&point) => GroceryCourtSurface::Apron,
                            _ => GroceryCourtSurface::Drive,
                        };
                        (point, surface)
                    })
                    .collect();
                delivery.crossing = surfaces
                    .iter()
                    .filter_map(|&(p, surface)| {
                        (surface == GroceryCourtSurface::Crossing).then_some(p)
                    })
                    .collect();
                if delivery.crossing.is_empty() {
                    return None;
                }
                Some(GroceryServiceCourt {
                    shop,
                    delivery,
                    sidewalk: side.sidewalk,
                    outward: access.outward,
                    surfaces,
                })
            })
            .collect();
        let mut atlas = Self::default();
        for site in candidates {
            if site
                .surfaces
                .iter()
                .any(|(p, _)| atlas.surfaces.contains_key(p))
            {
                continue;
            }
            let shop = site.shop;
            atlas.surfaces.extend(
                site.surfaces
                    .iter()
                    .map(|&(point, surface)| (point, (shop, surface))),
            );
            atlas.sites.insert(shop, site);
        }
        atlas
    }
}
