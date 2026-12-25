//! Fit wall-backed one-cell amenities around the signed working contacts.

use std::collections::BTreeSet;

use crate::{Feature, Point, PropRole, PropSlot, RoomKind};

use super::{PrintFixture, STEPS, StreetShop};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PrintAmenityKind {
    WaitingBench,
    WritingDesk,
    FormsRack,
    Washbasin,
    Toilet,
}

const ROLES: [PrintAmenityKind; 5] = [
    PrintAmenityKind::WaitingBench,
    PrintAmenityKind::WritingDesk,
    PrintAmenityKind::FormsRack,
    PrintAmenityKind::Washbasin,
    PrintAmenityKind::Toilet,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrintAmenity {
    pub kind: PrintAmenityKind,
    pub at: Point,
    pub approach: Point,
    /// Clockwise quarter-turns from negative world y, toward positive world x.
    pub facing: u8,
}

impl PrintAmenity {
    pub(in crate::district::street_shop) fn prop(self) -> PropSlot {
        let role = match self.kind {
            PrintAmenityKind::WaitingBench | PrintAmenityKind::Toilet => PropRole::Chair,
            PrintAmenityKind::WritingDesk | PrintAmenityKind::Washbasin => PropRole::Table,
            PrintAmenityKind::FormsRack => PropRole::Shelf,
        };
        PropSlot {
            point: self.at,
            role,
            facing: self.facing,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::district::street_shop) struct AmenitySlot {
    x: i16,
    y: i16,
    facing: u8,
}

impl AmenitySlot {
    fn amenity(self, shop: StreetShop, kind: PrintAmenityKind) -> PrintAmenity {
        let at = shop.world(i32::from(self.x), i32::from(self.y));
        PrintAmenity {
            kind,
            at,
            approach: along(at, STEPS[usize::from(self.facing)], 1),
            facing: self.facing,
        }
    }
}

impl StreetShop {
    pub(in crate::district::street_shop) fn print_amenities(
        self,
    ) -> impl Iterator<Item = PrintAmenity> {
        ROLES
            .into_iter()
            .zip(self.print_amenities)
            .filter_map(move |(kind, slot)| Some(slot?.amenity(self, kind)))
    }

    pub(super) fn dress_print(mut self, fixtures: [PrintFixture; 4]) -> Self {
        let entrance = self.world(self.entrance_x, 0);
        let production = self.world(self.entrance_x, self.stock_wall);
        let bath_door = self.world(2, self.stock_wall);
        let mut reserved: BTreeSet<_> = fixtures
            .iter()
            .flat_map(|fixture| [fixture.at, fixture.approach])
            .collect();
        reserved.insert(self.receipt);
        for prop in self.fixtures() {
            if reserved.insert(prop.point) {
                reserved.insert(along(prop.point, STEPS[usize::from(prop.facing)], 1));
            }
        }
        for door in [
            Some(entrance),
            Some(production),
            self.toilet.then_some(bath_door),
        ]
        .into_iter()
        .flatten()
        {
            reserved.insert(door);
            reserved.extend(STEPS.map(|step| along(door, step, 1)));
        }
        // Keep the central three metres available for arriving visitors and staff.
        for y in 1..self.stock_wall {
            for x in self.entrance_x - 1..=self.entrance_x + 1 {
                reserved.insert(self.world(x, y));
            }
        }
        let inside = self.world(self.entrance_x, 1);
        for (index, target) in [
            self.world(1, 1),
            self.world(self.width - 2, self.stock_wall / 2),
            self.world(1, self.stock_wall - 1),
        ]
        .into_iter()
        .enumerate()
        {
            self.place_amenity(index, RoomKind::Reception, inside, target, &mut reserved);
        }
        if self.toilet {
            // Admit a usable pair together within the existing Bath divider.
            let mut bathroom = self;
            let start = self.world(2, self.stock_wall + 1);
            if bathroom.place_amenity(3, RoomKind::Bath, start, bath_door, &mut reserved)
                && bathroom.place_amenity(
                    4,
                    RoomKind::Bath,
                    start,
                    self.world(2, self.depth - 2),
                    &mut reserved,
                )
            {
                self = bathroom;
            }
        }
        self
    }

    fn place_amenity(
        &mut self,
        index: usize,
        room: RoomKind,
        start: Point,
        target: Point,
        reserved: &mut BTreeSet<Point>,
    ) -> bool {
        let before = self.room_walk(start, room);
        let mut candidates = Vec::new();
        for &at in &before {
            if reserved.contains(&at) {
                continue;
            }
            let (x, y) = self.local(at);
            let (Ok(x), Ok(y)) = (i16::try_from(x), i16::try_from(y)) else {
                continue;
            };
            for (facing, step) in STEPS.into_iter().enumerate() {
                let stand = along(at, step, 1);
                if self.feature(along(at, step, -1)) != Some(Feature::Wall)
                    || !before.contains(&stand)
                    || reserved.contains(&stand)
                {
                    continue;
                }
                let distance = target.x.abs_diff(at.x) + target.y.abs_diff(at.y);
                candidates.push((
                    distance,
                    at,
                    stand,
                    AmenitySlot {
                        x,
                        y,
                        facing: facing as u8,
                    },
                ));
            }
        }
        candidates.sort_unstable_by_key(|&(distance, at, _, slot)| (distance, at, slot.facing));
        for (_, at, stand, slot) in candidates {
            let mut trial = *self;
            trial.print_amenities[index] = Some(slot);
            let after = trial.room_walk(start, room);
            if before.len() != after.len() + 1 || !after.contains(&stand) {
                continue;
            }
            reserved.extend([at, stand]);
            *self = trial;
            return true;
        }
        false
    }
}

fn along(p: Point, (dx, dy): (i32, i32), count: i32) -> Point {
    Point::new(p.x + dx * count, p.y + dy * count)
}
