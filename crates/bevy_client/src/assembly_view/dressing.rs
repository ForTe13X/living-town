//! Player-visible decorations fitted to the same immutable wall and furniture sockets as the inventory.
use super::*;
use crate::{ActiveStoreyView, Expedition};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};
use worldgen::furnishing::domestic::{BedroomAccent, BedroomAccentRole, bedroom_accents};
use worldgen::furnishing::dressing::{DressingKind, DressingMount, RoomDressing, room_dressings};
use worldgen::furnishing::living::LivingRoomPlan;
use worldgen::furnishing::seating::{SeatingGroup, seating_groups};
use worldgen::furnishing::service::{DiningSurface, FloorFixtures, WashFitting};
use worldgen::regional::{
    COURT_DISTRICT_REGION_GENERATOR_VERSION, DOMESTIC_ACCENT_REGION_GENERATOR_VERSION,
    FOCAL_FURNITURE_REGION_GENERATOR_VERSION, OfficeStation, PostalAmenityKind,
    RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION, ROOM_DRESSING_REGION_GENERATOR_VERSION,
    RegionalWorld, SEATING_GROUP_REGION_GENERATOR_VERSION,
};
#[path = "dressing/activity.rs"]
mod activity;
#[path = "dressing/shop_lamp.rs"]
mod shop_lamp;
pub(crate) use activity::home_worktop_grip;
#[path = "dressing/activity_playback.rs"]
mod activity_playback;
#[path = "dressing/bank.rs"]
mod bank;
pub(super) use bank::{
    branch as bank_branch, public_room as public_bank_room, view_room as bank_view_room,
};
#[path = "dressing/court.rs"]
mod court;
#[path = "dressing/domestic.rs"]
mod domestic;
pub(super) use domestic::bedroom;
#[path = "dressing/exam.rs"]
mod exam;
#[path = "dressing/focal.rs"]
mod focal;
#[path = "dressing/gallery.rs"]
mod gallery;
#[path = "dressing/hotel_lobby.rs"]
mod hotel_lobby;
#[path = "dressing/kitchen.rs"]
pub(super) mod kitchen;
#[path = "dressing/landing.rs"]
pub(super) mod landing;
#[path = "dressing/living.rs"]
pub(super) mod living;
#[path = "dressing/lodging.rs"]
mod lodging;
#[path = "dressing/lounge.rs"]
mod lounge;
#[path = "dressing/nursing.rs"]
mod nursing;
#[path = "dressing/objects.rs"]
mod objects;
#[path = "dressing/painting.rs"]
mod painting;
#[path = "dressing/plants.rs"]
mod plants;
pub(super) use plants::stock_tray as plant_stock_tray;
pub(crate) use plants::{plant_offset, plant_scene};
#[path = "dressing/prep_ledge.rs"]
mod prep_ledge;
#[path = "dressing/twin_rooms.rs"]
mod twin_rooms;
#[path = "dressing/upper_home.rs"]
pub(crate) mod upper_home;
#[path = "dressing/wall_groups.rs"]
mod wall_groups;
pub(super) use painting::Prints;
use worldgen::furnishing::upper_home::{UpperRoom, upper_rooms};

type FitKey = (u64, u32, Point, i8);
type Marks = Arc<[RoomDressing]>;
#[derive(Clone, Default)]
struct FloorFit {
    marks: Marks,
    equipment: Arc<FloorFixtures>,
    lounges: Arc<[SeatingGroup]>,
    upper: Arc<[UpperRoom]>,
    living: Arc<[LivingRoomPlan]>,
    domestic_accents: Arc<[BedroomAccent]>,
}

/// Loose goods and old dressing marks must leave a fitted seat, linked
/// table and the full length of wet furniture clear, including both ends.
fn occupied_surfaces(floor: &FloorFixtures) -> impl Iterator<Item = Point> + '_ {
    floor
        .dining
        .iter()
        .flat_map(|d| std::iter::once(d.side.at.point).chain(d.table()))
        .chain(
            floor
                .beds
                .iter()
                .flat_map(|b| [b.side.at.point, b.side.approach]),
        )
        .chain(floor.washing.iter().flat_map(|s| {
            let end = match s.fitting {
                WashFitting::Tub { other } => Some(other),
                _ => None,
            };
            std::iter::once(s.side.at.point).chain(end)
        }))
}
const DRESSING_CACHE_CAP: usize = 64;
const LRU_NONE: usize = usize::MAX;

struct LruNode {
    key: FitKey,
    slot: Arc<OnceLock<FloorFit>>,
    prev: usize,
    next: usize,
}

struct LruIndex {
    map: FxHashMap<FitKey, usize>,
    nodes: Vec<LruNode>,
    head: usize,
    tail: usize,
}

impl Default for LruIndex {
    fn default() -> Self {
        Self {
            map: FxHashMap::with_capacity_and_hasher(DRESSING_CACHE_CAP, Default::default()),
            nodes: Vec::with_capacity(DRESSING_CACHE_CAP),
            head: LRU_NONE,
            tail: LRU_NONE,
        }
    }
}

impl LruIndex {
    fn touch(&mut self, idx: usize) {
        if self.head == idx {
            return;
        }
        let prev = self.nodes[idx].prev;
        let next = self.nodes[idx].next;
        if prev != LRU_NONE {
            self.nodes[prev].next = next;
        }
        if next != LRU_NONE {
            self.nodes[next].prev = prev;
        } else {
            self.tail = prev;
        }
        self.nodes[idx].prev = LRU_NONE;
        self.nodes[idx].next = self.head;
        if self.head != LRU_NONE {
            self.nodes[self.head].prev = idx;
        }
        self.head = idx;
        if self.tail == LRU_NONE {
            self.tail = idx;
        }
    }

    fn get_or_insert(&mut self, key: FitKey) -> Arc<OnceLock<FloorFit>> {
        if let Some(&idx) = self.map.get(&key) {
            self.touch(idx);
            return Arc::clone(&self.nodes[idx].slot);
        }
        let slot = Arc::new(OnceLock::new());
        if self.nodes.len() < DRESSING_CACHE_CAP {
            let idx = self.nodes.len();
            self.nodes.push(LruNode {
                key,
                slot: Arc::clone(&slot),
                prev: LRU_NONE,
                next: self.head,
            });
            if self.head != LRU_NONE {
                self.nodes[self.head].prev = idx;
            }
            self.head = idx;
            if self.tail == LRU_NONE {
                self.tail = idx;
            }
            self.map.insert(key, idx);
        } else {
            let evict_idx = self.tail;
            let old_key = self.nodes[evict_idx].key;
            self.map.remove(&old_key);
            self.nodes[evict_idx].key = key;
            self.nodes[evict_idx].slot = Arc::clone(&slot);
            self.map.insert(key, evict_idx);
            self.touch(evict_idx);
        }
        slot
    }
}

#[derive(Default)]
pub(super) struct Index(Mutex<LruIndex>);

impl Index {
    fn acquire(&self, key: FitKey) -> Arc<OnceLock<FloorFit>> {
        let mut cache = self.0.lock();
        cache.get_or_insert(key)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.lock().map.len()
    }

    #[cfg(test)]
    fn contains(&self, key: &FitKey) -> bool {
        self.0.lock().map.contains_key(key)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    index: &'a Index,
    plan: &'a BuildingPlan,
    gallery: Option<&'a worldgen::motel::MotelGallery>,
    pub(super) bank: Option<&'a worldgen::regional::BankBranch>,
    pub(super) pottery: Option<&'a worldgen::regional::PotteryShop>,
    pub(super) nursing: &'a [worldgen::regional::ClinicalAlcove],
    pub(super) wards: &'a [worldgen::regional::WardObservation],
    pub(super) service_landing: Option<&'a worldgen::furnishing::service_landing::ServiceLanding>,
    pub(super) service_corridor: Option<&'a worldgen::hotel::HotelServiceCorridor>,
    exam: &'a [worldgen::regional::MedicalExamWorkgroup],
    regional_design: Option<&'a RegionalWorld>,
    // Only immutable layout queries are allowed in the cached survey.
    world: Option<&'a Sandbox>,
    seed: u64,
    version: u32,
    pub level: i8,
}

impl<'a> Binding<'a> {
    pub(super) fn new(
        assets: &'a ViewAssets,
        world: &'a Sandbox,
        plan: &'a BuildingPlan,
    ) -> Option<Self> {
        Self::with_index(&assets.dressing_index, assets.live.is_some(), world, plan)
    }

