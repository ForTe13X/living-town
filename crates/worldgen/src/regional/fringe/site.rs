//! A large roadside lot carrying a rotated, previously fitted detached plan.

use crate::{
    BuildingPlan, Feature, Point, PropSlot, district::BuildingLot, sample, storeys::FloorCellKind,
};

use super::compact::{CompactHouse, CompactHouseFamily};

const GROUNDS: u64 = 0x542a_8f61_d9bb_16e5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FringeTile {
    Lawn,
    Drive,
    Planting,
    Wall,
    Door,
    Floor,
}

impl FringeTile {
    pub const fn is_building(self) -> bool {
        matches!(self, Self::Wall | Self::Door | Self::Floor)
    }
}

/// A house relocated from the same municipality to an existing road shoulder.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FringeSite {
    /// The new street-facing door and building identity.
    pub id: Point,
    /// The last tile of the old public pavement at the driveway mouth.
    pub access: Point,
    /// The retired house's original entrance and building identity.
    pub donor: Point,
    pub settlement: u32,
    /// Shared centerline coordinate for the nearby group of houses.
    pub cluster: Point,
    /// Ordered endpoint IDs of the existing stitched road.
    pub road: [u32; 2],
    pub min: Point,
    /// Exclusive bounds of the whole roadside parcel.
    pub max: Point,
    /// Cardinal direction from the road into the parcel.
    pub forward: [i32; 2],
    /// A solid planting slot next to the driveway.
    pub mailbox: Point,
    house: BuildingLot,
    compact: Option<CompactHouse>,
    // Last road tile along the normal for each of five adjacent frontage columns.
    shoulder: [i32; 5],
    old_facing: i32,
    half_width: i32,
    front: i32,
    back: i32,
}

impl FringeSite {
    pub(super) fn new(
        seed: u64,
        access: Point,
        forward: [i32; 2],
        road: [u32; 2],
        cluster: Point,
        house: BuildingLot,
        shoulder: [i32; 5],
    ) -> Option<Self> {
        if !access.in_bounds() || !matches!(forward, [0, -1] | [0, 1] | [-1, 0] | [1, 0]) {
            return None;
        }
        let old = house.rect();
        let old_facing = if house.door.y == old.min.y { 1 } else { -1 };
        let roll = sample(seed, GROUNDS, access.x, access.y);
        let half_width = 16 + ((roll >> 1) % 7) as i32;
        // A diagonal shoulder can be several metres closer to the side wall
        // than to the door. Give some original parcels a deeper front garden.
        let front = 17
            + ((roll >> 8) % 31) as i32
            + if (roll >> 33).is_multiple_of(8) {
                12
            } else {
                0
            };
        let back = front + (old.max.y - old.min.y) + 8 + ((roll >> 14) % 7) as i32;
        let mut site = Self {
            id: access,
            access,
            donor: house.door,
            settlement: road[0],
            cluster,
            road,
            min: access,
            max: access,
            forward,
            mailbox: access,
            house,
            compact: None,
            shoulder,
            old_facing,
            half_width,
            front,
            back,
        };
        site.id = site.world(0, front);
        site.mailbox = site.world(2, shoulder[4] + 2);
        let a = site.world(-half_width, 1 + shoulder.into_iter().min().unwrap_or(0));
        let b = site.world(half_width, back);
        site.min = Point::new(a.x.min(b.x), a.y.min(b.y));
        let max = Point::new(a.x.max(b.x), a.y.max(b.y));
        site.max = Point::new(max.x + 1, max.y + 1);
        if !site.min.in_bounds() || !max.in_bounds() {
            return None;
        }
        Some(site)
    }

    pub(super) fn with_compact_house(mut self, seed: u64) -> Self {
        let house = CompactHouse::new(seed, self.id, self.back - self.front);
        self.compact = Some(house);
        self.compact = Some(
            house.with_kitchen_exit(seed, self.id, self.forward, |point| {
                self.tile(point) == Some(FringeTile::Lawn)
            }),
        );
        self
    }

    /// A compact replacement program, when enabled by the regional generator version.
    pub fn compact_family(self) -> Option<CompactHouseFamily> {
        self.compact.map(|house| house.family)
    }

    /// Optional kitchen-to-yard door, separate from the address and front entrance.
    pub fn kitchen_yard_door(self) -> Option<Point> {
        self.compact?
            .kitchen_exit(self.id, self.forward)
            .map(|(door, _)| door)
    }

    /// The exterior lawn tile at the kitchen door, directly opposite its clear work aisle.
    pub fn kitchen_yard_approach(self) -> Option<Point> {
        self.compact?
            .kitchen_exit(self.id, self.forward)
            .map(|(_, lawn)| lawn)
    }

