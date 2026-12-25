//! Process halls reuse the regional loading apron and its two separate entrances.
use super::{IndustrialSite, IndustryKind, IndustryTile};
use crate::{
    Point, PropRole, RoomKind,
    region::{LandUse, Settlement, SettlementKind},
    regional::RegionalWorld,
    sample,
    storeys::FloorCellKind,
};

const SECTOR: u64 = 0xd357_5add_c2f9_9319;

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum FactorySector {
    TextileMill,
    WoodProducts,
    FoodProcessing,
    Metalworking,
}

impl FactorySector {
    pub const ALL: [Self; 4] = [
        Self::TextileMill,
        Self::WoodProducts,
        Self::FoodProcessing,
        Self::Metalworking,
    ];
    pub const fn slug(self) -> &'static str {
        match self {
            Self::TextileMill => "textile-mill",
            Self::WoodProducts => "wood-products",
            Self::FoodProcessing => "food-processing",
            Self::Metalworking => "metalworking",
        }
    }
    pub const fn control(self) -> PropRole {
        match self {
            Self::TextileMill => PropRole::TextileMachine,
            Self::WoodProducts => PropRole::WoodMachine,
            Self::FoodProcessing => PropRole::FoodMachine,
            Self::Metalworking => PropRole::MetalMachine,
        }
    }
    pub const fn from_control(role: PropRole) -> Option<Self> {
        match role {
            PropRole::TextileMachine => Some(Self::TextileMill),
            PropRole::WoodMachine => Some(Self::WoodProducts),
            PropRole::FoodMachine => Some(Self::FoodProcessing),
            PropRole::MetalMachine => Some(Self::Metalworking),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FactoryDepartment {
    Receiving,
    Production,
    Finishing,
    Packing,
    FinishedGoods,
    Staff,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FactoryMachineKind {
    Loom,
    Winder,
    HeadSaw,
    Planer,
    Kettle,
    FillingLine,
    MetalCutoff,
    TurningCenter,
    InspectionBench,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FactoryMachine {
    pub kind: FactoryMachineKind,
    /// Operator control on the center of the front edge of the assembly.
    pub anchor: Point,
    pub operator: Point,
    pub forward: [i32; 2],
    pub width: i32,
    pub depth: i32,
}

impl FactoryMachine {
    pub fn local_cell(self, p: Point) -> Option<(i32, i32)> {
        let [dx, dy] = self.forward;
        let (x, y) = (p.x - self.anchor.x, p.y - self.anchor.y);
        let (u, v) = (x * dy - y * dx, x * dx + y * dy);
        let left = -(self.width / 2);
        ((left..left + self.width).contains(&u) && (0..self.depth).contains(&v)).then_some((u, v))
    }
}

impl IndustrialSite {
    pub(super) fn factory_grade(self, sector: FactorySector, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Room, Wall};
        let row = y - self.front;
        // Both old straight routes from the loading bay and staff door remain open.
        // Each sector has an independent partition with a transfer passage.
        let wall = match sector {
            FactorySector::TextileMill => row == 9 && x < 3 && x != -9,
            FactorySector::WoodProducts => x == -6 && (4..=13).contains(&row) && row != 8,
            FactorySector::FoodProcessing => {
                x == -6 && (3..=11).contains(&row) && row != 7 || row == 10 && x <= -7 && x != -9
            }
            FactorySector::Metalworking => row == 9 && (0..=6).contains(&x) && x != 3,
        };
        // Keep the transfer aisle directly in front of the existing stockroom.
        if wall && !(y + 1 == self.stock_front && x <= self.stock_right) {
            return Wall;
        }
        Room(match self.factory_department(sector, x, y) {
            FactoryDepartment::Production if sector == FactorySector::FoodProcessing => {
                RoomKind::Kitchen
            }
            FactoryDepartment::FinishedGoods => RoomKind::Storage,
            FactoryDepartment::Staff => RoomKind::Rest,
            FactoryDepartment::Receiving => RoomKind::Circulation,
            _ => RoomKind::Workshop,
        })
    }

    fn factory_department(self, sector: FactorySector, x: i32, y: i32) -> FactoryDepartment {
        use FactoryDepartment::*;
        let row = y - self.front;
        if y > self.stock_front && x < self.stock_right {
            return FinishedGoods;
        }
        let (left, front) = self.break_edge();
        if y > front && x > left {
            return Staff;
        }
        if row <= 2 || x == super::LOAD_X || x == self.personnel_x() {
            return Receiving;
        }
        match sector {
            FactorySector::TextileMill if row > 9 && x < 2 => Finishing,
            FactorySector::WoodProducts if x >= 0 && row <= 9 => Finishing,
            FactorySector::FoodProcessing if row >= 10 => Packing,
            FactorySector::Metalworking if x >= 1 && (9..=11).contains(&row) => Finishing,
            _ if row > 11 => Packing,
            _ => Production,
        }
    }

    pub fn department_at(self, p: Point) -> Option<FactoryDepartment> {
        let sector = self.factory?;
        match self.tile(p)? {
            IndustryTile::Drive | IndustryTile::Yard | IndustryTile::Pallets => {
                Some(FactoryDepartment::Receiving)
            }
            IndustryTile::Room(_) => {
                let (x, y) = self.local(p);
                Some(self.factory_department(sector, x, y))
            }
            _ => None,
        }
    }

    pub fn machines(self) -> impl Iterator<Item = FactoryMachine> {
        self.factory
            .into_iter()
            .flat_map(move |sector| self.machine_specs(sector))
    }

    pub(super) fn machine_specs(self, sector: FactorySector) -> [FactoryMachine; 3] {
        use FactoryMachineKind::*;
        let recipes = match sector {
            FactorySector::TextileMill => [
                (Loom, -10, 5, 3, 3),
                (Loom, 2, 5, 3, 3),
                (Winder, 0, 12, 3, 2),
            ],
            FactorySector::WoodProducts => [
                (HeadSaw, -10, 4, 3, 5),
                (Planer, 2, 5, 3, 3),
                (Planer, 1, 12, 3, 2),
            ],
            FactorySector::FoodProcessing => [
                (Kettle, -10, 4, 3, 3),
                (Kettle, 1, 5, 3, 3),
                (FillingLine, 2, 11, 3, 4),
            ],
            FactorySector::Metalworking => [
                (MetalCutoff, -10, 4, 3, 2),
                (TurningCenter, -2, 6, 3, 3),
                (InspectionBench, 3, 10, 2, 2),
            ],
        };
        recipes.map(|(kind, x, v, width, depth)| FactoryMachine {
            kind,
            anchor: self.world(x, self.front + v),
            operator: self.world(x, self.front + v - 1),
            forward: self.forward,
            width,
            depth,
        })
    }

    pub(super) fn factory_slot(self, sector: FactorySector, x: i32, y: i32) -> Option<PropRole> {
        let at = self.world(x, y);
        for machine in self.machine_specs(sector) {
            if at == machine.anchor {
                return Some(sector.control());
            }
            if machine.local_cell(at).is_some() {
                return Some(PropRole::MachineFrame);
            }
            if at == machine.operator {
                return None;
            }
        }
        match (x, y - self.front) {
            (-11, 3) if sector == FactorySector::Metalworking => Some(PropRole::Shelf),
            (-7, 6) if sector == FactorySector::Metalworking => Some(PropRole::Shelf),
            _ if sector == FactorySector::Metalworking => None,
            (-11 | -8, 3) if sector != FactorySector::WoodProducts => Some(PropRole::Shelf),
            (5, 14 | 16) => Some(PropRole::Shelf),
            _ => None,
        }
    }

    pub(in crate::regional) fn fit_factory(&mut self, world: &RegionalWorld, anchor: Settlement) {
        let roll = sample(world.seed(), SECTOR, self.id.x, self.id.y);
        if self.kind != IndustryKind::Fabrication || roll % 100 >= 82 {
            return;
        }
        let mut textile = 4u64;
        let mut lumber = 3u64;
        let mut food = 3u64;
        match anchor.kind {
            SettlementKind::Metro => textile += 16,
            SettlementKind::Regional => textile += 6,
            _ => {}
        }
        for dx in [-768, 0, 768] {
            for dy in [-768, 0, 768] {
                if let Some(s) = world
                    .atlas()
                    .sample(Point::new(self.access.x + dx, self.access.y + dy))
                {
                    match s.land_use {
                        LandUse::Woodland => lumber += 6,
                        LandUse::Cropland => food += 6,
                        LandUse::Pasture => food += 2,
                        _ => {}
                    }
                }
            }
        }
        let choice = (roll >> 8) % (textile + lumber + food);
        self.factory = Some(if choice < textile {
            FactorySector::TextileMill
        } else if choice < textile + lumber {
            FactorySector::WoodProducts
        } else {
            FactorySector::FoodProcessing
        });
    }
}