    pub(super) fn with_index(
        index: &'a Index,
        live: bool,
        world: &'a Sandbox,
        plan: &'a BuildingPlan,
    ) -> Option<Self> {
        (world.generation_version() >= ROOM_DRESSING_REGION_GENERATOR_VERSION && live).then_some(
            Self {
                index,
                plan,
                gallery: match world.worldgen() {
                    WorldSource::Region(r) if plan.kind == BuildingKind::Motel => {
                        r.motel_building_at(plan.id).and_then(|p| p.gallery())
                    }
                    _ => None,
                },
                nursing: clinical::alcoves(world, plan),
                wards: clinical::ward::rooms(world, plan),
                service_landing: match world.worldgen() {
                    WorldSource::Region(region) => region.service_landing(plan.id),
                    _ => None,
                },
                service_corridor: super::hotel::fitted_service(world, plan.id),
                exam: exam::groups(world, plan),
                world: Some(world),
                regional_design: match world.worldgen() {
                    WorldSource::Region(region)
                        if region.version() >= DOMESTIC_ACCENT_REGION_GENERATOR_VERSION
                            && plan.resolved_storeys.is_some() =>
                    {
                        Some(region)
                    }
                    _ => None,
                },
                bank: bank::branch(world, plan),
                pottery: pottery::shop(world, plan),
                seed: world.seed(),
                version: world.generation_version(),
                level: 0,
            },
        )
    }

    pub(super) fn hospital_admissions(self) -> &'a [worldgen::regional::HospitalAdmission] {
        if self.level != 0 || self.plan.kind != BuildingKind::Hospital {
            return &[];
        }
        self.regional_design
            .map_or(&[], |region| region.hospital_admissions(self.plan.id))
    }

