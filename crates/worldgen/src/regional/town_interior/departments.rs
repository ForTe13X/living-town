//! Room-sized programmes. Resolve each department from the actual use
//! of this storey and the enclosed room before allocating any equipment.
use super::*;
mod banks;
use NonGridBuildingRole as Role;
use NonGridFixtureKind as F;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TownDepartment {
    LivingRoom,
    Bedroom,
    Washroom,
    GuestRoom,
    GuestLounge,
    FrontDesk,
    Dispensary,
    Examination,
    Ward,
    Nursing,
    Market,
    Receiving,
    Stores,
    Workshop,
    Dispatch,
    Kitchen,
    Dining,
    Taproom,
    Counter,
    Reading,
    Assembly,
    Auditorium,
    Foyer,
}

impl TownFloor {
    pub fn department(&self, role: Role, index: usize) -> Option<TownDepartment> {
        use RoomKind::*;
        use TownDepartment as D;
        let role = role.use_on_floor(self.start_level as i8);
        Some(match self.rooms.get(index)?.kind {
            Bath => D::Washroom,
            Circulation => D::GuestLounge,
            Reception => D::FrontDesk,
            Rest if role == Role::HotelLodging => D::GuestRoom,
            Rest => D::Bedroom,
            Examination => D::Examination,
            Ward => D::Ward,
            Nursing => D::Nursing,
            Retail if role == Role::ClinicApothecary => D::Dispensary,
            Retail => D::Market,
            Storage => D::Stores,
            Staff => D::Dispatch,
            Workshop => D::Workshop,
            Kitchen => D::Kitchen,
            Reading => D::Reading,
            Meeting if role == Role::CinemaEntertainment => D::Auditorium,
            Meeting => D::Assembly,
            Living | Service if role == Role::CinemaEntertainment => D::Foyer,
            Living if role == Role::BarLounge => D::Taproom,
            Living if role == Role::DinerCafe => D::Dining,
            Living => D::LivingRoom,
            Service if role == Role::GroceryShop => D::Receiving,
            Service => D::Counter,
        })
    }
}

/// Net floor area needed per place, including its share of aisles.
/// In tenths of a square metre to keep the plan entirely integral.
#[derive(Clone, Copy)]
struct Capacity {
    kind: F,
    area: i64,
    max: usize,
    rows: bool,
}
const fn rows(kind: F, area: i64, max: usize) -> Capacity {
    Capacity {
        kind,
        area,
        max,
        rows: true,
    }
}
const fn loose(kind: F, area: i64, max: usize) -> Capacity {
    Capacity {
        kind,
        area,
        max,
        rows: false,
    }
}
impl TownDepartment {
    fn schedule(self) -> &'static [Capacity] {
        use F::*;
        use TownDepartment::*;
        match self {
            Washroom => const { &[] },
            Bedroom => {
                const {
                    &[
                        loose(BookshopShelf, 185, 1),
                        loose(EntertainmentSeat, 210, 1),
                    ]
                }
            }
            LivingRoom => {
                const {
                    &[
                        loose(EntertainmentSeat, 300, 3),
                        loose(DiningSeat, 215, 5),
                        loose(BookshopShelf, 380, 3),
                    ]
                }
            }
            GuestRoom => {
                const {
                    &[
                        loose(EntertainmentSeat, 115, 2),
                        loose(BookshopShelf, 138, 2),
                    ]
                }
            }
            GuestLounge => {
                const {
                    &[
                        rows(EntertainmentSeat, 145, 8),
                        loose(BookshopShelf, 280, 3),
                    ]
                }
            }
            FrontDesk => {
                const {
                    &[
                        rows(EntertainmentSeat, 125, 9),
                        loose(Workstation, 275, 4),
                        loose(DiningSeat, 290, 4),
                    ]
                }
            }
            Examination => const { &[loose(Workstation, 98, 2), loose(StageSeat, 114, 2)] },
            Ward => {
                const {
                    &[
                        loose(Bed, 138, 5),
                        loose(StageSeat, 101, 3),
                        loose(Workstation, 170, 2),
                    ]
                }
            }
            Nursing => {
                const {
                    &[
                        rows(StageSeat, 98, 12),
                        loose(Workstation, 188, 6),
                        loose(BookshopShelf, 260, 3),
                    ]
                }
            }
            Dispensary => {
                const {
                    &[
                        rows(RetailShelf, 102, 14),
                        loose(StageSeat, 195, 5),
                        loose(Workstation, 265, 4),
                    ]
                }
            }
            Market => const { &[rows(RetailShelf, 55, 28), loose(Workstation, 330, 4)] },
            Receiving => const { &[rows(RetailShelf, 86, 10), loose(Workstation, 200, 4)] },
            Stores => const { &[rows(RetailShelf, 48, 36)] },
            Workshop => const { &[rows(Workstation, 90, 24), loose(RetailShelf, 280, 6)] },
            Dispatch => {
                const {
                    &[
                        rows(Workstation, 120, 10),
                        loose(RetailShelf, 200, 5),
                        loose(StageSeat, 255, 4),
                    ]
                }
            }
            Kitchen => {
                const {
                    &[
                        rows(Workstation, 140, 7),
                        loose(Stove, 220, 3),
                        loose(Fridge, 240, 3),
                    ]
                }
            }
            Dining => const { &[rows(DiningSeat, 64, 24)] },
            Taproom => const { &[rows(DiningSeat, 92, 15)] },
            Counter => const { &[rows(Workstation, 125, 6), loose(Fridge, 210, 2)] },
            Reading => {
                const {
                    &[
                        rows(BookshopShelf, 68, 15),
                        loose(EntertainmentSeat, 142, 6),
                    ]
                }
            }
            Assembly => const { &[rows(StageSeat, 70, 24), loose(Workstation, 250, 6)] },
            Auditorium => const { &[rows(StageSeat, 47, 36)] },
            Foyer => {
                const {
                    &[
                        rows(EntertainmentSeat, 105, 9),
                        loose(ArcadeCabinet, 210, 4),
                    ]
                }
            }
        }
    }
}

