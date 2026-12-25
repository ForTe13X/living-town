//! Four measured, separately usable supports fitted inside an existing street shop.

use std::collections::{BTreeSet, VecDeque};

use crate::{Feature, Point, PropRole, PropSlot, RoomKind};

use super::{BuildingLot, CommercialUse, StreetShop};
use crate::district::LotProgram;

mod amenities;

pub(super) use amenities::AmenitySlot;
pub use amenities::{PrintAmenity, PrintAmenityKind};

const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PrintFixtureKind {
    Intake,
    Press,
    Output,
    Supply,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrintFixture {
    pub kind: PrintFixtureKind,
    pub at: Point,
    pub approach: Point,
    /// Clockwise quarter-turns from negative world y, toward positive world x.
    pub facing: u8,
}

impl PrintFixture {
    pub(super) fn prop(self) -> PropSlot {
        let role = match self.kind {
            PrintFixtureKind::Intake => PropRole::Counter,
            PrintFixtureKind::Press => PropRole::Table,
            PrintFixtureKind::Output | PrintFixtureKind::Supply => PropRole::Shelf,
        };
        PropSlot {
            point: self.at,
            role,
            facing: self.facing,
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum LibraryPrintLayout {
    Compact,
    Wide,
}

pub(crate) struct PrintInterior {
    pub layout: LibraryPrintLayout,
    pub production_door: Point,
    pub fixtures: [PrintFixture; 4],
    pub amenities: Vec<PrintAmenity>,
}

impl StreetShop {
    pub(super) fn fit_library_print(mut self) -> Option<(Self, PrintInterior)> {
        if self.use_.is_some() || self.staff_door.is_some() {
            return None;
        }
        self = self.for_service(CommercialUse::ServiceOffice);
        self.library_print = true;
        let fixtures = self.print_work_fixtures();
        let mut reserved = BTreeSet::new();
        for fixture in fixtures {
            let room = match fixture.kind {
                PrintFixtureKind::Intake | PrintFixtureKind::Output => RoomKind::Reception,
                PrintFixtureKind::Press | PrintFixtureKind::Supply => RoomKind::Staff,
            };
            for point in [fixture.at, fixture.approach] {
                if !reserved.insert(point)
                    || point == self.receipt
                    || self.feature(point).is_some()
                    || self.room(point) != room
                {
                    return None;
                }
            }
        }
        let public = self.room_walk(self.world(self.entrance_x, 1), RoomKind::Reception);
        let staff = self.room_walk(
            self.world(self.entrance_x, self.stock_wall + 1),
            RoomKind::Staff,
        );
        if !public.contains(&self.world(self.entrance_x, self.stock_wall - 1))
            || !fixtures.iter().all(|fixture| match fixture.kind {
                PrintFixtureKind::Intake | PrintFixtureKind::Output => {
                    public.contains(&fixture.approach)
                }
                PrintFixtureKind::Press | PrintFixtureKind::Supply => {
                    staff.contains(&fixture.approach)
                }
            })
        {
            return None;
        }
        let shop = self.dress_print(fixtures);
        let interior = PrintInterior {
            layout: if shop.wide_print() {
                LibraryPrintLayout::Wide
            } else {
                LibraryPrintLayout::Compact
            },
            production_door: shop.world(shop.entrance_x, shop.stock_wall),
            fixtures,
            amenities: shop.print_amenities().collect(),
        };
        Some((shop, interior))
    }

    fn wide_print(self) -> bool {
        self.width >= 12 && self.depth >= 15
    }

    pub(super) fn print_work_fixtures(self) -> [PrintFixture; 4] {
        let wide = self.wide_print();
        let make = |kind, x, y, dx: i32| PrintFixture {
            kind,
            at: self.world(x, y),
            approach: self.world(x + dx, y),
            facing: if dx > 0 { 1 } else { 3 },
        };
        let right = self.width - 2;
        let supply = if self.toilet { 5 } else { 1 };
        [
            make(PrintFixtureKind::Intake, 1, 3, 1),
            make(
                PrintFixtureKind::Press,
                right,
                if wide {
                    self.stock_wall + 2
                } else {
                    self.depth - 2
                },
                -1,
            ),
            make(
                PrintFixtureKind::Output,
                right,
                if wide { self.stock_wall - 2 } else { 3 },
                -1,
            ),
            make(PrintFixtureKind::Supply, supply, self.depth - 3, 1),
        ]
    }

    fn room_walk(self, start: Point, room: RoomKind) -> BTreeSet<Point> {
        let occupied: BTreeSet<_> = self.fixtures().map(|p| p.point).collect();
        let available = |p| {
            let (x, y) = self.local(p);
            (1..self.width - 1).contains(&x)
                && (1..self.depth - 1).contains(&y)
                && self.feature(p) != Some(Feature::Wall)
                && self.room(p) == room
                && !occupied.contains(&p)
        };
        if !available(start) {
            return BTreeSet::new();
        }
        let mut reached = BTreeSet::from([start]);
        let mut pending = VecDeque::from([start]);
        while let Some(point) = pending.pop_front() {
            for (dx, dy) in STEPS {
                let next = Point::new(point.x + dx, point.y + dy);
                if available(next) && reached.insert(next) {
                    pending.push_back(next);
                }
            }
        }
        reached
    }
}

impl BuildingLot {
    pub(crate) fn is_library_print_candidate(self) -> bool {
        self.kind == crate::BuildingKind::Shop
            && self.storeys == 1
            && self.wing.is_none()
            && self.frontage.is_some()
            && matches!(self.program, Some(LotProgram::StreetShop(shop)) if shop.use_.is_none())
    }

    pub(crate) fn fit_library_print(self) -> Option<(Self, PrintInterior)> {
        let Some(LotProgram::StreetShop(shop)) = self.program else {
            return None;
        };
        if !self.is_library_print_candidate() {
            return None;
        }
        let (shop, interior) = shop.fit_library_print()?;
        let fitted = Self {
            program: Some(LotProgram::StreetShop(shop)),
            ..self
        };
        Some((fitted, interior))
    }
}
