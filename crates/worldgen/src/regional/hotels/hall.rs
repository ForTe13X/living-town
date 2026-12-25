//! Three-storey corridor hotels with separately connected pedestrian and parking approaches.
mod siting;
mod turns;
use super::siting as geometry;
use super::{corridors::Corridor, *};
use crate::hall_hotel::{HallHotelProgram, HallHotelSite, LaundryPlan};
use crate::regional::block_cache::LruCache;
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
pub use turns::HallHotelTurn;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct HallHotelBuilding {
    pub site: HallHotelSite,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub street: Point,
    pub sidewalk: Point,
    pub frontage: HotelRoadFrontage,
    pub grade_variation_metres: u16,
    version: u32,
    seed: u64,
    skirt: Rect,
    walk: Rect,
    parking: Parking,
    #[serde(skip)]
    plan: Arc<OnceLock<FittedHallHotel>>,
}

#[derive(Debug)]
struct FittedHallHotel {
    building: BuildingPlan,
    laundry: Option<LaundryPlan>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Parking {
    origin: Point,
    across: Point,
    inward: Point,
    spaces: i32,
    court: Rect,
    // Last original drivable tile and the first aisle tile for each of five parallel drive lanes.
    lanes: [(Point, Point); 5],
}
impl Parking {
    fn at(&self, across: i32, depth: i32) -> Point {
        slide(slide(self.origin, self.across, across), self.inward, depth)
    }
    fn driveway(&self, p: Point) -> bool {
        self.lanes.iter().any(|&(curb, aisle)| {
            geometry::enclosing(slide(curb, self.inward, 1), aisle).contains(p)
        })
    }
}
impl HallHotelBuilding {
    pub fn plan(&self) -> &BuildingPlan {
        &self.fitted().building
    }

    pub fn laundry(&self) -> Option<&LaundryPlan> {
        self.fitted().laundry.as_ref()
    }

