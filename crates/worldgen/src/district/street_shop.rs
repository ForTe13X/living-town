//! Ground-only businesses with stock deliveries behind a sales floor.
use super::{
    BuildingLot, BuildingPlan, CommercialUse, Feature, Point, PropRole, PropSlot, RoomKind,
    ShopGoods,
};
use crate::storeys::{BuildingStoreys, FloorCellKind, plan_building};

mod print;
mod sales;

pub use print::{
    LibraryPrintLayout, PrintAmenity, PrintAmenityKind, PrintFixture, PrintFixtureKind,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct StreetShop {
    origin: Point,
    facing: i32,
    width: i32,
    depth: i32,
    entrance_x: i32,
    receipt: Point,
    stock_wall: i32,
    toilet: bool,
    use_: Option<CommercialUse>,
    staff_door: Option<Point>,
    library_print: bool,
    print_amenities: [Option<print::AmenitySlot>; 5],
    sales: Option<ShopGoods>,
}

impl StreetShop {
    pub(super) fn fit(lot: BuildingLot) -> Option<Self> {
        let width = lot.body.max.x - lot.body.min.x;
        let depth = lot.body.max.y - lot.body.min.y;
        let origin = Point::new(
            lot.body.min.x,
            if lot.facing > 0 {
                lot.body.min.y
            } else {
                lot.body.max.y - 1
            },
        );
        let entrance_x = lot.door.x - origin.x;
        let service_depth = (lot.service.y - origin.y) * lot.facing;
        if width < 7
            || depth < 10
            || lot.door.y != origin.y
            || !(2..width - 2).contains(&entrance_x)
            || !(7..depth - 1).contains(&service_depth)
        {
            return None;
        }
        Some(Self {
            origin,
            facing: lot.facing,
            width,
            depth,
            entrance_x,
            receipt: lot.service,
            stock_wall: (depth * 2 / 3).min(service_depth - 1).max(5),
            toilet: width >= 12 && depth >= 15 && lot.service.x - origin.x > 4,
            use_: None,
            staff_door: None,
            library_print: false,
            print_amenities: [None; 5],
            sales: None,
        })
    }
    pub(super) fn for_service(mut self, use_: CommercialUse) -> Self {
        self.use_ = Some(use_);
        if use_ == CommercialUse::ReceivingDepot {
            self.stock_wall = (self.depth / 3).max(5);
        }
        self
    }
    pub(super) fn with_staff_door(mut self, door: Point) -> Self {
        self.staff_door = Some(door);
        self
    }

    fn world(self, x: i32, y: i32) -> Point {
        Point::new(self.origin.x + x, self.origin.y + self.facing * y)
    }
    fn local(self, p: Point) -> (i32, i32) {
        (p.x - self.origin.x, (p.y - self.origin.y) * self.facing)
    }
    pub(super) fn feature(self, p: Point) -> Option<Feature> {
        let (x, y) = self.local(p);
        if y == 0 && x == self.entrance_x || self.staff_door == Some(p) {
            return Some(Feature::Door);
        }
        if x == 0 || x == self.width - 1 || y == 0 || y == self.depth - 1 {
            return Some(Feature::Wall);
        }
        if y == self.stock_wall {
            return Some(if x == self.entrance_x || (self.toilet && x == 2) {
                Feature::Door
            } else {
                Feature::Wall
            });
        }
        (self.toilet && x == 4 && y > self.stock_wall).then_some(Feature::Wall)
    }
    pub(super) fn room(self, p: Point) -> RoomKind {
        let (x, y) = self.local(p);
        if self.feature(p) == Some(Feature::Door) {
            RoomKind::Circulation
        } else if y < self.stock_wall {
            match self.use_ {
                None => RoomKind::Retail,
                Some(CommercialUse::ReceivingDepot) => RoomKind::Service,
                Some(CommercialUse::ServiceOffice) => RoomKind::Reception,
            }
        } else if self.toilet && x < 4 {
            RoomKind::Bath
        } else if self.use_ == Some(CommercialUse::ServiceOffice) {
            RoomKind::Staff
        } else {
            RoomKind::Storage
        }
    }
    /// Two bays on the rear wall leave the central door aisle open.
    /// The same pair reserves space in the floor plan and the street grid.
    pub(super) fn washroom(self) -> Option<[PropSlot; 2]> {
        self.toilet.then(|| {
            [(1, PropRole::Shelf), (3, PropRole::Counter)].map(|(x, role)| PropSlot {
                point: self.world(x, self.depth - 2),
                facing: if self.facing > 0 { 0 } else { 2 },
                role,
            })
        })
    }
    pub(super) fn fixtures(self) -> impl Iterator<Item = PropSlot> {
        let print = self.library_print.then(|| self.print_work_fixtures());
        let sales = self.sales_goods();
        self.base_fixtures()
            .filter(move |prop| {
                !(sales.is_some()
                    && prop.role == PropRole::Shelf
                    && self.room(prop.point) == RoomKind::Retail)
                    && print.is_none_or(|fixtures| {
                        fixtures.iter().all(|fixture| {
                            prop.point != fixture.at && prop.point != fixture.approach
                        })
                    })
            })
            .chain(
                sales
                    .into_iter()
                    .flat_map(move |goods| self.sales_fixtures(goods)),
            )
            .chain(print.into_iter().flatten().map(PrintFixture::prop))
            .chain(self.print_amenities().map(PrintAmenity::prop))
    }

    fn base_fixtures(self) -> impl Iterator<Item = PropSlot> {
        let edge = self.width - 2;
        let office = self.use_ == Some(CommercialUse::ServiceOffice);
        let stock = self.use_ == Some(CommercialUse::ReceivingDepot);
        [
            (1, 3, PropRole::Counter),
            (
                edge,
                3,
                if office {
                    PropRole::Chair
                } else {
                    PropRole::Shelf
                },
            ),
            (
                edge,
                self.stock_wall - 2,
                if office {
                    PropRole::Table
                } else {
                    PropRole::Shelf
                },
            ),
            (
                edge,
                self.depth - 2,
                if office {
                    PropRole::Table
                } else {
                    PropRole::Shelf
                },
            ),
            (
                if self.toilet { 5 } else { 1 },
                self.depth - 3,
                if office {
                    PropRole::Chair
                } else {
                    PropRole::Shelf
                },
            ),
            (edge, self.stock_wall + 2, PropRole::Shelf),
        ]
        .into_iter()
        .enumerate()
        .filter_map(move |(i, (x, y, role))| {
            if i == 2 && y == 3 || i == 4 && !office && !stock || i == 5 && !stock {
                return None;
            }
            let point = self.world(x, y);
            (point != self.receipt && self.feature(point).is_none()).then_some(PropSlot {
                point,
                role,
                facing: if x == 1 { 1 } else { 3 },
            })
        })
    }
    pub(super) fn finish(self, plan: &mut BuildingPlan) -> BuildingStoreys {
        plan.props = self.fixtures().collect();
        let mut storeys = plan_building(plan);
        for cell in &mut storeys.floors[0].cells {
            if self.feature(cell.point) == Some(Feature::Door) {
                cell.kind = FloorCellKind::Door;
            }
        }
        storeys
    }
}
