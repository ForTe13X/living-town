//! A staffed shop fulfils orders from its business inventory at the till.
//! Loose items on the floor keep their individual custody, freight and
//! crafting history. A large grocery may also support a prepared meal stand.
use super::*;
use worldgen::{BuildingKind, BuildingPlan, PropRole, RoomKind, regional::ShopGoods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SalesDesk {
    pub fixture: Point,
    pub customer: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopProgram {
    pub site: Point,
    pub checkout: Option<SalesDesk>,
    pub goods: ShopGoods,
    pub food: Option<SalesDesk>,
}

impl ShopProgram {
    pub fn role(self) -> FacilityRole {
        match self.goods {
            ShopGoods::Groceries => FacilityRole::Grocery,
            ShopGoods::Clothing => FacilityRole::ClothingShop,
            ShopGoods::Books => FacilityRole::Bookshop,
            ShopGoods::Hardware => FacilityRole::HardwareStore,
        }
    }

    pub(crate) fn business(self, world: &Sandbox) -> Establishment {
        // The same capital and starting inventory irrespective of which
        // side of a district border the first explorer came from.
        let scale = match world.worldgen() {
            WorldSource::Region(region) => region
                .atlas()
                .settlements()
                .iter()
                .min_by_key(|s| {
                    let dx = i64::from(self.site.x) - i64::from(s.center.x);
                    let dy = i64::from(self.site.y) - i64::from(s.center.y);
                    (dx * dx + dy * dy, s.id)
                })
                .map_or(1.0, |s| {
                    TownTrades::for_settlement(region, s.id).stock_scale
                }),
            _ => 1.0,
        };
        Establishment {
            site: self.site,
            role: self.role(),
            public: true,
            stock_scale: scale,
        }
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

impl Sandbox {
    /// A change of operator does not refit the archived regional layouts.
    pub fn shop_program(&self, plan: &BuildingPlan) -> Option<ShopProgram> {
        if self.generation_version() < worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION
            || plan.kind != BuildingKind::Shop
            || !plan.room_tiles.iter().any(|&(_, r)| r == RoomKind::Retail)
        {
            return None;
        }
        let goods = self.shop_goods_at(plan.id);
        let (checkout, food) = Self::fit_desks(plan, goods);
        Some(ShopProgram {
            site: plan.id,
            goods,
            checkout,
            food,
        })
    }

    fn fit_desks(b: &BuildingPlan, goods: ShopGoods) -> (Option<SalesDesk>, Option<SalesDesk>) {
        let floor = b
            .resolved_storeys
            .as_deref()
            .and_then(|storeys| storeys.floor(0));
        let clear_edge = |a, b| {
            floor.and_then(|f| f.edge_between(a, b)).is_none_or(|e| {
                !matches!(
                    e.kind,
                    worldgen::storeys::FloorEdgeKind::Wall
                        | worldgen::storeys::FloorEdgeKind::Window
                )
            })
        };
        let public = |at: Point| {
            b.room_tiles
                .iter()
                .any(|&(p, r)| p == at && matches!(r, RoomKind::Retail | RoomKind::Circulation))
                && !b.props.iter().any(|p| p.point == at)
                && floor.is_none_or(|f| f.cell(at).is_some_and(|c| c.walkable()))
        };
        let mut reachable = vec![b.door];
        let mut i = 0;
        while i < reachable.len() {
            let p = reachable[i];
            i += 1;
            for &(dx, dy, _) in &crate::nav::DIRS {
                let next = Point::new(p.x + dx, p.y + dy);
                if !reachable.contains(&next) && public(next) && clear_edge(p, next) {
                    reachable.push(next);
                }
            }
        }
        let sales_floor = |role| {
            b.props.iter().filter(move |prop| {
                prop.role == role
                    && b.room_tiles
                        .iter()
                        .any(|&(p, r)| p == prop.point && r == RoomKind::Retail)
            })
        };
        let sides = |role| {
            sales_floor(role).flat_map(|prop| {
                reachable
                    .iter()
                    .copied()
                    .filter(move |&at| {
                        distance(prop.point, at) == 1
                            && distance(at, b.door) > 1
                            && clear_edge(at, prop.point)
                    })
                    .map(move |customer| SalesDesk {
                        fixture: prop.point,
                        customer,
                    })
            })
        };
        let Some(checkout) = sides(PropRole::Counter)
            .min_by_key(|desk| (distance(desk.customer, b.door), desk.fixture, desk.customer))
        else {
            return (None, None);
        };
        // A single display table stays with its original department.
        let food =
            if goods == ShopGoods::Groceries && sales_floor(PropRole::Table).take(2).count() == 2 {
                sides(PropRole::Table)
                    .filter(|desk| desk.customer != checkout.customer)
                    .min_by_key(|desk| {
                        (
                            distance(checkout.fixture, desk.fixture),
                            distance(b.door, desk.customer),
                            desk.fixture,
                            desk.customer,
                        )
                    })
            } else {
                None
            };
        (Some(checkout), food)
    }

    pub(crate) fn open_grid_shop(&mut self, plan: ShopProgram) {
        self.index_building_affordances(plan.site);
        self.open_establishment(plan.business(self), None);
        if plan.food.is_some()
            && self.economy.production.role_of(plan.site) == Some(FacilityRole::Grocery)
        {
            self.routines.venues.publish(plan.site, FacilityRole::Diner);
        }
    }
}

#[cfg(test)]
mod tests;