    fn fitted(&self) -> &FittedHallHotel {
        self.plan.get_or_init(|| {
            let (building, laundry) = self.site.plan_and_laundry(self.seed, self.version);
            FittedHallHotel { building, laundry }
        })
    }
    pub fn street_to_lobby(&self) -> impl Iterator<Item = Point> + '_ {
        let length = self.street.x.abs_diff(self.site.entrance.x)
            + self.street.y.abs_diff(self.site.entrance.y);
        (0..=length as i32).map(move |i| slide(self.street, self.site.inward, i))
    }
    /// Half-open bounds for each three-by-five metre stall.
    pub fn parking_bays(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        (0..self.parking.spaces).map(|i| {
            let bounds =
                geometry::enclosing(self.parking.at(0, i * 3), self.parking.at(4, i * 3 + 2));
            (bounds.min, bounds.max)
        })
    }
    pub(in crate::regional) fn occupied_court(
        &self,
    ) -> impl Iterator<Item = crate::regional::ParkingBay> + '_ {
        let a = self.parking.across;
        self.parking_bays().map(move |rect| {
            crate::regional::ParkingBay::lodging(self.seed, self.site.entrance, rect, [-a.x, -a.y])
        })
    }

    /// Each lane begins on the actual named road and ends on the five-metre manoeuvring aisle.
    pub fn vehicle_lanes(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.parking.lanes.iter().copied()
    }
    fn tile_with_fitted(&self, fitted: &FittedHallHotel, p: Point, height: u16) -> Option<Tile> {
        let terrain = if self.site.contains(p)
            && fitted
                .building
                .resolved_storeys
                .as_ref()?
                .floor(0)?
                .cell(p)
                .is_some()
        {
            Terrain::Floor
        } else if self.skirt.contains(p)
            || self.walk.contains(p)
            || self.parking.court.contains(p)
            || self.parking.driveway(p)
        {
            Terrain::Pavement
        } else {
            return None;
        };
        Some(Tile {
            terrain,
            feature: None,
            elevation: height.min(255) as u8,
        })
    }
    fn blocks_ground_fitted(&self, fitted: &FittedHallHotel, point: Point) -> bool {
        fitted
            .building
            .resolved_storeys
            .as_ref()
            .and_then(|s| s.floor(0))
            .is_some_and(|f| {
                f.cell(point) == Some(FloorCellKind::Opening)
                    || f.props.iter().any(|prop| prop.point == point)
            })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Market {
    settlement: Settlement,
    program: HallHotelProgram,
    bounds: Rect,
    corridor: Corridor,
    #[serde(with = "crate::regional::bin_codec::once_lock_serde")]
    result: OnceLock<(Option<HallHotelBuilding>, HotelSitingStats)>,
}
impl Market {
    fn result(&self, w: &RegionalWorld) -> &(Option<HallHotelBuilding>, HotelSitingStats) {
        self.result.get_or_init(|| siting::fit(w, self))
    }
}
const MAX_HALL_HOTEL_CACHE: usize = 512;

fn default_hall_hotel_cache() -> Mutex<LruCache<Point, Arc<FittedHallHotel>>> {
    Mutex::new(LruCache::new(MAX_HALL_HOTEL_CACHE))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::regional) struct HallHotelAtlas {
    markets: Vec<Market>,
    bins: FxHashMap<Point, Vec<usize>>,
    #[serde(skip)]
    catalog: OnceLock<Vec<HallHotelBuilding>>,
    #[serde(skip, default = "default_hall_hotel_cache")]
    fitted_cache: Mutex<LruCache<Point, Arc<FittedHallHotel>>>,
}

impl Default for HallHotelAtlas {
    fn default() -> Self {
        Self {
            markets: Vec::new(),
            bins: FxHashMap::default(),
            catalog: OnceLock::new(),
            fitted_cache: Mutex::new(LruCache::new(MAX_HALL_HOTEL_CACHE)),
        }
    }
}

impl HallHotelAtlas {
    fn cached_fitted(&self, b: &HallHotelBuilding) -> Arc<FittedHallHotel> {
        if let Some(fitted) = self.fitted_cache.lock().get(&b.site.entrance) {
            return Arc::clone(fitted);
        }
        let (building, laundry) = b.site.plan_and_laundry(b.seed, b.version);
        let fitted = Arc::new(FittedHallHotel { building, laundry });
        self.fitted_cache
            .lock()
            .insert(b.site.entrance, Arc::clone(&fitted));
        fitted
    }

    pub(in crate::regional) fn blocks_ground(
        &self,
        w: &RegionalWorld,
        point: Point,
    ) -> Option<bool> {
        let b = self.at(w, point)?;
        if !b.site.contains(point) {
            return None;
        }
        let fitted = self.cached_fitted(b);
        fitted
            .building
            .resolved_storeys
            .as_ref()?
            .floor(0)?
            .cell(point)?;
        Some(b.blocks_ground_fitted(&fitted, point))
    }

    fn at<'a>(&'a self, w: &RegionalWorld, p: Point) -> Option<&'a HallHotelBuilding> {
        self.bins
            .get(&bin(p))?
            .iter()
            .map(|&i| &self.markets[i])
            .filter(|m| m.bounds.contains(p))
            .find_map(|m| m.result(w).0.as_ref())
    }
    pub(in crate::regional) fn tile(&self, w: &RegionalWorld, p: Point, h: u16) -> Option<Tile> {
        let hotel = self.at(w, p)?;
        let fitted = self.cached_fitted(hotel);
        let mut tile = hotel.tile_with_fitted(&fitted, p, h)?;
        if w.version() >= crate::regional::FRONTAGE_ZONE_REGION_GENERATOR_VERSION
            && hotel.parking.court.contains(p)
            && hotel.occupied_court().any(|bay| bay.blocks(p))
        {
            tile.feature = Some(Feature::ParkedVehicle);
        }
        Some(tile)
    }
    pub(in crate::regional) fn parking_in_chunk(
        &self,
        w: &RegionalWorld,
        c: ChunkCoord,
        bays: &mut Vec<crate::regional::ParkingBay>,
    ) {
        let lo = c.origin();
        let hi = end_of_chunk(lo);
        for &i in self.bins.get(&bin(lo)).into_iter().flatten() {
            let m = &self.markets[i];
            if m.bounds.intersects(lo, hi)
                && let Some(hotel) = m.result(w).0.as_ref()
                && hotel.parking.court.intersects(lo, hi)
            {
                bays.extend(hotel.occupied_court().filter(|b| b.center.chunk() == c));
            }
        }
    }
    pub(in crate::regional) fn buildings_in_chunk(
        &self,
        w: &RegionalWorld,
        c: ChunkCoord,
    ) -> Vec<BuildingPlan> {
        let lo = c.origin();
        let hi = end_of_chunk(lo);
        self.bins
            .get(&bin(lo))
            .into_iter()
            .flatten()
            .map(|&i| &self.markets[i])
            .filter(|m| m.bounds.intersects(lo, hi))
            .filter_map(|m| m.result(w).0.as_ref())
            .filter(|b| {
                let (a, z) = b.site.bounds();
                Rect { min: a, max: z }.intersects(lo, hi)
            })
            .filter_map(|b| {
                let fitted = self.cached_fitted(b);
                fitted
                    .building
                    .resolved_storeys
                    .as_ref()
                    .is_some_and(|s| {
                        s.floors
                            .iter()
                            .any(|floor| floor.cells.iter().any(|cell| cell.point.chunk() == c))
                    })
                    .then(|| fitted.building.clone())
            })
            .collect()
    }
}
impl RegionalWorld {
    pub fn first_hall_hotel(&self, program: HallHotelProgram) -> Option<&HallHotelBuilding> {
        self.hall_hotels
            .markets
            .iter()
            .filter(|m| m.program == program)
            .find_map(|m| m.result(self).0.as_ref())
    }
    pub(in crate::regional) fn hall_hotel_entrances(
        &self,
        near: Point,
    ) -> impl Iterator<Item = Point> + '_ {
        let mut markets: Vec<_> = self.hall_hotels.markets.iter().collect();
        markets.sort_by_key(|m| {
            (
                crate::regional::distance_squared(near, m.settlement.center),
                m.settlement.id,
            )
        });
        markets
            .into_iter()
            .filter_map(|m| Some(m.result(self).0.as_ref()?.site.entrance))
    }

    pub fn hall_hotels(&self) -> &[HallHotelBuilding] {
        self.hall_hotels.catalog.get_or_init(|| {
            self.hall_hotels
                .markets
                .iter()
                .filter_map(|m| m.result(self).0.clone())
                .collect()
        })
    }
    pub fn hall_hotel_siting_stats(
        &self,
    ) -> impl Iterator<Item = (Settlement, HallHotelProgram, [u32; 2], HotelSitingStats)> + '_ {
        self.hall_hotels
            .markets
            .iter()
            .map(|m| (m.settlement, m.program, m.corridor.link, m.result(self).1))
    }
    pub fn hall_hotel_building_on(&self, p: Point, level: i8) -> Option<&HallHotelBuilding> {
        let b = self.hall_hotels.at(self, p)?;
        if !b.site.contains(p) {
            return None;
        }
        let fitted = self.hall_hotels.cached_fitted(b);
        fitted
            .building
            .resolved_storeys
            .as_ref()?
            .floor(level)?
            .cell(p)?;
        Some(b)
    }
    pub fn hall_hotel_edge_between(&self, from: Point, to: Point, level: i8) -> Option<FloorEdge> {
        if from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y)) != 1 {
            return None;
        }
        let b = self
            .hall_hotels
            .at(self, from)
            .or_else(|| self.hall_hotels.at(self, to))?;
        if !b.site.contains(from) && !b.site.contains(to) {
            return None;
        }
        let fitted = self.hall_hotels.cached_fitted(b);
        fitted
            .building
            .resolved_storeys
            .as_ref()?
            .floor(level)?
            .edge_between(from, to)
            .copied()
    }
}
