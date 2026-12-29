//! Uses shared by generated room fixtures, independent of building shell and storey.
pub mod activity;
pub mod affordance;
pub mod civic_wall;
pub mod domestic;
pub mod dressing;
pub mod houseplants;
pub mod kitchen;
pub mod living;
pub mod lodging;
pub(crate) mod room_fit;
pub mod seating;
pub mod service;
pub mod service_landing;
pub mod upper_home;
pub mod wall_groups;
use crate::{PropRole, RoomKind, regional::ShopGoods};
pub use affordance::{
    FurnAffordanceSDF, FurnKind, FurnPrimitive, MAX_FURN_OBSTACLES, SlideRail,
    affordance_for_activity_role, affordance_for_domestic_role, affordance_for_prop_slot,
    affordance_for_transit_seat,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockSurface {
    Reserve,
    Worktop,
    Display,
}

pub const fn stock_surface(room: RoomKind, role: PropRole) -> Option<StockSurface> {
    use PropRole::*;
    use RoomKind::*;
    match (room, role) {
        (_, TextileMachine | WoodMachine | FoodMachine | MetalMachine) => {
            Some(StockSurface::Worktop)
        }
        (Staff, FilmProjector) => Some(StockSurface::Worktop),
        (_, Shelf | DepositBox) | (Storage, Counter) => Some(StockSurface::Reserve),
        (Retail, Table) => Some(StockSurface::Display),
        (Reception | Examination | Nursing, Table | Counter) => Some(StockSurface::Worktop),
        (Kitchen | Bath | Retail | Workshop | Service | Staff, Counter)
        | (Reading | Meeting | Staff | Workshop | Kitchen, Table) => Some(StockSurface::Worktop),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SupplyFamily {
    Groceries,
    Hardware,
    Stationery,
    Textiles,
    Wash,
    Personal,
    General,
    Passage,
    Medical,
}

/// Strongest fitted use in a public floor or private dwelling. Retail needs an
/// actual sales fixture, a workshop a work surface, and a home domestic furniture.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InteriorUse {
    #[default]
    General,
    Domestic,
    Service,
    Catering,
    Meeting,
    Reading,
    Workshop,
    Retail,
    Reception,
    Clinical,
    Nursing,
    Weaving,
    Woodworking,
    FoodProcessing,
    Metalworking,
}

impl InteriorUse {
    pub fn from_fixtures(fixtures: impl IntoIterator<Item = (RoomKind, PropRole)>) -> Self {
        fixtures
            .into_iter()
            .map(|(room, role)| Self::of_fixture(room, role))
            .max()
            .unwrap_or_default()
    }

    pub const fn of_fixture(room: RoomKind, role: PropRole) -> Self {
        use PropRole::*;
        match (room, role) {
            (_, TextileMachine) => Self::Weaving,
            (_, WoodMachine) => Self::Woodworking,
            (_, FoodMachine) => Self::FoodProcessing,
            (_, MetalMachine) => Self::Metalworking,
            (RoomKind::Reception, Counter | Table) => Self::Reception,
            (RoomKind::Examination, Counter | Table | Cot) => Self::Clinical,
            (RoomKind::Nursing, Counter | Table | Shelf) | (RoomKind::Ward, Cot) => Self::Nursing,
            (RoomKind::Retail, Counter | Table | Shelf) => Self::Retail,
            (RoomKind::Workshop, Counter | Table) => Self::Workshop,
            (RoomKind::Reading, Table | Shelf) => Self::Reading,
            (RoomKind::Meeting, Table) => Self::Meeting,
            (RoomKind::Kitchen | RoomKind::Staff, Counter | Table) => Self::Catering,
            (RoomKind::Service, Counter | Table | Shelf) => Self::Service,
            (RoomKind::Living, Chair | Table) | (RoomKind::Rest, Cot) => Self::Domestic,
            _ => Self::General,
        }
    }

    pub const fn supplies(self, room: RoomKind, specialty: ShopGoods) -> SupplyFamily {
        use SupplyFamily::*;
        let retail = match specialty {
            ShopGoods::Books => Stationery,
            ShopGoods::Groceries => Groceries,
            ShopGoods::Clothing => Textiles,
            ShopGoods::Hardware => Hardware,
        };
        match room {
            RoomKind::Retail => retail,
            RoomKind::Kitchen | RoomKind::Staff => Groceries,
            RoomKind::Service | RoomKind::Workshop => match self {
                Self::Weaving => Textiles,
                Self::FoodProcessing => Groceries,
                _ => Hardware,
            },
            RoomKind::Reading | RoomKind::Meeting => Stationery,
            RoomKind::Living | RoomKind::Rest => Personal,
            RoomKind::Bath => Wash,
            RoomKind::Circulation => Passage,
            RoomKind::Reception => Stationery,
            RoomKind::Examination | RoomKind::Nursing | RoomKind::Ward => Medical,
            RoomKind::Storage => match self {
                Self::Weaving => Textiles,
                Self::Woodworking | Self::Metalworking => Hardware,
                Self::FoodProcessing => Groceries,
                Self::Retail => retail,
                Self::Workshop | Self::Service => Hardware,
                Self::Reading | Self::Meeting => Stationery,
                Self::Catering => Groceries,
                Self::Reception => Stationery,
                Self::Clinical | Self::Nursing => Medical,
                Self::Domestic | Self::General => General,
            },
        }
    }
}

/// Associate reserve fixtures with their nearest fitted department. Distance
/// follows walkable aisle cells and operable doors. Shelves, windows, walls
/// and private dwelling boundaries prevent a neighboring tenant lending its use.
pub fn storage_departments(
    floor: &crate::storeys::FloorPlan,
    dwellings: &[crate::storeys::DwellingPlan],
) -> std::collections::BTreeMap<crate::Point, InteriorUse> {
    use crate::{
        Point,
        storeys::{FloorCellKind, FloorEdgeKind},
    };
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    let mut result = BTreeMap::new();
    let stores: Vec<_> = floor
        .props
        .iter()
        .filter(|p| {
            floor.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Storage))
                && stock_surface(RoomKind::Storage, p.role).is_some()
        })
        .collect();
    if stores.is_empty() {
        return result;
    }
    let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    let mut owners = BTreeMap::new();
    for d in dwellings.iter().filter(|d| d.entrance.level == floor.level) {
        for &point in d.cells.iter().chain(std::iter::once(&d.entrance.point)) {
            owners.insert(point, d.entrance.point);
        }
    }
    let aisle: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|s| s.kind.walkable() && !occupied.contains(&s.point))
        .map(|s| s.point)
        .collect();
    let adjacent = |p: Point| {
        [
            Point::new(p.x, p.y - 1),
            Point::new(p.x + 1, p.y),
            Point::new(p.x, p.y + 1),
            Point::new(p.x - 1, p.y),
        ]
    };
    let pass = |a: Point, b: Point| {
        aisle.contains(&b)
            && owners.get(&a) == owners.get(&b)
            && floor
                .edge_between(a, b)
                .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
    };
    let mut distances = BTreeMap::new();
    let mut queue = VecDeque::new();
    // Start all departments together. Resolve equidistant sites by fixture
    // coordinates, independent of fixture enumeration and stream order.
    let mut seeds = Vec::new();
    for prop in &floor.props {
        let Some(FloorCellKind::Room(room)) = floor.cell(prop.point) else {
            continue;
        };
        let use_ = InteriorUse::of_fixture(room, prop.role);
        if use_ <= InteriorUse::Domestic {
            continue;
        }
        for side in adjacent(prop.point) {
            if floor.cell(side) == Some(FloorCellKind::Room(room))
                && floor.edge_between(prop.point, side).is_none()
                && pass(prop.point, side)
            {
                seeds.push((prop.point, side, use_));
            }
        }
    }
    seeds.sort_unstable();
    for (origin, side, use_) in seeds {
        if let std::collections::btree_map::Entry::Vacant(e) = distances.entry(side) {
            e.insert((0u32, origin, use_));
            queue.push_back(side);
        }
    }
    while let Some(p) = queue.pop_front() {
        let (distance, origin, use_) = distances[&p];
        for q in adjacent(p) {
            if pass(p, q)
                && let std::collections::btree_map::Entry::Vacant(e) = distances.entry(q)
            {
                e.insert((distance + 1, origin, use_));
                queue.push_back(q);
            }
        }
    }
    for slot in stores {
        let use_ = adjacent(slot.point)
            .into_iter()
            .filter(|&side| {
                floor.cell(side) == Some(FloorCellKind::Room(RoomKind::Storage))
                    && floor.edge_between(slot.point, side).is_none()
                    && pass(slot.point, side)
            })
            .filter_map(|side| distances.get(&side))
            .min()
            .map(|&(_, _, u)| u)
            .unwrap_or_default();
        result.insert(slot.point, use_);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Point, PropSlot,
        storeys::{
            DwellingPlan, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
            StoreyPosition,
        },
    };

    #[test]
    fn stores_follow_aisles_doors_and_private_boundaries() {
        let p = Point::new;
        let kitchen_store = p(5, 1);
        let retail_store = p(9, 1);
        let mut cells = Vec::new();
        for x in 0..11 {
            for y in 0..3 {
                let room = match x {
                    0..=1 => RoomKind::Kitchen,
                    6..=8 => RoomKind::Retail,
                    _ => RoomKind::Storage,
                };
                cells.push(FloorCell {
                    point: p(x, y),
                    kind: FloorCellKind::Room(room),
                });
            }
        }
        let slot = |point, role| PropSlot {
            point,
            role,
            facing: 0,
        };
        let mut floor = FloorPlan {
            level: -2,
            cells,
            props: vec![
                slot(p(0, 1), PropRole::Counter),
                slot(p(7, 1), PropRole::Counter),
                slot(kitchen_store, PropRole::Shelf),
                slot(retail_store, PropRole::Shelf),
            ],
            edges: (0..3)
                .map(|y| FloorEdge::new(p(5, y), p(6, y), FloorEdgeKind::Window))
                .collect(),
        };
        let labels = storage_departments(&floor, &[]);
        assert_eq!(labels[&kitchen_store], InteriorUse::Catering);
        assert_eq!(labels[&retail_store], InteriorUse::Retail);
        floor.props.reverse();
        assert_eq!(storage_departments(&floor, &[]), labels);
        floor.edges[2].kind = FloorEdgeKind::Door { anchor: p(6, 2) };
        assert_eq!(
            storage_departments(&floor, &[])[&kitchen_store],
            InteriorUse::Retail
        );
        let home = DwellingPlan {
            entrance: StoreyPosition {
                point: p(6, 2),
                level: -2,
            },
            cells: floor
                .cells
                .iter()
                .map(|c| c.point)
                .filter(|p| p.x >= 6)
                .collect(),
        };
        assert_eq!(storage_departments(&floor, &[home]), labels);
    }
}
