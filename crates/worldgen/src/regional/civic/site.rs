//! An original branch library and its grounds, addressed in a road-facing frame.
mod recreation;
mod upper;
use super::ParkFieldhouseSurface;
pub use recreation::{RecreationFacility, RecreationFixture, RecreationTier, RecreationZone};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

const LIBRARY_LAYOUT: u64 = 0xc4a7_d089_35bb_709f;
const MIN_MEETING_WING_DEPTH: i32 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CivicTile {
    Lawn,
    Path,
    Planting,
    Wall,
    Door,
    Room(RoomKind),
}

impl CivicTile {
    pub const fn is_building(self) -> bool {
        matches!(self, Self::Wall | Self::Door | Self::Room(_))
    }
}

/// One furnished library, its managed grounds, and its existing road connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CivicSite {
    /// Public entrance and stable building ID.
    pub id: Point,
    /// Existing road tile at the mouth of the public footpath.
    pub access: Point,
    pub staff_entrance: Point,
    pub staff_door: Point,
    pub service_door: Point,
    pub washroom_door: Point,
    /// A street-accessible meeting room when the rest of the library is closed.
    pub meeting_entrance: Option<Point>,
    /// The matching interior threshold between the meeting room and library.
    pub meeting_door: Option<Point>,
    pub min: Point,
    /// Exclusive bounds of the site.
    pub max: Point,
    /// Cardinal direction from the road into the site.
    pub forward: [i32; 2],
    mirror: i32,
    half_width: i32,
    front: i32,
    back: i32,
    service_wall: i32,
    divided_at: i32,
    upper: Option<upper::UpperReading>,
    recreation: Option<RecreationTier>,
    park_fieldhouse: bool,
    /// Derived from the enclosing regional epoch on construction and decode.
    #[serde(skip)]
    pub(super) fitted_washroom: bool,
}

impl CivicSite {
    pub(super) fn park_candidate(
        seed: u64,
        mouth: Point,
        forward: [i32; 2],
        front: i32,
        tier: RecreationTier,
        mirror: i32,
    ) -> Option<Self> {
        let mut site = Self::new(seed, mouth, forward)?;
        site.park_fieldhouse = true;
        site.mirror = mirror;
        site.half_width = if tier == RecreationTier::Compact {
            8
        } else {
            9
        };
        site.front = front;
        site.back = front
            + if tier == RecreationTier::Compact {
                19
            } else {
                20
            };
        site.id = site.world(0, front);
        site.staff_entrance = site.world(-5, site.back);
        site.meeting_entrance = None;
        site.configure_recreation(tier);
        let a = site.world(-site.half_width, 1);
        let b = site.world(site.half_width, site.back);
        site.min = Point::new(a.x.min(b.x), a.y.min(b.y));
        let last = Point::new(a.x.max(b.x), a.y.max(b.y));
        site.max = Point::new(last.x + 1, last.y + 1);
        (site.min.in_bounds() && last.in_bounds()).then_some(site)
    }

    pub const fn is_park_fieldhouse(self) -> bool {
        self.park_fieldhouse
    }

    /// The porch and both side edges must fit dry, unoccupied land.
    pub(super) fn park_reservation(self) -> impl Iterator<Item = Point> {
        let side = self.half_width + 2;
        (self.front - 1..=self.back + 2)
            .flat_map(move |y| (-side..=side).map(move |x| self.world(x, y)))
            .chain((1..self.front - 1).flat_map(move |y| (-1..=1).map(move |x| self.world(x, y))))
    }

    pub(super) fn park_surface_at(self, point: Point) -> Option<ParkFieldhouseSurface> {
        let (x, y) = self.local(point);
        self.park_front_surface(x, y)
    }

    fn park_front_surface(self, x: i32, y: i32) -> Option<ParkFieldhouseSurface> {
        if y == self.front - 1 && x.abs() <= 4 {
            Some(ParkFieldhouseSurface::Terrace)
        } else if (1..self.front - 1).contains(&y) && x.abs() <= 1 {
            Some(ParkFieldhouseSurface::Walk)
        } else {
            None
        }
    }