impl Capacity {
    fn count(self, net: i64) -> usize {
        (net / (self.area * 100_000)).clamp(0, self.max as i64) as usize
    }
}

#[derive(Clone, Copy)]
struct Demand {
    room: usize,
    kind: F,
    installed: usize,
    goal: usize,
    rows: bool,
}

impl TownFloor {
    fn demands(&self, role: Role) -> Vec<Demand> {
        let mut tasks = vec![];
        for (i, room) in self.rooms.iter().enumerate() {
            let mut net = room.area_mm2();
            if i == 0 {
                net -= self.core.map_or(0, |s| s.bounds.area_mm2());
            }
            let dept = self.department(role, i).expect("surveyed room");
            // Small homes are already fully served by the residential brief.
            if matches!(dept, TownDepartment::LivingRoom | TownDepartment::Bedroom)
                && net < 32_000_000
            {
                continue;
            }
            for &activity in dept.schedule() {
                let count = activity.count(net);
                let installed = self
                    .fixtures
                    .iter()
                    .filter(|f| f.room == i && f.kind == activity.kind)
                    .count();
                let goal = count.max(installed);
                let rows =
                    activity.rows && (goal >= 3 || dept == TownDepartment::Auditorium && goal >= 2);
                if count > installed || rows {
                    tasks.push(Demand {
                        room: i,
                        kind: activity.kind,
                        installed,
                        goal,
                        rows,
                    });
                }
            }
        }
        tasks
    }
}

pub(super) fn equip(survey: &Plate, floor: &mut TownFloor, role: Role) {
    // Fit large groups first, then infill the individual pieces around
    // them. Releasing a row changes the graph. Individual insertions
    // can all use the same, progressively reduced set of links.
    let role = role.use_on_floor(floor.start_level as i8);
    let demands = floor.demands(role);
    if demands.is_empty() {
        return;
    }
    let plate = survey.clip(floor.start_level, floor.plate);
    for &d in demands.iter().filter(|d| d.rows) {
        banks::arrange(floor, &plate, role, d);
    }
    if demands.iter().all(|d| d.rows) {
        return;
    }
    let Some(mut paths) = furnishing::prepare(&plate, floor) else {
        return;
    };
    for d in demands.into_iter().filter(|d| !d.rows) {
        let bounds = floor.rooms[d.room].bounds;
        for j in d.installed..d.goal {
            // Opposing corners first, then the other diagonal.
            let sign = [[1, 1], [-1, -1], [1, -1], [-1, 1]][(j + d.room) % 4];
            let target = std::array::from_fn(|k| bounds.boundary(k, sign[k]));
            if !furnishing::install(floor, &mut paths, role, d.room, d.kind, target) {
                break;
            }
        }
    }
    floor.exits = paths.links;
}
