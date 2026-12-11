//! One loading door supplies a clear apron, outward-facing staging, and rack aisles.
use super::{IndustrialSite, IndustryKind, LOAD_X};
use crate::{Point, PropRole};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockistZone {
    Freight,
    Staff,
    Receiving,
    Dispatch,
    Bulk,
    Reserve,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockistEquipment {
    HandlingSkid,
    CasedSkid,
    PackingBench,
}

fn equipment(column: i32, row: i32) -> Option<StockistEquipment> {
    use StockistEquipment::*;
    match (column, row) {
        (-11, 6) => Some(HandlingSkid),
        (-9, 6) | (5, 6) => Some(CasedSkid),
        (5, 4) => Some(PackingBench),
        _ => None,
    }
}

impl IndustrialSite {
    pub fn has_stockist_floor(self) -> bool {
        self.fitted_warehouse
    }

    pub(in crate::regional) fn fit_stockist(&mut self) {
        self.fitted_warehouse = self.kind == IndustryKind::Warehouse;
    }

    pub(in crate::regional) fn mark_steel_stockist(&mut self) {
        self.steel_stockist = self.fitted_warehouse;
    }

    pub(in crate::regional) fn stockist_steel_contacts(self) -> Option<[Point; 2]> {
        self.steel_stockist
            .then(|| [self.frontage(-10, 4), self.frontage(7, 6)])
    }

    pub(super) fn stockist_reserve(self, x: i32, row: i32) -> bool {
        self.front + row > self.stock_front && x < self.stock_right
    }

    pub(super) fn stockist_lane(self, x: i32, row: i32) -> bool {
        matches!(row, 1..=3 | 7 | 14)
            || (x - LOAD_X).abs() <= 1
            || (self.personnel_x() - 1..=self.personnel_x()).contains(&x)
            || ((0..=2).contains(&x) && row >= 7)
    }

    pub(super) fn stockist_slot(self, x: i32, row: i32) -> Option<(PropRole, u8)> {
        use PropRole::{MachineFrame, Shelf, Table};
        if self.stockist_lane(x, row) {
            return None;
        }
        if let Some(fixture) = equipment(x, row) {
            let role = match fixture {
                StockistEquipment::PackingBench => Table,
                _ => MachineFrame,
            };
            return Some((role, 0));
        }
        match (x, row) {
            (-10 | -9, 4) | (6 | 7, 6) => Some((Shelf, 0)),
            (-1, 8..=12) => Some((Shelf, 1)),
            (3, 8..=12) => Some((Shelf, 3)),
            (3, 15..=17) | (7, 11..=13) if self.back - self.front >= 21 => Some((Shelf, 3)),
            (edge, 8..=12)
                if edge == 2 - self.half_width && self.front + row < self.stock_front =>
            {
                Some((Shelf, 1))
            }
            (edge, 8..=12 | 15..=17)
                if edge == self.half_width - 2 && row < self.back - self.front - 1 =>
            {
                Some((Shelf, 3))
            }
            _ => None,
        }
    }

    pub fn stockist_equipment(self, point: Point) -> Option<StockistEquipment> {
        if !self.fitted_warehouse {
            return None;
        }
        let (x, y) = self.local(point);
        equipment(x, y - self.front)
    }

    /// Zones are determined by the fitted floor, including the existing enclosed reserve.
    pub fn stockist_zone(self, point: Point) -> Option<StockistZone> {
        use StockistZone::*;
        let (x, y) = self.local(point);
        if !self.fitted_warehouse
            || x.abs() >= self.half_width
            || y <= self.front
            || y >= self.back
            || !matches!(self.grade(x, y), crate::storeys::FloorCellKind::Room(_))
        {
            return None;
        }
        let row = y - self.front;
        Some(if self.stockist_reserve(x, row) {
            Reserve
        } else if (self.personnel_x() - 1..=self.personnel_x()).contains(&x) {
            Staff
        } else if self.stockist_lane(x, row) {
            Freight
        } else if row <= 6 && x < LOAD_X - 1 {
            Receiving
        } else if row <= 6 && x >= 5 {
            Dispatch
        } else {
            Bulk
        })
    }

    /// Lights hang against the industrial roof grid over the working faces and reserve.
    pub fn stockist_light(self, point: Point) -> bool {
        let Some(zone) = self.stockist_zone(point) else {
            return false;
        };
        let (x, y) = self.local(point);
        let row = y - self.front;
        match zone {
            StockistZone::Reserve => x == self.stock_right - 3 && y == self.stock_front + 3,
            _ => {
                (row == 3 && matches!(x, -10 | LOAD_X | 6))
                    || (row == 6 && x == self.personnel_x())
                    || (matches!(row, 9 | 13) && matches!(x, 0 | 2 | 7))
                    || (row == 10 && x.abs() == self.half_width - 3)
                    || (self.back - self.front >= 21 && row == 17 && matches!(x, 1 | 6))
            }
        }
    }
}
