//! Fitted equipment and work surfaces in a street-connected pottery business.
mod district;
mod plan;
use super::RegionalWorld;
use crate::{Point, PropSlot};

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PotteryProgram {
    Production,
    UpperWet,
    Compact,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CommercialStreet {
    pub start: Point,
    pub end: Point,
    /// The new centreline reached a pre-existing carriageway.
    pub joined_existing_road: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PotteryShop {
    pub building: Point,
    pub entrance: Point,
    pub bank: Point,
    pub work_entrance: Option<Point>,
    pub program: PotteryProgram,
    /// Receive, form and rack clay on this signed storey.
    pub level: i8,
    /// Each pair is ordered from the wheel head to its attached frame.
    pub wheels: Vec<[PropSlot; 2]>,
    pub sink: PropSlot,
    pub sink_run: Vec<PropSlot>,
    pub bench: Vec<PropSlot>,
    pub press: Option<PropSlot>,
    pub clay: PropSlot,
    pub rack: PropSlot,
    /// Loading face and the adjacent body of the kiln on the work level.
    pub kiln: Option<[PropSlot; 2]>,
    /// Public retail stock and checkout are always on the grade storey.
    pub display: PropSlot,
    /// Merchandising fitted to these sales surfaces, including smaller storefronts.
    pub fitted_sales_displays: bool,
    pub wares: Vec<PropSlot>,
    /// Delivery storage behind the grade sales and work rooms.
    pub reserve: Vec<PropSlot>,
    /// Low sales fixtures grouped as the central island, also included in wares.
    pub retail_island: Vec<PropSlot>,
    /// Joined pairs of low tables flanking the grade sales entrance, separate from shelf stock.
    pub entrance_tables: Vec<[PropSlot; 2]>,
    pub checkout_run: Vec<PropSlot>,
    /// Small plants on the tops of the registered end cases.
    pub counter_plants: Vec<PropSlot>,
    pub amphora: Option<PropSlot>,
    pub checkout: PropSlot,
    /// Grade opaque wall and inward normal of a mounted glaze sample board.
    pub sample_board: Option<(Point, u8)>,
    pub checkout_plant: Option<PropSlot>,
    /// From the near carriageway edge to the public threshold.
    pub street_to_door: Vec<Point>,
}

impl PotteryShop {
    pub fn working_side(slot: PropSlot) -> Point {
        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(slot.facing)];
        Point::new(slot.point.x + dx, slot.point.y + dy)
    }
}

impl crate::BuildingPlan {
    /// A commercial workshop can be discovered from its streamed plan alone.
    pub fn is_pottery_shop(&self) -> bool {
        self.kind == crate::BuildingKind::Shop
            && self.resolved_storeys.as_ref().is_some_and(|s| {
                s.floors.iter().any(|f| {
                    f.props.iter().any(|p| {
                        p.role == crate::PropRole::MachineFrame
                            && f.cell(p.point)
                                == Some(crate::storeys::FloorCellKind::Room(
                                    crate::RoomKind::Workshop,
                                ))
                    })
                })
            })
    }
}

impl RegionalWorld {
    pub fn pottery_shops(&self) -> impl Iterator<Item = &PotteryShop> {
        self.pottery_shops.values()
    }

    pub fn pottery_shop(&self, building: Point) -> Option<&PotteryShop> {
        self.pottery_shops.get(&building)
    }
}
