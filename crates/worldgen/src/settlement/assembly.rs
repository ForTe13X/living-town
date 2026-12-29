use super::{OutpostKind, Plot, ROAD_SPACING, RoadPosition, nearest_road};
use crate::storeys::{DwellingPlan, StoreyPosition};
use crate::{
    CHUNK_SIZE, ChunkCoord, DetachedHouseFamily, Feature, Point, Terrain, WORLD_LIMIT, sample,
};

const FURNISHING: u64 = 0x0fc5_da95_60f2_579e;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RoomKind {
    Circulation,
    Storage,
    Workshop,
    Rest,
    Living,
    Kitchen,
    Bath,
    Retail,
    Reading,
    Meeting,
    Staff,
    Service,
    Reception,
    Examination,
    Nursing,
    Ward,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PropRole {
    Cot,
    Table,
    Chair,
    Shelf,
    Counter,
    Lamp,
    TextileMachine,
    WoodMachine,
    FoodMachine,
    MachineFrame,
    DepositBox,
    CinemaScreen,
    /// Solid second tile of a clinical cot. Its facing points back to the head anchor.
    BedFoot,
    /// Booth machine aimed through a projection window at an auditorium screen.
    FilmProjector,
    /// Fixed exterior objects occupying one walking square on a motel gallery.
    PottedFicus,
    LitterBin,
    MetalMachine,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PropSlot {
    pub point: Point,
    pub role: PropRole,
    /// Clockwise quarter-turns from negative world y, toward positive world x.
    pub facing: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StorefrontPlan {
    pub entrance: Point,
    pub stockroom_door: Point,
    /// Inclusive storefront span on the row of the entrance.
    pub frontage_min_x: i32,
    pub frontage_max_x: i32,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BuildingPlan {
    /// The entrance coordinate is the shared roof and building key.
    pub id: Point,
    pub kind: BuildingKind,
    /// Storeys in the exterior massing. Legacy outposts have a single storey.
    pub storeys: u8,
    pub door: Point,
    pub supply: Point,
    /// The entire in-bounds footprint, including walls and doors.
    pub tiles: Vec<Point>,
    /// Interior floor zones and the entrance, in front-to-back row order.
    pub room_tiles: Vec<(Point, RoomKind)>,
    /// Furnishing slots in open floor cells. These add no simulation state.
    pub props: Vec<PropSlot>,
    /// Explicit per-level geometry when a building program resolves the complete structure.
    pub resolved_storeys: Option<Box<crate::storeys::BuildingStoreys>>,
    /// Countable dwelling units with their own entry and private room cells.
    pub dwellings: Vec<crate::storeys::DwellingPlan>,
    /// The fitted architectural family of a two-storey detached house.
    pub detached_family: Option<DetachedHouseFamily>,
    /// A separately entered shop below an apartment stack.
    pub storefront: Option<StorefrontPlan>,
}

impl BuildingPlan {
    pub fn kitchen_runs(&self, level: i8) -> &[crate::furnishing::kitchen::KitchenRun] {
        self.resolved_storeys
            .as_ref()
            .map_or(&[], |storeys| storeys.kitchen_runs(level))
    }

    pub fn domestic_rooms(&self, level: i8) -> &[crate::furnishing::domestic::DomesticRoom] {
        self.resolved_storeys
            .as_ref()
            .map_or(&[], |storeys| storeys.domestic_rooms(level))
    }

    pub fn domestic_blocks_at(&self, level: i8, point: Point) -> bool {
        self.resolved_storeys
            .as_ref()
            .is_some_and(|storeys| storeys.domestic_blocks_at(level, point))
    }

    pub(crate) fn declare_detached_dwelling(&mut self) {
        if self.kind != BuildingKind::House || !self.dwellings.is_empty() {
            return;
        }
        let mut cells: Vec<_> = self
            .room_tiles
            .iter()
            .map(|&(point, _)| point)
            .filter(|&point| point != self.door)
            .collect();
        cells.sort_unstable();
        self.dwellings.push(DwellingPlan {
            entrance: StoreyPosition {
                point: self.door,
                level: 0,
            },
            cells,
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BuildingKind {
    Outpost(OutpostKind),
    House,
    Workshop,
    Shop,
    Apartment,
    Civic,
    Motel,
    Hotel,
    Hospital,
}

pub(crate) fn building_id_at(seed: u64, point: Point) -> Option<Point> {
    if !point.in_bounds() {
        return None;
    }
    let road = RoadPosition::at(seed, point);
    let plot = Plot::in_sector(seed, road.sector_x, road.row)?;
    let tile = plot.tile(point)?;
    (tile.terrain == Terrain::Floor && !road.is_road(point)).then(|| plot.door())
}

pub(crate) fn plans_in_chunk(seed: u64, chunk: ChunkCoord) -> Vec<BuildingPlan> {
    let origin = chunk.origin();
    let end = Point::new(
        origin.x.saturating_add(CHUNK_SIZE - 1),
        origin.y.saturating_add(CHUNK_SIZE - 1),
    );
    let min = Point::new(origin.x.max(-WORLD_LIMIT), origin.y.max(-WORLD_LIMIT));
    let max = Point::new(end.x.min(WORLD_LIMIT), end.y.min(WORLD_LIMIT));
    let mut plans = Vec::new();
    if min.x > max.x || min.y > max.y {
        return plans;
    }

    for row in nearest_road(min.y)..=nearest_road(max.y) {
        for x in min.x.div_euclid(ROAD_SPACING)..=max.x.div_euclid(ROAD_SPACING) {
            if let Some(plot) = Plot::in_sector(seed, x, row)
                && plot.intersects(min, max)
            {
                let plan = plot.assemble(seed);
                if plan.tiles.iter().any(|point| point.chunk() == chunk) {
                    plans.push(plan);
                }
            }
        }
    }
    plans
}

impl crate::WorldGen {
    /// Visit each expedition outpost once in expanding road-sector rings.
    /// A straddling plot has a single sector even when its floor spans four
    /// chunks. Use the same assembly as streaming, including clipped borders.
    pub fn nearby_outposts(self, focus: Point) -> impl Iterator<Item = BuildingPlan> {
        let here = RoadPosition::at(self.seed(), focus);
        let limit = WORLD_LIMIT / ROAD_SPACING + 1;
        (0..=2 * limit).flat_map(move |r| {
            let x = here.sector_x;
            let y = here.row;
            (-r..=r).flat_map(move |dy| {
                // The top and bottom include the corners. Other rows visit
                // only the first and last sector, in the same scan order.
                let step = if dy.abs() == r { 1 } else { (2 * r) as usize };
                (-r..=r).step_by(step).filter_map(move |dx| {
                    let plot = Plot::in_sector(self.seed(), x + dx, y + dy)?;
                    (plot.door().in_bounds() && plot.supply().in_bounds())
                        .then(|| plot.assemble(self.seed()))
                })
            })
        })
    }
}

impl Plot {
    fn point(self, x: i32, depth: i32) -> Point {
        Point::new(self.center_x + x, self.frontage_y + self.facing * depth)
    }

    fn bounding_x(self) -> (i32, i32) {
        match self.kind {
            OutpostKind::Storehouse => (-self.half_width, self.half_width),
            OutpostKind::FieldStation if self.wing < 0 => (-7, self.half_width),
            OutpostKind::FieldStation => (-self.half_width, 7),
        }
    }

    fn intersects(self, min: Point, max: Point) -> bool {
        let (left, right) = self.bounding_x();
        let back_y = self.point(0, self.depth).y;
        self.center_x + left <= max.x
            && self.center_x + right >= min.x
            && self.frontage_y.min(back_y) <= max.y
            && self.frontage_y.max(back_y) >= min.y
    }

    fn assemble(self, seed: u64) -> BuildingPlan {
        let door = self.door();
        let supply = self.supply();
        let mut tiles = Vec::new();
        let mut room_tiles = Vec::new();
        let (left, right) = self.bounding_x();
        for depth in 0..=self.depth {
            for x in left..=right {
                let point = self.point(x, depth);
                if !point.in_bounds() {
                    continue;
                }
                if let Some(tile) = self.tile(point) {
                    tiles.push(point);
                    if tile.feature != Some(Feature::Wall) {
                        let room = self.room(x, depth, point == supply);
                        room_tiles.push((point, room));
                    }
                }
            }
        }
        BuildingPlan {
            id: door,
            kind: BuildingKind::Outpost(self.kind),
            storeys: 1,
            door,
            supply,
            tiles,
            room_tiles,
            props: self.furnish(seed),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        }
    }

    fn room(self, x: i32, depth: i32, supply: bool) -> RoomKind {
        let storage_boundary = match self.kind {
            OutpostKind::Storehouse => self.half_width - 1,
            OutpostKind::FieldStation => 5,
        };
        if supply {
            RoomKind::Storage
        } else if x == 0 || depth == 1 || depth == 4 {
            RoomKind::Circulation
        } else if x * self.wing >= storage_boundary {
            RoomKind::Storage
        } else if x * self.wing > 0 {
            RoomKind::Workshop
        } else {
            RoomKind::Rest
        }
    }

    fn furnish(self, seed: u64) -> Vec<PropSlot> {
        use PropRole::{Chair, Cot, Counter, Lamp, Shelf, Table};

        let door = self.door();
        let variant = sample(seed, FURNISHING, door.x, door.y);
        let toward_entry = if self.facing > 0 { 0 } else { 2 };
        let toward_workside = if self.wing > 0 { 1 } else { 3 };
        let toward_restside = (toward_workside + 2) % 4;
        let storage_x = match self.kind {
            OutpostKind::Storehouse => self.half_width - 1,
            OutpostKind::FieldStation => 6,
        } * self.wing;
        let (extra_shelf_x, extra_shelf_depth) = match self.kind {
            OutpostKind::Storehouse if variant & 2 == 0 => (storage_x, 2),
            OutpostKind::FieldStation if variant & 2 == 0 => (storage_x - self.wing, 5),
            _ => (storage_x, 5),
        };
        let rest_x = -(self.half_width - 1) * self.wing;
        let work_x = 2 * self.wing;
        let table_depth = self.depth - 2;

        // Keep the entry, central aisle and supply cross-aisle clear. Group
        // sleeping, service and storage slots around the reserved circulation.
        [
            (rest_x, 2, Cot, toward_workside),
            (
                rest_x,
                if variant & 1 == 0 { 3 } else { 5 },
                Lamp,
                toward_workside,
            ),
            (work_x, 2, Counter, toward_entry),
            (storage_x, 3, Shelf, toward_restside),
            (extra_shelf_x, extra_shelf_depth, Shelf, toward_restside),
            (work_x, table_depth, Table, toward_entry),
            (work_x + self.wing, table_depth, Chair, toward_restside),
        ]
        .into_iter()
        .filter_map(|(x, depth, role, facing)| {
            let point = self.point(x, depth);
            (point.in_bounds() && self.tile(point).is_some_and(|tile| tile.feature.is_none()))
                .then_some(PropSlot {
                    point,
                    role,
                    facing,
                })
        })
        .collect()
    }
}
