//! Ground-floor lodging with two independent runs of guest bays opening onto
//! a continuous outdoor route. Only the occupied envelope belongs to the building.
use crate::storeys::{
    BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
};
use crate::{BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample};
use std::collections::BTreeMap;
mod gallery;
pub use gallery::{GalleryBoardSpecies, GalleryDeckFinish, GalleryReception, MotelGallery};

const BAY_WIDTH: i32 = 4;
const SERVICE_WIDTH: i32 = 6;
const SHAPE: u64 = 0x9cfb_85d3_721a_4fe1;
const LOCK: u64 = 0x1a42_6c8e_3597_aef3;
const DRESSING: u64 = 0xf739_e677_4cc2_c505;
const CARDINAL: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MotelSite {
    /// Interior anchor of the reception door on the street facade.
    pub entrance: Point,
    /// Cardinal direction from the street into reception.
    pub inward: Point,
    pub front_bays: u8,
    pub rear_bays: u8,
    /// Depth of one grade wing, measured from its outside wall to the rear partition.
    pub grade_bay_depth: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MotelPaving {
    Forecourt,
    Walkway,
    ServiceYard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MotelSpace {
    Guest { row: u8, index: u8 },
    Bath { row: u8, index: u8 },
    Reception,
    Office,
    Storage,
    Staff,
}

impl MotelSpace {
    pub fn room_kind(self) -> RoomKind {
        match self {
            Self::Guest { .. } => RoomKind::Rest,
            Self::Bath { .. } => RoomKind::Bath,
            Self::Reception => RoomKind::Meeting,
            Self::Office | Self::Staff => RoomKind::Staff,
            Self::Storage => RoomKind::Storage,
        }
    }
}

/// Guest numbers increase along each facade, independent of the length of the other row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MotelGuest {
    pub row: u8,
    pub index: u8,
    pub entrance: Point,
    pub outside: Point,
    pub bath_door: Point,
    pub bath_approach: Point,
    /// An art/prop choice on the same floor plan, independent of simulated occupancy.
    pub occupied_dressing: bool,
    pub furnishing: u8,
}

#[derive(Clone, Copy)]
struct Bay {
    depth: i32,
    row: u8,
    index: u8,
    left: i32,
    mirrored: bool,
    corner_bath: bool,
}

impl Bay {
    /// Coordinates inside a bay, measured inwards from its individual exterior entry.
    fn at(self, u: i32, depth: i32) -> Point {
        let x = self.left + if self.mirrored { BAY_WIDTH - 1 - u } else { u };
        Point::new(
            x,
            if self.row == 0 {
                depth
            } else {
                2 * self.depth - 1 - depth
            },
        )
    }

    fn bath(self, p: Point) -> bool {
        let u = if self.mirrored {
            self.left + BAY_WIDTH - 1 - p.x
        } else {
            p.x - self.left
        };
        let depth = if self.row == 0 {
            p.y
        } else {
            2 * self.depth - 1 - p.y
        };
        if self.corner_bath {
            u < 2 && depth >= 5
        } else {
            depth >= 7
        }
    }

    fn guest(self, site: &MotelSite, seed: u64) -> MotelGuest {
        let p = |u, v| site.world(self.at(u, v));
        let entry = p(1, 0);
        let decor = sample(seed, DRESSING, entry.x, entry.y);
        let (bath_door, bath_approach) = if self.corner_bath {
            (p(1, 6), p(2, 6))
        } else {
            (p(2, 7), p(2, 6))
        };
        MotelGuest {
            row: self.row,
            index: self.index,
            entrance: entry,
            outside: p(1, -1),
            bath_door,
            bath_approach,
            occupied_dressing: decor.is_multiple_of(4),
            furnishing: ((decor >> 19) % 5) as u8,
        }
    }
}

impl MotelSite {
    fn depth(&self) -> i32 {
        2 * i32::from(self.grade_bay_depth)
    }

    fn width(&self) -> i32 {
        SERVICE_WIDTH + BAY_WIDTH * i32::from(self.front_bays.max(self.rear_bays))
    }

    fn along(&self) -> Point {
        Point::new(self.inward.y.abs(), self.inward.x.abs())
    }

    fn world(&self, local: Point) -> Point {
        let along = self.along();
        Point::new(
            self.entrance.x + (local.x - 2) * along.x + local.y * self.inward.x,
            self.entrance.y + (local.x - 2) * along.y + local.y * self.inward.y,
        )
    }

    fn local(&self, world: Point) -> Point {
        let along = self.along();
        let (x, y) = (world.x - self.entrance.x, world.y - self.entrance.y);
        Point::new(
            2 + x * along.x + y * along.y,
            x * self.inward.x + y * self.inward.y,
        )
    }

    /// Half-open reservation including two squares at each side and three
    /// exterior approach rows front and back. Oriented along the real street.
    pub fn bounds(&self) -> (Point, Point) {
        let a = self.world(Point::new(-2, -3));
        let b = self.world(Point::new(self.width() + 1, self.depth() + 2));
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }

    pub fn contains(&self, p: Point) -> bool {
        let (a, b) = self.bounds();
        (a.x..b.x).contains(&p.x) && (a.y..b.y).contains(&p.y)
    }

    fn row(&self, row: u8) -> (i32, u8) {
        let count = if row == 0 {
            self.front_bays
        } else {
            self.rear_bays
        };
        // A short row leaves a recess alongside the service wing on some parcels.
        let right_aligned = sample(0, SHAPE, self.entrance.x, self.entrance.y) & 1 != 0;
        let setback = if right_aligned {
            self.front_bays.max(self.rear_bays) - count
        } else {
            0
        };
        (SERVICE_WIDTH + BAY_WIDTH * i32::from(setback), count)
    }

    fn bay(&self, seed: u64, row: u8, index: u8) -> Bay {
        let fit = sample(seed, SHAPE, self.entrance.x, self.entrance.y);
        let mirrored = row != (fit & 1) as u8;
        Bay {
            depth: i32::from(self.grade_bay_depth),
            row,
            index,
            left: self.row(row).0 + BAY_WIDTH * i32::from(index),
            mirrored,
            corner_bath: fit & 2 != 0,
        }
    }

    fn guest_index(&self, p: Point) -> Option<(u8, u8)> {
        if !(0..self.depth()).contains(&p.y) {
            return None;
        }
        let row = u8::from(p.y >= i32::from(self.grade_bay_depth));
        let (left, count) = self.row(row);
        let index = (p.x - left).div_euclid(BAY_WIDTH);
        (0..i32::from(count))
            .contains(&index)
            .then_some((row, index as u8))
    }

    fn service(&self, p: Point) -> Option<MotelSpace> {
        if !(0..SERVICE_WIDTH).contains(&p.x) {
            return None;
        }
        match p.y {
            0..=3 => Some(MotelSpace::Reception),
            4..=8 => Some(MotelSpace::Office),
            9..=13 => Some(MotelSpace::Storage),
            14.. if p.y < self.depth() => Some(MotelSpace::Staff),
            _ => None,
        }
    }

    fn space(&self, seed: u64, local: Point) -> Option<MotelSpace> {
        self.service(local).or_else(|| {
            let (row, index) = self.guest_index(local)?;
            Some(if self.bay(seed, row, index).bath(local) {
                MotelSpace::Bath { row, index }
            } else {
                MotelSpace::Guest { row, index }
            })
        })
    }

    /// Exact indoor ownership. Guest bays have no permanent household address.
    pub fn space_at(&self, seed: u64, p: Point) -> Option<MotelSpace> {
        self.space(seed, self.local(p))
    }

    fn indoor(&self, local: Point) -> bool {
        self.service(local).is_some() || self.guest_index(local).is_some()
    }

    /// Outdoor surface for the regional ground projection. The front two
    /// rows serve vehicles. The inner frontage and rear thresholds are pedestrian.
    pub fn paving_at(&self, p: Point) -> Option<MotelPaving> {
        if !self.contains(p) {
            return None;
        }
        let at = self.local(p);
        if self.indoor(at) {
            return None;
        }
        Some(if at.y <= -2 {
            MotelPaving::Forecourt
        } else if at.y == -1
            || at.y == self.depth()
            || CARDINAL
                .iter()
                .any(|d| self.indoor(Point::new(at.x + d.x, at.y + d.y)))
        {
            MotelPaving::Walkway
        } else {
            MotelPaving::ServiceYard
        })
    }

    pub fn guest_rooms(&self, seed: u64) -> Vec<MotelGuest> {
        (0..2)
            .flat_map(|row| {
                (0..self.row(row).1).map(move |index| self.bay(seed, row, index).guest(self, seed))
            })
            .collect()
    }

    /// Private-side check at a canonical door anchor. Returning the inside
    /// square keeps lock interaction independent of row direction and mirroring.
    pub fn private_side_for_lock(&self, seed: u64, anchor: Point) -> Option<Point> {
        let (row, index) = self.guest_index(self.local(anchor))?;
        let guest = self.bay(seed, row, index).guest(self, seed);
        (anchor == guest.entrance || anchor == guest.bath_door).then_some(anchor)
    }

    /// Default lock state before any saved interaction. Each private threshold
    /// uses its own world anchor. Reception and support doors start unlocked.
    pub fn initially_locked(&self, seed: u64, anchor: Point) -> bool {
        self.private_side_for_lock(seed, anchor).is_some()
            && sample(seed, LOCK, anchor.x, anchor.y) % 100 < 50
    }

    fn prop(&self, local: Point, toward: Point, role: PropRole) -> PropSlot {
        let point = self.world(local);
        let face = self.world(toward);
        let direction = Point::new(face.x - point.x, face.y - point.y);
        let facing = CARDINAL
            .iter()
            .position(|d| *d == direction)
            .expect("cardinal furniture facing") as u8;
        PropSlot {
            point,
            role,
            facing,
        }
    }

    fn furnishings(&self, seed: u64) -> Vec<PropSlot> {
        let mut props = Vec::new();
        for (x, y, dx, dy, role) in [
            (0, 1, 1, 0, PropRole::Counter),
            (5, 1, -1, 0, PropRole::Chair),
            (0, 5, 1, 0, PropRole::Table),
            (5, 7, -1, 0, PropRole::Chair),
            (5, 11, -1, 0, PropRole::Shelf),
            (5, 12, -1, 0, PropRole::Shelf),
            (0, 16, 1, 0, PropRole::Table),
            (0, 15, 1, 0, PropRole::Chair),
        ] {
            props.push(self.prop(Point::new(x, y), Point::new(x + dx, y + dy), role));
        }
        for g in self.guest_rooms(seed) {
            let bay = self.bay(seed, g.row, g.index);
            let mut beside = |u, v, role| {
                let direction = if u == 0 { 1 } else { -1 };
                props.push(self.prop(bay.at(u, v), bay.at(u + direction, v), role));
            };
            let side = if g.furnishing.is_multiple_of(2) { 0 } else { 3 };
            beside(side, 2, PropRole::Cot);
            beside(0, 8, PropRole::Counter);
            beside(3 - side, 3, PropRole::Chair);
            match g.furnishing {
                0 => beside(side, 1, PropRole::Lamp),
                1 => beside(3 - side, 4, PropRole::Table),
                2 => {
                    beside(side, 1, PropRole::Lamp);
                    beside(3 - side, 4, PropRole::Shelf);
                }
                3 => {
                    beside(3 - side, 1, PropRole::Table);
                    beside(side, 4, PropRole::Shelf);
                }
                _ => {
                    beside(3 - side, 1, PropRole::Lamp);
                    beside(side, 4, PropRole::Table);
                }
            }
            if g.occupied_dressing {
                beside(side, 3, PropRole::Chair);
            }
        }
        props.sort_unstable_by_key(|p| p.point);
        props
    }

    pub fn plan(&self, seed: u64) -> BuildingPlan {
        self.plan_with_version(seed, crate::regional::MOTEL_REGION_GENERATOR_VERSION)
    }

    /// Resolve guest furniture in the same generation as the owning regional property.
    pub fn plan_with_version(&self, seed: u64, version: u32) -> BuildingPlan {
        let gallery = MotelGallery::select(self, seed, version);
        self.plan_with_gallery(seed, version, gallery.as_ref())
    }

    pub(crate) fn plan_with_gallery(
        &self,
        seed: u64,
        version: u32,
        gallery: Option<&MotelGallery>,
    ) -> BuildingPlan {
        let mut building = self.shell(seed);
        if let Some(gallery) = gallery {
            gallery.install(self, &mut building);
        }
        if version >= crate::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION {
            use crate::furnishing::lodging;
            lodging::fit(
                seed,
                version,
                &mut building,
                match gallery.and_then(|g| g.district_fit) {
                    Some(crate::regional::MotelDistrictFit::TownCollector) => {
                        lodging::Property::GalleryLampCourt
                    }
                    Some(crate::regional::MotelDistrictFit::SparseCollector) => {
                        lodging::Property::GalleryWritingCourt
                    }
                    None => lodging::Property::MotorCourt,
                },
                |level| {
                    let guests = match level {
                        0 => self.guest_rooms(seed),
                        1 => gallery.map_or_else(Vec::new, |g| g.guests.clone()),
                        _ => Vec::new(),
                    };
                    guests
                        .into_iter()
                        .map(|g| lodging::motel_guest(g, level))
                        .collect()
                },
            );
        }
        building
    }

    fn shell(&self, seed: u64) -> BuildingPlan {
        assert!(
            self.front_bays > 0 && self.rear_bays > 0,
            "expected one or more bays per row"
        );
        assert!(
            CARDINAL.contains(&self.inward),
            "expected cardinal frontage"
        );
        let mut cells = Vec::new();
        let mut edges = BTreeMap::new();
        for y in 0..self.depth() {
            for x in 0..self.width() {
                let local = Point::new(x, y);
                let Some(room) = self.space(seed, local) else {
                    continue;
                };
                let point = self.world(local);
                cells.push(FloorCell {
                    point,
                    kind: FloorCellKind::Room(room.room_kind()),
                });
                for d in CARDINAL {
                    let q = Point::new(x + d.x, y + d.y);
                    let neighbor = self.space(seed, q);
                    if neighbor == Some(room) || neighbor.is_some() && q < local {
                        continue;
                    }
                    let window = neighbor.is_none()
                        && match room {
                            MotelSpace::Guest { row, index } => {
                                let bay = self.bay(seed, row, index);
                                local == bay.at(2, 0) && q == bay.at(2, -1)
                            }
                            MotelSpace::Reception => y == 0 && d.y == -1 && matches!(x, 1 | 3 | 4),
                            MotelSpace::Office | MotelSpace::Staff => {
                                x == 0 && d.x == -1 && y % 3 == 1
                            }
                            _ => false,
                        };
                    let e = FloorEdge::new(
                        point,
                        self.world(q),
                        if window {
                            FloorEdgeKind::Window
                        } else {
                            FloorEdgeKind::Wall
                        },
                    );
                    edges.insert((e.a, e.b), e);
                }
            }
        }
        let mut door = |inside, outside| {
            let e = FloorEdge::new(inside, outside, FloorEdgeKind::Door { anchor: inside });
            edges.insert((e.a, e.b), e);
        };
        for (x, y, dx, dy) in [
            (2, 0, 0, -1),
            (3, 4, 0, -1),
            (4, 9, 0, -1),
            (3, 14, 0, -1),
            (0, 10, -1, 0),
            (2, self.depth() - 1, 0, 1),
        ] {
            door(
                self.world(Point::new(x, y)),
                self.world(Point::new(x + dx, y + dy)),
            );
        }
        for g in self.guest_rooms(seed) {
            door(g.entrance, g.outside);
            door(g.bath_door, g.bath_approach);
        }
        cells.sort_unstable_by_key(|c| c.point);
        let tiles = cells.iter().map(|c| c.point).collect();
        let room_tiles = cells
            .iter()
            .filter_map(|c| match c.kind {
                FloorCellKind::Room(room) => Some((c.point, room)),
                _ => None,
            })
            .collect();
        let props = self.furnishings(seed);
        let grade = FloorPlan {
            level: 0,
            cells,
            edges: edges.into_values().collect(),
            props: props.clone(),
        };
        BuildingPlan {
            id: self.entrance,
            door: self.entrance,
            kind: BuildingKind::Motel,
            storeys: 1,
            supply: self.world(Point::new(2, 11)),
            tiles,
            room_tiles,
            props,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.entrance,
                floors: vec![grade],
                stairs: Vec::new(),
            })),
        }
    }
}
