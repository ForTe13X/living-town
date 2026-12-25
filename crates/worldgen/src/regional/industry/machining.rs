//! A machine shop shares a retained road approach with its steel stockist.
use super::{IndustryAtlas, Point, RegionalWorld};
use crate::IndustryKind;
use crate::regional::FactorySector;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MachineShopFreight {
    pub shop: Point,
    pub warehouse: Point,
    pub raw_stock: Point,
    pub receiving: Point,
    pub dispatch: Point,
    pub finished_stock: Point,
    /// Aisle approaches to the loading doors and the road distance between them.
    pub route_metres: u32,
    /// Contiguous road centerline from the stockist toward the machine shop.
    pub road: Vec<Point>,
}

impl RegionalWorld {
    pub fn machine_shop_freight(&self, shop: Point) -> Option<&MachineShopFreight> {
        self.industry.machining.get(&shop)
    }

    pub fn machine_shop_freights(&self) -> impl Iterator<Item = &MachineShopFreight> {
        self.industry.machining.values()
    }
}

impl IndustryAtlas {
    pub(super) fn fit_machine_shops(&mut self, gateway: &[(usize, usize)], road: &[Point]) {
        let pairs = gateway.iter().flat_map(|&(a, aa)| {
            gateway
                .iter()
                .map(move |&(b, bb)| (aa.abs_diff(bb), a, aa, b, bb))
        });
        let Some((_, shop_index, shop_road, warehouse_index, warehouse_road)) = pairs
            .filter(|&(_, a, _, b, _)| {
                let shop = self.sites[a];
                let warehouse = self.sites[b];
                shop.kind == IndustryKind::Fabrication
                    && shop.factory.is_none()
                    && warehouse.kind == IndustryKind::Warehouse
            })
            .min()
        else {
            return;
        };

        let warehouse = self.sites[warehouse_index];
        let mut shop = self.sites[shop_index];
        shop.factory = Some(FactorySector::Metalworking);
        shop.fit_workcells();
        let Some([receiving, dispatch]) = shop.machine_shop_shelf_contacts() else {
            return;
        };
        let Some([raw_stock, finished_stock]) = warehouse.machine_shop_shelf_contacts() else {
            return;
        };
        let lo = shop_road.min(warehouse_road);
        let hi = shop_road.max(warehouse_road);
        let mut road = road[lo..=hi].to_vec();
        if warehouse_road > shop_road {
            road.reverse();
        }
        let (Some(&road_start), Some(&road_end)) = (road.first(), road.last()) else {
            return;
        };
        let route_metres = road
            .windows(2)
            .map(|edge| metres(edge[0], edge[1]))
            .sum::<u32>()
            + metres(road_start, warehouse.access)
            + metres(road_end, shop.access)
            + metres(shop.access, shop.loading_door)
            + metres(warehouse.access, warehouse.loading_door);
        self.sites[shop_index] = shop;
        self.sites[warehouse_index].mark_steel_stockist();
        self.machining.insert(
            shop.id,
            MachineShopFreight {
                shop: shop.id,
                warehouse: warehouse.id,
                raw_stock,
                receiving,
                dispatch,
                finished_stock,
                route_metres,
                road,
            },
        );
    }
}

fn metres(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
