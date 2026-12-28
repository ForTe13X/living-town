//! Room and furnishing briefs for the two parts of a mixed-use building.
//! Positions are preferences. Only fittings accepted by circulation grant uses.
use super::*;
use NonGridBuildingRole as Role;
use NonGridFixtureKind::*;

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub kind: NonGridFixtureKind,
    pub target: Local,
    pub ordinal: usize,
}

#[derive(Clone)]
pub(super) struct Program {
    pub prioritize_enclosure: bool,
    pub hall: RoomKind,
    pub wing: Option<RoomKind>,
    pub requests: Vec<Request>,
}

impl Program {
    pub fn count(&self, k: NonGridFixtureKind) -> usize {
        self.requests.iter().filter(|a| a.kind == k).count()
    }

    pub fn wash_fittings(&self) -> usize {
        self.count(Toilet) + self.count(Vanity) + self.count(Shower)
    }

    pub fn destination(&self, request: &Request) -> RoomKind {
        let k = request.kind;
        if matches!(k, Toilet | Vanity | Shower) {
            return RoomKind::Bath;
        }
        if let Some(room) = self.wing {
            use RoomKind::*;
            let belongs = match room {
                Rest | Ward | Examination => k == Bed,
                Kitchen => {
                    matches!(k, Stove | Fridge)
                        || (k == Workstation && (self.hall != Reception || request.ordinal > 0))
                }
                Storage => matches!(k, RetailShelf | Fridge),
                Service if self.hall == Meeting => matches!(
                    k,
                    Workstation | RetailShelf | EntertainmentSeat | ArcadeCabinet
                ),
                Service => {
                    matches!(k, Workstation | Fridge)
                        && !(self.hall == Retail && k == Workstation && request.ordinal == 0)
                }
                Staff => k == Workstation && (self.hall != Workshop || request.ordinal == 0),
                Living => k == EntertainmentSeat,
                Reading => k == BookshopShelf,
                _ => false,
            };
            if belongs {
                return room;
            }
        }
        self.hall
    }

