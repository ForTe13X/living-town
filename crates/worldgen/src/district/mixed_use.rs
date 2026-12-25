//! A street shop with a stockroom and a dwelling above.

use crate::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorPlan, StairFlight,
        StoreyPosition,
    },
};

use super::BuildingLot;

mod shared_gallery;
use shared_gallery::SharedGallery;

const PROGRAM: u64 = 0x8868_de22_0e83_3c4b;
const SIDE_PASSAGE: u64 = 0x4927_3b9d_2765_6f65;
const TRANSVERSE_COURT: u64 = 0x5d51_bd76_3b48_ec1a;
const REAR_APPROACH: u64 = 0xc645_3f0a_2a7e_b7d3;
const STAIR_ACCESS: u64 = 0x7c21_8fe5_e4d9_170f;

/// The trade specialty shared by a shop's floor plan, inventory and presentation.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ShopGoods {
    Books,
    Groceries,
    Clothing,
    Hardware,
}

impl ShopGoods {
    /// Deterministic `v215` (and earlier) shop specialty selection.
    ///
    /// Kept stable for `version <= 215` so existing regional seeds, saves, and
    /// `diff_runner`/`stock` tests retain their exact `Books`/`Groceries`/`Clothing`
    /// assignments. New generators (`version >= SHOP_HARDWARE_REGION_GENERATOR_VERSION`,
    /// i.e. `216+`) should use [`ShopGoods::at_version`], which hashes coordinates via
    /// `.cast_unsigned()` and distributes across all 4 variants including `Hardware`.
    pub fn at(seed: u64, building: Point) -> Self {
        let mut value = seed
            ^ 0x1760_6afe_cbb2_3f85
            ^ (building.x as u64).wrapping_mul(0x95a5_68c5_05d9_b385)
            ^ (building.y as u64).wrapping_mul(0xb523_952a_06ca_481f);
        value = (value ^ (value >> 29)).wrapping_mul(0x17ad_e713_9e16_8771);
        match (value ^ (value >> 32)) % 3 {
            0 => Self::Books,
            1 => Self::Groceries,
            _ => Self::Clothing,
        }
    }

