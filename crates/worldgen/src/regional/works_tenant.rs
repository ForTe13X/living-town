//! Single-storey employers on an industrial block. Doors and rooms are shared by
//! the renderer, pedestrian routing, staff rosters and the freight ledger.
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum WorksTenantKind {
    Office,
    Warehouse,
    Retail,
    Service,
}

impl WorksTenantKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Office => "Works office",
            Self::Warehouse => "Dispatch warehouse",
            Self::Retail => "Trade showroom",
            Self::Service => "Repair shop",
        }
    }
    fn main_room(self) -> RoomKind {
        match self {
            Self::Office => RoomKind::Reading,
            Self::Warehouse => RoomKind::Storage,
            Self::Retail => RoomKind::Retail,
            Self::Service => RoomKind::Workshop,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OfficeStation {
    ReceptionDesk,
    VisitorSeat,
    ClerkDesk,
    DeskChair,
    ArchiveFiles,
    Copier,
    Refreshments,
    BreakSeat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorksTenant {
    pub kind: WorksTenantKind,
    pub door: Point,
    pub inward: [i32; 2],
    pub width: i32,
    /// Number of shell columns left of the signed entrance and freight aisle.
    pub left_of_aisle: i32,
    pub depth: i32,
    pub fitted_office: bool,
    pub dressed_office: bool,
}

impl WorksTenant {
    pub fn new(
        kind: WorksTenantKind,
        door: Point,
        inward: [i32; 2],
        width: i32,
        depth: i32,
    ) -> Self {
        assert!(matches!(inward, [1, 0] | [-1, 0] | [0, 1] | [0, -1]) && width >= 7 && depth >= 7);
        Self {
            kind,
            door,
            inward,
            width,
            left_of_aisle: width / 2,
            depth,
            fitted_office: kind == WorksTenantKind::Office,
            dressed_office: kind == WorksTenantKind::Office,
        }
    }
    pub fn with_region_version(mut self, version: u32) -> Self {
        self.fitted_office = self.kind == WorksTenantKind::Office
            && version >= super::FITTED_OFFICE_REGION_GENERATOR_VERSION;
        self.dressed_office =
            self.fitted_office && version >= super::ROOM_DRESSING_REGION_GENERATOR_VERSION;
        self
    }
    /// Resolve real fixtures from the fitted room program. Their facing marks
    /// the working or visiting side of the piece.
    pub fn office_station(&self, room: RoomKind, role: PropRole) -> Option<OfficeStation> {
        if !self.fitted_office {
            return None;
        }
        use OfficeStation::*;
        match (room, role) {
            (RoomKind::Reception, PropRole::Counter) => Some(ReceptionDesk),
            (RoomKind::Reception, PropRole::Chair) => Some(VisitorSeat),
            (RoomKind::Reading, PropRole::Table) => Some(ClerkDesk),
            (RoomKind::Reading, PropRole::Chair) => Some(DeskChair),
            (RoomKind::Storage, PropRole::Shelf) => Some(ArchiveFiles),
            (RoomKind::Service, PropRole::Counter) => Some(Copier),
            (RoomKind::Staff, PropRole::Counter) => Some(Refreshments),
            (RoomKind::Staff, PropRole::Chair) => Some(BreakSeat),
            _ => None,
        }
    }
    pub fn point(&self, lateral: i32, depth: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.door.x + lateral * dy + depth * dx,
            self.door.y - lateral * dx + depth * dy,
        )
    }
    /// A hard-wearing strip just inside the showroom, between the door mat and carpet.
    pub fn showroom_entry_tile(&self, point: Point) -> bool {
        let dx = point.x - self.door.x;
        let dy = point.y - self.door.y;
        let [fx, fy] = self.inward;
        let depth = dx * fx + dy * fy;
        let lateral = dx * fy - dy * fx;
        let width = (self.width - 2).min(16);
        self.kind == WorksTenantKind::Retail
            && (1..=3).contains(&depth)
            && (-(width / 2)..width - width / 2).contains(&lateral)
    }
    pub fn service_door(&self) -> Point {
        self.point(0, self.depth - 1)
    }
    /// The shelf beside the rear goods entrance is reachable from the unloading aisle.
    pub fn receiving_rack(&self) -> Point {
        self.point(-1, self.depth - 2)
    }

    pub fn plan(&self) -> BuildingPlan {
        let mut fit = Fit::new(self);
        fit.rooms();
        fit.furnish();
        fit.finish()
    }
}

struct Fit<'a> {
    tenant: &'a WorksTenant,
    cells: Vec<FloorCellKind>,
    props: std::collections::BTreeMap<Point, PropSlot>,
}

impl<'a> Fit<'a> {
    fn new(tenant: &'a WorksTenant) -> Self {
        Self {
            tenant,
            cells: vec![
                FloorCellKind::Room(tenant.kind.main_room());
                (tenant.width * tenant.depth) as usize
            ],
            props: Default::default(),
        }
    }
    fn index(&self, x: i32, y: i32) -> usize {
        (y * self.tenant.width + x) as usize
    }
    fn set(&mut self, x: i32, y: i32, cell: FloorCellKind) {
        let i = self.index(x, y);
        self.cells[i] = cell;
    }
    fn point(&self, x: i32, y: i32) -> Point {
        self.tenant.point(x - self.tenant.left_of_aisle, y)
    }
    fn stockroom_partition(&self) -> i32 {
        (self.tenant.depth * 4 / 5).clamp(3, (self.tenant.depth - 6).max(3))
    }
    fn rooms(&mut self) {
        use FloorCellKind::{Door, Room, Wall};
        let t = *self.tenant;
        let (w, d, c) = (t.width, t.depth, t.left_of_aisle);
        for y in 0..d {
            self.set(0, y, Wall);
            self.set(w - 1, y, Wall);
        }
        for x in 0..w {
            self.set(x, 0, Wall);
            self.set(x, d - 1, Wall);
        }
        self.set(c, 0, Door);
        self.set(c, d - 1, Door);
        // Showrooms accept goods across the rear bench. The stockroom partition
        // has a real operating door in line with the unloading aisle.
        if t.kind == WorksTenantKind::Retail {
            let divider = self.stockroom_partition();
            for x in 1..w - 1 {
                self.set(x, divider, if x == c { Door } else { Wall });
                for y in divider + 1..d - 1 {
                    self.set(x, y, Room(RoomKind::Storage));
                }
            }
        }
        if w >= 11 && d >= 9 {
            let right = w - 2;
            let back = d - 2;
            let side = if w >= 15 { 3 } else { 2 };
            self.back_room(right - side, back - side, right, back, RoomKind::Bath, true);
        }
        if (t.kind == WorksTenantKind::Warehouse && w >= 13 && d >= 14)
            || (t.kind == WorksTenantKind::Service && w >= 13 && d >= 12)
        {
            let left_width = ((w - 3) / 3).min(8);
            self.back_room(
                1,
                d - 2 - (d / 5).clamp(3, 6),
                left_width,
                d - 2,
                if t.kind == WorksTenantKind::Warehouse {
                    RoomKind::Staff
                } else {
                    RoomKind::Storage
                },
                false,
            );
        }
        if t.kind == WorksTenantKind::Office && w >= 20 && d >= 13 {
            // Partition two rows of offices off a continuous three-square hall.
            // The last bay opens into the larger common office at the rear.
            let rear = d - 6;
            for y in 1..rear {
                for x in c - 1..=c + 1 {
                    self.set(x, y, Room(RoomKind::Circulation));
                }
                for x in [c - 2, c + 2] {
                    self.set(x, y, if y % 6 == 2 { Door } else { Wall });
                }
                if y % 6 == 0 {
                    for x in 1..w - 1 {
                        if x < c - 2 || x > c + 2 {
                            self.set(x, y, Wall);
                        }
                    }
                }
            }
        }
        if t.kind == WorksTenantKind::Warehouse {
            // The shipping desk retains a service occupation in a predominantly
            // storage building, even on the smallest industrial lots.
            for y in 1..=2 {
                for x in c + 1..=w - 2 {
                    self.set(x, y, Room(RoomKind::Service));
                }
            }
        }
    }
    // A rear corner shares the shell's back and side walls, leaving two new
    // interior partitions. The door faces the central service aisle.
    fn back_room(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, kind: RoomKind, on_right: bool) {
        let side = if on_right { x0 } else { x1 };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let cell = if x == side && y == y1 - 1 {
                    FloorCellKind::Door
                } else if x == side || y == y0 {
                    FloorCellKind::Wall
                } else {
                    FloorCellKind::Room(kind)
                };
                self.set(x, y, cell);
            }
        }
    }
    fn place(&mut self, x: i32, y: i32, role: PropRole, local_facing: u8) {
        if !matches!(self.cells[self.index(x, y)], FloorCellKind::Room(_)) {
            return;
        }
        let p = self.point(x, y);
        let forward = match self.tenant.inward {
            [0, -1] => 0,
            [1, 0] => 1,
            [0, 1] => 2,
            _ => 3,
        };
        // Local 0 is outward and local 1 is positive lateral (clockwise viewed on the map).
        let facing = (forward + 2 + local_facing) % 4;
        self.props.entry(p).or_insert(PropSlot {
            point: p,
            role,
            facing,
        });
    }
    fn furnish_showroom(&mut self) {
        use PropRole::{Chair, Counter, Shelf, Table};
        let t = *self.tenant;
        let center = t.width / 2;
        let partition = self.stockroom_partition();
        // Narrow shops keep one through aisle; the larger sales floor has three.
        let first_bay = if t.width < 16 { 1 } else { 2 };
        self.place(1, 1, Counter, 1);
        // Two-deep furniture settings leave an open cross aisle behind each row.
        // Every occupied cell faces a clear approach. The first row is visible
        // through the street glazing across the ceramic entrance strip.
        let settings: &[&[(i32, i32, PropRole)]] = &[
            &[
                (0, 0, Table),
                (1, 0, Table),
                (0, 1, Chair),
                (1, 1, Chair),
                (2, 1, Chair),
                (2, 0, Chair),
            ],
            &[(0, 0, Table), (1, 0, Chair), (1, 1, Chair)],
            &[(0, 0, Shelf), (1, 0, Shelf), (2, 0, Shelf), (2, 1, Table)],
            &[(0, 0, Table), (0, 1, Chair)],
            &[
                (0, 0, Chair),
                (1, 0, Table),
                (2, 0, Chair),
                (0, 1, Chair),
                (2, 1, Chair),
            ],
            &[(0, 0, Table)],
            &[(0, 0, Shelf), (1, 0, Table), (2, 0, Table), (2, 1, Shelf)],
            &[(0, 0, Table), (1, 0, Table), (0, 1, Chair), (1, 1, Chair)],
        ];
        let rotation =
            (crate::sample(0, 0x52_f1_77, t.door.x, t.door.y) % settings.len() as u64) as usize;
        for (row, y) in (4..partition - 1).step_by(3).enumerate() {
            for (wing, sign) in [-1, 1].into_iter().enumerate() {
                let usable = if sign < 0 {
                    center - first_bay
                } else {
                    t.width - center - first_bay - 1
                };
                for (bay, offset) in (0..usable).step_by(4).enumerate() {
                    let room_width = (usable - offset).min(3);
                    let setting = settings[(rotation + row * 3 + bay * 5 + wing) % settings.len()];
                    for &(col, back, role) in setting {
                        if col >= room_width || y + back >= partition - 1 {
                            continue;
                        }
                        let x = center + sign * (first_bay + offset + col);
                        self.place(x, y + back, role, if back == 0 { 0 } else { 2 });
                    }
                }
            }
        }
    }
    /// Paint open work areas inside the shell and its existing closed partitions.
    fn office_zone(
        &mut self,
        xs: std::ops::RangeInclusive<i32>,
        ys: std::ops::RangeInclusive<i32>,
        room: RoomKind,
    ) {
        for y in ys {
            for x in xs.clone() {
                if self.cells[self.index(x, y)] == FloorCellKind::Room(RoomKind::Reading) {
                    self.set(x, y, FloorCellKind::Room(room));
                }
            }
        }
    }

    fn fit_office(&mut self) {
        use PropRole::{Chair, Counter, Shelf, Table};
        use RoomKind::{Reading, Reception, Service, Staff, Storage};
        let t = *self.tenant;
        let (w, d, c) = (t.width, t.depth, t.width / 2);
        let partitioned = w >= 20 && d >= 13;
        let corridor = if partitioned { 3 } else { 2 };
        // The main path stays visually continuous. In the small office its open
        // hall runs between the counter, the two desk banks and the rear store.
        self.office_zone(c..=c, 1..=d - 2, RoomKind::Circulation);
        self.office_zone(1..=w - 2, 1..=2, Reception);
        // The waiting seats and reception desk share one public lobby on either
        // side of the central hall. The enclosed offices begin behind this lobby.
        if partitioned {
            for x in [c - 2, c + 2] {
                for y in 1..=2 {
                    self.set(x, y, FloorCellKind::Room(Reception));
                }
            }
        }
        self.office_zone(1..=c - 1, d - 3..=d - 2, Storage);
        self.place(c - 1, d - 2, Shelf, 1);
        for x in 1..c - 2 {
            if x % 4 != 0 {
                self.place(x, d - 2, Shelf, 0);
            }
        }
        let desk_width = if w >= 15 { 2 } else { 1 };
        let front_x = (c - corridor - desk_width).max(1);
        for i in 0..desk_width {
            self.place(front_x + i, 2, Counter, 0);
        }
        let waiting = (c + corridor + 1).min(w - 2);
        self.place(waiting, 1, Chair, 2);
        if waiting < w - 2 {
            self.place(waiting + 1, 1, Chair, 2);
        }

        if w >= 11 && d >= 10 {
            // Copiers and the paper store share a corner. The controls face
            // open space on the east and the archive fronts face the cross aisle.
            self.office_zone(1..=2, d - 5..=d - 4, Service);
            if self.cells[self.index(1, d - 4)] == FloorCellKind::Room(Service) {
                self.place(1, d - 4, Counter, 1);
            }
        }
        if w >= 13 && d >= 12 {
            // Place a two-tile service counter on the side wall immediately in
            // front of the washroom. Keep a clear path between it and its seat.
            let nominal = d - 6;
            // A private-office partition can meet the washroom here. Keep
            // the open side of the refreshment alcove in the occupied room.
            let back = if self.cells[self.index(w - 3, nominal - 1)] == FloorCellKind::Wall {
                nominal - 2
            } else {
                nominal
            };
            self.office_zone(w - 4..=w - 2, back - 2..=back, Staff);
            if self.cells[self.index(w - 2, back)] == FloorCellKind::Room(Staff)
                && self.cells[self.index(w - 3, back)] == FloorCellKind::Room(Staff)
            {
                self.place(w - 2, back, Counter, 3);
            }
            if self.cells[self.index(w - 4, back)] == FloorCellKind::Room(Staff)
                && self.cells[self.index(w - 3, back)] == FloorCellKind::Room(Staff)
            {
                self.place(w - 4, back, Chair, 1);
            }
        }

        // Fit work groups to both wings. A desk and its chair face one another
        // across a usable working square. Closed cubicles and the break counter
        // take precedence over a group that would be split by them.
        let rear = d - 3;
        for (left, right) in [(1, c - corridor), (c + corridor, w - 2)] {
            let span = right - left + 1;
            if span < 1 {
                continue;
            }
            let cols = if span >= 5 { 2 } else { 1 };
            let first = left + if span >= 5 { 1 } else { (span - 1) / 2 };
            let pitch = if partitioned { 6 } else { 4 };
            for desk_y in (3..rear).step_by(pitch) {
                for start_x in (first..=right).step_by(if partitioned { 5 } else { 6 }) {
                    for x in start_x..=(start_x + cols - 1).min(right) {
                        if desk_y + 2 > rear
                            || self.beside_door(x, desk_y)
                            || self.beside_door(x, desk_y + 2)
                        {
                            continue;
                        }
                        if (desk_y..=desk_y + 2)
                            .all(|y| self.cells[self.index(x, y)] == FloorCellKind::Room(Reading))
                        {
                            // Alternate whole desk banks, preserving each pair's operating
                            // square, both outer aisles and the complete furniture footprint.
                            let reverse = t.dressed_office
                                && ((desk_y - 3) / pitch as i32 + i32::from(left > c)) % 2 == 1;
                            let (near, far) = if reverse {
                                (Chair, Table)
                            } else {
                                (Table, Chair)
                            };
                            self.place(x, desk_y, near, 2);
                            self.place(x, desk_y + 2, far, 0);
                        }
                    }
                }
            }
        }
    }
    fn beside_door(&self, x: i32, y: i32) -> bool {
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .any(|(dx, dy)| self.cells[self.index(x + dx, y + dy)] == FloorCellKind::Door)
    }
    fn furnish(&mut self) {
        use PropRole::{Chair, Counter, Shelf, Table};
        let t = *self.tenant;
        let (w, d, c) = (t.width, t.depth, t.left_of_aisle);
        self.place(c - 1, d - 2, Shelf, 1);
        if t.fitted_office {
            self.fit_office();
        }
        if t.kind == WorksTenantKind::Retail {
            self.furnish_showroom();
        }
        for y in 1..d - 1 {
            for x in 1..w - 1 {
                // Keep a continuous route at the center and a working approach to every internal door.
                if x == c || y == d - 2 && x == c - 1 {
                    continue;
                }
                if self.beside_door(x, y) {
                    continue;
                }
                match self.cells[self.index(x, y)] {
                    FloorCellKind::Room(RoomKind::Reading)
                        if !t.fitted_office
                            && y % 5 == 2
                            && (x == 1
                                || x == w - 2
                                || w >= 19 && x % 7 == 4 && (x - c).abs() > 2) =>
                    {
                        self.place(x, y, Table, if x < c { 1 } else { 3 })
                    }
                    FloorCellKind::Room(RoomKind::Reading)
                        if !t.fitted_office && y % 5 == 3 && (x == 1 || x == w - 2) =>
                    {
                        self.place(x, y, Chair, 0)
                    }
                    FloorCellKind::Room(RoomKind::Workshop)
                        if y % 4 == 2 && (x == 1 || x == w - 2) =>
                    {
                        self.place(x, y, Table, if x < c { 1 } else { 3 })
                    }
                    FloorCellKind::Room(RoomKind::Storage)
                        if !t.fitted_office
                            && (x == 1
                                || x == w - 2
                                || x >= 4 && x <= w - 5 && x % 4 == 2 && (x - c).abs() >= 3)
                            && (t.kind != WorksTenantKind::Retail
                                || y > self.stockroom_partition() + 1)
                            && y % 5 != 0
                            && y > 1
                            && y < d - 3 =>
                    {
                        self.place(x, y, Shelf, if x < c { 1 } else { 3 })
                    }
                    FloorCellKind::Room(RoomKind::Service) if y == 1 && x == w - 2 => {
                        self.place(x, y, Counter, 2)
                    }
                    FloorCellKind::Room(RoomKind::Staff)
                        if !t.fitted_office && (x == 1 || x == 2) && y == d - 3 =>
                    {
                        self.place(x, y, if x == 1 { Counter } else { Chair }, 2)
                    }
                    FloorCellKind::Room(RoomKind::Bath) if x == w - 2 && y == d - 2 => {
                        self.place(x, y, Counter, 0)
                    }
                    _ => {}
                }
            }
        }
    }
    fn finish(self) -> BuildingPlan {
        let t = self.tenant;
        let mut cells = Vec::with_capacity(self.cells.len());
        let mut tiles = Vec::with_capacity(self.cells.len());
        let mut room_tiles = Vec::new();
        for y in 0..t.depth {
            for x in 0..t.width {
                let point = self.point(x, y);
                let kind = self.cells[self.index(x, y)];
                tiles.push(point);
                cells.push(FloorCell { point, kind });
                match kind {
                    FloorCellKind::Room(r) => room_tiles.push((point, r)),
                    FloorCellKind::Door => room_tiles.push((point, RoomKind::Circulation)),
                    _ => {}
                }
            }
        }
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
        cells.sort_unstable_by_key(|c| c.point);
        let props: Vec<_> = self.props.into_values().collect();
        let floor = FloorPlan {
            level: 0,
            cells,
            props: props.clone(),
            edges: vec![],
        };
        let kind = match t.kind {
            WorksTenantKind::Office => BuildingKind::Civic,
            WorksTenantKind::Retail => BuildingKind::Shop,
            _ => BuildingKind::Workshop,
        };
        BuildingPlan {
            id: t.door,
            kind,
            storeys: 1,
            door: t.door,
            supply: t.receiving_rack(),
            tiles,
            room_tiles,
            props,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: t.door,
                floors: vec![floor],
                stairs: vec![],
            })),
            dwellings: vec![],
            detached_family: None,
            storefront: None,
        }
    }
}