    pub(super) fn new(seed: u64, access: Point, forward: [i32; 2]) -> Option<Self> {
        if !access.in_bounds() || !matches!(forward, [-1, 0] | [1, 0] | [0, -1] | [0, 1]) {
            return None;
        }
        let roll = sample(seed, LIBRARY_LAYOUT, access.x, access.y);
        let half_width = 8 + ((roll >> 1) % 3) as i32;
        let front = 9 + ((roll >> 6) % 4) as i32;
        let back = front + 16 + ((roll >> 9) % 5) as i32;
        let mut site = Self {
            id: access,
            access,
            staff_entrance: access,
            staff_door: access,
            service_door: access,
            washroom_door: access,
            meeting_entrance: None,
            meeting_door: None,
            min: access,
            max: access,
            forward,
            mirror: if roll & 1 == 0 { 1 } else { -1 },
            half_width,
            front,
            back,
            service_wall: 2 + ((roll >> 14) & 1) as i32,
            divided_at: back - 5 - ((roll >> 15) % 3) as i32,
            upper: None,
            recreation: None,
            park_fieldhouse: false,
            fitted_washroom: true,
        };
        site.id = site.world(0, front);
        site.staff_entrance = site.world(-5, back);
        site.staff_door = site.world(-4, site.divided_at);
        site.service_door = site.world(site.service_wall + 2, site.divided_at);
        site.washroom_door = site.world(2 - site.half_width, site.divided_at - 4);
        if (roll >> 23) % 100 < 44 && site.divided_at - front >= MIN_MEETING_WING_DEPTH {
            site.meeting_entrance = Some(site.world(half_width, front + 3));
            site.meeting_door = Some(site.world(site.service_wall, front + 3));
            site.washroom_door = site.world(site.service_wall, site.divided_at - 4);
        }
        let half = site.grounds_half_width();
        let a = site.world(-half, 1);
        let b = site.world(half, back + 4);
        site.min = Point::new(a.x.min(b.x), a.y.min(b.y));
        let last = Point::new(a.x.max(b.x), a.y.max(b.y));
        site.max = Point::new(last.x + 1, last.y + 1);
        (site.min.in_bounds() && last.in_bounds()).then_some(site)
    }

    pub fn tile(self, point: Point) -> Option<CivicTile> {
        use CivicTile::{Door, Lawn, Path, Planting, Wall};

        if point.x < self.min.x
            || point.x >= self.max.x
            || point.y < self.min.y
            || point.y >= self.max.y
        {
            return None;
        }
        let (x, y) = self.local(point);
        if (self.front..=self.back).contains(&y) && x.abs() <= self.half_width {
            return Some(
                if [
                    self.id,
                    self.staff_entrance,
                    self.staff_door,
                    self.service_door,
                    self.washroom_door,
                ]
                .contains(&point)
                    || self.meeting_entrance == Some(point)
                    || self.meeting_door == Some(point)
                    || self.recreation_door(x, y)
                {
                    Door
                } else {
                    self.interior(x, y).map_or(Wall, CivicTile::Room)
                },
            );
        }
        if self.park_fieldhouse {
            return (self.park_front_surface(x, y).is_some()).then_some(Path);
        }
        // A narrow mouth fits beside the existing shoulder. It opens onto the
        // entrance walk and branches around the staff side of the library.
        let walk_half_width = i32::from(y > 2);
        if y < self.front && x.abs() <= walk_half_width {
            return Some(Path);
        }
        let first = self.front - 5;
        let last = self.back + 4;
        let corner = (y - first).min(last - y);
        if corner < 0 || x.abs() > self.grounds_half_width() - (2 - corner).max(0) {
            return None;
        }
        if self.staff_walk(x, y) || self.meeting_walk(x, y) {
            Some(Path)
        } else if (first + 1..=first + 2).contains(&y) && (4..=6).contains(&x.abs()) {
            Some(Planting)
        } else {
            Some(Lawn)
        }
    }