    pub fn new(b: &NonGridBuilding, upper: bool, shell: FloorRect) -> Self {
        use Role::*;
        use RoomKind::*;
        let role = b.role();
        let domestic = matches!(
            role.use_on_floor(i8::from(upper)),
            ResidentialHouse | ApartmentBlock
        );
        let (hall, wing) = if domestic {
            (Living, Some(Rest))
        } else {
            match role {
                GroceryShop => (Retail, Some(Service)),
                DinerCafe => (Living, Some(Kitchen)),
                BarLounge => (Living, Some(Service)),
                CinemaEntertainment => (Meeting, Some(if upper { Living } else { Service })),
                WorkshopIndustrial => (Workshop, Some(if upper { Staff } else { Storage })),
                WarehouseDepot => (Storage, Some(Staff)),
                CivicHall => (Meeting, Some(Reading)),
                ClinicApothecary if upper => (Nursing, Some(Ward)),
                ClinicApothecary => (Retail, Some(Examination)),
                HotelLodging if upper => (Circulation, Some(Rest)),
                HotelLodging if b.storeys <= 1 => (Reception, Some(Rest)),
                HotelLodging => (Reception, Some(Kitchen)),
                ResidentialHouse | ApartmentBlock => unreachable!(),
            }
        };
        let mut result = Self {
            prioritize_enclosure: false,
            hall,
            wing,
            requests: vec![],
        };
        let [w, d] = shell.size();
        let [cx, cz] = shell.center();
        let mut add = |kind, x: i32, z: i32| {
            let ordinal = result.count(kind);
            result.requests.push(Request {
                kind,
                target: [cx + x * w / 200, cz + z * d / 200],
                ordinal,
            });
        };
        if !(upper && role == WarehouseDepot) {
            add(Toilet, 75, 72);
            add(Vanity, 45, 75);
        }
        if domestic {
            add(Shower, 78, 42);
            add(Stove, -72, 68);
            add(Fridge, -42, 72);
            add(DiningSeat, -35, -10);
            add(DiningSeat, 15, -10);
            add(Bed, -68, 25);
            if upper || b.storeys <= 1 || role == ApartmentBlock {
                add(Bed, -16, 5);
            }
            if upper && role == ApartmentBlock {
                add(Bed, 36, -15);
                add(Toilet, 30, 65);
                add(Vanity, 10, 65);
            }
            add(BookshopShelf, -72, -45);
            return result;
        }
        match role {
            GroceryShop => {
                for x in [-70, -30, 10, 50, -50] {
                    add(RetailShelf, x, -20);
                }
                add(Fridge, -60, 45);
                add(Workstation, -15, -65);
                add(Workstation, 25, -65);
            }
            DinerCafe => {
                for (x, z) in [(-60, -35), (-20, -35), (25, -35), (-55, 15), (15, 15)] {
                    add(DiningSeat, x, z);
                }
                add(Stove, -70, 70);
                add(Fridge, -40, 70);
                add(Workstation, -10, 65);
                add(Workstation, 20, 65);
                add(EntertainmentSeat, 65, -25);
            }
            BarLounge => {
                for (x, z) in [(-55, -30), (-15, -30), (30, -30), (-50, 15)] {
                    add(DiningSeat, x, z);
                }
                add(Workstation, -70, 65);
                add(Workstation, -40, 65);
                add(Fridge, -15, 70);
                add(StageSeat, 10, 25);
                add(StageSeat, 45, 25);
                add(ArcadeCabinet, 65, -5);
                add(ArcadeCabinet, 65, -45);
                add(EntertainmentSeat, -75, -60);
            }
            CinemaEntertainment if upper => {
                for x in [-50, -10, 30] {
                    add(StageSeat, x, 25);
                }
                add(EntertainmentSeat, 0, -35);
            }
            CinemaEntertainment => {
                for z in [10, 45] {
                    for x in [-55, -15, 25] {
                        add(StageSeat, x, z);
                    }
                }
                for sign in [-1, 1] {
                    add(ArcadeCabinet, sign * 65, -40);
                    add(EntertainmentSeat, sign * 30, -55);
                }
                add(RetailShelf, -75, -10);
                add(Workstation, -10, -75);
                add(Toilet, 75, 45);
            }
            WorkshopIndustrial if upper => {
                for x in [-55, 0, 45] {
                    add(Workstation, x, 0);
                }
            }
            WorkshopIndustrial => {
                for (x, z) in [(-65, -20), (-20, -20), (25, -20), (-55, 35), (5, 35)] {
                    add(Workstation, x, z);
                }
                add(RetailShelf, -75, 72);
                add(RetailShelf, -40, 72);
                add(Shower, 75, 45);
            }
            WarehouseDepot if upper => {
                for x in [-55, 0, 45] {
                    add(RetailShelf, x, 15);
                }
                add(Workstation, -40, -45);
            }
            WarehouseDepot => {
                for z in [-30, 25] {
                    for x in [-70, -30, 15] {
                        add(RetailShelf, x, z);
                    }
                }
                add(Workstation, -55, 72);
                add(Workstation, -10, 72);
            }
            CivicHall if upper => {
                add(BookshopShelf, -55, 35);
                add(BookshopShelf, 0, 35);
                add(Workstation, -35, -30);
                add(Workstation, 25, -30);
            }
            CivicHall => {
                for x in [-70, -30, 15] {
                    add(BookshopShelf, x, 55);
                }
                for x in [-55, 0, 45] {
                    add(Workstation, x, -45);
                }
                add(EntertainmentSeat, -40, 5);
                add(EntertainmentSeat, 10, 5);
                add(StageSeat, -15, 25);
                add(StageSeat, 35, 25);
                add(Toilet, 75, 45);
            }
            ClinicApothecary if upper => {
                for x in [-55, 0, 45] {
                    add(Bed, x, 25);
                }
                add(Workstation, -35, -45);
            }
            ClinicApothecary => {
                add(RetailShelf, -70, -35);
                add(RetailShelf, -35, -35);
                add(Fridge, -70, 45);
                add(Workstation, -15, -55);
                add(Workstation, 25, -35);
                add(Bed, -35, 35);
                add(Bed, 15, 35);
            }
            HotelLodging if upper => {
                for x in [-65, -5, 50] {
                    add(Bed, x, 20);
                }
                add(Toilet, 15, 75);
                add(Vanity, -20, 75);
                add(Shower, 75, 45);
            }
            HotelLodging => {
                add(Workstation, -55, -55);
                add(Workstation, -15, -55);
                add(DiningSeat, -55, 15);
                add(DiningSeat, -10, 15);
                add(EntertainmentSeat, 35, 15);
                add(Stove, -70, 70);
                add(Fridge, -40, 70);
                add(Toilet, 75, 45);
                if b.storeys <= 1 {
                    add(Bed, 25, -25);
                    add(Shower, 50, 45);
                }
            }
            ResidentialHouse | ApartmentBlock => unreachable!(),
        }
        result
    }
}
