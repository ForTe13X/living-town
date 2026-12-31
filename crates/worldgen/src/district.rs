//! Deterministic street blocks and parcels around a region's settlement anchors.

mod attached;
mod courts;
mod detached;
mod frontage_bands;
mod housing;
mod mixed_use;
mod service_front;
pub use service_front::CommercialUse;
mod street_shop;
mod workshop;
use street_shop::StreetShop;

pub use street_shop::{
    LibraryPrintLayout, PrintAmenity, PrintAmenityKind, PrintFixture, PrintFixtureKind,
};

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, Point, PropRole, PropSlot,
    RoomKind, StorefrontPlan,
    region::{Settlement, SettlementKind},
    sample,
};
pub use detached::DetachedHouseFamily;
use detached::DetachedLayout;
use frontage_bands::FrontageBands;
use housing::HousingLayout;
use mixed_use::MixedUseLayout;
pub use mixed_use::{ShopAccess, ShopAccessKind, ShopGoods};
use workshop::WorkshopLayout;

const STREET: u64 = 0x8d59_359e_6c20_9731;
const BLOCK: u64 = 0x59e4_4b40_a69c_321f;
const LOT: u64 = 0x771b_e1b4_d2c1_fa63;
const INFILL: u64 = 0x2acc_c421_16f7_1e69;
const COLLECTOR_PHASE: u64 = 0x369d_187e_050b_a469;
const DETACHED_BLOCK_STYLE: u64 = 0xe2c5_ed96_3eb6_914f;
const SHOPPING_STREET: u64 = 0x90b5_cdbf_1827_0437;
const STOREFRONT_UPTAKE: u64 = 0x3881_5cb6_60f2_d1a1;
const SETBACK_UPTAKE: u64 = 0xeec9_44a9_1529_6b47;
const DOWNTOWN_HEIGHT: u64 = 0x01e7_d0da_846c_3625;
const DOWNTOWN_PARCEL: u64 = 0xb2e3_c918_05fe_f1ae;
const DOWNTOWN_LANDMARK: u64 = 0x76f1_adf9_c1e2_7ab3;

pub const DOWNTOWN_RADIUS_METRES: i32 = 1_050;
pub(crate) const LANDMARK_RADIUS_METRES: i32 = 440;

pub use courts::{CourtKind, CourtTile, PublicCourt};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Rect {
    pub(crate) min: Point,
    pub(crate) max: Point,
}

impl Rect {
    pub(crate) fn contains(self, point: Point) -> bool {
        point.x >= self.min.x
            && point.x < self.max.x
            && point.y >= self.min.y
            && point.y < self.max.y
    }

    pub(crate) fn intersects(self, min: Point, max: Point) -> bool {
        self.min.x < max.x && self.min.y < max.y && self.max.x > min.x && self.max.y > min.y
    }