    pub(super) fn bank_hall(self) -> Option<&'a worldgen::regional::BankHall> {
        self.regional_design?.bank_hall(self.plan.id)
    }

    pub(super) fn cinema_public(self) -> Option<&'a worldgen::regional::venue::CinemaPublicPlan> {
        self.regional_design?.cinema_public(self.plan.id)
    }

    fn fit(self) -> FloorFit {
        let key = (self.seed, self.version, self.plan.id, self.level);
        let slot = self.index.acquire(key);
        slot.get_or_init(|| self.compute_fit()).clone()
    }

    fn compute_fit(self) -> FloorFit {
        let fallback;
        let storeys = if let Some(storeys) = self.plan.resolved_storeys.as_deref() {
            storeys
        } else {
            fallback = worldgen::storeys::plan_building(self.plan);
            &fallback
        };
        storeys
            .floor(self.level)
            .map(|floor| {
                let lounges = seating_groups(self.seed, self.version, self.plan, floor)
                    .into_iter()
                    .filter(|g| {
                        g.seats.first().is_some_and(|&p| {
                            floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Living))
                                || self.waiting_seat(p)
                        })
                    })
                    .collect();
                let mut marks = room_dressings(self.seed, self.version, self.plan, floor);
                let equipment = match self.world.map(Sandbox::worldgen) {
                    Some(WorldSource::Region(r))
                        if self.plan.residential_floor(self.level)
                            || floor.props.iter().any(|p| {
                                matches!(
                                    p.role,
                                    PropRole::Counter | PropRole::Shelf | PropRole::Chair
                                ) && matches!(
                                    floor.cell(p.point),
                                    Some(FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Bath))
                                )
                            }) =>
                    {
                        r.floor_fixtures(self.plan, self.level)
                    }
                    _ => Default::default(),
                };
                marks.retain(|m| {
                    m.mount == DressingMount::Wall
                        || equipment.counter_at(m.anchor).is_none()
                            && !occupied_surfaces(&equipment).any(|p| p == m.anchor)
                });
                if self.plan.kind == BuildingKind::Shop
                    && floor.level == 0
                    && let Some(world) = self.world
                {
                    // The floor plan still calls a fitted stall a table. Its sales
                    // decks and fascia occupy the volume of the generic ornament.
                    let grocer = super::compound_grocery::fit(world, self.plan);
                    let preserves = super::preserves_market::site(world, self.plan.id);
                    marks.retain(|m| {
                        if !matches!(m.mount, DressingMount::Furniture { .. })
                            || !matches!(m.kind, DressingKind::Bonsai | DressingKind::Earthenware)
                            || floor.cell(m.anchor) != Some(FloorCellKind::Room(RoomKind::Retail))
                        {
                            return true;
                        }
                        !floor.props.iter().any(|slot| {
                            slot.point == m.anchor
                                && slot.role == PropRole::Table
                                && (super::tract_trade::replaces(world, self.plan.id, floor, slot)
                                    || grocer.as_ref().is_some_and(|g| {
                                        super::compound_grocery::replaces(g, slot.point)
                                    })
                                    || preserves.is_some_and(|market| {
                                        super::preserves_market::replaces(market, slot.point)
                                    }))
                        })
                    });
                }
                let admissions = self.hospital_admissions();
                marks.retain(|mark| {
                    !matches!(mark.mount, DressingMount::Furniture { .. })
                        || !admissions.iter().any(|fitting| {
                            fitting.desk.iter().any(|desk| desk.point == mark.anchor)
                        })
                });
                if self.plan.kind == BuildingKind::Hotel
                    && let Some(laundry) = self
                        .regional_design
                        .and_then(|region| region.hall_hotel_building_on(self.plan.id, 0))
                        .and_then(|hotel| hotel.laundry())
                        .filter(|laundry| laundry.entry.level == floor.level)
                {
                    marks.retain(|mark| {
                        mark.mount == DressingMount::Wall
                            || laundry
                                .fixture_at(StoreyPosition {
                                    point: mark.anchor,
                                    level: floor.level,
                                })
                                .is_none()
                    });
                }
                if let Some(postal) = self
                    .regional_design
                    .filter(|_| floor.level == 0)
                    .and_then(|region| region.postal_branch(self.plan.id))
                {
                    marks.retain(|mark| match mark.mount {
                        DressingMount::Furniture { .. } => !postal.amenity_occupies(mark.anchor),
                        DressingMount::Wall => !postal.amenities.iter().any(|amenity| {
                            matches!(
                                amenity.kind,
                                PostalAmenityKind::Noticeboard
                                    | PostalAmenityKind::Artwork
                                    | PostalAmenityKind::RestroomBasin
                            ) && amenity.approach == mark.anchor
                                && (amenity.facing + 2) % 4 == mark.facing
                        }),
                    });
                }
                if let Some(hall) = self
                    .regional_design
                    .and_then(|region| region.neighborhood_hall(self.plan.id))
                {
                    marks.retain(|mark| {
                        !super::neighborhood_hall::covers_dressing(hall, floor, mark)
                    });
                    if floor.level == 1 && super::civic_interiors::enabled(self.version) {
                        let bays = super::civic_interiors::wall_bays(floor);
                        marks.retain(|mark| {
                            !super::civic_interiors::covers_wall(floor, &bays, mark)
                        });
                    }
                }
                marks.retain(|mark| {
                    !matches!(mark.mount, DressingMount::Furniture { .. })
                        || !self.ward_station(self.level, mark.anchor)
                });
                marks.retain(|mark| !domestic::covers_mark(self.plan, self.level, mark));
                marks.retain(|m| {
                    !activity::replaces(self.plan, self.level, m.anchor)
                        || (m.mount == DressingMount::Wall
                            && !worldgen::furnishing::activity::activity_groups(
                                self.plan, self.level,
                            )
                            .flat_map(|g| &g.details)
                            .any(|d| d.point == m.anchor && (d.facing + 2) % 4 == m.facing))
                });
                if let Some(p) = self.pottery {
                    marks.retain(|mark| {
                        !floor
                            .props
                            .iter()
                            .any(|s| s.point == mark.anchor && pottery::replaces(p, self.level, s))
                    });
                }
                if !self.nursing.is_empty() {
                    marks.retain(|m| !self.nursing_slot(m.anchor));
                }
                marks.retain(|mark| {
                    self.exam
                        .iter()
                        .filter(|g| g.room.level == self.level)
                        .all(|g| {
                            !g.fixtures().any(|f| f.at.point == mark.anchor)
                                && !g.wall_fixtures().any(|f| {
                                    f.wall.point == mark.anchor || f.inside.point == mark.anchor
                                })
                        })
                });
                if let Some(o) = self
                    .bank
                    .filter(|b| b.level == self.level)
                    .and_then(|b| b.office.as_ref())
                {
                    marks.retain(|m| !o.records.iter().any(|s| s.point == m.anchor));
                }
                FloorFit {
                    marks: marks.into(),
                    equipment: Arc::new(equipment),
                    lounges,
                    upper: upper_rooms(self.seed, self.version, self.plan, floor).into(),
                    living: self
                        .regional_design
                        .map_or_else(
                            || {
                                worldgen::furnishing::living::fit(
                                    self.seed,
                                    self.version,
                                    self.plan,
                                    floor,
                                )
                            },
                            |world| world.domestic_living(self.plan, floor),
                        )
                        .into(),
                    domestic_accents: self.regional_design.map_or_else(Arc::default, |world| {
                        bedroom_accents(world, self.plan, floor).into()
                    }),
                }
            })
            .unwrap_or_default()
    }
    pub(super) fn marks(self) -> Marks {
        self.fit().marks
    }
    pub(super) fn living_rooms(self) -> Arc<[LivingRoomPlan]> {
        self.fit().living
    }
    fn bank_sofa(self) -> Option<&'a SeatingGroup> {
        self.bank
            .filter(|b| b.level == self.level)?
            .waiting_sofa
            .as_ref()
    }
    fn waiting_seat(self, point: Point) -> bool {
        self.bank_sofa().is_some_and(|s| s.seats.contains(&point))
            || self
                .nursing
                .iter()
                .filter(|r| r.level == self.level)
                .filter_map(|r| r.waiting.as_ref())
                .any(|w| {
                    w.sofa
                        .into_iter()
                        .chain(w.facing_seats.into_iter().flatten())
                        .any(|s| s.point == point)
                })
    }
    pub(super) fn waiting_slot(self, slot: &worldgen::PropSlot) -> bool {
        self.waiting_seat(slot.point)
            || self
                .bank_sofa()
                .is_some_and(|s| s.coffee_table == Some(*slot))
            || self
                .nursing
                .iter()
                .filter(|r| r.level == self.level)
                .filter_map(|r| r.waiting.as_ref())
                .any(|w| w.low_table == Some(*slot))
    }
    fn replaces_living_chairs(self) -> bool {
        self.version >= FOCAL_FURNITURE_REGION_GENERATOR_VERSION
            && (matches!(
                self.plan.kind,
                BuildingKind::House | BuildingKind::Apartment
            ) || self.level > 0
                && self.plan.kind == BuildingKind::Shop
                && !self.plan.dwellings.is_empty())
    }
    pub(super) fn installed_service(self, p: Point) -> bool {
        let fit = self.fit();
        fit.equipment.counter_at(p).is_some() || occupied_surfaces(&fit.equipment).any(|q| q == p)
    }
    pub(super) fn activity_slot(self, point: Point) -> bool {
        activity::replaces(self.plan, self.level, point)
    }
    pub(super) fn exam_slot(self, slot: &worldgen::PropSlot) -> bool {
        self.exam
            .iter()
            .filter(|g| g.room.level == self.level)
            .flat_map(|g| g.fixtures())
            .any(|f| f.at.point == slot.point && f.role == slot.role)
    }
    pub(super) fn lounge_slot(self, slot: &worldgen::PropSlot) -> bool {
        if self.activity_slot(slot.point) {
            return true;
        }
        if slot.role == PropRole::Chair && self.replaces_living_chairs() {
            return true;
        }
        self.version >= SEATING_GROUP_REGION_GENERATOR_VERSION
            && matches!(slot.role, PropRole::Chair | PropRole::Table)
            && self.fit().lounges.iter().any(|g| match slot.role {
                PropRole::Chair => g.seats.contains(&slot.point),
                PropRole::Table => {
                    g.side_table == Some(slot.point)
                        || g.television.is_some_and(|tv| tv.point == slot.point)
                        || g.coffee_table == Some(*slot)
                }
                _ => false,
            })
    }
    pub(super) fn bank_slot(self, slot: &worldgen::PropSlot) -> bool {
        self.bank
            .is_some_and(|b| self.level == b.level && bank::replaces(b, slot))
    }
    pub(super) fn domestic_slot(self, slot: &worldgen::PropSlot) -> bool {
        domestic::replaces(self.plan, self.level, slot)
            || slot.role == PropRole::Lamp
                && self.regional_design.is_some()
                && self.fit().domestic_accents.iter().any(|accent| {
                    accent.role == BedroomAccentRole::FloorLamp
                        && accent.point == slot.point
                        && accent.facing == slot.facing
                })
    }
    pub(super) fn guest_slot(self, slot: &worldgen::PropSlot) -> bool {
        self.level == 0
            && (hotel_lobby::replaces(self.plan, slot)
                || self.gallery.is_some_and(|g| {
                    g.counter_run.contains(slot) || gallery::table(&self.marks(), slot)
                }))
            || lodging::rooms(self.plan, self.level)
                .iter()
                .any(|room| lodging::replaces(room, slot))
    }
    pub(super) fn nursing_slot(self, point: Point) -> bool {
        self.nursing
            .iter()
            .filter(|r| r.level == self.level)
            .flat_map(nursing::fixtures)
            .any(|s| s.point == point)
    }
    pub(super) fn ward_station(self, level: i8, point: Point) -> bool {
        self.wards
            .iter()
            .filter(|r| r.doorway.level == level)
            .any(|r| {
                r.station
                    .as_ref()
                    .is_some_and(|station| station.slot.point == point)
            })
    }
    pub(super) fn stock_trays(self) -> Vec<(Point, inhabited::stock::FittedTop)> {
        let mut trays = Vec::new();
        activity::stock_trays(self.plan, self.level, &mut trays);
        domestic::stock_trays(self.plan, self.level, &mut trays);
        if self.level == 0 {
            hotel_lobby::stock_trays(self.plan, &mut trays);
        }
        if self.level == 0
            && let Some(g) = self.gallery
        {
            let marks = self.marks();
            for slot in self
                .plan
                .props
                .iter()
                .filter(|s| g.counter_run.contains(s) || gallery::table(&marks, s))
            {
                let h = if slot.role == PropRole::Counter {
                    0.874
                } else {
                    0.779
                };
                trays.push((
                    slot.point,
                    inhabited::stock::FittedTop::Furniture((
                        Vec3::new(0., h, -0.247),
                        Vec2::new(0.591, 0.090),
                    )),
                ));
            }
        }
        let fit = self.fit();
        for g in fit.lounges.iter() {
            if let Some(p) = g.side_table {
                trays.push((p, inhabited::stock::FittedTop::Tray(lounge::cabinet_tray())));
            }
            for point in [
                g.television.map(|tv| tv.point),
                g.coffee_table.map(|slot| slot.point),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(mut tray) = focal::stock_tray(g, point) {
                    if g.coffee_table.is_some_and(|s| s.point == point)
                        && upper_home::sitting(&fit.upper, point)
                    {
                        tray = (Vec3::new(0., 0.406, 0.), Vec2::new(0.51, 0.26));
                    }
                    trays.push((point, inhabited::stock::FittedTop::Furniture(tray)));
                }
            }
        }
        if let Some(p) = self.pottery {
            pottery::stock_trays(self.seed, p, self.level, &mut trays);
        }
        if let Some(b) = self.bank.filter(|b| b.level == self.level) {
            bank::stock(b, &mut trays);
        }
        for alcove in self.nursing.iter().filter(|r| r.level == self.level) {
            nursing::stock(alcove, &mut trays);
        }
        for group in self.exam.iter().filter(|r| r.room.level == self.level) {
            exam::stock(group, &mut trays);
        }
        for room in lodging::rooms(self.plan, self.level) {
            lodging::stock_trays(room, &mut trays);
        }
        for &bank in fit.equipment.counters.iter() {
            let at = bank.side.at.point;
            trays.retain(|(p, _)| *p != at);
            trays.push((at, inhabited::stock::FittedTop::Cabinet(bank)));
        }
        for at in occupied_surfaces(&fit.equipment) {
            trays.retain(|(p, _)| *p != at);
            let top = if fit
                .equipment
                .bed_at(at)
                .is_some_and(|b| b.overhead.is_some())
            {
                inhabited::stock::FittedTop::LinenBridge
            } else {
                inhabited::stock::FittedTop::Occupied
            };
            trays.push((at, top));
        }
        trays
    }
    pub(super) fn rug_at(self, point: Point) -> bool {
        worldgen::furnishing::activity::activity_groups(self.plan, self.level)
            .any(|g| g.rug.contains(&point))
            || self.fit().lounges.iter().any(|group| {
                group
                    .rug
                    .as_ref()
                    .is_some_and(|rug| rug.cells.contains(&point))
            })
    }
    pub(super) fn bookcase(self, point: Point) -> bool {
        self.marks()
            .iter()
            .any(|m| m.anchor == point && m.kind == DressingKind::Bookcase)
    }
}

pub(super) fn book_stock(mesh: &mut Batch, variant: u8, quantity: u16) {
    let mut fixture = work_block::office::Fixture {
        mesh,
        at: Vec3::ZERO,
        turn: Quat::IDENTITY,
    };
    objects::books(&mut fixture, variant, quantity);
}

pub(super) fn top(
    kit: &Kit,
    room: RoomKind,
    role: PropRole,
    station: Option<OfficeStation>,
) -> f32 {
    match station {
        Some(OfficeStation::ReceptionDesk) => 0.851,
        Some(OfficeStation::ClerkDesk) => 0.790,
        Some(OfficeStation::Refreshments) => 0.818,
        Some(OfficeStation::Copier) => 0.80,
        _ => {
            kit.style(inhabited::stock::room_fixture_role(room, role, kit))
                .size[1]
        }
    }
}

