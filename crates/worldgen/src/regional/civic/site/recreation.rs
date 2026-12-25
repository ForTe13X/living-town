//! A fieldhouse fits distinct public, play and equipment routes onto civic grounds.
use super::CivicSite;
use crate::{Point, PropRole, RoomKind, sample};

const SITING: u64 = 0x70bc_78a1;
const WING_WALL: i32 = 3;
const LOBBY_WALL: i32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RecreationTier {
    Compact,
    Deep,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecreationZone {
    Lobby,
    Access,
    Court,
    Clubroom,
    Changing,
    Equipment,
    Staff,
}

impl RecreationZone {
    pub(super) fn room(self) -> RoomKind {
        match self {
            Self::Lobby => RoomKind::Reception,
            Self::Access => RoomKind::Circulation,
            Self::Court | Self::Clubroom => RoomKind::Meeting,
            Self::Changing => RoomKind::Bath,
            Self::Equipment => RoomKind::Storage,
            Self::Staff => RoomKind::Staff,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecreationFixture {
    CheckIn,
    Locker,
    BallCart,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecreationFacility {
    pub tier: RecreationTier,
    pub check_in: Point,
    pub gym_door: Point,
    pub clubroom_door: Point,
    pub equipment_door: Point,
    pub ball_cart: Point,
    pub cart_contact: Point,
    /// Center of the solid end-wall tile, with the rim projecting toward the lobby.
    pub backstop_wall: Point,
    pub forward: [i32; 2],
    /// Clear gym width and depth in metres, including runoff at the painted edges.
    pub room_size: [i32; 2],
}

impl CivicSite {
    pub(in crate::regional) fn fit_recreation(mut self, seed: u64) -> Self {
        if sample(seed, SITING, self.id.x, self.id.y) % 100 >= 31 {
            return self;
        }
        let depth = self.back - self.front;
        let tier = if self.half_width >= 9 && depth >= 19 {
            RecreationTier::Deep
        } else {
            RecreationTier::Compact
        };
        self.configure_recreation(tier);
        self
    }

    pub(super) fn configure_recreation(&mut self, tier: RecreationTier) {
        self.recreation = Some(tier);
        self.staff_door = self.world(-5, self.back - 3);
        self.service_door = self.world(WING_WALL, self.back - 1);
        self.washroom_door = self.world(self.half_width - 2, self.back - 5);
        self.meeting_door = None;
    }

    pub fn recreation(self) -> Option<RecreationFacility> {
        let tier = self.recreation?;
        let left = 1 - self.half_width;
        let right = WING_WALL - 1;
        Some(RecreationFacility {
            tier,
            check_in: self.world(2, self.front + 2),
            gym_door: self.world(0, self.front + LOBBY_WALL),
            clubroom_door: self.world(self.half_width - 2, self.front + 6),
            equipment_door: self.staff_door,
            ball_cart: self.world(left, self.back - 2),
            cart_contact: self.world(left + 1, self.back - 2),
            backstop_wall: self.world((left + right).div_euclid(2), self.back - 3),
            forward: self.forward,
            room_size: [right - left + 1, self.back - self.front - 8],
        })
    }

    pub fn recreation_zone_at(self, point: Point) -> Option<RecreationZone> {
        self.recreation?;
        if !matches!(self.tile(point), Some(super::CivicTile::Room(_))) {
            return None;
        }
        let (x, y) = self.local(point);
        self.recreation_room(x, y)
    }

    /// The roof volume includes the walls enclosing the practice court.
    pub fn recreation_high_bay(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        self.recreation.is_some()
            && (-self.half_width..=WING_WALL).contains(&x)
            && (self.front + LOBBY_WALL..=self.back - 3).contains(&y)
    }

    pub fn recreation_fixture_at(self, point: Point) -> Option<RecreationFixture> {
        let facility = self.recreation()?;
        let (x, y) = self.local(point);
        if point == facility.ball_cart {
            Some(RecreationFixture::BallCart)
        } else if point == facility.check_in {
            Some(RecreationFixture::CheckIn)
        } else if x == WING_WALL + 1 && matches!(self.back - y, 5 | 6) {
            Some(RecreationFixture::Locker)
        } else {
            None
        }
    }

    pub(super) fn recreation_door(self, x: i32, y: i32) -> bool {
        self.recreation.is_some()
            && ((y == self.front + LOBBY_WALL && (x == 0 || x == self.half_width - 1))
                || (x == self.half_width - 2 && y == self.front + 6))
    }

    pub(super) fn recreation_room(self, x: i32, y: i32) -> Option<RecreationZone> {
        use RecreationZone::*;
        let row = y - self.front;
        let depth = self.back - self.front;
        if x.abs() >= self.half_width || row <= 0 || row >= depth || row == LOBBY_WALL {
            return None;
        }
        if row < LOBBY_WALL {
            return Some(Lobby);
        }
        if x < WING_WALL {
            return match depth - row {
                1 | 2 => Some(Equipment),
                3 => None,
                _ => Some(Court),
            };
        }
        if x == WING_WALL {
            return None;
        }
        match depth - row {
            1 => return Some(Staff),
            2 => return (x < self.half_width - 1).then_some(Staff),
            _ if x == self.half_width - 1 => return Some(Access),
            _ => {}
        }
        if x == self.half_width - 2 || matches!(depth - row, 3 | 7) {
            return None;
        }
        Some(if depth - row > 7 { Clubroom } else { Changing })
    }

    pub(super) fn recreation_furnishing(self, x: i32, y: i32) -> Option<(PropRole, [i32; 2])> {
        use PropRole::{Chair, Counter, Shelf, Table};
        use RecreationZone::*;
        let row = y - self.front;
        let from_back = self.back - y;
        let chair = Some((Chair, [0, -1]));
        match self.recreation_room(x, y)? {
            Lobby if (x, row) == (2, 2) => Some((Counter, [0, -1])),
            Lobby if row == 2 && (2 - self.half_width..=3 - self.half_width).contains(&x) => chair,
            Clubroom if x == 4 && row == 6 => Some((Table, [1, 0])),
            Clubroom if x == 4 && row == 7 => chair,
            Changing if x == 4 && matches!(from_back, 5 | 6) => Some((Shelf, [1, 0])),
            Changing if x == 4 && from_back == 4 => Some((Counter, [1, 0])),
            Equipment if x == 1 - self.half_width && from_back == 2 => Some((Shelf, [1, 0])),
            Equipment if x == 1 && from_back == 2 => Some((Shelf, [0, 1])),
            Staff if x == 4 && from_back == 2 => Some((Counter, [1, 0])),
            _ => None,
        }
    }
}
