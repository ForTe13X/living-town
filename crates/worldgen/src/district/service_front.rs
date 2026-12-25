//! Non-sales premises with an independent street entrance and an open side court.
use super::{BuildingKind, BuildingLot, LotProgram, Point, Rect, StreetShop};
use crate::OutpostKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CommercialUse {
    ReceivingDepot,
    ServiceOffice,
}

impl BuildingLot {
    pub(crate) fn with_office_staff_door(self, door: Point) -> Self {
        let Some(LotProgram::StreetShop(shop)) = self.program else {
            return self;
        };
        Self {
            program: Some(LotProgram::StreetShop(shop.with_staff_door(door))),
            ..self
        }
    }

    pub(crate) fn service_front(self, use_: CommercialUse) -> Option<(Self, Rect)> {
        if self.kind != BuildingKind::House || !self.may_become_frontage_yard() {
            return None;
        }
        // Split the previously admitted rectangle. Keep the entrance on the
        // same public approach and use the wider shoulder for the open court.
        let old = self.body;
        let mut body = old;
        let left = self.door.x - old.min.x;
        let right = old.max.x - 1 - self.door.x;
        let width = (left.max(right) - 3).clamp(0, 8);
        if width < 3 {
            return None;
        }
        let mut court = old;
        if left > right {
            body.min.x += width;
            court.max.x = body.min.x;
        } else {
            body.max.x -= width;
            court.min.x = body.max.x;
        }
        let depth = old.max.y - old.min.y;
        let service = Point::new(self.door.x, self.door.y + self.facing * (depth - 3));
        let mut lot = Self {
            body,
            wing: None,
            service,
            storeys: 1,
            program: None,
            kind: match use_ {
                CommercialUse::ReceivingDepot => BuildingKind::Outpost(OutpostKind::Storehouse),
                CommercialUse::ServiceOffice => BuildingKind::Civic,
            },
            ..self
        };
        lot.program = Some(LotProgram::StreetShop(
            StreetShop::fit(lot)?.for_service(use_),
        ));
        Some((lot, court))
    }
}