pub(super) fn stock_tray(
    collection_house: bool,
    mark: &RoomDressing,
    kit: &Kit,
    room: RoomKind,
    role: PropRole,
    station: Option<OfficeStation>,
) -> Option<(Vec3, Vec2)> {
    if prep_ledge::eligible(collection_house, room, role, mark, kit) {
        return Some(prep_ledge::stock());
    }
    match mark.kind {
        DressingKind::Painting => None,
        DressingKind::Bookcase => Some((Vec3::new(0., 0.690, -0.042), Vec2::new(0.72, 0.332))),
        _ => match station {
            Some(OfficeStation::ClerkDesk) => {
                Some((Vec3::new(-0.25, 0.805, -0.294), Vec2::new(0.31, 0.175)))
            }
            Some(OfficeStation::Refreshments) => {
                Some((Vec3::new(-0.07, 0.839, -0.282), Vec2::new(0.66, 0.174)))
            }
            Some(office) => work_block::office::tray(office),
            None => {
                let [w, h, d] = kit
                    .style(inhabited::stock::room_fixture_role(room, role, kit))
                    .size;
                Some((
                    Vec3::new(0., h + 0.028, -d * 0.31),
                    Vec2::new(w * 0.71, d * 0.212),
                ))
            }
        },
    }
}

#[derive(Default)]
pub(crate) struct Visible {
    lounge_models: Option<lounge::Models>,
    focal_models: Option<focal::Models>,
    guest_models: Option<lodging::Models>,
    domestic_models: Option<domestic::Models>,
    living_models: Option<living::Models>,
    gallery_models: Option<gallery::Models>,
    court_models: Option<court::Models>,
    landing_catalog: Option<Handle<bevy::gltf::Gltf>>,
    nursing_models: Option<nursing::Models>,
    ward_models: Option<clinical::ward::Models>,
    exam_models: Option<exam::Models>,
    bank_models: Option<bank::Models>,

    pottery: Vec<pottery::Machine>,
    bank_pictures: Vec<Entity>,
    exam_mounts: Vec<(Point, Entity)>,
    plants: Vec<(Point, Entity)>,
    cabinet_decor: Vec<(Point, Entity)>,
    plant_revision: Option<(u64, Option<sandbox_world::houseplants::PlantId>)>,
    shelf_displays: upper_home::Displays,
    playback: activity_playback::Playback,
    beds: Vec<lodging::Bed>,
    screens: Vec<focal::Screen>,
    section: Option<inhabited::Section>,
    root: Option<Entity>,
    items: Vec<(Point, Entity)>,
    viewer: Option<Point>,
    doors: BTreeSet<StoreyPosition>,
}

impl Visible {
    fn refresh_screens(&mut self, cmd: &mut Commands, world: &Sandbox) {
        for machine in &mut self.pottery {
            machine.refresh(cmd, world);
        }
        if let Some(models) = &self.focal_models {
            for screen in &mut self.screens {
                screen.refresh(cmd, models, world);
            }
        }
        if !self.beds.is_empty()
            && let Some(plan) = world.active_building_plan()
        {
            for bed in &mut self.beds {
                bed.refresh(cmd, world, plan);
            }
        }
    }
}

pub(super) fn house_collection(version: u32, kind: BuildingKind) -> bool {
    workroom_collection(version) && kind == BuildingKind::House
}

fn workroom_collection(version: u32) -> bool {
    version >= worldgen::regional::POTTERY_SALES_REGION_GENERATOR_VERSION
}

