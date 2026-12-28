//! The grade program fits distinct tenants around a shared public concourse.
//! All coordinates are original facade-relative design dimensions.
use super::{DRESS, KITCHEN_SERVICE_THRESHOLD, Plate, REAR_SERVICE_THRESHOLD, p};
use crate::hotel::HotelSpace;
use crate::{Point, PropRole, sample};

impl Plate {
    fn public_bath(&self) -> bool {
        crate::regional::fitted_public_washrooms(self.version)
    }
    fn bar_start(&self) -> i32 {
        6 + ((self.draw >> 9) % 7) as i32
    }
    pub(super) fn commercial_space(&self, at: Point) -> HotelSpace {
        use HotelSpace::*;
        let (x, y) = (at.x, at.y);
        let bar_depth = (self.bar_start()..self.bar_start() + 5).contains(&y);
        if (47..53).contains(&x) && bar_depth {
            return Bar;
        }
        if (17..23).contains(&x) && bar_depth {
            return Lobby;
        }
        if (23..53).contains(&x) && y < 22 && !(y == 21 && x < 28) {
            return Lobby;
        }
        if (53..73).contains(&x) && y < 20 || (x, y) == (73, 9) {
            return Dining;
        }
        if (57..71).contains(&x) && (20..25).contains(&y) || y == 25 && (57..61).contains(&x) {
            return Kitchen;
        }
        if (3..17).contains(&x) && (24..36).contains(&y) {
            return Storage;
        }
        if (3..15).contains(&x) && (3..13).contains(&y)
            || (56..59).contains(&x) && (30..33).contains(&y)
        {
            return Staff;
        }
        if (27..37).contains(&x) && (26..34).contains(&y) {
            return Lounge;
        }
        if self.public_bath() && (23..27).contains(&x) && (26..30).contains(&y) {
            return Bath { index: 0 };
        }
        Hall
    }
    pub(super) fn commercial_connection(
        &self,
        a: Point,
        b: Point,
        room: HotelSpace,
        neighbor: Option<HotelSpace>,
    ) -> bool {
        let hall_group = |q: Point| {
            if q.x < 23 && (14..31).contains(&q.y) {
                1
            } else if q.x >= 52 && q.y >= 25 {
                2
            } else {
                0
            }
        };
        if room == HotelSpace::Hall && neighbor == Some(HotelSpace::Hall) {
            return hall_group(a) == hall_group(b);
        }
        // An unobstructed arch between the lounge bar and the restaurant.
        if a.y == b.y
            && a.x.min(b.x) == 52
            && (self.bar_start() + 2..self.bar_start() + 4).contains(&a.y)
        {
            return true;
        }
        neighbor == Some(room)
    }
    pub(super) fn commercial_doors(&self) -> Vec<(Point, Point)> {
        let bar = self.bar_start();
        let mut doors = vec![
            (p(47, bar + 2), p(46, bar + 2)),
            (p(53, 17), p(52, 17)),
            (p(20, 30), p(20, 31)),
            (p(20, 14), p(20, 13)),
            (p(22, 20), p(23, 20)),
            (p(52, 33), p(51, 33)),
            (p(71, 25), p(71, 24)),
            (p(72, 13), p(73, 13)),
            (p(61, 20), p(61, 19)),
            KITCHEN_SERVICE_THRESHOLD,
            (p(44, 21), p(44, 22)),
            (p(47, 21), p(47, 22)),
            (p(23, 2), p(22, 2)),
            (p(10, 24), p(10, 23)),
            (p(11, 35), p(11, 36)),
            (p(14, 7), p(15, 7)),
            (p(57, 30), p(57, 29)),
            (p(32, 26), p(32, 25)),
            (p(0, 30), p(-1, 30)),
            REAR_SERVICE_THRESHOLD,
        ];
        if self.public_bath() {
            doors.push((p(25, 26), p(25, 25)));
        }
        for x in [8, 26, 27, 37, 38, 46, 47, 65] {
            doors.push((p(x, 0), p(x, -1)))
        }
        doors
    }
    pub(super) fn furnish_commercial(&self, place: &mut impl FnMut(Point, Point, PropRole)) {
        use PropRole::*;
        for x in 25..31 {
            place(p(x, 11), p(x, 10), Counter)
        }
        for y in 12..15 {
            place(p(25, y), p(26, y), Counter)
        }
        for (x, y) in [
            (30, 18),
            (46, 18),
            (30, 30),
            (34, 30),
            (27, 5),
            (43, 5),
            (34, 16),
            (40, 16),
            (28, 2),
            (43, 2),
            (40, 26),
        ] {
            place(p(x, y), p(x + 1, y), Table);
            place(p(x - 1, y), p(x, y), Chair);
            place(p(x + 1, y), p(x, y), Chair);
        }
        let bar = self.bar_start();
        for x in 47..52 {
            place(p(x, bar), p(x, bar + 1), Counter)
        }
        place(p(52, bar), p(52, bar + 1), Shelf);
        for x in 48..52 {
            place(p(x, bar + 1), p(x, bar + 2), Counter)
        }
        for x in [48, 50, 51] {
            place(p(x, bar + 3), p(x, bar + 2), Chair)
        }
        // Rows facing a lectern in the assembly hall; clusters and broad
        // service aisles in the banquet hall beyond the dining room.
        place(p(9, 14), p(9, 15), Table);
        for y in [16, 18, 20, 22] {
            for x in [3, 4, 6, 7, 9, 10, 12, 13, 15, 16] {
                place(p(x, y), p(x, y - 1), Chair);
            }
        }
        for y in [27, 34, 37] {
            for x in [54, 61, 67, 72] {
                place(p(x, y), p(x + 1, y), Table);
                place(p(x - 1, y), p(x, y), Chair);
                place(p(x + 1, y), p(x, y), Chair);
            }
        }
        for x in [56, 61, 66, 70] {
            for y in [3, 7, 12, 17] {
                let center = p(x, y);
                place(center, p(x + 1, y), Table);
                place(p(x - 1, y), center, Chair);
                place(p(x + 1, y), center, Chair);
                if sample(self.draw, DRESS, x, y) & 1 != 0 {
                    place(p(x, y - 1), center, Chair);
                    place(p(x, y + 1), center, Chair);
                }
            }
        }
        for x in [58, 59, 60, 65, 66, 67] {
            place(p(x, 22), p(x, 23), Counter)
        }
        for x in [57, 58, 68, 69] {
            place(p(x, 20), p(x, 21), Counter)
        }
        for x in [58, 59, 60] {
            place(p(x, 24), p(x, 23), Counter)
        }
        for x in 62..68 {
            place(p(x, 20), p(x, 21), Shelf)
        }
        for x in [5, 10, 14] {
            for y in 27..30 {
                place(p(x, y), p(x + 1, y), Shelf)
            }
        }
        for (x, y) in [(6, 6), (11, 9), (57, 32)] {
            place(p(x, y), p(x, y - 1), Table);
            place(p(x, y - 1), p(x, y), Chair);
        }
        // Public lobby restroom off the ground concourse (`Bath { index: 0 }`).
        if self.public_bath() {
            place(p(23, 28), p(24, 28), Counter);
            place(p(23, 29), p(24, 29), Shelf);
        }
    }
}