    /// Version-gated shop specialty selection.
    ///
    /// - For `version < SHOP_HARDWARE_REGION_GENERATOR_VERSION` (`<= 215`), this
    ///   delegates to [`ShopGoods::at`] for bit-identical `v215` compatibility.
    /// - For `version >= SHOP_HARDWARE_REGION_GENERATOR_VERSION` (`>= 216`), coordinates
    ///   are zero-extended via `i32::cast_unsigned` (avoiding negative-coordinate
    ///   sign-extension into the upper 32 bits) and reduced modulo 4 so
    ///   [`ShopGoods::Hardware`] is reachable.
    pub fn at_version(seed: u64, building: Point, version: u32) -> Self {
        if version < crate::regional::SHOP_HARDWARE_REGION_GENERATOR_VERSION {
            return Self::at(seed, building);
        }
        let mut value = seed
            ^ 0x1760_6afe_cbb2_3f85
            ^ u64::from(building.x.cast_unsigned()).wrapping_mul(0x95a5_68c5_05d9_b385)
            ^ u64::from(building.y.cast_unsigned()).wrapping_mul(0xb523_952a_06ca_481f);
        value = (value ^ (value >> 29)).wrapping_mul(0x17ad_e713_9e16_8771);
        match (value ^ (value >> 32)) % 4 {
            0 => Self::Books,
            1 => Self::Groceries,
            2 => Self::Clothing,
            _ => Self::Hardware,
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ShopAccessKind {
    FrontLobby,
    SidePassage,
    ExteriorStair,
    ThroughSales,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopAccess {
    pub kind: ShopAccessKind,
    pub shop_entrance: Point,
    pub stockroom_door: Point,
    /// Grade entry for residents. Exterior stairs use the lower landing; through-sales flats share the shop door.
    pub resident_entrance: Point,
    /// Cardinal walk from public pavement to the tile immediately before the grade entry.
    pub resident_approach: Vec<Point>,
    pub dwelling_door: StoreyPosition,
    /// A separately closable flat on the same open-air landing in v36.
    pub second_dwelling_door: Option<StoreyPosition>,
    pub third_dwelling_door: Option<StoreyPosition>,
    /// Ordinary communal swing between an open landing and a covered, indoor hall.
    pub gallery_hall_door: Option<StoreyPosition>,
}

impl ShopAccess {
    pub fn has_shared_gallery(&self) -> bool {
        self.second_dwelling_door.is_some()
    }

    /// Private entrances in the same order as BuildingPlan::dwellings.
    pub fn dwelling_doors(&self) -> impl Iterator<Item = StoreyPosition> + '_ {
        std::iter::once(self.dwelling_door)
            .chain(self.second_dwelling_door)
            .chain(self.third_dwelling_door)
    }

    /// Shared indoor circulation excludes all thresholds and exterior landings.
    pub fn is_gallery_hall_cell(&self, point: Point, level: i8) -> bool {
        let (Some(gate), Some(last)) = (self.gallery_hall_door, self.third_dwelling_door) else {
            return false;
        };
        if level != gate.level {
            return false;
        }
        let x = (point.x - gate.point.x) * (last.point.x - gate.point.x).signum();
        let y = (point.y - gate.point.y) * (gate.point.y - self.shop_entrance.y).signum();
        let length = gate.point.x.abs_diff(last.point.x) as i32;
        (y == -1 && (0..=2).contains(&x))
            || (y == 0 && x == 2)
            || ((1..=2).contains(&y) && (2..=length).contains(&x))
    }

    /// Interior standing square immediately across a private gallery door.
    pub fn gallery_latch_side(&self, at: StoreyPosition) -> Option<Point> {
        self.second_dwelling_door?;
        self.dwelling_doors().any(|door| at == door).then(|| {
            Point::new(
                at.point.x,
                at.point.y + (self.shop_entrance.y - at.point.y).signum(),
            )
        })
    }

    /// Whether this outdoor flight runs along the shop facade rather than along its side wall.
    pub fn is_frontage_stair(&self) -> bool {
        self.kind == ShopAccessKind::ExteriorStair
            && self
                .resident_entrance
                .x
                .abs_diff(self.dwelling_door.point.x)
                == 4
    }

    /// A deep, street-parallel flight in the service court behind the sales floor.
    pub fn is_transverse_rear_court(&self) -> bool {
        self.is_frontage_stair() && self.resident_entrance.y.abs_diff(self.shop_entrance.y) > 4
    }

    /// The outdoor flight ascends from the back of the parcel toward its street frontage.
    pub fn rises_toward_frontage(&self) -> bool {
        self.kind == ShopAccessKind::ExteriorStair
            && !self.is_frontage_stair()
            && self.resident_entrance.y.abs_diff(self.shop_entrance.y)
                > self.dwelling_door.point.y.abs_diff(self.shop_entrance.y)
    }

    /// Exterior paving or air within the parcel recess, including the exposed upper deck.
    pub fn is_exterior_stair_cell(&self, point: Point, level: i8) -> bool {
        if self.kind != ShopAccessKind::ExteriorStair || !(0..=1).contains(&level) {
            return false;
        }
        let toe = self.resident_entrance;
        let flat = self.dwelling_door.point;
        if self.is_transverse_rear_court() {
            let x = (point.x - toe.x) * (flat.x - toe.x).signum();
            let y = (point.y - toe.y) * (toe.y - self.shop_entrance.y).signum();
            if level == 1
                && self.gallery_hall_door.is_none()
                && let Some(last) = self.third_dwelling_door.or(self.second_dwelling_door)
            {
                let end = last.point.x.abs_diff(toe.x) as i32;
                let width = if self.third_dwelling_door.is_some() {
                    2
                } else {
                    1
                };
                if (0..width).contains(&y) && (4..=end).contains(&x) {
                    return true;
                }
            }
            return (0..=4).contains(&x) && (0..=2).contains(&y);
        }
        if self.is_frontage_stair() {
            let x = (point.x - flat.x) * (toe.x - flat.x).signum() + 1;
            let depth = (point.y - self.shop_entrance.y) * (flat.y - self.shop_entrance.y).signum();
            return frontage_recess(x, depth);
        }
        let side = toe.x + (toe.x - flat.x).signum();
        let back = if self.rises_toward_frontage() {
            toe.y
        } else {
            flat.y
        };
        (toe.x.min(side)..=toe.x.max(side)).contains(&point.x)
            && (self.shop_entrance.y.min(back)..=self.shop_entrance.y.max(back)).contains(&point.y)
    }

    /// Operable grade door from the sales floor into a through-sales stair hall.
    pub fn sales_stair_door(&self) -> Option<Point> {
        (self.kind == ShopAccessKind::ThroughSales).then(|| {
            let flat = self.dwelling_door.point;
            Point::new(
                flat.x,
                self.shop_entrance.y + (flat.y - self.shop_entrance.y).signum(),
            )
        })
    }
}

fn frontage_recess(x: i32, depth: i32) -> bool {
    ((-2..=5).contains(&x) && (0..=1).contains(&depth)) || ((-2..=1).contains(&x) && depth == 2)
}

fn frontage_wall(x: i32, depth: i32) -> bool {
    (x <= 1 && depth == 3) || ((2..=6).contains(&x) && depth == 2) || (x == 6 && depth < 2)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct MixedUseLayout {
    front_left: Point,
    width: i32,
    depth: i32,
    facing: i32,
    shop_x: i32,
    party_wall: i32,
    inward: i32,
    stock_wall: i32,
    stock_portal_x: i32,
    // Depth used to segment the kitchen, living hall, bedroom and bath upstairs.
    upper_hall_depth: i32,
    gallery_run: i32,
    frontage_stair: bool,
    rear_stair: bool,
    transverse: Option<RearCourt>,
    shared_gallery: Option<SharedGallery>,
    access: ShopAccessKind,
    goods: Option<ShopGoods>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct RearCourt {
    foot_x: i32,
    front_setback: i32,
}

impl MixedUseLayout {
    pub(super) fn fit(seed: u64, lot: BuildingLot) -> Option<Self> {
        if lot.kind != BuildingKind::Shop || lot.wing.is_some() || !matches!(lot.facing, -1 | 1) {
            return None;
        }
        let width = lot.body.max.x - lot.body.min.x;
        let depth = lot.body.max.y - lot.body.min.y;
        let front = if lot.facing > 0 {
            lot.body.min.y
        } else {
            lot.body.max.y - 1
        };
        let shop_x = lot.door.x - lot.body.min.x;
        let service_x = lot.service.x - lot.body.min.x;
        let service_depth = (lot.service.y - front) * lot.facing;
        if width < 9
            || depth < 13
            || lot.door.y != front
            || !(1..width - 1).contains(&shop_x)
            || !(1..width - 1).contains(&service_x)
            || !(7..depth - 1).contains(&service_depth)
        {
            return None;
        }

        let roll = sample(seed, PROGRAM, lot.door.x, lot.door.y);
        let prefer_right = roll & 1 != 0;
        let (party_wall, inward) = [prefer_right, !prefer_right]
            .into_iter()
            .map(|right| if right { (width - 3, -1) } else { (2, 1) })
            .find(|&(wall, inward)| {
                (shop_x - wall) * inward > 0 && (service_x - wall) * inward > 0
            })?;
        let stock_wall = service_depth - 1 - i32::from(roll & 2 != 0);
        let stock_portal_x = party_wall + inward * (1 + ((roll >> 8) % (width - 4) as u64) as i32);
        let upper_hall_depth = 6 + i32::from(depth >= 15 && roll & 4 != 0);
        Some(Self {
            front_left: Point::new(lot.body.min.x, front),
            width,
            depth,
            facing: lot.facing,
            shop_x,
            party_wall,
            inward,
            stock_wall,
            stock_portal_x,
            upper_hall_depth,
            gallery_run: 0,
            frontage_stair: false,
            rear_stair: false,
            transverse: None,
            shared_gallery: None,
            access: ShopAccessKind::FrontLobby,
            goods: None,
        })
    }

    pub(super) fn selected_for_side_passage(self, seed: u64) -> bool {
        let door = self.world(Point::new(self.shop_x, 0));
        sample(seed, SIDE_PASSAGE, door.x, door.y) % 100 < 50
    }

    pub(super) fn fit_side_passage(self) -> Option<Self> {
        // Moving the stair inward leaves a clear grade vestibule beside the passage.
        // The extra footprint depth keeps two usable rows in the upstairs rear rooms.
        (self.width >= 10 && self.depth >= 15).then_some(Self {
            access: ShopAccessKind::SidePassage,
            upper_hall_depth: 8,
            ..self
        })
    }

    pub(super) fn with_merchandise(self, seed: u64, version: u32) -> Self {
        Self {
            goods: Some(ShopGoods::at_version(
                seed,
                self.world(Point::new(self.shop_x, 0)),
                version,
            )),
            ..self
        }
    }

    pub(super) fn after_hours_candidate(self, seed: u64) -> Option<Self> {
        let door = self.world(Point::new(self.shop_x, 0));
        let roll = sample(seed, STAIR_ACCESS, door.x, door.y);
        let access = match roll % 100 {
            0..=12 => ShopAccessKind::ExteriorStair,
            13..=19 => ShopAccessKind::ThroughSales,
            _ => return None,
        };
        let mut layout = Self { access, ..self };
        if access == ShopAccessKind::ExteriorStair {
            // The flight ends before the private door. The surplus of frontage depth
            // makes a gallery linking the landing to the entrance above the shop.
            if self.depth >= 15 {
                layout.upper_hall_depth = 8;
                // Five stair positions plus the enclosing return wall must clear
                // the original sales entrance and the two upstairs bedroom rows.
                layout.frontage_stair = self.unit_x(Point::new(self.shop_x, 0)) >= 7;
            }
            layout.gallery_run = match (roll >> 16) % 8 {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            }
            .min(layout.upper_hall_depth - 5);
        }
        Some(layout)
    }

    /// Leave a continuous grade passage beside the flight and turn at the rear foot.
    pub(super) fn fit_rear_approach(self, seed: u64) -> Option<Self> {
        if self.access != ShopAccessKind::ExteriorStair {
            return None;
        }
        let door = self.world(Point::new(self.shop_x, 0));
        let choice = sample(seed, REAR_APPROACH, door.x, door.y);
        if choice.is_multiple_of(4) {
            return None;
        }
        // Keep room for the kitchen above the front of the store and reserve
        // a rear return wall or connected stock annex behind the foot.
        let toe = (self.depth - 2 - ((choice >> 8) % 3) as i32).max(10);
        let gallery_run = self.gallery_run.min(toe - 10);
        Some(Self {
            rear_stair: true,
            frontage_stair: false,
            upper_hall_depth: toe - 4 - gallery_run,
            gallery_run,
            ..self
        })
    }

    /// Fit the five-square flight across an open service court. A corner wing can use
    /// the reserved end margin of the block; a midblock setback releases front land.
    pub(super) fn fit_transverse(
        self,
        seed: u64,
        version: u32,
        lot: BuildingLot,
        corner: Option<(i32, i32)>,
    ) -> Option<BuildingLot> {
        if self.access != ShopAccessKind::ExteriorStair {
            return None;
        }
        let roll = sample(seed, TRANSVERSE_COURT, lot.door.x, lot.door.y);
        if roll % 100 >= if corner.is_some() { 90 } else { 79 } {
            return None;
        }
        let available = (self.depth - 14).min(7);
        let setback = if corner.is_none() && available >= 3 && !(roll >> 12).is_multiple_of(4) {
            3 + ((roll >> 18) % (available - 2) as u64) as i32
        } else {
            0
        };
        let mut fitted = lot;
        fitted.door.y += setback * self.facing;
        if self.facing > 0 {
            fitted.body.min.y += setback;
        } else {
            fitted.body.max.y -= setback;
        }
        let depth = self.depth - setback;
        for inward in [self.inward, -self.inward] {
            if corner.is_some_and(|(side, _)| side != inward) {
                continue;
            }
            let edge = if inward > 0 { 0 } else { self.width - 1 };
            let foot_x = edge - corner.map_or(0, |(_, margin)| margin) * inward;
            let layout = Self {
                front_left: Point::new(self.front_left.x, fitted.door.y),
                depth,
                inward,
                party_wall: edge + 2 * inward,
                stock_wall: self.stock_wall - setback,
                upper_hall_depth: if depth >= 15 { 8 } else { 7 },
                gallery_run: 0,
                frontage_stair: false,
                rear_stair: false,
                transverse: Some(RearCourt {
                    foot_x,
                    front_setback: setback,
                }),
                ..self
            }
            .with_merchandise(seed, version);
            let foot = layout.resident_local();
            let stock = Point::new(layout.stock_portal_x, layout.stock_wall);
            let supply = layout.local(lot.service);
            // The stock door must open onto stock, including its first interior step.
            // The original supply remains a usable storage cell beyond that door.
            if layout.ground_cell(stock) != FloorCellKind::Door
                || layout.ground_cell(Point::new(stock.x, stock.y + 1))
                    != FloorCellKind::Room(RoomKind::Storage)
                || layout.ground_cell(supply) != FloorCellKind::Room(RoomKind::Storage)
            {
                continue;
            }
            if corner.is_some() {
                let start = layout.world(Point::new(foot.x, foot.y - 1));
                let end = layout.world(Point::new(edge - inward, depth - 1));
                fitted.wing = Some(super::Rect {
                    min: Point::new(start.x.min(end.x), start.y.min(end.y)),
                    max: Point::new(start.x.max(end.x) + 1, start.y.max(end.y) + 1),
                });
            }
            fitted.program = Some(super::LotProgram::MixedUse(layout));
            return Some(fitted);
        }
        None
    }

    pub(super) fn with_shared_gallery(self, seed: u64, version: u32) -> Self {
        Self {
            shared_gallery: SharedGallery::fit(self, seed).map(|g| {
                if version >= crate::regional::THREE_FLAT_SHOP_REGION_GENERATOR_VERSION {
                    g.fit_third(self, seed, version)
                } else {
                    g
                }
            }),
            ..self
        }
    }

    pub(super) fn dwelling_count(self) -> u8 {
        self.shared_gallery.map_or(1, SharedGallery::unit_count)
    }

    pub(super) fn has_exterior_stair(self) -> bool {
        self.access == ShopAccessKind::ExteriorStair
    }

    /// Shared by the plan's fixture listing and the versioned point collision query.
    pub(super) fn ground_fixture(self, point: Point, supply: Point) -> Option<PropSlot> {
        let goods = self.goods?;
        let local = self.local(point);
        if point == supply
            || !(0..self.width).contains(&local.x)
            || !(0..self.depth).contains(&local.y)
        {
            return None;
        }
        let x = self.unit_x(local);
        let y = local.y;
        if let Some(court) = self.transverse {
            let dx = (local.x - court.foot_x) * self.inward;
            if y >= self.stock_wall && (dx <= 7 || local.x == self.stock_portal_x) {
                return None; // Keep both sides of the court return and the stock receiving aisle clear.
            }
        }
        let far_wall = self.width - 4;
        let back = self.depth - 2;
        if self.access == ShopAccessKind::ExteriorStair && x <= 1 && y == back {
            // Keep the back-of-house extension connected to the stock aisle.
            return None;
        }
        let mut facing = if self.facing > 0 { 0 } else { 2 };
        let checkout = if self.frontage_stair {
            self.unit_x(Point::new(self.shop_x, 0)) + 1
        } else {
            1
        };
        let role = match self.ground_cell(local) {
            FloorCellKind::Room(RoomKind::Retail) if (x, y) == (checkout, 2) => PropRole::Counter,
            FloorCellKind::Room(RoomKind::Retail) if (x, y) == (far_wall, 2) => PropRole::Table,
            FloorCellKind::Room(RoomKind::Retail) => {
                let (role, direction) = self.sales_fixture(goods, x, y)?;
                facing = if direction * self.inward > 0 { 1 } else { 3 };
                role
            }
            FloorCellKind::Room(RoomKind::Storage)
                if y == back && self.stock_shelf(x) && local.x != self.stock_portal_x =>
            {
                PropRole::Shelf
            }
            _ => return None,
        };
        Some(PropSlot {
            point,
            role,
            facing,
        })
    }

    fn sales_fixture(self, goods: ShopGoods, x: i32, y: i32) -> Option<(PropRole, i32)> {
        let width = self.width - 4;
        let (pitch, columns, target) = match goods {
            ShopGoods::Books => (3, (width + 1) / 3 + (width - 1) / 3, 31),
            ShopGoods::Groceries => (3, (width + 1) / 3 + (width - 1) / 3, 29),
            ShopGoods::Clothing => (4, (width + 2) / 4 + width / 4, 14),
            ShopGoods::Hardware => (4, (width + 2) / 4 + width / 4, 25),
        };
        // Back-to-back fixtures use the clear aisle facing away from the pair.
        let direction = match x % pitch {
            2 => -1,
            column if column == 3 % pitch && x < width => 1,
            _ => return None,
        };
        let [first, second] = self.sales_partitions();
        let (near, far) = if first == 0 {
            (0, self.stock_wall)
        } else if y < first {
            (0, first)
        } else if second == 0 {
            (first, self.stock_wall)
        } else if y < second {
            (first, second)
        } else {
            (second, self.stock_wall)
        };
        let depth = far - near - 1;
        let r = y - near;
        if !(2..depth).contains(&r) {
            return None;
        }
        let interior = depth - 2;
        let front_fixtures = if near == 0 { 2 } else { 0 };
        let rack_area = target * width * depth - 100 * front_fixtures;
        let rows = ((rack_area + 50 * columns) / (100 * columns)).clamp(1, interior - interior / 5);
        let groups = (rows + 3) / 4;
        let group_length = (rows + groups - 1) / groups;
        // Keep every arrival row clear, and gap long runs with transverse aisles.
        let gap = if rows + 2 * (groups - 1) <= interior {
            2
        } else {
            1
        };
        let period = group_length + gap;
        let group = (r - 2) / period;
        if (r - 2) % period >= (rows - group * group_length).min(group_length) {
            return None;
        }
        let stripe = (x - 2) / pitch;
        let role = match goods {
            ShopGoods::Groceries if (stripe + group) % 3 == 1 => PropRole::Table,
            ShopGoods::Clothing if (stripe + group) % 3 == 2 => PropRole::Table,
            _ => PropRole::Shelf,
        };
        Some((role, direction))
    }

    fn stock_shelf(self, x: i32) -> bool {
        match self.depth - 2 - self.stock_wall {
            2 => matches!(x % 5, 1..=3),
            3.. => x % 6 != 0,
            _ => false,
        }
    }

    fn sales_partitions(self) -> [i32; 2] {
        let rows = self.stock_wall - 1;
        let area = (self.width - 4) * rows;
        if self.goods.is_none() {
            [0, 0]
        } else if rows >= 11 && area >= 140 {
            [self.stock_wall / 3, self.stock_wall * 2 / 3]
        } else if rows >= 7 && area >= 80 {
            [self.stock_wall / 2, 0]
        } else {
            [0, 0]
        }
    }

    pub(super) fn access(self) -> ShopAccess {
        let resident = self.resident_local();
        let (x, last) = match self.access {
            ShopAccessKind::ExteriorStair if self.transverse.is_some() => {
                (resident.x - self.inward, resident.y)
            }
            ShopAccessKind::FrontLobby | ShopAccessKind::ThroughSales => (resident.x, -1),
            ShopAccessKind::ExteriorStair if self.rear_stair => {
                (resident.x - self.inward, resident.y)
            }
            ShopAccessKind::ExteriorStair => (resident.x, resident.y - 1),
            ShopAccessKind::SidePassage => (resident.x - self.inward, resident.y),
        };
        ShopAccess {
            kind: self.access,
            shop_entrance: self.world(Point::new(self.shop_x, 0)),
            stockroom_door: self.world(Point::new(self.stock_portal_x, self.stock_wall)),
            resident_entrance: self.world(resident),
            resident_approach: (-1 - self.transverse.map_or(0, |c| c.front_setback)..=last)
                .map(|y| self.world(Point::new(x, y)))
                .collect(),
            second_dwelling_door: self.shared_gallery.map(|gallery| StoreyPosition {
                point: self.world(gallery.second_door(self)),
                level: 1,
            }),
            third_dwelling_door: self
                .shared_gallery
                .and_then(|g| g.third_door(self))
                .map(|p| StoreyPosition {
                    point: self.world(p),
                    level: 1,
                }),
            gallery_hall_door: self.shared_gallery.filter(|g| g.has_hall()).map(|_| {
                StoreyPosition {
                    point: self.world(self.unit_door()),
                    level: 1,
                }
            }),
            dwelling_door: StoreyPosition {
                point: self.world(
                    self.shared_gallery
                        .map_or_else(|| self.unit_door(), |g| g.first_door(self)),
                ),
                level: 1,
            },
        }
    }

    fn resident_local(self) -> Point {
        if let Some(court) = self.transverse {
            return Point::new(court.foot_x, self.depth - 3);
        }
        match self.access {
            ShopAccessKind::FrontLobby => Point::new(self.private_x(), 0),
            ShopAccessKind::SidePassage => Point::new(self.private_x() - self.inward, 3),
            ShopAccessKind::ExteriorStair if self.frontage_stair => {
                Point::new(self.party_wall + 5 * self.inward, 1)
            }
            ShopAccessKind::ExteriorStair if self.rear_stair => Point::new(
                self.private_x(),
                self.upper_hall_depth + self.gallery_run + 4,
            ),
            ShopAccessKind::ExteriorStair => Point::new(
                self.private_x(),
                self.upper_hall_depth - 4 - self.gallery_run,
            ),
            ShopAccessKind::ThroughSales => Point::new(self.shop_x, 0),
        }
    }

    fn unit_door(self) -> Point {
        if let Some(court) = self.transverse {
            Point::new(court.foot_x + 4 * self.inward, self.depth - 4)
        } else if self.frontage_stair {
            Point::new(self.party_wall + self.inward, 3)
        } else {
            Point::new(self.party_wall, self.upper_hall_depth)
        }
    }

    pub(super) const fn storeys(self) -> u8 {
        2
    }

    pub(super) fn feature(self, point: Point) -> Option<Feature> {
        match self.ground_cell(self.local(point)) {
            FloorCellKind::Wall => Some(Feature::Wall),
            FloorCellKind::Door => Some(Feature::Door),
            _ => None,
        }
    }

    pub(super) fn room(self, point: Point) -> RoomKind {
        match self.ground_cell(self.local(point)) {
            FloorCellKind::Room(room) => room,
            _ => RoomKind::Circulation,
        }
    }

    pub(super) fn finish(self, ground: &mut BuildingPlan) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let run: [Point; 5] = std::array::from_fn(|offset| {
            let offset = offset as i32;
            if let Some(court) = self.transverse {
                self.world(Point::new(
                    court.foot_x + offset * self.inward,
                    self.depth - 3,
                ))
            } else if self.frontage_stair {
                self.world(Point::new(self.party_wall + (5 - offset) * self.inward, 1))
            } else if self.rear_stair {
                self.world(Point::new(
                    self.private_x(),
                    self.resident_local().y - offset,
                ))
            } else {
                self.world(Point::new(
                    self.private_x(),
                    self.upper_hall_depth - 4 - self.gallery_run + offset,
                ))
            }
        });
        let [lower, first, middle, last, upper] = run;
        let flight = StairFlight {
            lower: StoreyPosition {
                point: lower,
                level: 0,
            },
            upper: StoreyPosition {
                point: upper,
                level: 1,
            },
            treads: [first, middle, last],
        };

        let far_wall = self.width - 4;
        let back = self.depth - 2;
        let ground_props = if self.goods.is_some() {
            ground
                .tiles
                .iter()
                .filter_map(|&p| self.ground_fixture(p, ground.supply))
                .collect()
        } else {
            [
                (1, 2, PropRole::Counter),
                (1, 3, PropRole::Shelf),
                (far_wall, 2, PropRole::Table),
                (1, back, PropRole::Shelf),
                (far_wall, back, PropRole::Shelf),
            ]
            .into_iter()
            .filter(|&(x, y, _)| {
                self.party_wall + self.inward * x != self.stock_portal_x || y != self.stock_wall + 1
            })
            .map(|(x, y, role)| self.fixture(x, y, role))
            .filter(|prop| prop.point != ground.supply)
            .collect()
        };
        if let Some(gallery) = self.shared_gallery {
            let mut grade = self.floor(&ground.tiles, 0, ground_props, Self::ground_cell);
            face_aisles(&mut grade);
            ground.props.clone_from(&grade.props);
            let (upper, units) = gallery.floor(self, &ground.tiles, flight);
            return (
                BuildingStoreys {
                    upper_home: Default::default(),
                    lodging: Default::default(),
                    kitchen_runs: Default::default(),
                    domestic_rooms: Default::default(),
                    seating: Default::default(),
                    id: ground.id,
                    floors: vec![grade, upper],
                    stairs: vec![flight],
                },
                units,
            );
        }
        let side_passage = self.access == ShopAccessKind::SidePassage;
        let mut upper_slots = vec![
            (1, 1, PropRole::Counter),
            (2, 1, PropRole::Shelf),
            (far_wall, 1, PropRole::Table),
            (far_wall - 1, 1, PropRole::Chair),
        ];
        if self.transverse.is_some() {
            upper_slots = vec![
                (far_wall, 1, PropRole::Counter),
                (far_wall - 2, 1, PropRole::Shelf),
                (far_wall - 1, 3, PropRole::Table),
                (far_wall - 2, 3, PropRole::Chair),
            ];
        } else if self.frontage_stair {
            upper_slots[0] = (2, 3, PropRole::Counter);
            upper_slots[1] = (3, 3, PropRole::Shelf);
        }
        if side_passage {
            upper_slots.extend([
                (far_wall, self.upper_hall_depth - 1, PropRole::Table),
                (far_wall, self.upper_hall_depth, PropRole::Chair),
                (2, back, PropRole::Counter),
                (far_wall - 1, back, PropRole::Cot),
                (far_wall, back, PropRole::Lamp),
                (1, back, PropRole::Chair),
                (far_wall - 1, back - 1, PropRole::Cot),
            ]);
        } else {
            upper_slots.extend([
                (2, self.upper_hall_depth - 1, PropRole::Table),
                (3, self.upper_hall_depth - 1, PropRole::Chair),
                (2, back, PropRole::Counter),
                (far_wall - 1, back, PropRole::Cot),
                (far_wall, back, PropRole::Lamp),
            ]);
        }
        let upper_props = upper_slots
            .into_iter()
            .map(|(x, y, role)| {
                self.fixture(
                    x,
                    if self.transverse.is_some() {
                        self.depth - 1 - y
                    } else {
                        y
                    },
                    role,
                )
            })
            .filter(|slot| {
                self.transverse.is_none()
                    || matches!(
                        self.upper_cell(self.local(slot.point)),
                        FloorCellKind::Room(_)
                    )
            })
            .collect();
        let mut ground_floor = self.floor(&ground.tiles, 0, ground_props, Self::ground_cell);
        let mut upper_floor = self.floor(&ground.tiles, 1, upper_props, Self::upper_cell);
        if self.access == ShopAccessKind::ExteriorStair {
            // The open court is cut through the upper footprint. Only the stairwell
            // voids and the supported landing belong to the storey in this recess.
            upper_floor.cells.retain(|cell| {
                let local = self.local(cell.point);
                !self.open_recess(local)
                    || self.upper_gallery(local)
                    || flight.treads.contains(&cell.point)
            });
        }
        if matches!(
            self.access,
            ShopAccessKind::ExteriorStair | ShopAccessKind::ThroughSales
        ) {
            face_aisles(&mut ground_floor);
            face_aisles(&mut upper_floor);
        }
        ground.props.clone_from(&ground_floor.props);
        let unit_door = self.world(self.unit_door());
        let dwelling = DwellingPlan {
            entrance: StoreyPosition {
                point: unit_door,
                level: 1,
            },
            cells: upper_floor
                .cells
                .iter()
                .filter_map(|cell| {
                    let local = self.local(cell.point);
                    (cell.kind.walkable()
                        && (cell.point == unit_door
                            || ((self.unit_x(local) > 0
                                || (self.transverse.is_some() && self.unit_x(local) == 0))
                                && !(self.access == ShopAccessKind::ExteriorStair
                                    && self.open_recess(local)))))
                    .then_some(cell.point)
                })
                .collect(),
        };
        (
            BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: ground.id,
                floors: vec![ground_floor, upper_floor],
                stairs: vec![flight],
            },
            vec![dwelling],
        )
    }

    fn floor(
        self,
        points: &[Point],
        level: i8,
        props: Vec<PropSlot>,
        kind_at: fn(Self, Point) -> FloorCellKind,
    ) -> FloorPlan {
        let mut cells = points
            .iter()
            .map(|&point| FloorCell {
                point,
                kind: kind_at(self, self.local(point)),
            })
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|cell| cell.point);
        FloorPlan {
            edges: Vec::new(),
            level,
            cells,
            props,
        }
    }

    fn ground_cell(self, local: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};

        if let Some(court) = self.transverse {
            let dx = (local.x - court.foot_x) * self.inward;
            if self.open_recess(local) {
                return Room(RoomKind::Circulation);
            }
            if ((0..=4).contains(&dx) && local.y == self.depth - 4)
                || (dx == 5 && local.y >= self.depth - 3)
            {
                return Wall;
            }
        } else if self.access == ShopAccessKind::ExteriorStair {
            if self.open_recess(local) {
                return Room(RoomKind::Circulation);
            }
            if self.frontage_stair && frontage_wall(self.unit_x(local), local.y) {
                return Wall;
            }
            if self.unit_x(local) == -1 {
                return if (!self.frontage_stair && local.y == self.recess_end() + 1)
                    || self.outer(local)
                {
                    Wall
                } else {
                    Room(RoomKind::Storage)
                };
            }
            if self.unit_x(local) == 0
                && local.y == self.depth - 2
                && (!self.rear_stair || local.y > self.recess_end() + 1)
            {
                return Room(RoomKind::Storage);
            }
        }
        if self.access == ShopAccessKind::ThroughSales && local == Point::new(self.party_wall, 1) {
            return Door;
        }
        if (local.y == 0 && local.x == self.shop_x) || local == self.resident_local() {
            Door
        } else if self.outer(local) || (self.transverse.is_none() && local.x == self.party_wall) {
            Wall
        } else if self.transverse.is_none() && local.x == self.private_x() {
            Room(RoomKind::Circulation)
        } else if local.y == self.stock_wall {
            if local.x == self.stock_portal_x {
                Door
            } else {
                Wall
            }
        } else if local.y > self.stock_wall {
            Room(RoomKind::Storage)
        } else if self.sales_partitions().contains(&local.y) {
            let aisle = self.width / 2 - 1 + i32::from(local.y > self.stock_wall / 2);
            if self.unit_x(local) == aisle {
                Door
            } else {
                Wall
            }
        } else {
            Room(RoomKind::Retail)
        }
    }

    fn recess_end(self) -> i32 {
        if self.rear_stair {
            self.resident_local().y
        } else {
            self.upper_hall_depth
        }
    }

    fn open_recess(self, local: Point) -> bool {
        if let Some(court) = self.transverse {
            return (0..=4).contains(&((local.x - court.foot_x) * self.inward))
                && local.y >= self.depth - 3;
        }
        if self.frontage_stair {
            frontage_recess(self.unit_x(local), local.y)
        } else {
            self.unit_x(local) < 0 && local.y <= self.recess_end()
        }
    }

    fn upper_gallery(self, local: Point) -> bool {
        if let Some(court) = self.transverse {
            return self.open_recess(local) && local.x == court.foot_x + 4 * self.inward;
        }
        if self.frontage_stair {
            return (0..=1).contains(&self.unit_x(local)) && local.y <= 2;
        }
        let landing = self.upper_hall_depth;
        let deck = if self.rear_stair {
            landing..=landing + self.gallery_run
        } else {
            landing - self.gallery_run..=landing
        };
        self.open_recess(local)
            && deck.contains(&local.y)
            && (self.gallery_run > 0 || local.x == self.private_x())
    }

    fn upper_cell(self, mut local: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Opening, Room, Wall};

        let landing = self.upper_hall_depth;
        let kitchen_wall = landing - 2;
        let bedroom_wall = landing + 2;
        let x = self.unit_x(local);
        let last = self.width - 4;
        let side_passage = self.access == ShopAccessKind::SidePassage;
        if let Some(court) = self.transverse {
            if self.upper_gallery(local) {
                return Room(RoomKind::Circulation);
            }
            if self.open_recess(local) {
                return Opening;
            }
            if self.unit_door() == local {
                return Door;
            }
            if x == 0 && local.x == self.unit_door().x && local.y == self.depth - 5 {
                return Room(RoomKind::Kitchen);
            }
            let dx = (local.x - court.foot_x) * self.inward;
            if x <= 0
                || (dx <= 4 && local.y == self.depth - 4)
                || (dx == 5 && local.y >= self.depth - 3)
            {
                return Wall;
            }
            local.y = self.depth - 1 - local.y;
        } else if self.access == ShopAccessKind::ExteriorStair {
            if self.upper_gallery(local) {
                return Room(RoomKind::Circulation);
            }
            if (self.rear_stair || self.frontage_stair) && self.open_recess(local) {
                return Opening;
            }
            if self.frontage_stair {
                if local == self.unit_door() {
                    return Door;
                }
                if x <= 0 || frontage_wall(x, local.y) {
                    return Wall;
                }
            }
        }
        // The landing touches the unit door across the party wall. The hall
        // inside the unit reaches the kitchen and both rear rooms.
        if self.outer(local) {
            Wall
        } else if x == -1 {
            match local.y {
                y if y == landing => Room(RoomKind::Circulation),
                y if y < landing => Opening,
                _ => Wall,
            }
        } else if x == 0 {
            if local.y == landing { Door } else { Wall }
        } else if local.y == kitchen_wall {
            let portal = if side_passage { 1 } else { last - 1 };
            if x == portal { Door } else { Wall }
        } else if local.y < kitchen_wall {
            Room(RoomKind::Kitchen)
        } else if local.y == bedroom_wall {
            if x == 1 || x == last { Door } else { Wall }
        } else if local.y < bedroom_wall {
            match (side_passage, x) {
                (true, 1) => Room(RoomKind::Circulation),
                (true, 2) if local.y == landing => Door,
                (true, 2) => Wall,
                _ => Room(RoomKind::Living),
            }
        } else {
            let bath_wall = (last / 3 + 1).clamp(3, last - 2);
            if x < bath_wall {
                Room(RoomKind::Bath)
            } else if x == bath_wall {
                Wall
            } else {
                Room(RoomKind::Rest)
            }
        }
    }