    fn center(self) -> Point {
        Point::new((self.min.x + self.max.x) / 2, (self.min.y + self.max.y) / 2)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct District {
    seed: u64,
    version: u32,
    anchor: Settlement,
    pitch: Point,
    frontage_bands: Option<FrontageBands>,
    half_street: i32,
    lot_width: i32,
    workshops: bool,
    urban_programs_preserve: Option<Point>,
    ew_lots: bool,
    real_scale_buildings: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreetPattern {
    Grid,
    TeeJunction,
    CulDeSac,
    RearAlley,
    Roundabout,
    ContourAligned,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UrbanBlockV2Features {
    pub block_key: Point,
    pub pattern: StreetPattern,
    pub ew_lot_doors: Vec<Point>,
    pub alley_y: Option<i32>,
    pub cul_de_sac_center: Option<Point>,
    pub roundabout_center: Option<Point>,
    pub contour_shift_y: i32,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct Block {
    pub(crate) rect: Rect,
    pub(crate) key: Point,
}

/// Original district allocation on one signed public street.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceFrontage {
    pub block: Point,
    pub slot: i32,
    pub inward: [i32; 2],
    pub street_y: i32,
    pub left: i32,
    /// Exclusive end of the slot.
    pub right: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct BuildingLot {
    body: Rect,
    wing: Option<Rect>,
    pub(crate) door: Point,
    pub(crate) service: Point,
    pub(crate) frontage: Option<SourceFrontage>,
    facing: i32,
    kind: BuildingKind,
    storeys: u8,
    program: Option<LotProgram>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum LotProgram {
    Attached(attached::AttachedLayout),
    Workshop(WorkshopLayout),
    StreetShop(StreetShop),
    Housing(HousingLayout),
    MixedUse(MixedUseLayout),
    Detached(DetachedLayout),
}

impl LotProgram {
    fn feature(self, point: Point) -> Option<Feature> {
        match self {
            Self::Attached(layout) => layout.feature(point),
            Self::Workshop(layout) => layout.feature(point),
            Self::StreetShop(layout) => layout.feature(point),
            Self::Housing(layout) => layout.feature(point),
            Self::MixedUse(layout) => layout.feature(point),
            Self::Detached(layout) => layout.feature(point),
        }
    }

    fn room(self, point: Point) -> RoomKind {
        match self {
            Self::Attached(layout) => layout.room(point),
            Self::Workshop(layout) => layout.room(point),
            Self::StreetShop(layout) => layout.room(point),
            Self::Housing(layout) => layout.room(point),
            Self::MixedUse(layout) => layout.room(point),
            Self::Detached(layout) => layout.room(point),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Ground {
    Street,
    Sidewalk,
    Yard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BlockV2GroundInfo {
    pub(crate) pattern: StreetPattern,
    pub(crate) alley_y: Option<i32>,
    pub(crate) cul_de_sac_center: Option<Point>,
    pub(crate) roundabout_center: Option<Point>,
    pub(crate) contour_shift_y: i32,
}

impl District {
    pub(crate) fn new(seed: u64, anchor: Settlement) -> Self {
        let (width, depth, half_street, lot_width) = match anchor.kind {
            SettlementKind::Metro => (76, 83, 4, 13),
            SettlementKind::Regional => (90, 96, 3, 17),
            SettlementKind::Town => (110, 103, 3, 21),
            SettlementKind::Village => (142, 128, 2, 29),
        };
        Self {
            seed: seed ^ u64::from(anchor.id),
            version: crate::regional::REGION_GENERATOR_VERSION,
            anchor,
            pitch: Point::new(width, depth),
            frontage_bands: None,
            half_street,
            lot_width,
            workshops: false,
            urban_programs_preserve: None,
            ew_lots: false,
            real_scale_buildings: false,
        }
    }

    pub(crate) fn for_version(seed: u64, anchor: Settlement, version: u32) -> Self {
        let mut district = Self::new(seed, anchor);
        district.version = version;
        if version >= crate::regional::FRONTAGE_BANDS_REGION_GENERATOR_VERSION {
            district.frontage_bands = FrontageBands::for_kind(anchor.kind);
        }
        if version >= crate::regional::PCG_V2_REGION_GENERATOR_VERSION {
            district.ew_lots = true;
        }
        district
    }

    pub(crate) fn with_workshops(mut self, enabled: bool) -> Self {
        self.workshops = enabled;
        self
    }

    pub(crate) fn with_urban_programs(mut self, preserve: Option<Point>) -> Self {
        self.urban_programs_preserve = preserve;
        self
    }

    pub(crate) fn with_real_scale_buildings(mut self, enabled: bool) -> Self {
        self.real_scale_buildings = enabled;
        self
    }

    pub(crate) fn fit_detached_house(self, block: Block, lot: BuildingLot) -> BuildingLot {
        if lot.kind != BuildingKind::House
            || lot.storeys != 2
            || self
                .urban_programs_preserve
                .is_none_or(|door| door == lot.door)
        {
            return lot;
        }
        let block_style = sample(self.seed, DETACHED_BLOCK_STYLE, block.key.x, block.key.y);
        let family = match block_style % 3 {
            0 => DetachedHouseFamily::CenterHall,
            1 => DetachedHouseFamily::SideHallWing,
            _ => DetachedHouseFamily::RearStair,
        };
        let choice = sample(block_style, DETACHED_BLOCK_STYLE, lot.door.x, lot.door.y);
        let preferred = (choice % 100 < 55).then_some(family);
        let program =
            DetachedLayout::fit(self.seed, self.version, lot, preferred).map(LotProgram::Detached);
        BuildingLot { program, ..lot }
    }

    fn line(self, index: i32, x_axis: bool) -> i32 {
        let (center, grid, salt) = if x_axis {
            (self.anchor.center.x, self.pitch.x, STREET)
        } else {
            (self.anchor.center.y, self.pitch.y, STREET.rotate_left(23))
        };
        let jitter = if index == 0 {
            0
        } else {
            (sample(self.seed, salt, index, 0) % 21) as i32 - 10
        };
        let offset = self
            .frontage_bands
            .filter(|_| x_axis)
            .map_or(index * grid, |bands| {
                bands.line_offset(index, grid, self.seed)
            });
        center + offset + jitter
    }

    fn index(self, coordinate: i32, x_axis: bool) -> i32 {
        let (center, grid) = if x_axis {
            (self.anchor.center.x, self.pitch.x)
        } else {
            (self.anchor.center.y, self.pitch.y)
        };
        let delta = coordinate - center;
        let estimate = self.frontage_bands.filter(|_| x_axis).map_or_else(
            || delta.div_euclid(grid),
            |bands| bands.estimate(delta, grid, self.seed),
        );
        if coordinate < self.line(estimate, x_axis) {
            estimate - 1
        } else if coordinate >= self.line(estimate + 1, x_axis) {
            estimate + 1
        } else {
            estimate
        }
    }

    pub(crate) fn block(self, key: Point) -> Block {
        Block {
            key,
            rect: Rect {
                min: Point::new(self.line(key.x, true), self.line(key.y, false)),
                max: Point::new(self.line(key.x + 1, true), self.line(key.y + 1, false)),
            },
        }
    }

    pub(crate) fn block_at(self, point: Point) -> Block {
        self.block(Point::new(
            self.index(point.x, true),
            self.index(point.y, false),
        ))
    }

    pub(crate) fn blocks_in_chunk(self, coord: ChunkCoord) -> impl Iterator<Item = Block> {
        let min = coord.origin();
        let max = Point::new(min.x + CHUNK_SIZE - 1, min.y + CHUNK_SIZE - 1);
        let start = self.block_at(min).key;
        let end = self.block_at(max).key;
        (start.y..=end.y)
            .flat_map(move |y| (start.x..=end.x).map(move |x| self.block(Point::new(x, y))))
    }

    pub(crate) fn ground(self, block: Block, point: Point) -> Ground {
        let edge_x = (point.x - block.rect.min.x).min(block.rect.max.x - point.x);
        let edge_y = (point.y - block.rect.min.y).min(block.rect.max.y - point.y);
        let edge = edge_x.min(edge_y);
        if edge < self.half_street {
            Ground::Street
        } else if edge < self.half_street + 2 {
            Ground::Sidewalk
        } else {
            Ground::Yard
        }
    }

    #[allow(dead_code)]
    pub(crate) fn ground_v2(
        self,
        block: Block,
        point: Point,
        elev_fn: impl Fn(Point) -> i32,
    ) -> Ground {
        let base = self.ground(block, point);
        if !self.ew_lots {
            return base;
        }
        let info = self.block_v2_ground_info(block, elev_fn);
        self.ground_v2_with_info(block, point, info)
    }

    pub(crate) fn ground_v2_with_info(
        self,
        block: Block,
        point: Point,
        info: BlockV2GroundInfo,
    ) -> Ground {
        let base = self.ground(block, point);
        if !self.ew_lots {
            return base;
        }
        let center = block.rect.center();
        if let Some(center) = info.roundabout_center {
            let d2 = crate::geom::distance_squared(point, center);
            if (9..=64).contains(&d2) {
                return Ground::Street;
            }
            if d2 < 9 {
                return Ground::Yard;
            }
        }
        if let Some(cul) = info.cul_de_sac_center {
            let d2 = crate::geom::distance_squared(point, cul);
            if d2 <= 25 {
                return Ground::Street;
            }
            if (point.x - cul.x).abs() <= 2 && point.y >= block.rect.min.y && point.y <= cul.y {
                return Ground::Street;
            }
        }
        if info.pattern == StreetPattern::TeeJunction
            && base == Ground::Yard
            && (((point.x - center.x).abs() <= 1
                && point.y >= block.rect.min.y
                && point.y <= center.y)
                || ((point.y - center.y).abs() <= 1 && (point.x - center.x).abs() <= 8))
        {
            return Ground::Street;
        }
        if info.pattern == StreetPattern::ContourAligned
            && base == Ground::Yard
            && (point.y - (center.y + info.contour_shift_y)).abs() <= 1
            && point.x >= block.rect.min.x + self.half_street
            && point.x < block.rect.max.x - self.half_street
        {
            return Ground::Street;
        }
        if let Some(alley_y) = info.alley_y
            && base == Ground::Yard
            && (point.y - alley_y).abs() <= 1
            && point.x >= block.rect.min.x + self.half_street
            && point.x < block.rect.max.x - self.half_street
        {
            return Ground::Street;
        }
        base
    }

    #[allow(dead_code)]
    pub(crate) fn ground_v2_with_features(
        self,
        block: Block,
        point: Point,
        features: &UrbanBlockV2Features,
    ) -> Ground {
        self.ground_v2_with_info(
            block,
            point,
            BlockV2GroundInfo {
                pattern: features.pattern,
                alley_y: features.alley_y,
                cul_de_sac_center: features.cul_de_sac_center,
                roundabout_center: features.roundabout_center,
                contour_shift_y: features.contour_shift_y,
            },
        )
    }

    pub(crate) fn lot_clear_of_v2_streets_info(
        self,
        block: Block,
        lot: BuildingLot,
        info: BlockV2GroundInfo,
    ) -> bool {
        if !self.ew_lots {
            return true;
        }
        let rect = lot.rect();
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let p = Point::new(x, y);
                if lot.contains(p) && self.ground_v2_with_info(block, p, info) != Ground::Yard {
                    return false;
                }
            }
        }
        true
    }

    #[allow(dead_code)]
    pub(crate) fn lot_clear_of_v2_streets(
        self,
        block: Block,
        lot: BuildingLot,
        features: &UrbanBlockV2Features,
    ) -> bool {
        if !self.ew_lots {
            return true;
        }
        let rect = lot.rect();
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let p = Point::new(x, y);
                if lot.contains(p)
                    && self.ground_v2_with_features(block, p, features) != Ground::Yard
                {
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn block_v2_ground_info(
        self,
        block: Block,
        elev_fn: impl Fn(Point) -> i32,
    ) -> BlockV2GroundInfo {
        let draw = sample(self.seed, BLOCK ^ 0x44a1, block.key.x, block.key.y);
        let center = block.rect.center();
        let (pattern, contour_shift_y) = if self.collector_junction(block.rect.min).is_some() {
            (StreetPattern::Roundabout, 0)
        } else {
            let h_n = elev_fn(Point::new(center.x, block.rect.min.y));
            let h_s = elev_fn(Point::new(center.x, block.rect.max.y));
            let shift = ((h_s - h_n) / 100).clamp(-4, 4);
            let pat = if shift.abs() >= 2 {
                StreetPattern::ContourAligned
            } else {
                match draw % 5 {
                    0 => StreetPattern::RearAlley,
                    1 => StreetPattern::CulDeSac,
                    2 => StreetPattern::TeeJunction,
                    3 => StreetPattern::Roundabout,
                    _ => StreetPattern::Grid,
                }
            };
            (pat, shift)
        };
        let alley_y =
            matches!(pattern, StreetPattern::RearAlley | StreetPattern::Grid).then_some(center.y);
        let roundabout_center = (pattern == StreetPattern::Roundabout)
            .then_some(Point::new(block.rect.min.x, block.rect.min.y));
        let cul_de_sac_center = (pattern == StreetPattern::CulDeSac)
            .then_some(Point::new(center.x, block.rect.min.y + 24));
        BlockV2GroundInfo {
            pattern,
            alley_y,
            cul_de_sac_center,
            roundabout_center,
            contour_shift_y,
        }
    }

    pub(crate) fn block_v2_features_from_info(
        self,
        block: Block,
        info: BlockV2GroundInfo,
    ) -> UrbanBlockV2Features {
        let center = block.rect.center();
        let mut ew_lot_doors = Vec::new();
        if self.ew_lots {
            let clearance = self.half_street + 2;
            let min_y = block.rect.min.y + clearance + 18;
            let max_y = block.rect.max.y - clearance - 18;
            if max_y - min_y >= 16 {
                let ew_y = if center.y + 12 <= max_y {
                    center.y + 12
                } else if center.y - 12 >= min_y {
                    center.y - 12
                } else {
                    center.y
                };
                for &(road_x, facing) in &[(block.rect.min.x, 1), (block.rect.max.x, -1)] {
                    let door = Point::new(road_x + facing * (clearance + 2), ew_y);
                    ew_lot_doors.push(door);
                }
            }
        }
        UrbanBlockV2Features {
            block_key: block.key,
            pattern: info.pattern,
            ew_lot_doors,
            alley_y: info.alley_y,
            cul_de_sac_center: info.cul_de_sac_center,
            roundabout_center: info.roundabout_center,
            contour_shift_y: info.contour_shift_y,
        }
    }

    pub(crate) fn block_v2_features(
        self,
        block: Block,
        elev_fn: impl Fn(Point) -> i32,
    ) -> UrbanBlockV2Features {
        let center = block.rect.center();
        let h_n = elev_fn(Point::new(center.x, block.rect.min.y));
        let h_s = elev_fn(Point::new(center.x, block.rect.max.y));
        let contour_shift_y = ((h_s - h_n) / 100).clamp(-4, 4);
        let draw = sample(self.seed, BLOCK ^ 0x44a1, block.key.x, block.key.y);
        let pattern = if self.collector_junction(block.rect.min).is_some() {
            StreetPattern::Roundabout
        } else if contour_shift_y.abs() >= 2 {
            StreetPattern::ContourAligned
        } else {
            match draw % 5 {
                0 => StreetPattern::RearAlley,
                1 => StreetPattern::CulDeSac,
                2 => StreetPattern::TeeJunction,
                3 => StreetPattern::Roundabout,
                _ => StreetPattern::Grid,
            }
        };
        let alley_y =
            matches!(pattern, StreetPattern::RearAlley | StreetPattern::Grid).then_some(center.y);
        let roundabout_center = (pattern == StreetPattern::Roundabout)
            .then_some(Point::new(block.rect.min.x, block.rect.min.y));
        let cul_de_sac_center = (pattern == StreetPattern::CulDeSac)
            .then_some(Point::new(center.x, block.rect.min.y + 24));
        self.block_v2_features_from_info(
            block,
            BlockV2GroundInfo {
                pattern,
                alley_y,
                cul_de_sac_center,
                roundabout_center,
                contour_shift_y,
            },
        )
    }

    pub(crate) fn frontages(self, block: Block) -> impl ExactSizeIterator<Item = (i32, i32, i32)> {
        let clearance = self.half_street + 2;
        let first = block.rect.min.x + clearance;
        let last = block.rect.max.x - clearance;
        let span = last - first;
        let slots = (span / self.lot_width).max(2);
        let edge = move |index| first + index * span / slots;
        (0..slots).map(move |slot| (slot, edge(slot), edge(slot + 1)))
    }

    pub(crate) fn infill_belt(self, block: Block) -> bool {
        self.dense_settlement() && !self.inside_core(block)
    }

    pub(crate) fn infill_collector(self, block: Block, facing: i32) -> bool {
        let phase = sample(self.seed, COLLECTOR_PHASE, 0, 0);
        let street_row = block.key.y + i32::from(facing < 0);
        street_row.rem_euclid(7) == (phase % 7) as i32
            || block.key.x.rem_euclid(8) == ((phase >> 8) % 8) as i32
    }

    pub(crate) fn collector_junction(self, street: Point) -> Option<Point> {
        let block = self.block_at(street);
        if block.rect.min.y != street.y {
            return None;
        }
        let phase = sample(self.seed, COLLECTOR_PHASE, 0, 0);
        let column = ((phase >> 8) % 8) as i32;
        let node = (block.key.x - column + 4).div_euclid(8) * 8 + column;
        (block.key.y.rem_euclid(7) == (phase % 7) as i32)
            .then(|| Point::new(self.line(node, true), street.y))
    }

    pub(crate) fn collector_junctions(self) -> impl Iterator<Item = Point> {
        let phase = sample(self.seed, COLLECTOR_PHASE, 0, 0);
        let radius = i64::from(self.anchor.radius);
        self.blocks_near_center(self.anchor.radius)
            .filter(move |block| {
                block.key.x.rem_euclid(8) == ((phase >> 8) % 8) as i32
                    && block.key.y.rem_euclid(7) == (phase % 7) as i32
            })
            .map(|block| block.rect.min)
            .filter(move |p| {
                let dx = i64::from(p.x - self.anchor.center.x);
                let dy = i64::from(p.y - self.anchor.center.y);
                dx * dx + dy * dy <= radius * radius
            })
    }

    pub(crate) fn sidewalk_offset(self) -> i32 {
        self.half_street
    }

    pub(crate) fn mixed_use_core(self, block: Block) -> bool {
        self.dense_settlement() && self.inside_core(block)
    }

    fn dense_settlement(self) -> bool {
        matches!(
            self.anchor.kind,
            SettlementKind::Metro | SettlementKind::Regional
        )
    }

    fn inside_core(self, block: Block) -> bool {
        let center = block.rect.center();
        let dx = i64::from(center.x - self.anchor.center.x);
        let dy = i64::from(center.y - self.anchor.center.y);
        dx * dx + dy * dy <= i64::from(self.anchor.radius / 3).pow(2)
    }

    pub(crate) fn fit_storefront(
        self,
        block: Block,
        lot: BuildingLot,
        arterial: bool,
    ) -> Option<BuildingLot> {
        if lot.kind != BuildingKind::Apartment
            || lot.storeys >= 7
            || self.urban_programs_preserve == Some(lot.door)
        {
            return None;
        }
        let Some(LotProgram::Housing(layout)) = lot.program else {
            return None;
        };
        // Both sides of the street use the same collector phase, while each
        // parcel keeps a separate draw for its ability to support a shop.
        let phase = sample(self.seed, SHOPPING_STREET, 0, 0);
        let street_row = block.key.y + i32::from(lot.facing < 0);
        let shopping_street = street_row.rem_euclid(3) == (phase % 3) as i32;
        let uptake = if arterial {
            90
        } else if shopping_street {
            82
        } else {
            0
        };
        let roll = sample(self.seed, STOREFRONT_UPTAKE, lot.door.x, lot.door.y);
        if roll % 100 >= uptake {
            return None;
        }
        let layout = layout.fit_storefront(self.seed)?;
        Some(BuildingLot {
            program: Some(LotProgram::Housing(layout)),
            ..lot
        })
    }

    pub(crate) fn fit_apartment_setback(self, block: Block, lot: BuildingLot) -> BuildingLot {
        if lot.kind != BuildingKind::Apartment
            || !self.dense_settlement()
            || self.urban_programs_preserve == Some(lot.door)
        {
            return lot;
        }
        let uptake = if self.inside_core(block) { 72 } else { 48 };
        let roll = sample(self.seed, SETBACK_UPTAKE, lot.door.x, lot.door.y);
        if roll % 100 >= uptake {
            return lot;
        }
        let Some(LotProgram::Housing(layout)) = lot.program else {
            return lot;
        };
        layout
            .fit_upper_setback(self.seed)
            .map_or(lot, |layout| BuildingLot {
                program: Some(LotProgram::Housing(layout)),
                ..lot
            })
    }

    pub(crate) fn fit_downtown_tower(
        self,
        block: Block,
        lot: BuildingLot,
        near_arterial: bool,
    ) -> Option<BuildingLot> {
        if self.anchor.kind != SettlementKind::Metro
            || lot.kind != BuildingKind::Apartment
            || lot.storeys >= 7
            || self.urban_programs_preserve == Some(lot.door)
        {
            return None;
        }
        let Some(LotProgram::Housing(layout)) = lot.program else {
            return None;
        };
        let reach = i64::from(DOWNTOWN_RADIUS_METRES);
        let radial = self.block_radius_squared(block);
        if radial >= reach * reach {
            return None;
        }
        let distance = radial.isqrt().max(160);
        if self.real_scale_buildings && distance >= 720 {
            // Preserve a 720..1050 m mid-rise transition band between core towers and cottages.
            return None;
        }
        let concentration = (reach - distance) * 100 / (reach - 160);
        let roll = sample(self.seed, DOWNTOWN_PARCEL, lot.door.x, lot.door.y);
        let uptake = 12 + concentration * 36 / 100 + i64::from(near_arterial) * 9;
        let broad = lot.body.max.x - lot.body.min.x >= 22
            && (!self.real_scale_buildings || distance < i64::from(LANDMARK_RADIUS_METRES));
        if !broad && roll % 100 >= uptake as u64 {
            return None;
        }
        // Adjacent blocks share a height preference, then each parcel takes
        // its own draw below the distance-based ceiling.
        let precinct = sample(
            self.seed,
            DOWNTOWN_HEIGHT,
            block.key.x.div_euclid(3),
            block.key.y.div_euclid(3),
        );
        let ceiling = 7 + (concentration * 5 / 100) as u8;
        let variation = ((precinct % 3 + (roll >> 16) % 3) / 2) as u8;
        let mut storeys = if broad {
            13 + (roll >> 20) as u8 % 4
        } else {
            ceiling.saturating_sub(variation).max(7)
        };
        if self.real_scale_buildings {
            let ramp_cap = if distance >= 560 {
                8
            } else if distance >= i64::from(LANDMARK_RADIUS_METRES) {
                10
            } else {
                16
            };
            storeys = storeys.min(ramp_cap).max(7);
        }
        let layout = layout.fit_downtown_tower(self.seed, storeys)?;
        Some(BuildingLot {
            storeys: layout.storeys(),
            program: Some(LotProgram::Housing(layout)),
            ..lot
        })
    }

    fn block_radius_squared(self, block: Block) -> i64 {
        let center = block.rect.center();
        let x = i64::from(center.x - self.anchor.center.x);
        let y = i64::from(center.y - self.anchor.center.y);
        x * x + y * y
    }

    pub(crate) fn blocks_near_center(self, d: i32) -> impl Iterator<Item = Block> {
        let center = self.anchor.center;
        let first = self.block_at(Point::new(center.x - d, center.y - d)).key;
        let last = self.block_at(Point::new(center.x + d, center.y + d)).key;
        (first.y..=last.y)
            .flat_map(move |y| (first.x..=last.x).map(move |x| self.block(Point::new(x, y))))
    }

    pub(crate) fn consolidate_downtown_landmark(
        self,
        block: Block,
        lots: &mut Vec<BuildingLot>,
        near_arterial: bool,
        mut admit: impl FnMut(BuildingLot) -> Option<BuildingLot>,
    ) -> bool {
        if self.anchor.kind != SettlementKind::Metro
            || self.block_radius_squared(block) > i64::from(LANDMARK_RADIUS_METRES).pow(2)
        {
            return false;
        }
        let roll = sample(self.seed, DOWNTOWN_LANDMARK, block.key.x, block.key.y);
        if roll % 100 >= if near_arterial { 62 } else { 34 } {
            return false;
        }
        for index in 0..lots.len().saturating_sub(1) {
            let Some(candidate) = self.merge_tower_frontages(lots[index], lots[index + 1]) else {
                continue;
            };
            if let Some(tower) = admit(candidate) {
                lots[index] = tower;
                lots.remove(index + 1);
                return true;
            }
        }
        false
    }

    fn merge_tower_frontages(self, left: BuildingLot, right: BuildingLot) -> Option<BuildingLot> {
        if left.kind != BuildingKind::Apartment
            || right.kind != BuildingKind::Apartment
            || left.facing != right.facing
            || left.door.y != right.door.y
            || right.body.min.x - left.body.max.x != 2
            || self.urban_programs_preserve == Some(left.door)
            || self.urban_programs_preserve == Some(right.door)
        {
            return None;
        }
        let body = Rect {
            min: Point::new(left.body.min.x, left.body.min.y.min(right.body.min.y)),
            max: Point::new(right.body.max.x, left.body.max.y.max(right.body.max.y)),
        };
        if body.max.x - body.min.x < 22 || body.max.y - body.min.y < 16 {
            return None;
        }
        let door = Point::new(body.center().x, left.door.y);
        let service = Point::new(
            door.x + 1,
            door.y + left.facing * (body.max.y - body.min.y - 3),
        );
        let lot = BuildingLot {
            body,
            door,
            service,
            storeys: left.storeys.max(right.storeys),
            frontage: None,
            program: None,
            ..left
        };
        Some(BuildingLot {
            program: Some(self.program(lot)?),
            ..lot
        })
    }

    pub(crate) fn infill_lot(
        self,
        block: Block,
        lot: BuildingLot,
        arterial: bool,
    ) -> Option<BuildingLot> {
        if lot.kind != BuildingKind::House || self.urban_programs_preserve == Some(lot.door) {
            return None;
        }
        // This frontage is served by one of two regularly spaced streets in
        // the signed grid, with a separate allowance for stitched arterials.
        let collector = self.infill_collector(block, lot.facing);
        let roll = sample(self.seed, INFILL, lot.door.x, lot.door.y);
        let uptake = if arterial {
            55
        } else if collector {
            48
        } else {
            0
        };
        if roll % 100 >= uptake {
            return None;
        }

        let (_, left, right) = self
            .frontages(block)
            .find(|&(_, left, right)| (left..right).contains(&lot.door.x))?;
        let width = right - left - 2;
        let min_depth = match width {
            10 => 22,
            11..=12 => 18,
            13.. => 16,
            _ => return None,
        };
        let former = lot.rect();
        let depth = (former.max.y - former.min.y).max(min_depth);
        let rear_limit = (block.rect.center().y - lot.door.y).abs() - 3;
        if depth > rear_limit {
            return None;
        }
        let back = lot.door.y + lot.facing * (depth - 1);
        let candidate = BuildingLot {
            body: Rect {
                min: Point::new(left + 1, lot.door.y.min(back)),
                max: Point::new(right - 1, lot.door.y.max(back) + 1),
            },
            wing: None,
            kind: BuildingKind::Apartment,
            storeys: 4 + ((roll >> 8) % 2) as u8,
            service: Point::new(lot.door.x + 1, back - lot.facing * 2),
            ..lot
        };
        let layout = HousingLayout::fit_infill(self.seed, candidate)?;
        Some(BuildingLot {
            program: Some(LotProgram::Housing(layout)),
            ..candidate
        })
    }

    pub(crate) fn lots(self, block: Block) -> Vec<BuildingLot> {
        let center = block.rect.center();
        let radial = i64::from(center.x.abs_diff(self.anchor.center.x)).pow(2)
            + i64::from(center.y.abs_diff(self.anchor.center.y)).pow(2);
        let radius = i64::from(self.anchor.radius.max(1));
        if radial > radius.pow(2) {
            return Vec::new();
        }

        let near_main = block.key.x.abs() <= 1 || block.key.y.abs() <= 1;
        let central = radial <= (radius / 3).pow(2);
        let form = sample(self.seed, BLOCK, block.key.x, block.key.y);
        let intensity = match self.anchor.kind {
            SettlementKind::Metro => {
                if central {
                    96
                } else {
                    82
                }
            }
            SettlementKind::Regional => {
                if central {
                    90
                } else {
                    78
                }
            }
            SettlementKind::Town => {
                if central {
                    86
                } else {
                    70
                }
            }
            SettlementKind::Village => {
                if near_main {
                    67
                } else {
                    38
                }
            }
        };
        let clearance = self.half_street + 2;
        let frontages = self.frontages(block);
        let mut lots = Vec::with_capacity(frontages.len() * 2);
        for row in 0..2 {
            let facing = if row == 0 { 1 } else { -1 };
            let road_y = if row == 0 {
                block.rect.min.y
            } else {
                block.rect.max.y
            };
            for (slot, left, right) in self.frontages(block) {
                let roll = sample(self.seed, LOT, left, road_y + facing);
                if roll % 100 >= intensity {
                    continue;
                }
                let kind = if near_main && (roll >> 12) % 5 < 2 {
                    BuildingKind::Shop
                } else if matches!(
                    self.anchor.kind,
                    SettlementKind::Metro | SettlementKind::Regional
                ) && central
                    && form % 5 <= 2
                {
                    BuildingKind::Apartment
                } else if form.is_multiple_of(7) && slot % 2 == 0 {
                    BuildingKind::Workshop
                } else {
                    BuildingKind::House
                };
                let setback = match kind {
                    BuildingKind::Shop => 0,
                    BuildingKind::Apartment => 1,
                    _ => 2 + ((roll >> 19) % 4) as i32,
                };
                let storeys = match kind {
                    BuildingKind::Apartment => 3 + ((roll >> 35) % 3) as u8,
                    BuildingKind::Workshop => 1,
                    _ => 1 + ((roll >> 35) % 2) as u8,
                };
                let margin = match kind {
                    BuildingKind::Apartment | BuildingKind::Shop => 1,
                    _ => 2 + ((roll >> 23) % 2) as i32,
                };
                let front = road_y + facing * (clearance + setback);
                let rear_limit = (center.y - front).abs() - 3;
                let depth = (11 + ((roll >> 27) % 11) as i32).min(rear_limit);
                let back = front + facing * (depth - 1);
                let body = Rect {
                    min: Point::new(left + margin, front.min(back)),
                    max: Point::new(right - margin, front.max(back) + 1),
                };
                let door = Point::new(body.center().x, front);
                let service = Point::new(door.x + 1, front + facing * (depth - 3));
                let wing = (kind == BuildingKind::House
                    && roll & 0x100 != 0
                    && depth + 4 <= rear_limit
                    && (!self.real_scale_buildings || storeys != 1))
                    .then(|| {
                        let room_min_x = body.min.x + 1;
                        let room_max_x = door.x + 1;
                        let wing_back = back + facing * 4;
                        Rect {
                            min: Point::new(room_min_x, back.min(wing_back)),
                            max: Point::new(room_max_x, back.max(wing_back) + 1),
                        }
                    });
                let mut lot = BuildingLot {
                    body,
                    wing,
                    door,
                    service,
                    frontage: Some(SourceFrontage {
                        block: block.key,
                        slot,
                        inward: [0, facing],
                        street_y: road_y,
                        left,
                        right,
                    }),
                    facing,
                    kind,
                    storeys,
                    program: None,
                };
                lot.program = self.program(lot);
                lot.storeys = match lot.program {
                    Some(LotProgram::Workshop(_)) => 2,
                    Some(LotProgram::StreetShop(_)) => 1,
                    Some(LotProgram::Housing(layout)) => layout.storeys(),
                    Some(LotProgram::MixedUse(layout)) => layout.storeys(),
                    Some(LotProgram::Attached(_)) => 2,
                    Some(LotProgram::Detached(_)) | None => storeys,
                };
                lots.push(lot);
            }
        }
        if self.ew_lots {
            let min_y = block.rect.min.y + clearance + 20;
            let max_y = block.rect.max.y - clearance - 20;
            if max_y - min_y >= 16 {
                let ew_y = if center.y + 12 <= max_y {
                    center.y + 12
                } else if center.y - 12 >= min_y {
                    center.y - 12
                } else {
                    center.y
                };
                for &(road_x, facing) in &[(block.rect.min.x, 1), (block.rect.max.x, -1)] {
                    let door = Point::new(road_x + facing * (clearance + 2), ew_y);
                    if let Some(ew_lot) =
                        BuildingLot::side_street_cottage(self.seed, door, 9, 11, facing)
                    {
                        let ew_rect = ew_lot.rect();
                        let overlaps_existing = lots.iter().any(|existing| {
                            let r = existing.rect();
                            ew_rect.min.x - 1 < r.max.x
                                && ew_rect.max.x + 1 > r.min.x
                                && ew_rect.min.y - 1 < r.max.y
                                && ew_rect.max.y + 1 > r.min.y
                        });
                        if !overlaps_existing {
                            lots.push(ew_lot);
                        }
                    }
                }
            }
        }
        lots
    }

    fn program(self, lot: BuildingLot) -> Option<LotProgram> {
        if self.workshops && lot.kind == BuildingKind::Workshop {
            return WorkshopLayout::fit(self.seed, lot.body, lot.door, lot.service, lot.facing)
                .map(LotProgram::Workshop);
        }
        if self
            .urban_programs_preserve
            .is_none_or(|point| point == lot.door)
        {
            return None;
        }
        match lot.kind {
            BuildingKind::Apartment => HousingLayout::fit(self.seed, lot).map(LotProgram::Housing),
            BuildingKind::House if lot.storeys == 1 => {
                HousingLayout::fit(self.seed, lot).map(LotProgram::Housing)
            }
            BuildingKind::Shop => MixedUseLayout::fit(self.seed, lot).map(LotProgram::MixedUse),
            _ => None,
        }
    }

    /// Refit within the admitted parcel. Apartment towers, joined houses and shops
    /// with independent exterior stairs keep their bespoke footprint and routes.
    pub(crate) fn fit_frontage(
        self,
        lot: BuildingLot,
        kind: BuildingKind,
        grade_shop: bool,
    ) -> BuildingLot {
        if (lot.kind == kind && !grade_shop)
            || lot.kind == BuildingKind::Apartment
            || matches!(lot.program, Some(LotProgram::Attached(_)))
            || lot.has_exterior_shop_stair()
            || self.urban_programs_preserve == Some(lot.door)
        {
            return lot;
        }
        let mut candidate = BuildingLot {
            kind,
            wing: None,
            program: None,
            storeys: 1,
            ..lot
        };
        let program = if grade_shop {
            StreetShop::fit(candidate).map(LotProgram::StreetShop)
        } else {
            self.program(candidate)
        };
        let Some(program) = program else {
            return lot;
        };
        candidate.storeys = match program {
            LotProgram::MixedUse(layout) => layout.storeys(),
            LotProgram::Workshop(_) => 2,
            LotProgram::StreetShop(_) => 1,
            LotProgram::Housing(layout) => layout.storeys(),
            _ => return lot,
        };
        candidate.program = Some(program);
        candidate.with_shop_merchandise(self.seed, self.version)
    }
}

pub(crate) fn urban_apartments(
    seed: u64,
    id: Point,
    forward: [i32; 2],
    dimensions: [i32; 2],
    levels: u8,
) -> BuildingPlan {
    HousingLayout::urban_apartments(seed, id, forward, dimensions, levels)
}

impl BuildingLot {
    /// Fit the house program in local frontage coordinates, then project the
    /// complete floor, walls, doors and fixtures onto an east/west entrance.
    pub(crate) fn side_street_cottage(
        seed: u64,
        door: Point,
        width: i32,
        depth: i32,
        facing: i32,
    ) -> Option<Self> {
        let front = Point::new(door.y, door.x);
        let back = front.y + facing * (depth - 1);
        let body = Rect {
            min: Point::new(front.x - width / 2, front.y.min(back)),
            max: Point::new(front.x - width / 2 + width, front.y.max(back) + 1),
        };
        let service = Point::new(front.x + 1, front.y + facing * (depth - 3));
        let virtual_lot = Self {
            body,
            wing: None,
            door: front,
            service,
            frontage: None,
            facing,
            kind: BuildingKind::House,
            storeys: 1,
            program: None,
        };
        let layout = HousingLayout::fit(seed, virtual_lot)?.transpose();
        Some(Self {
            body: Rect {
                min: Point::new(body.min.y, body.min.x),
                max: Point::new(body.max.y, body.max.x),
            },
            door,
            service: Point::new(service.y, service.x),
            program: Some(LotProgram::Housing(layout)),
            ..virtual_lot
        })
    }

    pub(crate) fn storeys(self) -> u8 {
        self.storeys
    }

    pub(crate) fn frontage_kind(self) -> BuildingKind {
        self.kind
    }

    pub(crate) fn has_operating_frontage(self) -> bool {
        matches!(
            self.program,
            Some(LotProgram::Workshop(_) | LotProgram::MixedUse(_) | LotProgram::StreetShop(_))
        )
    }

    pub(crate) fn may_become_frontage_yard(self) -> bool {
        self.kind != BuildingKind::Apartment
            && !matches!(self.program, Some(LotProgram::Attached(_)))
            && !self.has_exterior_shop_stair()
    }
    /// Count the same dwellings as plan() without expanding furniture or floor cells.
    pub(crate) fn dwelling_count(self) -> u8 {
        match self.program {
            Some(LotProgram::Housing(layout)) => layout.dwelling_count(),
            Some(LotProgram::MixedUse(layout)) => layout.dwelling_count(),
            Some(LotProgram::Attached(_) | LotProgram::Detached(_)) => 1,
            _ => u8::from(self.kind == BuildingKind::House),
        }
    }

    pub(crate) fn belt_apartment_units(self) -> Option<u8> {
        if self.kind != BuildingKind::Apartment {
            return None;
        }
        let Some(LotProgram::Housing(layout)) = self.program else {
            return None;
        };
        layout.belt_units().filter(|units| (5..=9).contains(units))
    }

    pub(crate) fn with_housing_mix(self, seed: u64, units: u8) -> Option<Self> {
        let Some(LotProgram::Housing(layout)) = self.program else {
            return None;
        };
        let (layout, service) = layout.fit_belt_mix(seed, units)?;
        Some(Self {
            kind: if units == 1 {
                BuildingKind::House
            } else {
                BuildingKind::Apartment
            },
            storeys: layout.storeys(),
            program: Some(LotProgram::Housing(layout)),
            service,
            ..self
        })
    }

    pub(crate) fn housing_mix_ground_fixture(self, point: Point) -> Option<bool> {
        let Some(LotProgram::Housing(layout)) = self.program else {
            return None;
        };
        layout.belt_ground_fixture(point)
    }

    pub(crate) fn outward_from_door(self, metres: i32) -> Point {
        if matches!(self.program,Some(LotProgram::Housing(h)) if h.faces_side_street()) {
            return Point::new(self.door.x - self.facing * metres, self.door.y);
        }
        Point::new(self.door.x, self.door.y - self.facing * metres)
    }

    pub(crate) fn footprint_tiles(self) -> impl Iterator<Item = Point> {
        let rect = self.rect();
        (rect.min.y..rect.max.y).flat_map(move |y| {
            (rect.min.x..rect.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.contains(point).then_some(point)
            })
        })
    }

    pub(crate) fn has_fitted_shop(self) -> bool {
        matches!(self.program, Some(LotProgram::MixedUse(_)))
    }

    pub(crate) fn has_exterior_shop_stair(self) -> bool {
        matches!(self.program, Some(LotProgram::MixedUse(layout)) if layout.has_exterior_stair())
    }

    pub(crate) fn shop_access(self) -> Option<ShopAccess> {
        match self.program {
            Some(LotProgram::MixedUse(layout)) => Some(layout.access()),
            _ => None,
        }
    }

    pub(crate) fn shop_side_passage_selected(self, seed: u64) -> Option<bool> {
        match self.program {
            Some(LotProgram::MixedUse(layout)) => Some(layout.selected_for_side_passage(seed)),
            _ => None,
        }
    }

    pub(crate) fn fit_shop_side_passage(self, seed: u64) -> Option<Self> {
        if let Some(LotProgram::MixedUse(layout)) = self.program
            && layout.selected_for_side_passage(seed)
            && let Some(layout) = layout.fit_side_passage()
        {
            Some(Self {
                program: Some(LotProgram::MixedUse(layout)),
                ..self
            })
        } else {
            None
        }
    }

    pub(crate) fn fit_after_hours_shop(self, seed: u64) -> Option<Self> {
        let Some(LotProgram::MixedUse(layout)) = self.program else {
            return None;
        };
        Some(Self {
            program: Some(LotProgram::MixedUse(layout.after_hours_candidate(seed)?)),
            ..self
        })
    }

    pub(crate) fn fit_shop_rear_approach(self, seed: u64) -> Option<Self> {
        let Some(LotProgram::MixedUse(layout)) = self.program else {
            return None;
        };
        Some(Self {
            program: Some(LotProgram::MixedUse(layout.fit_rear_approach(seed)?)),
            ..self
        })
    }

    pub(crate) fn fit_transverse_court(
        self,
        seed: u64,
        version: u32,
        corner: Option<(i32, i32)>,
    ) -> Option<Self> {
        let Some(LotProgram::MixedUse(layout)) = self.program else {
            return None;
        };
        layout.fit_transverse(seed, version, self, corner)
    }

    pub(crate) fn with_shared_shop_gallery(self, seed: u64, version: u32) -> Self {
        let Some(LotProgram::MixedUse(layout)) = self.program else {
            return self;
        };
        Self {
            program: Some(LotProgram::MixedUse(
                layout.with_shared_gallery(seed, version),
            )),
            ..self
        }
    }

    pub(crate) fn with_shop_merchandise(self, seed: u64, version: u32) -> Self {
        let Some(LotProgram::MixedUse(layout)) = self.program else {
            return self;
        };
        Self {
            program: Some(LotProgram::MixedUse(layout.with_merchandise(seed, version))),
            ..self
        }
    }

    pub(crate) fn with_street_shop_sales(mut self, seed: u64, version: u32) -> Self {
        if let Some(LotProgram::StreetShop(layout)) = self.program {
            self.program = Some(LotProgram::StreetShop(
                layout.with_sales(ShopGoods::at_version(seed, self.door, version)),
            ));
        }
        self
    }

    pub(crate) fn street_shop_display_island(self, point: Point) -> bool {
        matches!(self.program, Some(LotProgram::StreetShop(layout)) if layout.display_island(point))
    }

    pub(crate) fn street_washroom(self, version: u32) -> Option<[PropSlot; 2]> {
        if crate::regional::fitted_public_washrooms(version)
            && let Some(LotProgram::StreetShop(layout)) = self.program
        {
            return layout.washroom();
        }
        None
    }

    pub(crate) fn shop_fixture_blocks(self, point: Point, version: u32) -> Option<bool> {
        match self.program {
            Some(LotProgram::StreetShop(layout)) => Some(
                layout
                    .fixtures()
                    .chain(self.street_washroom(version).into_iter().flatten())
                    .any(|p| p.point == point),
            ),
            Some(LotProgram::MixedUse(layout)) => {
                Some(layout.ground_fixture(point, self.service).is_some())
            }
            _ => None,
        }
    }

    /// Selected infill floors that can fit two private entrances. A zero mask
    /// records a selected candidate whose existing floor fits are too tight.
    pub(crate) fn walkup_vestibule_levels(self, seed: u64) -> Option<u16> {
        match self.program {
            Some(LotProgram::Housing(layout)) => layout.walkup_vestibule_levels(seed),
            _ => None,
        }
    }

    /// Give eligible ordinary infill apartments a second access pattern.
    pub(crate) fn with_walkup_vestibules(self, seed: u64) -> Self {
        if let Some(LotProgram::Housing(layout)) = self.program
            && let Some(levels) = self.walkup_vestibule_levels(seed)
            && levels != 0
        {
            Self {
                program: Some(LotProgram::Housing(
                    layout.with_walkup_vestibule_levels(levels),
                )),
                ..self
            }
        } else {
            self
        }
    }

    pub(crate) fn is_downtown_landmark(self) -> bool {
        self.kind == BuildingKind::Apartment && self.storeys >= 13
    }

    pub(crate) fn storefront(self) -> Option<StorefrontPlan> {
        match self.program {
            Some(LotProgram::Housing(layout)) => layout.storefront(),
            _ => None,
        }
    }

    pub(crate) fn storefront_approach(self) -> Option<[Point; 2]> {
        let entrance = self.storefront()?.entrance;
        Some([1, 2].map(|step| Point::new(entrance.x, entrance.y - self.facing * step)))
    }

    pub(crate) fn cellar_chance(self) -> u64 {
        match self.program {
            Some(LotProgram::Workshop(_)) => 35,
            Some(LotProgram::Detached(_)) => 14,
            _ => 0,
        }
    }

    pub(crate) fn is_fitted_detached(self) -> bool {
        matches!(self.program, Some(LotProgram::Detached(_)))
    }

    pub(crate) fn is_single_house_candidate(self) -> bool {
        self.kind == BuildingKind::House
    }

    pub(crate) fn has_fitted_workshop(self) -> bool {
        matches!(self.program, Some(LotProgram::Workshop(_)))
    }

    pub(crate) fn fit_workshop_equipment(self, seed: u64, plan: &mut BuildingPlan) {
        if let Some(LotProgram::Workshop(layout)) = self.program {
            layout.fit_equipment(seed, plan);
        }
    }

    pub(crate) fn rect(self) -> Rect {
        let Some(wing) = self.wing else {
            return self.body;
        };
        Rect {
            min: Point::new(
                self.body.min.x.min(wing.min.x),
                self.body.min.y.min(wing.min.y),
            ),
            max: Point::new(
                self.body.max.x.max(wing.max.x),
                self.body.max.y.max(wing.max.y),
            ),
        }
    }

    pub(crate) fn intersects(self, min: Point, max: Point) -> bool {
        self.rect().intersects(min, max)
    }

    pub(crate) fn contains(self, point: Point) -> bool {
        if let Some(LotProgram::Attached(layout)) = self.program {
            return layout.contains(point);
        }
        self.body.contains(point) || self.wing.is_some_and(|wing| wing.contains(point))
    }

    pub(crate) fn feature(self, point: Point) -> Option<Feature> {
        if let Some(program) = self.program {
            return program.feature(point);
        }
        if point == self.door {
            return Some(Feature::Door);
        }
        let outer = [
            Point::new(point.x - 1, point.y),
            Point::new(point.x + 1, point.y),
            Point::new(point.x, point.y - 1),
            Point::new(point.x, point.y + 1),
        ]
        .into_iter()
        .any(|next| !self.contains(next));
        let divider = point.y == self.body.center().y && point.x != self.door.x;
        (outer || divider).then_some(Feature::Wall)
    }

    pub(crate) fn plan(self) -> BuildingPlan {
        let rect = self.rect();
        let mut tiles = Vec::new();
        let mut room_tiles = Vec::new();
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let point = Point::new(x, y);
                if !self.contains(point) {
                    continue;
                }
                tiles.push(point);
                if self.feature(point) != Some(Feature::Wall) {
                    let room = if let Some(program) = self.program {
                        program.room(point)
                    } else if x == self.door.x {
                        RoomKind::Circulation
                    } else if (y - self.body.center().y) * self.facing < 0 {
                        RoomKind::Workshop
                    } else if x < self.door.x {
                        RoomKind::Rest
                    } else {
                        RoomKind::Storage
                    };
                    room_tiles.push((point, room));
                }
            }
        }
        let facing = if self.facing > 0 { 0 } else { 2 };
        let mut plan = BuildingPlan {
            id: self.door,
            kind: self.kind,
            storeys: self.storeys,
            door: self.door,
            supply: self.service,
            tiles,
            room_tiles,
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: self.storefront(),
        };
        if let Some(program) = self.program {
            let (structure, dwellings) = match program {
                LotProgram::Attached(layout) => layout.finish(&mut plan),
                LotProgram::Workshop(layout) => (layout.finish(&mut plan), Vec::new()),
                LotProgram::StreetShop(layout) => (layout.finish(&mut plan), Vec::new()),
                LotProgram::Housing(layout) => layout.finish(&mut plan),
                LotProgram::MixedUse(layout) => layout.finish(&mut plan),
                LotProgram::Detached(layout) => {
                    plan.detached_family = Some(layout.family());
                    layout.finish(&mut plan)
                }
            };
            plan.resolved_storeys = Some(Box::new(structure));
            plan.dwellings = dwellings;
            return plan;
        }
        plan.props = [
            (
                self.door.x - 1,
                self.door.y + self.facing * 3,
                PropRole::Table,
            ),
            (
                self.door.x - 2,
                self.door.y + self.facing * 3,
                PropRole::Chair,
            ),
            (
                self.door.x + 2,
                self.door.y + self.facing * 2,
                PropRole::Counter,
            ),
            (self.service.x + 1, self.service.y, PropRole::Shelf),
            (self.service.x - 2, self.service.y, PropRole::Cot),
            (self.service.x - 3, self.service.y, PropRole::Lamp),
        ]
        .into_iter()
        .filter_map(|(x, y, role)| {
            let point = Point::new(x, y);
            (self.contains(point) && self.feature(point).is_none() && point != self.service)
                .then_some(PropSlot {
                    point,
                    role,
                    facing,
                })
        })
        .collect();
        plan.declare_detached_dwelling();
        plan
    }
}
