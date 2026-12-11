//! Fit retail displays with an open entrance, central aisle and stockroom crossing.
use super::{Point, PropRole, PropSlot, ShopGoods, StreetShop};

impl StreetShop {
    pub(in crate::district) fn with_sales(mut self, goods: ShopGoods) -> Self {
        self.sales = Some(goods);
        self
    }

    pub(super) fn sales_goods(self) -> Option<ShopGoods> {
        if self.use_.is_none() && !self.library_print {
            self.sales
        } else {
            None
        }
    }

    pub(super) fn sales_fixtures(self, goods: ShopGoods) -> impl Iterator<Item = PropSlot> {
        let counter = self.world(1, 3);
        let rack = move |x, y, facing| PropSlot {
            point: self.world(x, y),
            role: PropRole::Shelf,
            facing,
        };
        let wall = (2..self.stock_wall - 1)
            .flat_map(move |y| [rack(1, y, 1), rack(self.width - 2, y, 3)])
            .filter(move |slot| slot.point != counter);
        wall.chain(self.island_fixtures(goods))
    }

    pub(in crate::district) fn display_island(self, point: Point) -> bool {
        self.sales_goods()
            .is_some_and(|goods| self.island_fixtures(goods).any(|slot| slot.point == point))
    }

    fn island_fixtures(self, goods: ShopGoods) -> impl Iterator<Item = PropSlot> {
        [(-1, 3), (1, 1)]
            .into_iter()
            .flat_map(move |(side, facing)| {
                let x = self.entrance_x + side * 2;
                // Keep three cells down the middle and two between an island and a wall shelf.
                let placed = (4..=self.width - 5).contains(&x);
                let (first, length) = match goods {
                    ShopGoods::Groceries => (3, 4),
                    ShopGoods::Clothing => (if side < 0 { 2 } else { 4 }, 2),
                    ShopGoods::Books => (4, 2),
                    ShopGoods::Hardware => (3, 3),
                };
                let last = if placed {
                    (first + length).min(self.stock_wall - 1)
                } else {
                    first
                };
                (first..last).map(move |y| PropSlot {
                    point: self.world(x, y),
                    role: PropRole::Shelf,
                    facing,
                })
            })
    }
}