    fn local(self, point: Point) -> Point {
        Point::new(
            point.x - self.front_left.x,
            (point.y - self.front_left.y) * self.facing,
        )
    }

    fn world(self, local: Point) -> Point {
        Point::new(
            self.front_left.x + local.x,
            self.front_left.y + local.y * self.facing,
        )
    }

    fn outer(self, local: Point) -> bool {
        local.x == 0 || local.x == self.width - 1 || local.y == 0 || local.y == self.depth - 1
    }

    fn private_x(self) -> i32 {
        self.party_wall - self.inward
    }

    fn unit_x(self, local: Point) -> i32 {
        (local.x - self.party_wall) * self.inward
    }

    fn fixture(self, x: i32, depth: i32, role: PropRole) -> PropSlot {
        PropSlot {
            point: self.world(Point::new(self.party_wall + self.inward * x, depth)),
            role,
            facing: if self.facing > 0 { 0 } else { 2 },
        }
    }
}

fn face_aisles(floor: &mut FloorPlan) {
    use std::collections::BTreeSet;
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let clear: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind.walkable() && !occupied.contains(&cell.point))
        .map(|cell| cell.point)
        .collect();
    for slot in &mut floor.props {
        let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        for turn in 0..4 {
            let facing = (slot.facing + turn) % 4;
            let (dx, dy) = sides[usize::from(facing)];
            if clear.contains(&Point::new(slot.point.x + dx, slot.point.y + dy)) {
                slot.facing = facing;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use super::*;
    use crate::district::Rect;

    #[test]
    fn retail_stock_and_private_dwelling_have_separate_portal_graphs() {
        let mut sides = BTreeSet::new();
        let mut stock_depths = BTreeSet::new();
        let mut stair_depths = BTreeSet::new();
        for (width, depth) in [(9, 13), (11, 15), (18, 18), (27, 21)] {
            for facing in [-1, 1] {
                for seed in 0..24 {
                    let mut lot = shop_lot(width, depth, facing);
                    if seed % 3 == 0 {
                        lot.service.y += facing;
                    }
                    let layout = MixedUseLayout::fit(seed, lot).unwrap();
                    assert_eq!(MixedUseLayout::fit(seed, lot), Some(layout));
                    sides.insert(layout.inward);
                    stock_depths.insert(layout.local(lot.service).y - layout.stock_wall);
                    stair_depths.insert(layout.upper_hall_depth - 4);

                    let mut plan = lot.plan();
                    assert!(
                        plan.tiles
                            .iter()
                            .any(|point| point.chunk() != lot.door.chunk())
                    );
                    let (storeys, dwellings) = layout.finish(&mut plan);
                    let ground = storeys.floor(0).unwrap();
                    let upper = storeys.floor(1).unwrap();
                    assert_eq!(storeys.floors.len(), usize::from(layout.storeys()));
                    assert_eq!(ground.props, plan.props);
                    assert_floor(ground, &plan.tiles);
                    assert_floor(upper, &plan.tiles);
                    for cell in &ground.cells {
                        let feature = layout.feature(cell.point);
                        assert_eq!(
                            feature == Some(Feature::Wall),
                            cell.kind == FloorCellKind::Wall
                        );
                        assert_eq!(
                            feature == Some(Feature::Door),
                            cell.kind == FloorCellKind::Door
                        );
                        if let FloorCellKind::Room(room) = cell.kind {
                            assert_eq!(layout.room(cell.point), room);
                        }
                    }

                    let flight = storeys.stairs[0];
                    assert_eq!(storeys.stair_at(flight.lower, true), Some(flight.upper));
                    assert_eq!(storeys.stair_at(flight.upper, false), Some(flight.lower));
                    assert!(flight.treads.iter().all(|&point| {
                        upper.cell(point) == Some(FloorCellKind::Opening)
                            && ground.cell(point)
                                == Some(FloorCellKind::Room(RoomKind::Circulation))
                    }));

                    let private_door = layout.world(Point::new(layout.private_x(), 0));
                    let stock_door =
                        layout.world(Point::new(layout.stock_portal_x, layout.stock_wall));
                    for door in [lot.door, private_door, stock_door] {
                        assert_eq!(ground.cell(door), Some(FloorCellKind::Door));
                    }
                    for door in [lot.door, private_door] {
                        let outside = Point::new(door.x, door.y - facing);
                        assert!(!lot.contains(outside));
                    }
                    let public = reachable(ground, lot.door, None);
                    let private = reachable(ground, private_door, None);
                    assert!(public.is_disjoint(&private));
                    assert_eq!(
                        public.union(&private).copied().collect::<BTreeSet<_>>(),
                        walkable(ground)
                    );
                    assert!(public.contains(&lot.service));
                    assert!(private.contains(&flight.lower.point));
                    assert!(!reachable(ground, lot.door, Some(stock_door)).contains(&lot.service));
                    assert_eq!(
                        ground.cell(lot.service),
                        Some(FloorCellKind::Room(RoomKind::Storage))
                    );
                    assert!(ground.props.iter().all(|prop| prop.point != lot.service));

                    let [dwelling] = dwellings.as_slice() else {
                        panic!("expected a single dwelling")
                    };
                    assert_eq!(dwelling.entrance.level, 1);
                    assert_eq!(
                        upper.cell(dwelling.entrance.point),
                        Some(FloorCellKind::Door)
                    );
                    let closed_unit =
                        reachable(upper, flight.upper.point, Some(dwelling.entrance.point));
                    assert_eq!(closed_unit, BTreeSet::from([flight.upper.point]));
                    let open_unit = reachable(upper, flight.upper.point, None);
                    assert_eq!(open_unit, walkable(upper));
                    assert!(dwelling.cells.contains(&dwelling.entrance.point));
                    assert!(!dwelling.cells.contains(&flight.upper.point));
                    for room in [
                        RoomKind::Living,
                        RoomKind::Bath,
                        RoomKind::Kitchen,
                        RoomKind::Rest,
                    ] {
                        assert!(dwelling.cells.iter().any(|point| {
                            open_unit.contains(point)
                                && upper.cell(*point) == Some(FloorCellKind::Room(room))
                        }));
                    }
                }
            }
        }
        assert_eq!(sides, BTreeSet::from([-1, 1]));
        assert_eq!(stock_depths, BTreeSet::from([1, 2]));
        assert_eq!(stair_depths, BTreeSet::from([2, 3]));
    }

    #[test]
    fn both_stair_axes_fit_clear_supported_rooms_at_the_smallest_and_largest_frontages() {
        let mut axis = BTreeSet::new();
        let mut fitted = 0;
        let mut rear_fits = 0;
        for width in [9, 12, 17, 18, 21, 27] {
            for depth in [13, 15, 18, 21] {
                for facing in [-1, 1] {
                    let lot = shop_lot(width, depth, facing);
                    let shell = lot.plan();
                    for seed in 0..64 {
                        let Some(layout) = MixedUseLayout::fit(seed, lot)
                            .and_then(|s| s.after_hours_candidate(seed))
                        else {
                            continue;
                        };
                        for layout in [Some(layout), layout.fit_rear_approach(seed)]
                            .into_iter()
                            .flatten()
                        {
                            let mut plan = shell.clone();
                            let (storeys, dwellings) = layout
                                .with_merchandise(seed, crate::regional::REGION_GENERATOR_VERSION)
                                .finish(&mut plan);
                            let access = layout.access();
                            let grade = storeys.floor(0).unwrap();
                            let upper = storeys.floor(1).unwrap();
                            let flight = storeys.stairs[0];
                            let customer = reachable(grade, lot.door, None);
                            let resident = reachable(grade, access.resident_entrance, None);
                            assert!(customer.contains(&lot.service));
                            assert!(resident.contains(&flight.lower.point));
                            assert_eq!(
                                customer.is_disjoint(&resident),
                                access.kind == ShopAccessKind::ExteriorStair
                            );
                            assert_eq!(
                                customer.union(&resident).copied().collect::<BTreeSet<_>>(),
                                walkable(grade),
                                "grade vacancy at {width}×{depth} seed {seed} {:?}",
                                access.kind
                            );
                            let furnished = reachable(upper, flight.upper.point, None);
                            assert_eq!(
                                furnished,
                                walkable(upper),
                                "upper {width}×{depth} seed {seed}"
                            );
                            let shut = reachable(
                                upper,
                                flight.upper.point,
                                Some(access.dwelling_door.point),
                            );
                            assert!(dwellings[0].cells.iter().all(|p| !shut.contains(p)));
                            assert!(
                                flight
                                    .treads
                                    .iter()
                                    .all(|&p| upper.cell(p) == Some(FloorCellKind::Opening))
                            );
                            if access.kind == ShopAccessKind::ExteriorStair {
                                axis.insert((
                                    access.is_frontage_stair(),
                                    access.rises_toward_frontage(),
                                    facing,
                                    layout.inward,
                                ));
                                if access.rises_toward_frontage() {
                                    rear_fits += 1;
                                    let foot = layout.local(flight.lower.point);
                                    let head = layout.local(flight.upper.point);
                                    assert!(foot.y >= 10);
                                    assert_eq!(head, Point::new(foot.x, foot.y - 4));
                                    assert_eq!(upper.cell(flight.lower.point), None);
                                    assert_eq!(dwellings[0].entrance, access.dwelling_door);
                                    let last = *access.resident_approach.last().unwrap();
                                    assert_eq!(
                                        layout.local(last),
                                        Point::new(foot.x - layout.inward, foot.y)
                                    );
                                    assert!(access.resident_approach.iter().skip(1).all(|&p| {
                                        grade.cell(p)
                                            == Some(FloorCellKind::Room(RoomKind::Circulation))
                                            && grade.props.iter().all(|slot| slot.point != p)
                                    }));
                                    for p in [flight.lower.point].into_iter().chain(flight.treads) {
                                        assert_eq!(
                                            grade.cell(Point::new(p.x + layout.inward, p.y)),
                                            Some(FloorCellKind::Wall)
                                        );
                                    }
                                }
                                for cell in &grade.cells {
                                    if access.is_exterior_stair_cell(cell.point, 0) {
                                        assert_eq!(
                                            cell.kind,
                                            FloorCellKind::Room(RoomKind::Circulation)
                                        );
                                    }
                                }
                            }
                            fitted += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(axis.len(), 12);
        assert!(rear_fits > 250);
        assert!(fitted > 500);
        eprintln!(
            "contracted and wide furnished fits verified: {fitted}, including {rear_fits} rear approaches"
        );
    }

    #[test]
    fn transverse_courts_fit_furnished_shops_on_both_corners_and_recessed_frontages() {
        let mut classes = BTreeSet::new();
        let mut visited = 0;
        for width in [9, 10, 11, 13, 15, 20, 27] {
            for depth in 13..=21 {
                for facing in [-1, 1] {
                    let lot = shop_lot(width, depth, facing);
                    for seed in 0..52 {
                        let Some(layout) = MixedUseLayout::fit(seed, lot)
                            .and_then(|l| l.after_hours_candidate(seed))
                        else {
                            continue;
                        };
                        for corner in [None, Some((1, 1)), Some((-1, 2))] {
                            let Some(fitted) = layout.fit_transverse(
                                seed,
                                crate::regional::REGION_GENERATOR_VERSION,
                                lot,
                                corner,
                            ) else {
                                continue;
                            };
                            let access = fitted.shop_access().unwrap();
                            let plan = fitted.plan();
                            let storeys = plan.resolved_storeys.as_ref().unwrap();
                            let ground = storeys.floor(0).unwrap();
                            let upper = storeys.floor(1).unwrap();
                            let flight = storeys.stairs[0];
                            let shop = reachable(ground, fitted.door, None);
                            let court = reachable(ground, flight.lower.point, None);
                            assert!(shop.contains(&lot.service));
                            assert!(shop.is_disjoint(&court));
                            assert_eq!(
                                shop.union(&court).copied().collect::<BTreeSet<_>>(),
                                walkable(ground),
                                "grade {width}x{depth} seed {seed} corner {corner:?}"
                            );
                            assert!(
                                !reachable(ground, fitted.door, Some(access.stockroom_door))
                                    .contains(&lot.service)
                            );
                            assert_eq!(court.len(), 15);
                            let all = reachable(upper, flight.upper.point, None);
                            assert_eq!(
                                all,
                                walkable(upper),
                                "upper {width}x{depth} seed {seed} corner {corner:?}"
                            );
                            let locked = reachable(
                                upper,
                                flight.upper.point,
                                Some(access.dwelling_door.point),
                            );
                            assert_eq!(locked.len(), 3);
                            assert!(plan.dwellings[0].cells.iter().all(|p| !locked.contains(p)));
                            for (floor, accessible) in [(ground, &shop), (upper, &all)] {
                                let mut taken = BTreeSet::new();
                                for prop in &floor.props {
                                    assert!(taken.insert(prop.point), "duplicate fixture {prop:?}");
                                    let (dx, dy) =
                                        [(0, -1), (1, 0), (0, 1), (-1, 0)][prop.facing as usize];
                                    assert!(
                                        accessible.contains(&Point::new(
                                            prop.point.x + dx,
                                            prop.point.y + dy
                                        )),
                                        "blocked {prop:?} level {} {width}x{depth} seed {seed} corner {corner:?}",
                                        floor.level
                                    );
                                }
                            }
                            let flat = &plan.dwellings[0];
                            for (room, role) in [
                                (RoomKind::Kitchen, PropRole::Counter),
                                (RoomKind::Bath, PropRole::Counter),
                                (RoomKind::Rest, PropRole::Cot),
                                (RoomKind::Living, PropRole::Table),
                            ] {
                                assert!(
                                    upper.props.iter().any(|slot| slot.role == role
                                        && flat.cells.contains(&slot.point)
                                        && upper.cell(slot.point)
                                            == Some(FloorCellKind::Room(room))),
                                    "missing {room:?} {role:?} {width}x{depth}, seed {seed}"
                                );
                            }
                            assert_eq!(upper.cell(flight.lower.point), None);
                            for tread in flight.treads {
                                assert_eq!(upper.cell(tread), Some(FloorCellKind::Opening));
                            }
                            let facing_wall = [flight.lower.point].into_iter().chain(flight.treads);
                            assert!(
                                facing_wall
                                    .into_iter()
                                    .all(|p| ground.cell(Point::new(p.x, p.y - facing))
                                        == Some(FloorCellKind::Wall))
                            );
                            assert_eq!(access.stockroom_door, layout.access().stockroom_door);
                            classes.insert((
                                corner.map(|(side, _)| side),
                                fitted.door != lot.door,
                                facing,
                            ));
                            visited += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(classes.len(), 8);
        eprintln!("verified {visited} furnished transverse court fits spanning {classes:?}");
    }

    #[test]
    fn shared_gallery_counts_are_additive_and_each_closed_gate_excludes_one_furnished_flat() {
        let mut visited = 0;
        let mut forms = BTreeSet::new();
        for width in [16, 17, 20, 24, 28, 32] {
            for depth in [13, 16, 21] {
                for facing in [-1, 1] {
                    let base = shop_lot(width, depth, facing);
                    for seed in 0..80 {
                        let Some(layout) = MixedUseLayout::fit(seed, base)
                            .and_then(|l| l.after_hours_candidate(seed))
                        else {
                            continue;
                        };
                        for corner in [None, Some((1, 1)), Some((-1, 2))] {
                            let Some(old) = layout.fit_transverse(
                                seed,
                                crate::regional::REGION_GENERATOR_VERSION,
                                base,
                                corner,
                            ) else {
                                continue;
                            };
                            let lot = old.with_shared_shop_gallery(
                                seed,
                                crate::regional::SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
                            );
                            let access = lot.shop_access().unwrap();
                            assert_eq!(old.dwelling_count(), 1);
                            assert_eq!(
                                lot.dwelling_count(),
                                1 + u8::from(access.has_shared_gallery())
                            );
                            if !access.has_shared_gallery() {
                                assert_eq!(old, lot);
                                continue;
                            }
                            assert!(width >= 17);
                            let plan = lot.plan();
                            assert_eq!(usize::from(lot.dwelling_count()), plan.dwellings.len());
                            let storeys = plan.resolved_storeys.as_ref().unwrap();
                            let upper = storeys.floor(1).unwrap();
                            let flight = storeys.stairs[0];
                            let clear = walkable(upper);
                            assert_eq!(reachable(upper, flight.upper.point, None), clear);
                            for (index, unit) in plan.dwellings.iter().enumerate() {
                                let closed =
                                    reachable(upper, flight.upper.point, Some(unit.entrance.point));
                                assert!(unit.cells.iter().all(|p| !closed.contains(p)));
                                let other = &plan.dwellings[1 - index];
                                assert!(
                                    other
                                        .cells
                                        .iter()
                                        .filter(|p| clear.contains(p))
                                        .all(|p| closed.contains(p))
                                );
                            }
                            let beds = upper
                                .props
                                .iter()
                                .filter(|s| s.role == PropRole::Cot)
                                .count();
                            forms.insert((facing, beds));
                            visited += 1;
                        }
                    }
                }
            }
        }
        eprintln!(
            "Verified {visited} furnished two-flat plans, mirror and bedroom forms {forms:?}"
        );
        assert!(visited > 300 && forms.len() == 6);
    }

    #[test]
    fn three_flat_fits_keep_each_public_and_private_route_accessible_across_bay_sizes() {
        let mut visited = 0;
        let mut forms = BTreeSet::new();
        for width in [17, 21, 22, 23, 24, 25, 27, 32, 36] {
            for depth in [13, 14, 15, 16, 17, 18, 21] {
                for facing in [-1, 1] {
                    let base = shop_lot(width, depth, facing);
                    for seed in 0..32 {
                        let Some(layout) = MixedUseLayout::fit(seed, base)
                            .and_then(|l| l.after_hours_candidate(seed))
                        else {
                            continue;
                        };
                        for corner in [None, Some((1, 1)), Some((-1, 2))] {
                            let Some(old) = layout.fit_transverse(
                                seed,
                                crate::regional::REGION_GENERATOR_VERSION,
                                base,
                                corner,
                            ) else {
                                continue;
                            };
                            let previous = old.with_shared_shop_gallery(
                                seed,
                                crate::regional::SHARED_SHOP_GALLERY_REGION_GENERATOR_VERSION,
                            );
                            let lot = old.with_shared_shop_gallery(
                                seed,
                                crate::regional::GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION,
                            );
                            if lot.dwelling_count() != 3 {
                                assert_eq!(lot, previous);
                                continue;
                            }
                            assert_eq!(previous.dwelling_count(), 2);
                            let access = lot.shop_access().unwrap();
                            let plan = lot.plan();
                            let floors = plan.resolved_storeys.as_ref().unwrap();
                            let upper = floors.floor(1).unwrap();
                            let landing = floors.stairs[0].upper.point;
                            let clear = walkable(upper);
                            assert_eq!(
                                reachable(upper, landing, None),
                                clear,
                                "disconnected {width}x{depth} seed {seed} facing {facing}"
                            );
                            for (index, flat) in plan.dwellings.iter().enumerate() {
                                let closed = reachable(upper, landing, Some(flat.entrance.point));
                                for (n, other) in plan.dwellings.iter().enumerate() {
                                    assert!(
                                        other
                                            .cells
                                            .iter()
                                            .filter(|p| clear.contains(p))
                                            .all(|p| closed.contains(p) == (n != index))
                                    );
                                }
                                for (room, role) in [
                                    (RoomKind::Kitchen, PropRole::Counter),
                                    (RoomKind::Bath, PropRole::Counter),
                                    (RoomKind::Rest, PropRole::Cot),
                                    (RoomKind::Living, PropRole::Table),
                                ] {
                                    assert!(
                                        upper.props.iter().any(|s| s.role == role
                                            && flat.cells.binary_search(&s.point).is_ok()
                                            && upper.cell(s.point)
                                                == Some(FloorCellKind::Room(room))),
                                        "missing {room:?} {width}x{depth} seed {seed} facing {facing} flat {index}"
                                    );
                                }
                            }
                            if let Some(gate) = access.gallery_hall_door {
                                let closed = reachable(upper, landing, Some(gate.point));
                                assert!(
                                    closed.iter().all(|p| access.is_exterior_stair_cell(*p, 1))
                                );
                            }
                            forms.insert((facing, access.gallery_hall_door.is_some()));
                            visited += 1;
                        }
                    }
                }
            }
        }
        eprintln!("Verified {visited} furnished three-flat fits across {forms:?}");
        assert!(visited > 200 && forms.len() == 4);
    }

    #[test]
    fn fitting_rejects_tight_or_incompatible_lots() {
        assert!(MixedUseLayout::fit(731, shop_lot(8, 15, 1)).is_none());
        assert!(MixedUseLayout::fit(731, shop_lot(12, 12, -1)).is_none());
        let mut lot = shop_lot(12, 17, 1);
        lot.kind = BuildingKind::House;
        assert!(MixedUseLayout::fit(731, lot).is_none());
        lot.kind = BuildingKind::Shop;
        lot.service.x = lot.body.max.x - 1;
        assert!(MixedUseLayout::fit(731, lot).is_none());
    }

    fn shop_lot(width: i32, depth: i32, facing: i32) -> BuildingLot {
        let body = Rect {
            min: Point::new(-4, -30),
            max: Point::new(width - 4, depth - 30),
        };
        let front = if facing > 0 {
            body.min.y
        } else {
            body.max.y - 1
        };
        let door = Point::new(body.center().x, front);
        BuildingLot {
            body,
            wing: None,
            door,
            service: Point::new(door.x + 1, front + facing * (depth - 3)),
            frontage: None,
            facing,
            kind: BuildingKind::Shop,
            storeys: 1,
            program: None,
        }
    }

    fn assert_floor(floor: &FloorPlan, tiles: &[Point]) {
        assert_eq!(floor.cells.len(), tiles.len());
        assert!(tiles.iter().all(|&point| floor.cell(point).is_some()));
        let mut props = BTreeSet::new();
        for prop in &floor.props {
            assert!(props.insert(prop.point));
            assert!(matches!(
                floor.cell(prop.point),
                Some(FloorCellKind::Room(_))
            ));
        }
    }

    fn walkable(floor: &FloorPlan) -> BTreeSet<Point> {
        floor
            .cells
            .iter()
            .filter_map(|cell| {
                (cell.kind.walkable() && !floor.props.iter().any(|prop| prop.point == cell.point))
                    .then_some(cell.point)
            })
            .collect()
    }

    fn reachable(floor: &FloorPlan, from: Point, closed: Option<Point>) -> BTreeSet<Point> {
        let clear = walkable(floor);
        let mut pending = VecDeque::from([from]);
        let mut found = BTreeSet::new();
        while let Some(point) = pending.pop_front() {
            if Some(point) == closed || !clear.contains(&point) || !found.insert(point) {
                continue;
            }
            pending.extend(
                [(0, 1), (0, -1), (1, 0), (-1, 0)]
                    .map(|(x, y)| Point::new(point.x + x, point.y + y)),
            );
        }
        found
    }

    #[test]
    fn shop_goods_at_preserves_v215_and_at_version_216_reaches_hardware() {
        let samples = [
            (0, Point::new(0, 0), ShopGoods::Groceries),
            (0, Point::new(-1, 0), ShopGoods::Books),
            (0, Point::new(0, -1), ShopGoods::Clothing),
            (42, Point::new(53_680, -206_503), ShopGoods::Books),
            (731, Point::new(-195_941, 30_827), ShopGoods::Clothing),
            (
                u64::MAX,
                Point::new(i32::MAX, i32::MIN),
                ShopGoods::Groceries,
            ),
        ];
        for (seed, point, expected_v215) in samples {
            assert_eq!(ShopGoods::at(seed, point), expected_v215);
            for version in [0, 1, 215] {
                assert_eq!(ShopGoods::at_version(seed, point, version), expected_v215);
            }
        }

        // Legacy ShopGoods::at never emits Hardware.
        for x in -16..16 {
            for y in -16..16 {
                assert_ne!(ShopGoods::at(42, Point::new(x, y)), ShopGoods::Hardware);
            }
        }

        // Version 216+ uses unsigned coordinate extension and modulo 4, reaching all 4 variants.
        let mut seen = BTreeSet::new();
        for x in -16..16 {
            for y in -16..16 {
                let point = Point::new(x, y);
                let goods = ShopGoods::at_version(
                    42,
                    point,
                    crate::regional::SHOP_HARDWARE_REGION_GENERATOR_VERSION,
                );
                assert_eq!(goods, ShopGoods::at_version(42, point, 300));
                seen.insert(goods);
            }
        }
        assert_eq!(
            seen,
            BTreeSet::from([
                ShopGoods::Books,
                ShopGoods::Groceries,
                ShopGoods::Clothing,
                ShopGoods::Hardware,
            ])
        );

        // Verify negative coordinates use cast_unsigned() (no sign extension into upper 32 bits).
        let neg = Point::new(-1, -7);
        let expected_hash = {
            let mut value = 42u64
                ^ 0x1760_6afe_cbb2_3f85
                ^ u64::from(u32::MAX).wrapping_mul(0x95a5_68c5_05d9_b385)
                ^ u64::from((-7i32).cast_unsigned()).wrapping_mul(0xb523_952a_06ca_481f);
            value = (value ^ (value >> 29)).wrapping_mul(0x17ad_e713_9e16_8771);
            match (value ^ (value >> 32)) % 4 {
                0 => ShopGoods::Books,
                1 => ShopGoods::Groceries,
                2 => ShopGoods::Clothing,
                _ => ShopGoods::Hardware,
            }
        };
        assert_eq!(ShopGoods::at_version(42, neg, 216), expected_hash);
    }
}