    pub fn tile(self, point: Point) -> Option<FringeTile> {
        use FringeTile::{Door, Drive, Floor, Lawn, Planting, Wall};

        if !(self.min.x..self.max.x).contains(&point.x)
            || !(self.min.y..self.max.y).contains(&point.y)
        {
            return None;
        }
        let (x, y) = self.local(point);
        if let Some(compact) = self.compact {
            if let Some(cell) = compact.ground_cell(x, y - self.front) {
                return Some(match cell {
                    FloorCellKind::Wall => Wall,
                    FloorCellKind::Door => Door,
                    FloorCellKind::Room(_) | FloorCellKind::Opening => Floor,
                });
            }
        } else {
            let donor = self.donor_point(x, y);
            if self.house.contains(donor) {
                return Some(match self.house.feature(donor) {
                    Some(Feature::Wall) => Wall,
                    Some(Feature::Door) => Door,
                    _ => Floor,
                });
            }
        }
        if x.abs() <= 1 && y > self.shoulder[(x + 2) as usize] && y < self.front {
            return Some(Drive);
        }
        if point == self.mailbox {
            return Some(Planting);
        }
        // Leave the uncut road verge outside the drive and taper the mown
        // frontage into the wider garden. The rear corners are clipped.
        let front_edge = 4 + (x.abs() + 1) / 2;
        let rear = self.back - y;
        if y < front_edge || rear < 0 || x.abs() > self.half_width - (2 - rear).max(0) {
            return None;
        }
        if (self.half_width - 5..=self.half_width - 3).contains(&x.abs())
            && (y == self.front + 2 || (self.back - 4..=self.back - 3).contains(&y))
        {
            Some(Planting)
        } else {
            Some(Lawn)
        }
    }

    /// First private pavement tile in each column bordering existing public road.
    pub fn is_drive_mouth(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        x.abs() <= 1 && y == self.shoulder[(x + 2) as usize] + 1
    }

    pub fn tiles(self) -> impl Iterator<Item = (Point, FringeTile)> {
        (self.min.y..self.max.y).flat_map(move |y| {
            (self.min.x..self.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.tile(point).map(|role| (point, role))
            })
        })
    }

    pub fn donor_bounds(self) -> (Point, Point) {
        let rect = self.house.rect();
        (rect.min, rect.max)
    }

    pub fn donor_tiles(self) -> impl Iterator<Item = Point> {
        let (min, max) = self.donor_bounds();
        (min.y..max.y).flat_map(move |y| {
            (min.x..max.x)
                .map(move |x| Point::new(x, y))
                .filter(move |&point| self.owns_donor(point))
        })
    }

    pub(super) fn owns_donor(self, point: Point) -> bool {
        self.house.contains(point)
    }

    pub fn plan(self) -> BuildingPlan {
        if let Some(compact) = self.compact {
            return compact.plan(self.id, self.forward);
        }
        let mut plan = self.house.plan();
        let relocate = |point| self.relocate(point);
        plan.id = self.id;
        plan.door = self.id;
        plan.supply = relocate(plan.supply);
        for point in &mut plan.tiles {
            *point = relocate(*point);
        }
        plan.tiles.sort_unstable_by_key(|point| (point.y, point.x));
        for (point, _) in &mut plan.room_tiles {
            *point = relocate(*point);
        }
        plan.room_tiles
            .sort_unstable_by_key(|(point, _)| (point.y, point.x));
        for prop in &mut plan.props {
            self.relocate_prop(prop);
        }
        for dwelling in &mut plan.dwellings {
            dwelling.entrance.point = relocate(dwelling.entrance.point);
            for point in &mut dwelling.cells {
                *point = relocate(*point);
            }
            dwelling.cells.sort_unstable();
        }
        if let Some(storeys) = &mut plan.resolved_storeys {
            storeys.id = self.id;
            for floor in &mut storeys.floors {
                for cell in &mut floor.cells {
                    cell.point = relocate(cell.point);
                }
                floor.cells.sort_unstable_by_key(|cell| cell.point);
                for prop in &mut floor.props {
                    self.relocate_prop(prop);
                }
            }
            for stairs in &mut storeys.stairs {
                stairs.lower.point = relocate(stairs.lower.point);
                stairs.upper.point = relocate(stairs.upper.point);
                stairs.treads = stairs.treads.map(relocate);
            }
        }
        plan
    }

    fn relocate(self, point: Point) -> Point {
        let x = (point.x - self.donor.x) * self.old_facing;
        let y = (point.y - self.donor.y) * self.old_facing;
        self.world(x, self.front + y)
    }

    fn relocate_prop(self, prop: &mut PropSlot) {
        const FACINGS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let (dx, dy) = FACINGS[usize::from(prop.facing) & 3];
        let orientation = self.relocate(Point::new(self.donor.x + dx, self.donor.y + dy));
        let direction = (orientation.x - self.id.x, orientation.y - self.id.y);
        prop.point = self.relocate(prop.point);
        prop.facing = FACINGS
            .iter()
            .position(|&facing| facing == direction)
            .unwrap_or(0) as u8;
    }

    fn donor_point(self, x: i32, y: i32) -> Point {
        Point::new(
            self.donor.x + x * self.old_facing,
            self.donor.y + (y - self.front) * self.old_facing,
        )
    }

    fn local(self, point: Point) -> (i32, i32) {
        let dx = point.x - self.access.x;
        let dy = point.y - self.access.y;
        let [fx, fy] = self.forward;
        (dx * fy - dy * fx, dx * fx + dy * fy)
    }

    fn world(self, x: i32, y: i32) -> Point {
        let [fx, fy] = self.forward;
        Point::new(
            self.access.x + x * fy + y * fx,
            self.access.y - x * fx + y * fy,
        )
    }
}
