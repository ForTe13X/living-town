use super::{Activity, Address, Person};
use crate::Sandbox;
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{InteriorUse, StockSurface, stock_surface},
    storeys::{DwellingPlan, FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

pub(super) const PATRON_REST_TICKS: u8 = 12;
pub(super) const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

pub(super) fn offset(point: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing % 4)];
    Point::new(point.x + dx, point.y + dy)
}

pub(super) fn mix(mut n: u64) -> u64 {
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    n ^ (n >> 31)
}

pub(super) fn identity(seed: u64, a: Address, slot: usize) -> u64 {
    let packed = |p: Point| u64::from(p.x as u32) << 32 | u64::from(p.y as u32);
    let home = a.home.map_or(0, |p| mix(packed(p) ^ 0x9172_444a));
    mix(seed
        ^ mix(packed(a.building))
        ^ home.rotate_left(7)
        ^ (a.level as u8 as u64).rotate_left(14)
        ^ mix(slot as u64 + 1))
}

pub(super) fn name(id: u64) -> String {
    crate::names::format_name(id)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Duties {
    pub use_: InteriorUse,
    pub(super) household: bool,
    pub(super) venue: Option<worldgen::regional::CivicVenue>,
    pub(super) r2_venue: Option<worldgen::config::R2VenueKind>,
    pub(super) works: Option<worldgen::regional::WorksTenantKind>,
    pub support: bool,
    pub bank: Option<super::bank::Post>,
    pub pottery: Option<super::pottery::Role>,
    pub vocational: Option<super::vocational::Post>,
    pub clinical: Option<Point>,
    pub patron_seat: Option<(Point, u8)>,
    pub patient_bed: Option<Point>,
    pub lodging: Option<super::lodging::Post>,
    pub reception: Option<super::reception::Post>,
    pub row: Option<super::cinema::Row>,
    pub projector: Option<(Point, Point)>,
    pub(super) projected_cinema: bool,
    pub(super) print_room: bool,
}

impl Duties {
    pub(super) fn occupied_seat(self, p: &Person) -> Option<(Point, u8)> {
        self.patron_seat.filter(|(chair, _)| {
            p.activity == Activity::Resting
                && if self.row.is_some() {
                    p.point == *chair
                } else {
                    p.point.x.abs_diff(chair.x) + p.point.y.abs_diff(chair.y) == 1
                }
        })
    }

    pub fn interior_use(self) -> InteriorUse {
        if self.household
            || self.patron_seat.is_some()
            || matches!(self.lodging, Some(super::lodging::Post::Guest(_)))
        {
            InteriorUse::Domestic
        } else {
            self.use_
        }
    }

    pub fn occupation(self) -> &'static str {
        if let Some(post) = self.vocational {
            return post.role.occupation();
        }
        if self.reception.is_some() {
            return "Hotel receptionist";
        }
        if self.print_room {
            return "Print clerk";
        }
        if let Some(role) = self.pottery {
            return match role {
                super::pottery::Role::Potter => "Potter",
                super::pottery::Role::Customer => "Pottery customer",
            };
        }
        if let Some(post) = self.lodging {
            return match post {
                super::lodging::Post::Guest(_) => "Hotel guest",
                super::lodging::Post::Attendant => "Linen attendant",
            };
        }
        if let Some(r2) = self.r2_venue {
            use worldgen::config::R2VenueKind::*;
            return match (r2, self.support) {
                (Restaurant, false) => "Server",
                (Restaurant, true) => "Kitchen cook",
                (Gym, false) => "Fitness trainer",
                (Gym, true) => "Gym front desk",
                (KaraokeLounge, false) => "Karaoke host",
                (KaraokeLounge, true) => "Lounge bartender",
                (PartyHall, false) => "Event host",
                (PartyHall, true) => "Banquet server",
                (SportsCourt, false) => "Court attendant",
                (SportsCourt, true) => "Equipment clerk",
            };
        }
        if self.household {
            return if self.use_ == InteriorUse::Nursing {
                "Patient"
            } else {
                "Resident"
            };
        }
        if self.patron_seat.is_some() {
            if self.works == Some(worldgen::regional::WorksTenantKind::Office) {
                return "Office visitor";
            }
            return if self.venue == Some(worldgen::regional::CivicVenue::Cinema) {
                "Cinema patron"
            } else {
                "Bank customer"
            };
        }
        if let Some(works) = self.works {
            use worldgen::regional::WorksTenantKind::*;
            return match (works, self.support, self.use_) {
                (Warehouse, false, InteriorUse::Catering) => "Canteen attendant",
                (Office, false, InteriorUse::Reception) => "Receptionist",
                (Office, false, InteriorUse::Service) => "Copy clerk",
                (Office, false, InteriorUse::Catering) => "Office assistant",
                (Office, false, _) => "Office clerk",
                (Office, true, _) => "Records assistant",
                (Warehouse, false, _) => "Dispatch clerk",
                (Warehouse, true, _) => "Warehouse keeper",
                (Retail, false, _) => "Showroom salesperson",
                (Retail, true, _) => "Showroom stock clerk",
                (Service, false, _) => "Repair mechanic",
                (Service, true, _) => "Parts clerk",
            };
        }
        if self.projector.is_some() {
            return "Projectionist";
        }
        if self.projected_cinema && !self.support && self.use_ == InteriorUse::Catering {
            return "Concession attendant";
        }
        if self.projected_cinema && !self.support && self.use_ == InteriorUse::Meeting {
            return "Usher";
        }
        if let Some(venue) = self.venue {
            use worldgen::regional::CivicVenue;
            return match (venue, self.support, self.use_) {
                (CivicVenue::Bank, true, _) => "Branch assistant",
                (CivicVenue::Bank, false, InteriorUse::Service) => "Bank teller",
                (CivicVenue::Bank, false, _) => "Branch officer",
                (CivicVenue::Cinema, true, _) => "Usher",
                (CivicVenue::Cinema, false, InteriorUse::Meeting) => "Projectionist",
                (CivicVenue::Cinema, false, _) => "Box office attendant",
            };
        }
        match (self.use_, self.support) {
            (InteriorUse::Weaving, false) => "Weaver",
            (InteriorUse::Woodworking, false) => "Mill operator",
            (InteriorUse::FoodProcessing, false) => "Process operator",
            (InteriorUse::Metalworking, false) => "Machinist",
            (
                InteriorUse::Weaving
                | InteriorUse::Woodworking
                | InteriorUse::FoodProcessing
                | InteriorUse::Metalworking,
                true,
            ) => "Dispatch clerk",
            (InteriorUse::Clinical, false) => "Clinician",
            (InteriorUse::Nursing, false) => "Ward nurse",
            (InteriorUse::Clinical | InteriorUse::Nursing, true) => "Medical supply aide",
            (InteriorUse::Reception, _) => "Receptionist",
            (InteriorUse::Retail, false) => "Shopkeeper",
            (InteriorUse::Retail, _) => "Stock clerk",
            (InteriorUse::Workshop, false) => "Mechanic",
            (InteriorUse::Workshop, _) => "Stores clerk",
            (InteriorUse::Reading, false) => "Archivist",
            (InteriorUse::Reading, _) => "Library assistant",
            (InteriorUse::Meeting, false) => "Coordinator",
            (InteriorUse::Meeting, _) => "Office assistant",
            (InteriorUse::Catering, false) => "Cook",
            (InteriorUse::Catering, _) => "Pantry assistant",
            (InteriorUse::Service, false) => "Technician",
            (InteriorUse::Service, _) => "Stores clerk",
            (InteriorUse::Domestic, _) => "Resident",
            _ => "Caretaker",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Station {
    pub fixture: Point,
    pub stand: Point,
    pub facing: u8,
    pub role: PropRole,
    pub room: RoomKind,
}

#[derive(Debug)]
pub(super) struct Plan {
    pub key: Address,
    primary: Duties,
    pub posts: Vec<Duties>,
    pub mixed: bool,
    pub compact_count: usize,
    pub transfers: bool,
    pub legacy_count: usize,
    pub staff_count: usize,
    pub cells: BTreeSet<Point>,
    pub bath_cells: BTreeSet<Point>,
    stair_side_blocked: BTreeSet<(Point, Point)>,
    pub path_grid: Option<super::paths::PathGrid>,
    pub starts: Vec<Point>,
    pub stations: Vec<Station>,
    pub lounge_seats: BTreeMap<Point, u8>,
    pub wall_shelves: Vec<Station>,
    pub home_stands: Vec<crate::home_activity::HomeStand>,
    pub pantry: Option<worldgen::furnishing::activity::KitchenCupboard>,
    pub lodging: Option<super::lodging::HotelFloor>,
    pub stock_points: BTreeSet<Point>,
    pub clinical: Vec<worldgen::regional::ClinicalAlcove>,
    pub branch: Option<worldgen::regional::BankBranch>,
    pub pottery: Option<worldgen::regional::PotteryShop>,
    pub pottery_idle: [Option<Point>; 2],
    pub warehouse: Option<super::warehouse::Post>,
    doors: BTreeSet<Point>,
    boundaries: BTreeMap<(Point, Point), FloorEdgeKind>,
    suite_doors: BTreeSet<Point>,
}

impl Plan {
    pub(super) fn build(
        b: &BuildingPlan,
        floor: &FloorPlan,
        key: Address,
        world: &Sandbox,
        patient_rooms: &[DwellingPlan],
    ) -> Self {
        let generation = world.generation_version();
        let neighborhood_hall = match world.worldgen() {
            crate::WorldSource::Region(region) => region.neighborhood_hall(b.id),
            _ => None,
        };
        let civic_hall = neighborhood_hall.filter(|_| floor.level == 0);
        let escalator = (b.kind == BuildingKind::Hotel && floor.level == 0)
            .then(|| world.hotel_escalator(b.id))
            .flatten();
        let reserved_landing = |point| {
            neighborhood_hall.is_some()
                && b.resolved_storeys.as_ref().is_some_and(|stack| {
                    stack
                        .stairs
                        .iter()
                        .flat_map(|flight| [flight.lower, flight.upper])
                        .any(|at| at.level == floor.level && at.point == point)
                })
        };
        let units: Vec<_> = b
            .dwellings
            .iter()
            .chain(patient_rooms)
            .filter(|u| u.entrance.level == key.level)
            .collect();
        let mine = units.iter().find(|u| Some(u.entrance.point) == key.home);
        let occupied: BTreeSet<_> = floor
            .props
            .iter()
            .filter(|p| !world.passable_gallery_fixture(b.id, floor.level, p.role))
            .map(|p| p.point)
            .collect();
        let excluded: BTreeSet<_> = units
            .iter()
            .filter(|_| key.home.is_none())
            .flat_map(|u| std::iter::once(&u.entrance.point).chain(u.cells.iter()))
            .copied()
            .collect();
        let allowed = |p: Point| match (key.home, mine) {
            (Some(_), Some(u)) => u.cells.binary_search(&p).is_ok(),
            (Some(_), None) => false,
            _ => {
                let guest_room = matches!(b.kind, BuildingKind::Hotel | BuildingKind::Motel)
                    && matches!(
                        floor.cell(p),
                        Some(FloorCellKind::Room(RoomKind::Rest | RoomKind::Bath))
                    );
                !excluded.contains(&p) && !guest_room
            }
        };
        let mut cells = BTreeSet::new();
        let mut bath_cells = BTreeSet::new();
        let mut doors = BTreeSet::new();
        for c in &floor.cells {
            if !c.kind.walkable()
                || !allowed(c.point)
                || occupied.contains(&c.point)
                || escalator.is_some_and(|layout| layout.run_at(c.point).is_some())
                || civic_hall.is_some_and(|hall| c.point == hall.reception_approach)
                || reserved_landing(c.point)
            {
                continue;
            }
            if c.kind == FloorCellKind::Room(RoomKind::Bath) {
                bath_cells.insert(c.point);
            }
            if c.kind == FloorCellKind::Door {
                doors.insert(c.point);
            }
            cells.insert(c.point);
        }
        let wall_shelves: Vec<_> =
            worldgen::furnishing::upper_home::upper_rooms(world.seed(), generation, b, floor)
                .into_iter()
                .flat_map(|r| r.shelves)
                .filter(|s| allowed(s.anchor) && cells.contains(&s.approach))
                .map(|s| Station {
                    fixture: s.anchor,
                    stand: s.approach,
                    facing: (s.facing + 2) % 4,
                    role: PropRole::Shelf,
                    room: RoomKind::Living,
                })
                .collect();
        let lounge_seats =
            worldgen::furnishing::seating::seating_groups(world.seed(), generation, b, floor)
                .into_iter()
                .flat_map(|g| g.seats.into_iter().map(move |p| (p, g.facing)))
                .filter(|(point, _)| allowed(*point))
                .collect();
        let linen_shelves: BTreeSet<_> = worldgen::furnishing::lodging::guest_rooms(b, key.level)
            .iter()
            .filter_map(|r| r.service.map(|s| s.point))
            .collect();
        let gallery_visitor_chairs = match world.worldgen() {
            crate::WorldSource::Region(region)
                if floor.level == 1 && b.kind == BuildingKind::Motel =>
            {
                region
                    .motel_parcel_at(b.id)
                    .and_then(|m| m.gallery())
                    .map_or(&[][..], |g| g.deck_chairs.as_slice())
            }
            _ => &[],
        };
        let clinical: Vec<_> = super::clinical::alcoves(world.worldgen(), b.id)
            .iter()
            .filter(|a| key.home.is_none() && a.level == key.level)
            .cloned()
            .collect();
        let mut clinical_cells: BTreeSet<_> = clinical
            .iter()
            .flat_map(|a| a.work_cells.iter().chain(&a.store_cells))
            .copied()
            .collect();
        // Visitor seating and its reading shelf are public amenities. Neither
        // assigns a new shift nor supplies the hospital's stock-hauling staff.
        for waiting in clinical.iter().filter_map(|a| a.waiting.as_ref()) {
            clinical_cells.extend(
                waiting
                    .sofa
                    .into_iter()
                    .chain(waiting.facing_seats.into_iter().flatten())
                    .chain(waiting.low_table)
                    .chain(waiting.bookcase)
                    .map(|s| s.point),
            );
        }
        let branch = crate::bank::branch(world.worldgen(), b.id)
            .filter(|branch| key.home.is_none() && key.level == branch.level)
            .cloned();
        let bedroom_storage = crate::stock::fitted_bedroom_storage(world.worldgen(), b, floor);
        let metal_freight = (floor.level == 0)
            .then(|| world.machine_shop_link(b.id))
            .flatten();
        let postal = match world.worldgen() {
            crate::WorldSource::Region(region) if floor.level == 0 => region.postal_branch(b.id),
            _ => None,
        };
        let laundry = match world.worldgen() {
            crate::WorldSource::Region(region) if b.kind == BuildingKind::Hotel => region
                .hall_hotel_building_on(b.id, 0)
                .and_then(|hotel| hotel.laundry())
                .filter(|laundry| laundry.entry.level == floor.level),
            _ => None,
        };
        let print_room = (floor.level == 0)
            .then(|| crate::library_print::fitted_room(world.worldgen(), b.id))
            .flatten();
        let mut stations = Vec::new();
        for p in &floor.props {
            // Visitor chairs on the open gallery occupy a tile but do not employ a caretaker.
            if clinical_cells.contains(&p.point)
                || linen_shelves.contains(&p.point)
                || gallery_visitor_chairs.contains(p)
                // These fixtures serve signed player handoffs. Postal staff need their own posts.
                || postal.is_some_and(|branch| {
                    branch.fixture_at(p.point).is_some() || branch.amenity_occupies(p.point)
                })
                || laundry.is_some_and(|plan| plan.fixture_at(key.at(p.point)).is_some())
                || print_room.is_some_and(|plan| {
                    plan.fixtures.iter().any(|fixture| fixture.at == p.point)
                })
            {
                continue;
            }
            let Some(FloorCellKind::Room(room)) = floor.cell(p.point) else {
                continue;
            };
            // The public writing and waiting fixtures may support clerks. The
            // active copy equipment and its standing space belong to the signed flow.
            if print_room.is_some() && room != RoomKind::Reception {
                continue;
            }
            if matches!(
                p.role,
                PropRole::MachineFrame
                    | PropRole::DepositBox
                    | PropRole::BedFoot
                    | PropRole::PottedFicus
                    | PropRole::LitterBin
            ) || !allowed(p.point)
            {
                continue;
            }
            // Bedroom joinery has a signed front shared by player and resident access.
            // Other fixtures can admit more than one working side.
            let metal_rack = p.role == PropRole::Shelf
                && metal_freight
                    .is_some_and(|link| [link.receiving, link.dispatch].contains(&p.point));
            let storage = bedroom_storage.get(&p.point);
            let sides = if metal_rack || storage.is_some() {
                1
            } else {
                4
            };
            for i in 0..sides {
                let side = storage.map_or((p.facing + i) % 4, |bay| bay.slot.facing);
                let stand = offset(p.point, side);
                if print_room.is_some_and(|plan| {
                    plan.fixtures
                        .iter()
                        .any(|fixture| fixture.approach == stand)
                        || stand.x.abs_diff(plan.production_door.x)
                            + stand.y.abs_diff(plan.production_door.y)
                            <= 1
                }) {
                    continue;
                }
                if civic_hall.is_some_and(|hall| {
                    p.point == hall.reception_counter && stand != hall.reception_staff
                        || room == RoomKind::Reading
                            && (p.point == hall.records_counter && stand != hall.records_approach
                                || p.point == hall.records_shelf
                                    && stand != hall.records_shelf_approach)
                }) {
                    continue;
                }
                if cells.contains(&stand)
                    && (metal_rack || floor.cell(stand) == Some(FloorCellKind::Room(room)))
                    && floor.edge_between(stand, p.point).is_none()
                {
                    stations.push(Station {
                        fixture: p.point,
                        stand,
                        facing: (side + 2) % 4,
                        role: p.role,
                        room,
                    });
                }
            }
        }
        // A public shop starts its workers at the sales counter or shelves.
        // A residential upper flat begins the day beside a piece of domestic furniture.
        let pantry = worldgen::furnishing::activity::kitchen_cupboards(b, floor.level)
            .find(|p| Some(p.entrance.point) == key.home && cells.contains(&p.approach))
            .copied();
        if let Some(p) = pantry {
            stations.retain(|s| s.fixture != p.point);
            stations.push(Station {
                fixture: p.point,
                stand: p.approach,
                facing: (p.facing + 2) % 4,
                role: PropRole::Shelf,
                room: RoomKind::Kitchen,
            });
        }
        let mut ranked = stations.clone();
        ranked.sort_by_key(|s| {
            let priority = match (s.room, s.role) {
                (RoomKind::Reception, PropRole::Counter)
                    if civic_hall.is_some_and(|hall| s.fixture == hall.reception_counter) =>
                {
                    0
                }
                (RoomKind::Retail, PropRole::Counter) | (RoomKind::Living, PropRole::Chair) => 0,
                (RoomKind::Retail, PropRole::Shelf) | (RoomKind::Rest, PropRole::Cot) => 1,
                (_, PropRole::Table | PropRole::Counter) => 2,
                _ => 3,
            };
            (priority, s.fixture)
        });
        let use_ = if print_room.is_some() {
            InteriorUse::Reception
        } else {
            InteriorUse::from_fixtures(stations.iter().map(|s| (s.room, s.role)))
        };
        let domestic = key.home.is_some()
            || (use_ <= InteriorUse::Catering
                && (stations
                    .iter()
                    .any(|s| matches!(s.room, RoomKind::Living | RoomKind::Rest))));
        let halls = worldgen::regional::venue::auditoriums(b);
        let primary = Duties {
            use_,
            household: domestic,
            venue: b.civic_venue(),
            r2_venue: match world.worldgen() {
                crate::WorldSource::Region(region) => region.building_r2_venue(b.id),
                _ => None,
            },
            works: match world.worldgen() {
                crate::WorldSource::Region(region) => {
                    region.works_tenant_at(b.id).map(|a| a.tenant.kind)
                }
                _ => None,
            },
            patron_seat: None,
            patient_bed: None,
            support: false,
            projected_cinema: halls.is_some(),
            print_room: print_room.is_some(),
            ..Default::default()
        };
        let transfers = stations
            .iter()
            .any(|s| stock_surface(s.room, s.role) == Some(StockSurface::Reserve))
            && stations
                .iter()
                .any(|s| stock_surface(s.room, s.role) == Some(StockSurface::Worktop));
        let mut starts = Vec::new();
        // Compute the old roster size solely to validate an already occupied site.
        // Jobs, new populations, and signed storeys use the fitted surfaces.
        let legacy_pair = key.home.is_none()
            && matches!(
                b.kind,
                BuildingKind::Shop | BuildingKind::Workshop | BuildingKind::Civic
            )
            && ranked
                .iter()
                .any(|s| Some(s.fixture) != ranked.first().map(|t| t.fixture));
        let count = if !domestic && transfers { 2 } else { 1 };
        for station in &ranked {
            if starts
                .iter()
                .all(|p: &Point| p.x.abs_diff(station.stand.x) + p.y.abs_diff(station.stand.y) > 1)
            {
                starts.push(station.stand);
                if starts.len() == 2 {
                    break;
                }
            }
        }
        let legacy_count = starts.len().min(if legacy_pair { 2 } else { 1 });
        let compact_count = starts.len().min(count);
        starts.clear();
        let mut posts = Vec::new();
        let tract_shop = key.level == 0 && world.tract_shop_kind(b.id).is_some();
        let department_worktop = |s: &Station| {
            s.role != PropRole::FilmProjector
                && stock_surface(s.room, s.role) == Some(StockSurface::Worktop)
                && (!tract_shop || s.room != RoomKind::Staff)
        };
        let departments: BTreeSet<_> = ranked
            .iter()
            .filter(|s| department_worktop(s))
            .map(|s| InteriorUse::of_fixture(s.room, s.role))
            .filter(|u| *u > InteriorUse::Domestic)
            .collect();
        let spaced = |starts: &[Point], p: Point| {
            starts
                .iter()
                .all(|q| p.x.abs_diff(q.x) + p.y.abs_diff(q.y) > 1)
        };
        let mixed = departments.len() > 1;
        if !domestic {
            // Each fitted department gets a worker at one of its own worktops.
            // In a mixed building a retail shelf thus cannot turn the dining
            // room and kitchen into additional sales posts.
            for use_ in departments.into_iter().rev() {
                let station = ranked
                    .iter()
                    .filter(|s| {
                        department_worktop(s) && InteriorUse::of_fixture(s.room, s.role) == use_
                    })
                    .filter(|s| !starts.contains(&s.stand))
                    .min_by_key(|s| !spaced(&starts, s.stand));
                if let Some(s) = station {
                    starts.push(s.stand);
                    posts.push(Duties { use_, ..primary });
                }
            }
        }
        if let Some(unit) = mine
            && b.kind == BuildingKind::Hospital
            && let Some(&point) = unit.cells.first()
        {
            let beds = floor.ward_beds(point);
            if beds.len() > 1
                || generation >= worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION
            {
                for bed in beds {
                    if let Some(s) = ranked
                        .iter()
                        .filter(|s| s.fixture == bed.point && !starts.contains(&s.stand))
                        .min_by_key(|s| (s.stand != offset(bed.point, bed.facing), s.stand))
                    {
                        starts.push(s.stand);
                        posts.push(Duties {
                            patient_bed: Some(bed.point),
                            ..primary
                        });
                    }
                }
            }
        }
        if let Some(halls) = &halls {
            for hall in halls.iter().filter(|h| h.projector.level == key.level) {
                let work = hall.projection_work.point;
                let [dx, dy] = hall.facing;
                let arrival = [1, -1, 2, -2]
                    .into_iter()
                    .map(|lateral| Point::new(work.x + lateral * dy, work.y - lateral * dx))
                    .find(|p| cells.contains(p) && !starts.contains(p))
                    .unwrap_or(work);
                starts.push(arrival);
                posts.push(Duties {
                    projector: Some((hall.projector.point, work)),
                    ..primary
                });
            }
        }
        if starts.is_empty()
            && let Some(s) = ranked.first()
        {
            starts.push(s.stand);
            posts.push(primary);
        }
        if !domestic
            && transfers
            && let Some(s) = ranked
                .iter()
                .filter(|s| spaced(&starts, s.stand))
                .min_by_key(|s| {
                    mixed
                        && !(InteriorUse::of_fixture(s.room, s.role) == primary.use_
                            && stock_surface(s.room, s.role) == Some(StockSurface::Reserve))
                })
        {
            starts.push(s.stand);
            posts.push(Duties {
                support: true,
                ..primary
            });
        }
        for clinic in &clinical {
            let counter = clinic.counters[0];
            starts.push(offset(counter.point, counter.facing));
            posts.push(Duties {
                use_: InteriorUse::Nursing,
                household: false,
                support: true,
                clinical: Some(counter.point),
                ..primary
            });
        }
        let mut staff_count = posts.len();
        if let Some(halls) = halls {
            if key.level == 0 {
                for hall in &halls {
                    super::cinema::audience(hall, primary, &cells, &mut starts, &mut posts);
                }
            }
        } else if let Some(room) = match primary.venue {
            Some(worldgen::regional::CivicVenue::Bank) => Some(RoomKind::Service),
            Some(worldgen::regional::CivicVenue::Cinema) => Some(RoomKind::Meeting),
            None if primary.works == Some(worldgen::regional::WorksTenantKind::Office)
                && generation >= worldgen::regional::FITTED_OFFICE_REGION_GENERATOR_VERSION =>
            {
                Some(RoomKind::Reception)
            }
            None => None,
        } {
            let mut seats: Vec<_> = floor
                .props
                .iter()
                .filter(|s| {
                    s.role == PropRole::Chair
                        && floor.cell(s.point) == Some(FloorCellKind::Room(room))
                })
                .collect();
            seats.sort_unstable_by_key(|s| {
                (
                    mix(((s.point.x as u32 as u64) << 32) | s.point.y as u32 as u64),
                    s.point,
                )
            });
            let count = (1 + seats.len() / 4).min(5);
            for seat in seats.into_iter().take(count) {
                let Some(s) = stations
                    .iter()
                    .filter(|s| s.fixture == seat.point && spaced(&starts, s.stand))
                    .min_by_key(|s| s.stand != offset(seat.point, seat.facing))
                else {
                    continue;
                };
                starts.push(s.stand);
                posts.push(Duties {
                    patron_seat: Some((seat.point, seat.facing)),
                    support: false,
                    ..primary
                });
            }
        }
        let lodging = super::lodging::HotelFloor::build(
            b,
            floor,
            key,
            world,
            &mut starts,
            &mut posts,
            primary,
        );
        if let Some(b) = &branch {
            staff_count =
                super::bank::roster(b, primary, &mut stations, &mut starts, &mut posts, &cells);
        }
        let pottery = crate::pottery::shop(world.worldgen(), b.id)
            .filter(|_| key.home.is_none())
            .cloned();
        if let Some(s) = &pottery {
            use super::pottery::Role;
            starts.clear();
            posts.clear();
            if key.level == s.level {
                starts.push(worldgen::regional::PotteryShop::working_side(s.clay));
                posts.push(Duties {
                    pottery: Some(Role::Potter),
                    use_: InteriorUse::Workshop,
                    ..Default::default()
                });
            }
            if key.level == 0 {
                starts.push(worldgen::regional::PotteryShop::working_side(s.checkout));
                posts.push(Duties {
                    pottery: Some(Role::Customer),
                    use_: InteriorUse::Retail,
                    ..Default::default()
                });
            }
            staff_count = posts.len();
        }
        if floor.level == 0
            && key.home.is_none()
            && let crate::WorldSource::Region(region) = world.worldgen()
            && let Some(studio) = region.vocational_site(b.id)
        {
            use super::vocational::{Post, Role};
            let instructor = Post {
                role: Role::Instructor,
                station: studio.instructor,
                reset: studio.reception,
                offset: 0,
            };
            let students = studio
                .wheels
                .iter()
                .take(studio.wheels.len().saturating_sub(1))
                .zip(studio.wash.iter().cycle())
                .enumerate()
                .map(|(index, (&wheel, &wash))| Post {
                    role: Role::Student,
                    station: wheel,
                    reset: wash,
                    offset: index as u8 * 2,
                });
            starts.clear();
            posts.clear();
            for post in std::iter::once(instructor).chain(students) {
                if cells.contains(&post.station.contact) && cells.contains(&post.reset.contact) {
                    starts.push(post.station.contact);
                    posts.push(Duties {
                        use_: InteriorUse::Workshop,
                        vocational: Some(post),
                        ..Default::default()
                    });
                }
            }
            staff_count = posts.len();
        }
        let home_stands = crate::home_activity::stands(b, floor.level)
            .filter(|s| {
                Some(s.entrance.point) == key.home
                    && allowed(s.subject)
                    && cells.contains(&s.session.approach)
            })
            .collect();
        let boundaries: BTreeMap<(Point, Point), FloorEdgeKind> =
            floor.edges.iter().map(|e| ((e.a, e.b), e.kind)).collect();
        let mut stair_side_blocked = BTreeSet::new();
        if let Some(stack) = b.resolved_storeys.as_ref() {
            for flight in &stack.stairs {
                if flight.lower.level != floor.level {
                    continue;
                }
                let ax = (flight.treads[0].x - flight.lower.point.x).signum();
                let ay = (flight.treads[0].y - flight.lower.point.y).signum();
                let (px, py) = (-ay, ax);
                for &tread in &flight.treads {
                    for s in [-1, 1] {
                        let nb = Point::new(tread.x + px * s, tread.y + py * s);
                        let key_edge = (tread.min(nb), tread.max(nb));
                        if !matches!(boundaries.get(&key_edge), Some(FloorEdgeKind::Door { .. })) {
                            stair_side_blocked.insert(key_edge);
                        }
                    }
                }
            }
        }
        let mut plan = Self {
            key,
            branch,
            warehouse: None,
            pottery_idle: pottery
                .as_ref()
                .map_or([None; 2], |s| super::pottery::idle_stands(s, floor, &cells)),
            pottery,
            clinical,
            lodging,
            primary,
            staff_count,
            posts,
            mixed,
            compact_count,
            transfers,
            legacy_count,
            path_grid: super::paths::PathGrid::from_cells(&cells),
            cells,
            starts,
            stock_points: stations
                .iter()
                .filter(|s| stock_surface(s.room, s.role).is_some())
                .map(|s| s.fixture)
                .chain(wall_shelves.iter().map(|s| s.fixture))
                .collect(),
            home_stands,
            pantry,
            wall_shelves,
            stations,
            lounge_seats,
            bath_cells,
            stair_side_blocked,
            doors,
            boundaries,
            suite_doors: b
                .domestic_rooms(floor.level)
                .iter()
                .filter_map(|room| room.bedroom.as_ref()?.subdivision.as_ref())
                .flat_map(|fit| fit.doors.iter().map(|door| door.anchor))
                .collect(),
        };
        super::reception::assign(world, b, floor, &mut plan);
        plan.warehouse = super::warehouse::fit(world, &plan, floor);
        plan
    }

    pub(super) fn clinic_for(&self, duties: Duties) -> Option<&worldgen::regional::ClinicalAlcove> {
        let counter = duties.clinical?;
        self.clinical
            .iter()
            .find(|a| a.counters[0].point == counter)
    }

    pub(super) fn operating_door(&self, from: Point, to: Point) -> Option<Point> {
        match self.boundaries.get(&(from.min(to), from.max(to))) {
            Some(FloorEdgeKind::Door { anchor }) => Some(*anchor),
            None if self.doors.contains(&to) => Some(to),
            _ => None,
        }
    }

    pub(super) fn saved_duties(&self, roster: u8, count: usize) -> Vec<Duties> {
        if roster >= 2 {
            return self.posts[..count].to_vec();
        }
        (0..count)
            .map(|i| Duties {
                support: i > 0,
                ..self.primary
            })
            .collect()
    }

    pub(super) fn passable(&self, world: &Sandbox, from: Point, to: Point) -> bool {
        self.cells.contains(&to) && self.can_cross(world, from, to)
    }

    pub(super) fn can_cross(&self, world: &Sandbox, from: Point, to: Point) -> bool {
        (self.key.level != 0
            || (!world.stretcher_blocks_ground(to)
                && !world.grocery_handler_blocks_at(self.key.building, to)))
            && self
                .branch
                .as_ref()
                .is_none_or(|b| !b.queue_blocks(from, to))
            && (!self.doors.contains(&to) || world.door_open_at(self.key.at(to)))
            && !self
                .stair_side_blocked
                .contains(&(from.min(to), from.max(to)))
            && match self.boundaries.get(&(from.min(to), from.max(to))) {
                None => true,
                Some(FloorEdgeKind::Door { anchor }) => world.door_open_at(self.key.at(*anchor)),
                Some(_) => false,
            }
    }

    /// An unlocked interior leaf on this resident's own side of the private threshold.
    pub(super) fn closed_household_door(
        &self,
        world: &Sandbox,
        from: Point,
        to: Point,
    ) -> Option<StoreyPosition> {
        if !self.cells.contains(&from) || !self.cells.contains(&to) {
            return None;
        }
        let anchor = match self.boundaries.get(&(from.min(to), from.max(to))) {
            Some(FloorEdgeKind::Door { anchor }) => *anchor,
            None if self.doors.contains(&to) => to,
            _ => return None,
        };
        if !self.suite_doors.contains(&anchor)
            && self.wall_shelves.is_empty()
            && self.home_stands.is_empty()
        {
            return None;
        }
        let at = self.key.at(anchor);
        (Some(anchor) != self.key.home && !world.door_open_at(at) && !world.door_locked_at(at))
            .then_some(at)
    }

    pub(super) fn is_doorway_tile(&self, point: Point) -> bool {
        if self.doors.contains(&point) || self.suite_doors.contains(&point) {
            return true;
        }
        (0..4).any(|f| {
            let nb = offset(point, f);
            matches!(
                self.boundaries
                    .get(&(point, nb))
                    .or_else(|| self.boundaries.get(&(nb, point))),
                Some(FloorEdgeKind::Door { .. })
            )
        })
    }

    pub(super) fn yield_doorway_step(
        &self,
        world: &Sandbox,
        point: Point,
        occupied: &super::OccupiedGrid,
    ) -> Option<(Point, u8)> {
        let player = world.player();
        let player_pos = StoreyPosition {
            point: player,
            level: world.player_level(),
        };
        let mut best: Option<((bool, i32), Point, u8)> = None;
        for f in 0..4 {
            let q = offset(point, f);
            if !self.cells.contains(&q)
                || !self.can_cross(world, point, q)
                || occupied.contains(&self.key.at(q))
                || self.key.at(q) == player_pos
            {
                continue;
            }
            let clear_of_door = !self.is_doorway_tile(q);
            let dist = (q.x - player.x).abs() + (q.y - player.y).abs();
            let score = (clear_of_door, dist);
            if best.is_none_or(|(bs, _, _)| score > bs) {
                best = Some((score, q, f));
            }
        }
        best.map(|(_, q, f)| (q, f))
    }

    pub(super) fn free_neighbor(
        &self,
        world: &Sandbox,
        point: Point,
        occupied: &super::OccupiedGrid,
        reserved: &[Point],
    ) -> Option<Point> {
        let player = StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        };
        (0..4).map(|f| offset(point, f)).find(|&q| {
            self.passable(world, point, q)
                && !occupied.contains(&self.key.at(q))
                && self.key.at(q) != player
                && !reserved.contains(&q)
        })
    }

    pub(super) fn spawn(
        &self,
        world: &Sandbox,
        occupied: &super::OccupiedGrid,
    ) -> Option<Vec<Person>> {
        let mut used: Vec<_> = self.starts.clone();
        self.starts
            .iter()
            .enumerate()
            .map(|(i, &spawn)| {
                let point = if self.key.visitor_here(world, spawn)
                    || occupied.contains(&self.key.at(spawn))
                    || (self.key.level == 0
                        && (world.stretcher_blocks_ground(spawn)
                            || world.grocery_handler_blocks_at(self.key.building, spawn)))
                {
                    self.free_neighbor(world, spawn, occupied, &used)?
                } else {
                    spawn
                };
                used.push(point);
                let id = identity(world.seed(), self.key, i);
                Some(Person {
                    point,
                    away_level: None,
                    lounge_seated: false,
                    home_activity: None,
                    portion: None,
                    clinical_source: None,
                    pottery_water: false,
                    pottery_racked: false,
                    linen_for: None,
                    linen_bed: None,
                    lodging_night: None,
                    warehouse: None,
                    facing: (id % 4) as u8,
                    activity: Activity::Waiting,
                    hunger: if i == 0 { 40 } else { 8 + (id % 8) as u8 },
                    hold: 0,
                    meals: 0,
                    jobs: 0,
                    deliveries: 0,
                    parcel: None,
                })
            })
            .collect()
    }
}