pub(crate) fn update(
    mut cmd: Commands,
    expedition: Res<Expedition>,
    storeys: Res<ActiveStoreyView>,
    assets: Res<ViewAssets>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (mut scene, mut registers): (Local<Visible>, Query<(Entity, &mut court::StockRegister)>),
) {
    let world = &expedition.world;
    let baked_walnut =
        world.generation_version() >= worldgen::regional::PARLOR_WALNUT_REGION_GENERATOR_VERSION;
    if world.generation_version() >= SEATING_GROUP_REGION_GENERATOR_VERSION && assets.live.is_some()
    {
        let models = scene
            .lounge_models
            .get_or_insert_with(|| lounge::Models::load(&server));
        if baked_walnut {
            models.prepare_baked_cabinet(&server);
        }
    }
    if world.generation_version() >= FOCAL_FURNITURE_REGION_GENERATOR_VERSION
        && assets.live.is_some()
        && scene.focal_models.is_none()
    {
        scene.focal_models = Some(focal::Models::load(&server));
    }
    let section = (world.generation_version() >= ROOM_DRESSING_REGION_GENERATOR_VERSION
        && assets.live.is_some())
    .then(|| {
        inhabited::Section::active(
            world,
            expedition.render_origin,
            storeys.scene.map(|(k, _)| k),
            scene.section,
        )
    })
    .flatten();
    let fresh = section != scene.section;
    if fresh {
        if let Some(root) = scene.root.take() {
            cmd.entity(root).despawn();
        }
        scene.items.clear();
        scene.bank_pictures.clear();
        scene.exam_mounts.clear();
        scene.plants.clear();
        scene.cabinet_decor.clear();
        scene.plant_revision = None;
        scene.shelf_displays = upper_home::Displays::default();
        scene.playback = activity_playback::Playback::default();
        scene.screens.clear();
        scene.beds.clear();
        scene.pottery.clear();
        scene.viewer = None;
        scene.section = section;
    }
    let Some(section) = section else {
        return;
    };
    let level = world.player_level();
    let eye = world.player();
    let doors = world.open_storey_doors();
    if !fresh
        && let Some(numerals) = scene
            .court_models
            .as_ref()
            .and_then(|m| m.numerals.as_ref())
    {
        court::refresh_registers(&mut cmd, world, numerals, &mut registers);
    }
    let covered_plant = crate::houseplants::hidden_placement(&expedition);
    let plant_revision = (world.plant_revision(), covered_plant);
    let plants_changed = world.generation_version()
        >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION
        && scene.plant_revision != Some(plant_revision);
    if !fresh && !plants_changed && scene.viewer == Some(eye) && &scene.doors == doors {
        scene.shelf_displays.refresh(&mut cmd, &server, &expedition);
        scene.refresh_screens(&mut cmd, world);
        scene
            .playback
            .refresh(&mut cmd, world, expedition.view_restore_epoch);
        return;
    }
    let Some(plan) = world.active_building_plan() else {
        return;
    };
    let Some(floor) = world.active_interior().and_then(|s| s.floor(level)) else {
        return;
    };
    if fresh {
        let root = cmd.spawn((Transform::IDENTITY, Visibility::Inherited)).id();
        scene.root = Some(root);
        if scene.landing_catalog.is_none()
            && world.generation_version() >= RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION
            && plan.kind == BuildingKind::House
            && plan
                .resolved_storeys
                .as_deref()
                .is_some_and(|storeys| storeys.floor(1).is_some())
        {
            // Resolve mesh and material dependencies while the player is
            // still approaching the stair on the ground floor.
            scene.landing_catalog = Some(server.load(landing::CATALOG));
        }
        let mut binding = Binding::new(&assets, world, plan).expect("active v54 room");
        binding.level = level;
        let fit = binding.fit();
        let state = &mut *scene;
        let lobby = (level == 0)
            .then(|| worldgen::furnishing::lodging::public_waiting(plan))
            .flatten();
        if let Some(group) = lobby {
            hotel_lobby::View {
                world,
                plan,
                floor,
                section,
                root,
                server: &server,
                assets: &assets,
                meshes: &mut meshes,
                items: &mut state.items,
            }
            .place(&mut cmd, group);
        }
        let wall_groups = worldgen::furnishing::wall_groups::fit(
            binding.version,
            binding.seed,
            plan,
            floor,
            tract_trade::compound(world, plan.id),
        );
        wall_groups::place(
            &mut cmd,
            (root, section),
            (plan.kind, level),
            &wall_groups,
            (&assets, &mut meshes),
            &mut state.items,
            binding.seed,
        );
        if let Some(display) = binding
            .regional_design
            .and_then(|region| region.domestic_landing_display(plan, floor))
        {
            landing::View {
                root,
                section,
                kind: plan.kind,
                assets: &assets,
                meshes: &mut meshes,
                server: &server,
                visible: &mut state.items,
            }
            .place(&mut cmd, floor, &display);
        }
        let rooms = lodging::rooms(plan, level);
        let gallery = binding.gallery;
        let detailed = binding.version >= COURT_DISTRICT_REGION_GENERATOR_VERSION;
        let collection = workroom_collection(binding.version);
        if detailed
            && state
                .court_models
                .as_ref()
                .is_none_or(|m| m.numerals.is_some() != collection)
        {
            state.court_models = Some(court::Models::load(&server, collection));
        }
        let court_models = detailed.then_some(state.court_models.as_ref()).flatten();
        let training = super::vocational::at(world, plan.id).filter(|_| level == 0);
        if binding.pottery.is_some() || training.is_some() {
            let models = assets
                .live
                .as_ref()
                .expect("installed live kit")
                .pottery_fittings
                .get_or_init(|| pottery::Models::load(&server));
            let front = retail_front::Front::for_world(plan, world);
            let mut view = pottery::View {
                front: front.as_ref(),
                root,
                origin: section.origin,
                plan,
                level,
                items: &mut state.items,
                machines: &mut state.pottery,
            };
            if let Some(shop) = binding.pottery {
                models.place(&mut cmd, shop, &mut view);
            } else if let Some(studio) = training {
                models.place_vocational(&mut cmd, studio, &mut view);
            }
        }
        if let Some(b) = binding.bank.filter(|b| b.level == level) {
            let models = state
                .bank_models
                .get_or_insert_with(|| bank::Models::load(&server));
            models.place(
                &mut cmd,
                b,
                &mut bank::View {
                    seed: world.seed(),
                    root,
                    section,
                    floor,
                    hall: binding.bank_hall(),
                    items: &mut state.items,
                    pictures: &mut state.bank_pictures,
                    assets: &assets,
                    meshes: &mut meshes,
                    office: court_models.expect("bank terminal assets"),
                },
            );
        }
        for room in binding.nursing.iter().filter(|r| r.level == level) {
            let models = state
                .nursing_models
                .get_or_insert_with(|| nursing::Models::load(&server));
            let mut view = nursing::RoomView {
                root,
                section,
                items: &mut state.items,
                office: court_models.expect("nursing reception computer materials"),
                floor,
            };
            models.spawn(&mut cmd, room, &mut view);
        }
        for ward in binding
            .wards
            .iter()
            .filter(|ward| ward.doorway.level == level)
        {
            let models = state
                .ward_models
                .get_or_insert_with(|| clinical::ward::Models::load(&server));
            models.place(
                &mut cmd,
                (root, section),
                ward,
                floor,
                |point| {
                    assets.kit.style(Role::BedsideTable).model.is_some()
                        && !fit.marks.iter().any(|mark| {
                            mark.anchor == point
                                && matches!(mark.mount, DressingMount::Furniture { .. })
                        })
                },
                &mut state.items,
            );
        }
        for group in binding.exam.iter().filter(|r| r.room.level == level) {
            let models = state
                .exam_models
                .get_or_insert_with(|| exam::Models::load(&server, assets.kit.fixture_tier));
            models.place(
                &mut cmd,
                (root, section),
                group,
                &mut state.items,
                &mut state.exam_mounts,
            );
        }
        if gallery.is_some() && state.gallery_models.is_none() {
            state.gallery_models = Some(gallery::Models::load(&server));
        }
        if level == 0
            && let Some(g) = gallery
            && let Some(models) = &state.gallery_models
        {
            for slot in &g.counter_run {
                let e = models.counter(
                    &mut cmd,
                    root,
                    section.base(
                        StoreyPosition {
                            point: slot.point,
                            level,
                        },
                        plan.kind,
                    ),
                    slot,
                    g,
                );
                state.items.push((slot.point, e));
            }
        }
        if !plan.domestic_rooms(level).is_empty() {
            let models = state
                .domestic_models
                .get_or_insert_with(|| domestic::Models::load(&server));
            models.prepare(&server, plan, level, &fit.domestic_accents);
            domestic::RoomView {
                root,
                section,
                floor,
                plan,
                equipment: &fit.equipment,
                accents: &fit.domestic_accents,
                assets: &assets,
                meshes: &mut meshes,
                items: &mut state.items,
            }
            .place(&mut cmd, models);
        }
        if !fit.living.is_empty() {
            let models = state
                .living_models
                .get_or_insert_with(|| living::Models::load(&server));
            living::View {
                root,
                section,
                floor,
                building: plan.kind,
                items: &mut state.items,
                cabinet_decor: &mut state.cabinet_decor,
                assets: &assets,
                meshes: &mut meshes,
            }
            .place(&mut cmd, &server, models, &fit.living);
        }
        if !rooms.is_empty() {
            let models = state
                .guest_models
                .get_or_insert_with(|| lodging::Models::load(&server));
            models.prepare_twins(&server, rooms);
            let mut visitor = lodging::Visitor {
                world,
                plan,
                floor,
                section,
                root,
                assets: &assets,
                meshes: &mut meshes,
                models,
                gallery: gallery.and(state.gallery_models.as_ref()),
                court: court_models,
                focal: state
                    .focal_models
                    .as_ref()
                    .expect("fitted guest television assets"),
                items: &mut state.items,
                screens: &mut state.screens,
                beds: &mut state.beds,
            };
            for room in rooms {
                visitor.spawn(&mut cmd, room);
            }
            visitor.reception_backdrop(&mut cmd, &fit.marks);
        }
        if let Some(models) = &state.lounge_models {
            for group in fit.lounges.iter() {
                lounge::spawn(
                    &mut cmd,
                    models,
                    group,
                    lounge::RoomStyle {
                        baked_walnut,
                        paired: group.seats.first().and_then(|at| {
                            fit.upper
                                .iter()
                                .find(|r| r.cells.binary_search(at).is_ok())?
                                .activities
                                .iter()
                                .find(|g| !g.rug.is_empty())
                                .map(|g| g.kind)
                        }),
                        waiting: group
                            .seats
                            .first()
                            .is_some_and(|&p| binding.waiting_seat(p)),
                        upholstery: if let Some(room) = group.seats.first().and_then(|seat| {
                            fit.living.iter().find(|room| {
                                room.zones.iter().any(|zone| zone.cells.contains(seat))
                            })
                        }) {
                            living::upholstery(room.tier)
                        } else if group
                            .seats
                            .first()
                            .is_some_and(|&p| upper_home::sitting(&fit.upper, p))
                        {
                            lounge::sitting_upholstery(world.seed(), plan.id)
                        } else {
                            group.variant
                        },
                    },
                    root,
                    |p| section.finished(StoreyPosition { point: p, level }, plan.kind),
                    &mut state.items,
                );
            }
        }
        let kitchen_run =
            !plan.kitchen_runs(level).is_empty() || !fit.equipment.counters.is_empty();
        let plumbed = !fit.equipment.washing.is_empty();
        let installed = plumbed
            || !fit.equipment.counters.is_empty()
            || !fit.equipment.dining.is_empty()
            || !fit.equipment.beds.is_empty();
        if kitchen_run || installed {
            let mut view = activity::View {
                root,
                base: &|point| section.finished(StoreyPosition { point, level }, plan.kind),
                server: &server,
                items: &mut state.items,
                playback: &mut state.playback,
                level,
            };
            if installed {
                let run = fittings::Run::new(plan.id, design::school(world, plan.id));
                for &bed in &fit.equipment.beds {
                    let parent = view.mount(&mut cmd, bed.side.at.point, 0);
                    run.install_bed(&mut cmd, &mut meshes, &assets, parent, bed);
                }
                for &station in &fit.equipment.washing {
                    let parent = view.mount(&mut cmd, station.side.at.point, 0);
                    run.install_plumbing(&mut cmd, &mut meshes, &assets, parent, station, || {
                        let p = station.side.at.point;
                        let user = station.side.approach;
                        interior_light::solid_backing(
                            world,
                            plan,
                            floor,
                            p,
                            (p.x - user.x, p.y - user.y),
                        )
                    });
                }
                for &bank in fit.equipment.counters.iter() {
                    let parent = view.mount(&mut cmd, bank.side.at.point, 0);
                    run.install_counter(&mut cmd, &mut meshes, &assets, parent, bank);
                }
                let mut tables = BTreeSet::new();
                for &d in fit.equipment.dining.iter() {
                    let chair = view.mount(&mut cmd, d.side.at.point, 0);
                    let top = if let DiningSurface::Group(point) | DiningSurface::Table(point) =
                        d.surface
                    {
                        let parent = view.mount(&mut cmd, point, 0);
                        if matches!(d.surface, DiningSurface::Table(_)) && tables.insert(point) {
                            view.model(
                                &mut cmd,
                                parent,
                                "home-activity-round-table",
                                Transform::IDENTITY,
                            );
                        }
                        parent
                    } else {
                        chair
                    };
                    run.install_place(&mut cmd, &mut meshes, &assets, chair, top, d);
                }
            }
            if kitchen_run {
                activity::kitchen(&mut cmd, &mut view, plan, &fit.equipment.counters);
                kitchen::accents(
                    &mut cmd,
                    (root, section),
                    (plan, floor, world),
                    (&assets, &mut meshes, &server),
                    &mut state.items,
                );
            }
        }
        for room in &*fit.upper {
            let mut view = activity::View {
                root,
                base: &|point| section.finished(StoreyPosition { point, level }, plan.kind),
                server: &server,
                items: &mut state.items,
                playback: &mut state.playback,
                level,
            };
            for group in &room.activities {
                activity::spawn(
                    &mut cmd,
                    &mut view,
                    group,
                    &fit.equipment.dining,
                    room.program == worldgen::furnishing::upper_home::UpperProgram::ShopStudy,
                );
            }
            if let Some(cupboard) = &room.pantry
                && !binding.installed_service(cupboard.point)
            {
                activity::pantry(&mut cmd, &mut view, cupboard);
            }
            for shelf in &room.shelves {
                let base = section.base(
                    StoreyPosition {
                        point: shelf.anchor,
                        level,
                    },
                    plan.kind,
                );
                let parent = cmd
                    .spawn((
                        Transform::from_translation(base),
                        Visibility::Hidden,
                        ChildOf(root),
                    ))
                    .id();
                let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(shelf.facing));
                let support = cmd
                    .spawn((
                        WorldAssetRoot(upper_home::model(&server, "hardwood-shelf")),
                        Transform::from_rotation(turn),
                        ExteriorDetailFacing(turn * Vec3::NEG_Z),
                        ChildOf(parent),
                    ))
                    .id();
                state.shelf_displays.register(
                    StoreyPosition {
                        point: shelf.anchor,
                        level,
                    },
                    support,
                );

                state.items.push((shelf.anchor, parent));
            }
        }
        if let Some(models) = &state.focal_models {
            let mut place = |cmd: &mut Commands, point, facing| {
                let base = section.base(StoreyPosition { point, level }, plan.kind);
                let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
                let e = cmd
                    .spawn((
                        Transform::from_translation(base).with_rotation(turn),
                        Visibility::Hidden,
                        ChildOf(root),
                    ))
                    .id();
                state.items.push((point, e));
                e
            };
            for group in fit.lounges.iter() {
                focal::spawn(
                    &mut cmd,
                    models,
                    group,
                    level,
                    group
                        .coffee_table
                        .filter(|s| upper_home::sitting(&fit.upper, s.point))
                        .map(|_| upper_home::model(&server, "oval-glass-table")),
                    &mut place,
                    &mut state.screens,
                );
            }
            if binding.replaces_living_chairs() {
                for slot in &floor.props {
                    if slot.role == PropRole::Chair
                        && !binding.installed_service(slot.point)
                        && !activity::replaces(plan, level, slot.point)
                        && !fit
                            .equipment
                            .dining
                            .iter()
                            .any(|d| d.side.at.point == slot.point)
                        && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Living))
                        && !fit
                            .lounges
                            .iter()
                            .any(|group| group.seats.contains(&slot.point))
                    {
                        let parent = place(&mut cmd, slot.point, slot.facing);
                        models.spare_chair(&mut cmd, parent);
                    }
                }
            }
        }
        let marks = fit.marks;
        let office = work_block::address(world, plan.id).map(|a| a.tenant);
        let reception_desk = (floor.level == 0)
            .then(|| hotel_lobby::desk_dressing_at(world, plan))
            .flatten();
        for m in &*marks {
            if matches!(m.mount, DressingMount::Furniture { .. })
                && (Some(m.anchor) == reception_desk
                    || lobby.is_some_and(|group| hotel_lobby::table_at(group, m.anchor)))
            {
                continue;
            }
            if wall_groups::covers_mark(&wall_groups, m) {
                continue;
            }
            // The signed bonsai mark still reserves its original stock tray when the player moves the pot.
            if m.kind == DressingKind::Bonsai
                && plants::domestic(binding.version, plan, level)
                && floor.cell(m.anchor) == Some(FloorCellKind::Room(RoomKind::Living))
            {
                continue;
            }
            let mut at = section.base(
                StoreyPosition {
                    point: m.anchor,
                    level,
                },
                plan.kind,
            );
            if plan.kind == BuildingKind::Hotel
                && matches!(m.mount, DressingMount::Furniture { .. })
            {
                // Match `HOTEL_FIXTURE_LIFT` applied to level-0/upper furniture in `hotel.rs:575`.
                at.y += 0.018;
            }
            let entity = cmd
                .spawn((
                    Transform::from_translation(at),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id();
            match m.mount {
                DressingMount::Wall => {
                    let mut framing =
                        painting::Framing::for_wall(world, plan, floor, m, &fit.lounges);
                    if fit.upper.iter().any(|room| {
                        room.program == worldgen::furnishing::upper_home::UpperProgram::ShopSitting
                            && {
                                let tv = room.frontage.as_ref().and_then(|_| {
                                    fit.lounges
                                        .iter()
                                        .filter_map(|g| g.television)
                                        .find(|tv| room.cells.binary_search(&tv.point).is_ok())
                                });
                                marks
                                    .iter()
                                    .filter(|candidate| {
                                        candidate.kind == DressingKind::Painting
                                            && room.cells.binary_search(&candidate.anchor).is_ok()
                                    })
                                    .min_by_key(|candidate| {
                                        tv.map(|tv| {
                                            (
                                                candidate.facing != (tv.facing + 2) % 4,
                                                tv.point.x.abs_diff(candidate.anchor.x)
                                                    + tv.point.y.abs_diff(candidate.anchor.y),
                                            )
                                        })
                                    })
                                    == Some(m)
                            }
                    }) {
                        let variant = worldgen::windows::facade_sample(world.seed(), m.anchor) % 2;
                        framing.gallery = Some(upper_home::model(
                            &server,
                            if variant == 0 {
                                "family-gallery-farm"
                            } else {
                                "family-gallery-estuary"
                            },
                        ));
                    }
                    painting::spawn(&mut cmd, &mut meshes, &assets, entity, m, floor, framing)
                }
                DressingMount::Furniture { lateral, depth } => {
                    let Some(cell) = floor.cell(m.anchor) else {
                        cmd.entity(entity).despawn();
                        continue;
                    };
                    let FloorCellKind::Room(room) = cell else {
                        cmd.entity(entity).despawn();
                        continue;
                    };
                    let Some(slot) = floor.props.iter().find(|s| s.point == m.anchor) else {
                        cmd.entity(entity).despawn();
                        continue;
                    };
                    let station = office.and_then(|t| t.office_station(room, slot.role));
                    let cabinet = fit.lounges.iter().any(|g| g.side_table == Some(m.anchor));
                    let fitted_gallery = gallery.is_some_and(|g| {
                        m.kind == DressingKind::Bookcase
                            || level == 0
                                && (g.counter_run.contains(slot) || gallery::table(&marks, slot))
                    });
                    let height = if fitted_gallery {
                        match slot.role {
                            PropRole::Counter => 0.871,
                            PropRole::Table => 0.779,
                            _ => 0.,
                        }
                    } else if cabinet {
                        lounge::CABINET_TOP
                    } else if m.kind == DressingKind::Bookcase {
                        0.
                    } else {
                        top(&assets.kit, room, slot.role, station)
                    };
                    let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(m.facing));
                    let mut b = Batch::default();
                    let local = if prep_ledge::eligible(
                        house_collection(binding.version, plan.kind),
                        room,
                        slot.role,
                        m,
                        &assets.kit,
                    ) {
                        prep_ledge::draw(&mut b, turn);
                        prep_ledge::pottery(lateral)
                    } else {
                        Vec3::new(f32::from(lateral) * 0.1, height, -f32::from(depth) * 0.1)
                    };
                    if m.kind == DressingKind::Computer && height <= 0.05 {
                        cmd.entity(entity).despawn();
                        continue;
                    }
                    let offset = turn * local;
                    if fitted_gallery {
                        state.gallery_models.as_ref().unwrap().spawn(
                            &mut cmd,
                            entity,
                            m,
                            slot.role,
                            (offset, turn),
                            court_models,
                        );
                    } else if !court_models
                        .is_some_and(|model| model.furnishing(&mut cmd, entity, m, offset, turn))
                    {
                        objects::draw(&mut b, offset, turn, m.kind, m.variant);
                    }
                    work_block::waiting::counter_lamp(&mut b, m, station, turn, height);
                    b.spawn(&mut cmd, &mut meshes, &assets, entity);
                }
            }
            state.items.push((m.anchor, entity));
        }
        // Stride 2 (v12g): Richer client-side shop merchandising for ground-floor shops
        // (woven aisle runner rug, perimeter wall bookshelves/display racks, warm counter lamp
        // & checkout vignette) without mutating worldgen or G6 atlas determinism.
        if plan.kind == BuildingKind::Shop && level == 0 {
            spawn_shop_merchandising(
                &mut cmd,
                &mut meshes,
                &mut materials,
                &assets,
                root,
                world,
                plan,
                floor,
                section,
                &marks,
                &mut state.items,
            );
        }
    }
    if plants_changed {
        for (_, entity) in scene.plants.drain(..) {
            cmd.entity(entity).despawn();
        }
        if plants::domestic(world.generation_version(), plan, level) {
            let parent = scene.root.expect("active room");
            let mut occupied_decor_tops = BTreeSet::new();
            for placement in world.houseplants_on_floor(level) {
                if Some(placement.origin) == covered_plant {
                    continue;
                }
                let plant = placement.plant;
                if matches!(
                    plant.mount,
                    worldgen::furnishing::houseplants::PlantMount::Surface(_)
                ) {
                    occupied_decor_tops.insert(plant.anchor);
                }
                let base = section.base(
                    StoreyPosition {
                        point: plant.anchor,
                        level,
                    },
                    plan.kind,
                );
                let entity = plants::spawn(
                    &mut cmd,
                    &server,
                    parent,
                    base,
                    plant_offset(world, &assets, level, &plant),
                    &plant,
                );
                scene.plants.push((plant.anchor, entity));
            }
            for &(anchor, model) in &scene.cabinet_decor {
                cmd.entity(model)
                    .insert(if occupied_decor_tops.contains(&anchor) {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
            }
        }
        scene.plant_revision = Some(plant_revision);
    }
    let seen = interior_light::lit_cells(floor, eye, |p| {
        world.door_open_at(StoreyPosition { point: p, level })
    });
    let show_bank_pictures =
        scene.bank_pictures.is_empty() || bank::public_room(bank::view_room(floor, eye));
    if !scene.exam_mounts.is_empty() {
        // The clinical cutaway raises walls only for the occupied room.
        // The model child also follows the same facing mask as its wall.
        let room = (floor.cell(eye) == Some(FloorCellKind::Room(RoomKind::Examination)))
            .then(|| floor.room_region(eye, |_| true));
        for &(point, mount) in &scene.exam_mounts {
            cmd.entity(mount)
                .insert(if room.as_ref().is_some_and(|r| r.contains(&point)) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
        }
    }
    for &(p, e) in scene.items.iter().chain(&scene.plants) {
        let visible = seen.contains(&p)
            && section.observes(world, StoreyPosition { point: p, level })
            && (show_bank_pictures || !scene.bank_pictures.contains(&e));
        cmd.entity(e).insert(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    scene.shelf_displays.refresh(&mut cmd, &server, &expedition);
    scene.refresh_screens(&mut cmd, world);
    scene
        .playback
        .refresh(&mut cmd, world, expedition.view_restore_epoch);
    scene.viewer = Some(eye);
    scene.doors.clone_from(doors);
}

#[allow(clippy::too_many_arguments)]
fn spawn_shop_merchandising(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &ViewAssets,
    root: Entity,
    world: &Sandbox,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    section: super::inhabited::Section,
    marks: &[RoomDressing],
    items: &mut Vec<(Point, Entity)>,
) {
    use worldgen::regional::ShopGoods;
    let goods = world.shop_goods_at(plan.id);
    let (rug_main, rug_border, rug_trim) = match goods {
        ShopGoods::Books => ([0.50, 0.22, 0.20], [0.76, 0.59, 0.34], [0.87, 0.80, 0.66]),
        ShopGoods::Groceries => ([0.29, 0.42, 0.31], [0.74, 0.54, 0.34], [0.88, 0.84, 0.74]),
        ShopGoods::Clothing => ([0.22, 0.30, 0.46], [0.76, 0.66, 0.48], [0.90, 0.87, 0.80]),
        _ => ([0.34, 0.36, 0.38], [0.68, 0.50, 0.31], [0.84, 0.78, 0.68]),
    };

    let prop_pts: BTreeSet<Point> = floor.props.iter().map(|s| s.point).collect();
    let mark_pts: BTreeSet<Point> = marks.iter().map(|m| m.anchor).collect();
    let mut public_cells: Vec<Point> = plan
        .tiles
        .iter()
        .copied()
        .filter(|&p| {
            matches!(
                floor.cell(p),
                Some(FloorCellKind::Room(
                    RoomKind::Retail | RoomKind::Circulation
                ))
            )
        })
        .collect();
    public_cells.sort_unstable_by_key(|p| (p.y, p.x));
    if public_cells.is_empty() {
        return;
    }

    // 1. Woven decorative floor runner rug centered on an open hall / sales-floor span (flush, walkable).
    let open_public: Vec<Point> = public_cells
        .iter()
        .copied()
        .filter(|&p| !prop_pts.contains(&p) && p != plan.door)
        .collect();
    if open_public.len() >= 4 {
        let sum_x: i64 = open_public.iter().map(|p| i64::from(p.x)).sum();
        let sum_y: i64 = open_public.iter().map(|p| i64::from(p.y)).sum();
        let cx = (sum_x as f32 / open_public.len() as f32).round() as i32;
        let cy = (sum_y as f32 / open_public.len() as f32).round() as i32;
        if let Some(&anchor) = open_public
            .iter()
            .min_by_key(|p| (p.x - cx).abs() + (p.y - cy).abs())
        {
            let at = section.base(
                StoreyPosition {
                    point: anchor,
                    level: 0,
                },
                plan.kind,
            );
            let e = cmd
                .spawn((
                    Transform::from_translation(at),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id();
            let mut b = Batch::default();
            // Outer border, inner field, subtle cream pinstripe & fringe end-bars.
            b.surface_box(
                Vec3::new(0.0, 0.007, 0.0),
                Vec3::new(1.76, 0.012, 2.36),
                color(rug_border, 1.0),
                Surface::Concrete,
            );
            b.surface_box(
                Vec3::new(0.0, 0.011, 0.0),
                Vec3::new(1.52, 0.010, 2.12),
                color(rug_trim, 1.0),
                Surface::Concrete,
            );
            b.surface_box(
                Vec3::new(0.0, 0.014, 0.0),
                Vec3::new(1.36, 0.010, 1.94),
                color(rug_main, 1.0),
                Surface::Concrete,
            );
            for z in [-1.22_f32, 1.22] {
                b.surface_box(
                    Vec3::new(0.0, 0.006, z),
                    Vec3::new(1.62, 0.008, 0.08),
                    color(rug_trim, 0.95),
                    Surface::Concrete,
                );
            }
            b.spawn(cmd, meshes, assets, e);
            items.push((anchor, e));
        }
    }

    // 2. Perimeter wall bookshelves / stocked merchandise display units on clear solid walls
    //    (thin 0.28 m cabinet pushed flush to wall edge so indoor tile walkability & sightlines stay clean).
    let dirs = [(0_i32, -1_i32, 0_u8), (1, 0, 1), (0, 1, 2), (-1, 0, 3)];
    let spine_palette = [
        [0.64, 0.24, 0.20],
        [0.22, 0.39, 0.52],
        [0.29, 0.47, 0.30],
        [0.74, 0.56, 0.26],
        [0.46, 0.31, 0.48],
        [0.78, 0.72, 0.58],
    ];
    let mut placed_shelves = 0usize;
    let mut used_wall_cells = BTreeSet::new();
    for &p in &public_cells {
        if placed_shelves >= 6 {
            break;
        }
        if prop_pts.contains(&p)
            || mark_pts.contains(&p)
            || p == plan.door
            || (p.x - plan.door.x).abs() + (p.y - plan.door.y).abs() <= 1
        {
            continue;
        }
        if used_wall_cells
            .iter()
            .any(|&u: &Point| (u.x - p.x).abs() + (u.y - p.y).abs() <= 1)
        {
            continue;
        }
        // Find a solid wall neighbor (no floor cell on neighbor side and no door/window feature).
        let wall_dir = dirs.iter().copied().find(|&(dx, dy, _)| {
            let nb = Point::new(p.x + dx, p.y + dy);
            floor.cell(nb).is_none()
                && nb != plan.door
                && world.interaction_feature_between(p, nb).is_none()
        });
        let Some((dx, dy, facing)) = wall_dir else {
            continue;
        };
        // Avoid the exterior front wall (keeps windows/doorways unobstructed).
        if (dx == 0 && dy == 1) || (dx == 1 && dy == 0 && p.x == plan.door.x) {
            continue;
        }
        used_wall_cells.insert(p);
        placed_shelves += 1;

        let at = section.base(StoreyPosition { point: p, level: 0 }, plan.kind);
        let e = cmd
            .spawn((
                Transform::from_translation(at),
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
        let mut b = Batch::default();
        let timber = color([0.40, 0.27, 0.17], 1.0);
        let timber_dark = color([0.28, 0.18, 0.11], 1.0);
        let put = |b: &mut Batch, local: Vec3, sz: Vec3, col: [f32; 4]| {
            let rot_sz = if facing % 2 == 1 {
                Vec3::new(sz.z, sz.y, sz.x)
            } else {
                sz
            };
            b.surface_box(turn * local, rot_sz, col, Surface::Concrete);
        };
        // Slim walnut wall bookcase pushed flush against wall (-Z in local coords).
        put(
            &mut b,
            Vec3::new(0.0, 0.92, -0.35),
            Vec3::new(0.84, 1.84, 0.04),
            timber_dark,
        );
        for sx in [-0.40_f32, 0.40] {
            put(
                &mut b,
                Vec3::new(sx, 0.92, -0.24),
                Vec3::new(0.05, 1.84, 0.24),
                timber,
            );
        }
        put(
            &mut b,
            Vec3::new(0.0, 0.08, -0.24),
            Vec3::new(0.84, 0.16, 0.24),
            timber_dark,
        );
        put(
            &mut b,
            Vec3::new(0.0, 1.82, -0.23),
            Vec3::new(0.88, 0.06, 0.27),
            timber,
        );
        let seed_base = visual_sample(world.seed(), p);
        for (si, &sy) in [0.44_f32, 0.84, 1.24, 1.60].iter().enumerate() {
            put(
                &mut b,
                Vec3::new(0.0, sy, -0.24),
                Vec3::new(0.78, 0.035, 0.22),
                timber,
            );
            // Multi-colored book spines / stacked goods resting neatly on each shelf.
            for bi in 0..7 {
                let bh_hash = seed_base.rotate_left((si as u32) * 17 + (bi as u32) * 7);
                let col_rgb = spine_palette[(bh_hash as usize) % spine_palette.len()];
                let item_h = 0.17 + ((bh_hash >> 8) & 15) as f32 * 0.008;
                let bx = -0.30 + bi as f32 * 0.10;
                put(
                    &mut b,
                    Vec3::new(bx, sy + 0.02 + item_h * 0.5, -0.23),
                    Vec3::new(0.075, item_h, 0.15),
                    color(col_rgb, 0.96),
                );
            }
        }
        b.spawn(cmd, meshes, assets, e);
        items.push((p, e));
    }

    // 3. Respect the point, rotation and stock surface of an authored till.
    let fitted = super::compound_grocery::fit(world, plan);
    if let Some(slot) = floor.props.iter().find(|s| {
        if let Some(fit) = fitted.as_ref() {
            return s.point == fit.checkout.point;
        }
        matches!(s.role, PropRole::Counter | PropRole::Table)
            && matches!(
                floor.cell(s.point),
                Some(FloorCellKind::Room(
                    RoomKind::Retail | RoomKind::Circulation
                ))
            )
    }) {
        let at = section.base(
            StoreyPosition {
                point: slot.point,
                level: 0,
            },
            plan.kind,
        );
        let e = cmd
            .spawn((
                Transform::from_translation(at).with_rotation(
                    fitted.as_ref().map_or(Quat::IDENTITY, |fit| {
                        Quat::from_rotation_y(-FRAC_PI_2 * f32::from(fit.checkout.facing))
                    }),
                ),
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        let top_y = if slot.role == PropRole::Counter {
            0.92
        } else {
            0.78
        };
        if fitted.is_none() {
            let mut b = Batch::default();
            // Compact brass checkout register / ledger stack on corner of counter.
            b.surface_box(
                Vec3::new(-0.24, top_y + 0.07, -0.18),
                Vec3::new(0.24, 0.14, 0.20),
                color([0.24, 0.25, 0.27], 1.0),
                Surface::Concrete,
            );
            b.surface_box(
                Vec3::new(-0.24, top_y + 0.16, -0.20),
                Vec3::new(0.20, 0.08, 0.12),
                color([0.74, 0.60, 0.30], 1.0),
                Surface::Concrete,
            );
            // Stacked display books beside register.
            b.surface_box(
                Vec3::new(0.24, top_y + 0.022, 0.16),
                Vec3::new(0.22, 0.044, 0.16),
                color(rug_main, 1.0),
                Surface::Concrete,
            );
            b.surface_box(
                Vec3::new(0.23, top_y + 0.062, 0.15),
                Vec3::new(0.19, 0.036, 0.14),
                color(rug_border, 1.0),
                Surface::Concrete,
            );
            b.spawn(cmd, meshes, assets, e);
        }
        shop_lamp::place(cmd, meshes, materials, assets, e, fitted.is_some(), top_y);
        items.push((slot.point, e));
    }
}

#[cfg(test)]
mod bank_waiting_tests {
    use super::*;

    #[test]
    fn fitted_terminal_sofa_and_coffee_table_keep_their_models_and_stock_surface() {
        let seed = 191;
        let version = worldgen::regional::BANK_BRANCH_REGION_GENERATOR_VERSION;
        let region = worldgen::regional::RegionalWorld::with_version(seed, version).unwrap();
        let bank = region
            .bank_branches()
            .find(|b| b.waiting_sofa.is_some())
            .unwrap();
        let plan = region
            .buildings_in_chunk(bank.building.chunk())
            .into_iter()
            .find(|p| p.id == bank.building)
            .unwrap();
        let index = Index::default();
        let binding = Binding {
            index: &index,
            plan: &plan,
            gallery: None,
            regional_design: None,
            world: None,
            bank: Some(bank),
            pottery: None,
            nursing: &[],
            wards: &[],
            service_landing: None,
            service_corridor: None,
            exam: &[],
            seed,
            version,
            level: bank.level,
        };
        let group = bank.waiting_sofa.as_ref().unwrap();
        let table = group.coffee_table.unwrap();
        assert!(binding.fit().lounges.contains(group));
        assert!(group.seats.iter().all(|&p| binding.waiting_seat(p)));
        assert!(binding.waiting_slot(&table));
        assert!(
            binding
                .stock_trays()
                .into_iter()
                .any(|(at, top)| at == table.point
                    && matches!(top, inhabited::stock::FittedTop::Furniture(_)))
        );
    }
}

#[cfg(test)]
mod bedroom_accent_tests {
    use super::*;

    #[test]
    fn the_fitted_lamp_replaces_only_its_own_floor_slot_in_current_bedrooms() {
        let seed = 42;
        let version = DOMESTIC_ACCENT_REGION_GENERATOR_VERSION;
        let region = RegionalWorld::with_version(seed, version).unwrap();
        let index = Index::default();
        for (address, level) in [
            (Point::new(-116394, -26255), 0),
            (Point::new(63138, -212120), 1),
        ] {
            let plan = region
                .buildings_in_chunk(address.chunk())
                .into_iter()
                .find(|p| p.id == address)
                .unwrap();
            let floor = plan
                .resolved_storeys
                .as_deref()
                .unwrap()
                .floor(level)
                .unwrap();
            let live = Binding {
                index: &index,
                plan: &plan,
                gallery: None,
                bank: None,
                pottery: None,
                nursing: &[],
                wards: &[],
                service_landing: None,
                service_corridor: None,
                exam: &[],
                regional_design: Some(&region),
                world: None,
                seed,
                version,
                level,
            };
            let archived = Binding {
                regional_design: None,
                version: version - 1,
                ..live
            };
            let fit = live.fit();
            assert!(
                fit.domestic_accents
                    .iter()
                    .any(|a| a.role == BedroomAccentRole::FloorLamp)
            );
            for slot in &floor.props {
                let signed_lamp = fit.domestic_accents.iter().any(|accent| {
                    slot.role == PropRole::Lamp
                        && accent.role == BedroomAccentRole::FloorLamp
                        && accent.point == slot.point
                        && accent.facing == slot.facing
                });
                assert_eq!(
                    live.domestic_slot(slot),
                    signed_lamp || archived.domestic_slot(slot)
                );
                if signed_lamp {
                    assert!(!archived.domestic_slot(slot));
                }
            }
        }
    }

    #[test]
    fn dressing_index_is_o1_bounded_lru_and_builds_outside_lock() {
        let index = Index::default();
        let first_key: FitKey = (1, 215, Point::new(0, 0), 0);
        let first_slot = index.acquire(first_key);
        // Holding the slot while computing must not hold the cache mutex.
        assert!(index.0.try_lock().is_some());
        first_slot.get_or_init(FloorFit::default);

        for i in 1..DRESSING_CACHE_CAP as i32 {
            let key: FitKey = (1, 215, Point::new(i, 0), 0);
            index.acquire(key).get_or_init(FloorFit::default);
        }
        assert_eq!(index.len(), DRESSING_CACHE_CAP);

        // Touch the first key so key (1, 0) becomes LRU.
        let _ = index.acquire(first_key);
        let overflow_key: FitKey = (1, 215, Point::new(999, 0), 0);
        index.acquire(overflow_key).get_or_init(FloorFit::default);

        assert_eq!(index.len(), DRESSING_CACHE_CAP);
        assert!(index.contains(&first_key));
        assert!(index.contains(&overflow_key));
        assert!(!index.contains(&(1, 215, Point::new(1, 0), 0)));
    }
}