    pub fn tiles(self) -> impl Iterator<Item = (Point, CivicTile)> {
        (self.min.y..self.max.y).flat_map(move |y| {
            (self.min.x..self.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.tile(point).map(|role| (point, role))
            })
        })
    }

    /// Add an upper reading floor when its stair and approaches fit the finished grade plan.
    pub fn fit_upper(mut self, seed: u64) -> Self {
        if self.upper.is_none() {
            self.upper = upper::fit(self, seed);
        }
        self
    }

    pub const fn has_upper(self) -> bool {
        self.upper.is_some()
    }

    pub fn blocks_ground(self, point: Point) -> bool {
        if self.park_fieldhouse {
            let (x, y) = self.local(point);
            if x.abs() == 2 && y == self.front - 1 {
                return true;
            }
        }
        if self
            .upper
            .is_some_and(|upper| upper.flight.treads.contains(&point))
        {
            return true;
        }
        match self.tile(point) {
            Some(CivicTile::Planting) => true,
            Some(CivicTile::Room(room)) => {
                let (x, y) = self.local(point);
                self.furnishing(x, y, room).is_some()
            }
            _ => false,
        }
    }

    pub fn plan(self) -> BuildingPlan {
        let mut tiles = Vec::new();
        let mut room_tiles = Vec::new();
        let mut props = Vec::new();
        let mut cells = Vec::new();
        for (point, role) in self.tiles().filter(|(_, role)| role.is_building()) {
            let kind = match role {
                CivicTile::Door => {
                    room_tiles.push((point, RoomKind::Circulation));
                    FloorCellKind::Door
                }
                CivicTile::Room(room) => {
                    room_tiles.push((point, room));
                    let (x, y) = self.local(point);
                    if let Some((role, front)) = self.furnishing(x, y, room) {
                        props.push(PropSlot {
                            point,
                            role,
                            facing: self.facing(front),
                        });
                    }
                    FloorCellKind::Room(room)
                }
                _ => FloorCellKind::Wall,
            };
            tiles.push(point);
            let kind = if self
                .upper
                .is_some_and(|upper| upper.flight.treads.contains(&point))
            {
                FloorCellKind::Opening
            } else {
                kind
            };
            cells.push(FloorCell { point, kind });
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        props.sort_unstable_by_key(|prop| prop.point);
        let mut floors = vec![FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props: props.clone(),
        }];
        let mut stairs = Vec::new();
        if let Some(upper) = self.upper
            && let Some(upper_floor) = upper.floor(self)
        {
            floors.push(upper_floor);
            stairs.push(upper.flight);
        }
        BuildingPlan {
            id: self.id,
            kind: BuildingKind::Civic,
            storeys: floors.len() as u8,
            door: self.id,
            supply: self.recreation().map_or_else(
                || self.world(self.service_wall + 2, self.divided_at + 1),
                |facility| facility.cart_contact,
            ),
            tiles,
            room_tiles,
            props,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.id,
                floors,
                stairs,
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        }
    }

    fn grounds_half_width(self) -> i32 {
        self.half_width + 5
    }

    fn staff_walk(self, x: i32, y: i32) -> bool {
        let outer = -self.half_width - 2;
        ((self.front - 3..=self.front - 2).contains(&y) && (outer..=0).contains(&x))
            || ((outer..=outer + 1).contains(&x) && (self.front - 3..=self.back + 3).contains(&y))
            || ((self.back + 2..=self.back + 3).contains(&y) && (outer..=-5).contains(&x))
            || (y == self.back + 1 && x == -5)
    }

    fn meeting_walk(self, x: i32, y: i32) -> bool {
        let side = self.half_width + 1;
        self.meeting_entrance.is_some()
            && (((self.front - 3..=self.front - 2).contains(&y) && (0..=side + 1).contains(&x))
                || ((side..=side + 1).contains(&x)
                    && (self.front - 3..=self.front + 3).contains(&y)))
    }

    fn interior(self, x: i32, y: i32) -> Option<RoomKind> {
        use RoomKind::{Bath, Circulation, Meeting, Reading, Service, Staff};

        if self.recreation.is_some() {
            return self.recreation_room(x, y).map(RecreationZone::room);
        }
        if x.abs() == self.half_width || y == self.front || y == self.back || y == self.divided_at {
            return None;
        }
        if y > self.divided_at {
            return match x.cmp(&self.service_wall) {
                std::cmp::Ordering::Less => Some(Staff),
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(Service),
            };
        }
        if self.meeting_entrance.is_some() {
            let washroom_wall = self.service_wall - 4;
            if (washroom_wall..self.service_wall).contains(&x)
                && (self.divided_at - 5..=self.divided_at - 2).contains(&y)
            {
                return (x > washroom_wall
                    && (self.divided_at - 4..=self.divided_at - 3).contains(&y))
                .then_some(Bath);
            }
        } else {
            let washroom_wall = 3 - self.half_width;
            if y >= self.divided_at - 4 && x <= washroom_wall {
                return (y > self.divided_at - 4 && x < washroom_wall).then_some(Bath);
            }
        }
        // The last public row stays a through route to the service door.
        // A wall in front of it closes the wing off from the public corridor.
        if self.meeting_door.is_some()
            && ((x == self.service_wall && y <= self.divided_at - 2)
                || (x > self.service_wall && y == self.divided_at - 2))
        {
            return None;
        }
        if y >= self.divided_at - 2 || (x.abs() <= 1 && y == self.front + 1) {
            return Some(Circulation);
        }
        if x == self.service_wall {
            return (self.front + 3..=self.front + 4)
                .contains(&y)
                .then_some(Circulation);
        }
        Some(if x < self.service_wall {
            Reading
        } else {
            Meeting
        })
    }

    fn furnishing(self, x: i32, y: i32, room: RoomKind) -> Option<(PropRole, [i32; 2])> {
        use PropRole::{Chair, Counter, Lamp, Shelf};
        if self.recreation.is_some() {
            return self.recreation_furnishing(x, y);
        }

        match room {
            RoomKind::Reading | RoomKind::Meeting => {
                let candidate = match room {
                    RoomKind::Reading => self.reading_furnishing(x, y),
                    _ => self.meeting_furnishing(x, y),
                }?;
                // Keep both sides of the thresholds clear, including the
                // meeting suite's exterior entrance and washroom door.
                let at_threshold = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .any(|(dx, dy)| self.tile(self.world(x + dx, y + dy)) == Some(CivicTile::Door));
                return (!at_threshold).then_some(candidate);
            }
            RoomKind::Staff => match (x, y - self.divided_at) {
                (-2, 2) => Some(Counter),
                (-3, 2) => Some(Chair),
                (0, 3) => Some(Lamp),
                (x, 1) if x == 1 - self.half_width => Some(Shelf),
                _ => None,
            },
            RoomKind::Bath => {
                let (sink_x, back) = if self.meeting_entrance.is_some() {
                    (self.service_wall - 3, self.divided_at - 3)
                } else {
                    (1 - self.half_width, self.divided_at - 1)
                };
                match (x - sink_x, y == back) {
                    (0, true) => Some(Counter),
                    (1, true) => Some(if self.fitted_washroom { Shelf } else { Chair }),
                    _ => None,
                }
            }
            RoomKind::Service => (y == self.back - 2
                && (x == self.service_wall + 1 || x == self.half_width - 1))
                .then_some(Shelf),
            _ => None,
        }
        .map(|role| (role, [0, -1]))
    }

    fn reading_furnishing(self, x: i32, y: i32) -> Option<(PropRole, [i32; 2])> {
        use PropRole::{Chair, Counter, Shelf, Table};

        let depth = self.divided_at - self.front;
        let row = y - self.front;
        let has_wing = self.meeting_entrance.is_some();
        let aisle = if has_wing { self.service_wall - 5 } else { -1 };
        // The front vestibule and washroom carve into the reading rectangle.
        // Keep more free floor in the smallest plates by ending one stack early
        // and furnishing only the front reading desk.
        let width = self.half_width + self.service_wall - 1;
        let washroom_mask = if has_wing { 12 } else { 6 };
        let ample = width * (depth - 3) - 3 - washroom_mask >= 50;
        // Reading desks at the ends of the stacks leave a free cross aisle
        // into each run. The wing uses the wider route around its washroom.
        let desk = (aisle - 2).min(-4);
        let desk_row = row == 2 || (ample && row == depth - 3);
        if desk_row && x == desk {
            return Some((Table, [0, -1]));
        }
        if desk_row && x == desk + 1 {
            return Some((Chair, [-1, 0]));
        }
        if (x, row) == (-1, 2) {
            return Some((Counter, [0, -1]));
        }

        let wall_bank = 1 - self.half_width;
        if x == wall_bank && (2..=depth - 3).contains(&row) {
            return Some((Shelf, [1, 0]));
        }
        let first_bank = wall_bank + 3;
        let next_bank = (first_bank + 3).min(aisle - 1);
        let bank = x == first_bank
            || (x == next_bank && next_bank - first_bank >= 2 && (ample || row == 3));
        let cross_aisle = depth >= 13 && row == (depth - 2) / 2;
        (bank && !cross_aisle && (3..=depth - 5).contains(&row)).then_some((Shelf, [1, 0]))
    }

    fn meeting_furnishing(self, x: i32, y: i32) -> Option<(PropRole, [i32; 2])> {
        use PropRole::{Chair, Lamp, Table};

        let room_width = self.half_width - self.service_wall - 1;
        let depth = self.divided_at - self.front;
        let across = x - self.service_wall;
        let row = y - self.front;
        if (across, row) == (room_width, 1) {
            return Some((Lamp, [0, -1]));
        }
        // Leave perimeter aisles on both sides of each table. Deeper rooms
        // fit a second group with a clear cross aisle between the two.
        if across <= 1 || across >= room_width {
            return None;
        }
        let center = (room_width + 1) / 2;
        let table_row = if depth >= 13 && row >= 8 { 9 } else { 5 };
        match (across - center, row - table_row) {
            (0, 0) => Some((Table, [0, -1])),
            (-1, 0) => Some((Chair, [1, 0])),
            (1, 0) => Some((Chair, [-1, 0])),
            (0, -1) => Some((Chair, [0, 1])),
            (0, 1) => Some((Chair, [0, -1])),
            _ => None,
        }
    }

    fn facing(self, [across, inward]: [i32; 2]) -> u8 {
        let [fx, fy] = self.forward;
        let across = across * self.mirror;
        crate::geom::facing_from_delta(across * fy + inward * fx, inward * fy - across * fx)
            .unwrap_or(0)
    }

    fn local(self, point: Point) -> (i32, i32) {
        let dx = point.x - self.access.x;
        let dy = point.y - self.access.y;
        let [fx, fy] = self.forward;
        ((dx * fy - dy * fx) * self.mirror, dx * fx + dy * fy)
    }

    fn world(self, x: i32, y: i32) -> Point {
        let [fx, fy] = self.forward;
        let across = x * self.mirror;
        Point::new(
            self.access.x + across * fy + y * fx,
            self.access.y - across * fx + y * fy,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::storeys::StoreyPosition;

    use super::*;

    #[test]
    fn library_furniture_scales_without_blocking_aisles_or_door_landings() {
        const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
        let mut reading_shelf_counts = BTreeSet::new();
        let mut meeting_group_counts = BTreeSet::new();
        for seed in 0..96 {
            for forward in DIRECTIONS {
                let site = CivicSite::new(seed, Point::new(-73, 209), forward).unwrap();
                let plan = site.plan();
                let storeys = plan.resolved_storeys.unwrap();
                let floor = storeys.floor(0).unwrap();
                let at = |point| StoreyPosition { point, level: 0 };
                let reachable = storeys.reachable_cells(at(site.id), |_| true);
                let occupied: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
                assert_eq!(occupied.len(), floor.props.len());
                let mut open_reading = 0;
                for cell in &floor.cells {
                    let furnished = occupied.contains(&cell.point);
                    assert_eq!(site.blocks_ground(cell.point), furnished);
                    if cell.kind.walkable() && !furnished {
                        assert!(reachable.contains(&at(cell.point)), "{site:?}, {cell:?}");
                        open_reading +=
                            usize::from(cell.kind == FloorCellKind::Room(RoomKind::Reading));
                    }
                }
                assert!(
                    open_reading >= 36,
                    "{site:?} has {open_reading} free reading tiles"
                );

                let mut reading_shelves = 0;
                let mut meeting_tables = 0;
                let mut meeting_chairs = 0;
                for prop in &floor.props {
                    let room = floor.cell(prop.point);
                    if !matches!(
                        room,
                        Some(FloorCellKind::Room(RoomKind::Reading | RoomKind::Meeting))
                    ) {
                        continue;
                    }
                    let nearby =
                        DIRECTIONS.map(|[dx, dy]| Point::new(prop.point.x + dx, prop.point.y + dy));
                    assert!(
                        nearby
                            .iter()
                            .all(|&point| floor.cell(point) != Some(FloorCellKind::Door))
                    );
                    if prop.role != PropRole::Table {
                        assert!(
                            nearby.iter().any(|&point| reachable.contains(&at(point))),
                            "{site:?}, {prop:?}"
                        );
                    }
                    if prop.role == PropRole::Chair {
                        let table = nearby[usize::from(prop.facing)];
                        assert!(floor.props.iter().any(|candidate| candidate.point == table
                            && candidate.role == PropRole::Table));
                    }
                    reading_shelves += usize::from(
                        room == Some(FloorCellKind::Room(RoomKind::Reading))
                            && prop.role == PropRole::Shelf,
                    );
                    if room == Some(FloorCellKind::Room(RoomKind::Meeting)) {
                        meeting_tables += usize::from(prop.role == PropRole::Table);
                        meeting_chairs += usize::from(prop.role == PropRole::Chair);
                    }
                }
                assert!(reading_shelves >= 6);
                assert!(meeting_chairs >= 3 * meeting_tables);
                reading_shelf_counts.insert(reading_shelves);
                meeting_group_counts.insert(meeting_tables);
            }
        }
        assert!(reading_shelf_counts.len() >= 6);
        assert_eq!(meeting_group_counts, BTreeSet::from([1, 2]));
    }
}
