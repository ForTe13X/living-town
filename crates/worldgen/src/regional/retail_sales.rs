//! Admit display shelves on the signed public floor of an ordinary shop.
use super::{
    RETAIL_SALES_REGION_GENERATOR_VERSION, RegionalWorld,
    STREET_SHOP_SALES_REGION_GENERATOR_VERSION, ShopGoods,
};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};
use std::collections::BTreeSet;

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const SALES: FloorCellKind = FloorCellKind::Room(RoomKind::Retail);

#[derive(Debug, Eq, PartialEq)]
pub struct RetailSalesShelves {
    pub goods: ShopGoods,
    pub slots: Vec<PropSlot>,
    /// Publicly accessible shelves fitted away from the perimeter.
    pub islands: Vec<Point>,
}

impl RegionalWorld {
    pub fn retail_sales_shelves(
        &self,
        plan: &BuildingPlan,
        grade: &FloorPlan,
    ) -> Option<RetailSalesShelves> {
        if self.version() < RETAIL_SALES_REGION_GENERATOR_VERSION
            || grade.level != 0
            || plan.kind != BuildingKind::Shop
            || plan.is_pottery_shop()
            || self.compound_for_building(plan.id).is_some()
        {
            return None;
        }
        let door = self
            .shop_access_at(plan.id)
            .map_or(plan.door, |access| access.shop_entrance);
        let occupied: BTreeSet<_> = grade.props.iter().map(|slot| slot.point).collect();
        let available = |point| grade.cell(point) == Some(SALES) && !occupied.contains(&point);
        let open_edge = |a, b| {
            !matches!(
                grade.edge_between(a, b).map(|edge| edge.kind),
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
            )
        };
        let mut reached = BTreeSet::from([door]);
        let mut pending = vec![door];
        while let Some(p) = pending.pop() {
            for (dx, dy) in DIRECTIONS {
                let next = Point::new(p.x + dx, p.y + dy);
                if available(next) && open_edge(p, next) && reached.insert(next) {
                    pending.push(next);
                }
            }
        }
        let slots: Vec<_> = grade
            .props
            .iter()
            .copied()
            .filter(|slot| {
                let Some(&(dx, dy)) = DIRECTIONS.get(usize::from(slot.facing)) else {
                    return false;
                };
                let stand = Point::new(slot.point.x + dx, slot.point.y + dy);
                slot.role == PropRole::Shelf
                    && grade.cell(slot.point) == Some(SALES)
                    && reached.contains(&stand)
                    && available(stand)
                    && grade.edge_between(slot.point, stand).is_none()
            })
            .collect();
        let lot = (self.version() >= STREET_SHOP_SALES_REGION_GENERATOR_VERSION)
            .then(|| self.lot_at(plan.door, self.atlas.sample(plan.door)?.settlement?))
            .flatten()
            .filter(|lot| lot.door == plan.door);
        (!slots.is_empty()).then(|| RetailSalesShelves {
            goods: ShopGoods::at_version(self.seed(), plan.id, self.version()),
            islands: slots
                .iter()
                .filter(|slot| lot.is_some_and(|lot| lot.street_shop_display_island(slot.point)))
                .map(|slot| slot.point)
                .collect(),
            slots,
        })
    }
}
