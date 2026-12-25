use crate::{Point, PropRole, RoomKind, storeys::FloorCellKind};

use super::{
    FactoryDepartment, FactoryMachineKind, FactorySector, IndustrialSite, IndustryKind, LOAD_X,
    workcells::FactoryWalk,
};
use crate::regional::{
    CorrugatedTier, GrainStation,
    feed_mills::site::{Frame, append_line, project},
};

const DIRS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum CorrugatedFit {
    Converter(CorrugatedTier),
    Packing {
        receiver: LocalFixture,
        bench: LocalFixture,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct LocalFixture {
    x: i8,
    row: i8,
    facing: u8,
}

pub(in crate::regional) struct Converter {
    pub site: IndustrialSite,
    pub tier: CorrugatedTier,
    pub intake: GrainStation,
    pub line: GrainStation,
    pub dispatch: GrainStation,
    pub trim: GrainStation,
}

pub(in crate::regional) struct Packing {
    pub site: IndustrialSite,
    pub receiver: GrainStation,
    pub packing: GrainStation,
    pub preserves: Point,
}

impl IndustrialSite {
    pub(in crate::regional) fn fit_corrugated(self) -> Option<Converter> {
        if self.kind != IndustryKind::Warehouse || !self.fitted_warehouse || self.steel_stockist {
            return None;
        }
        let deep = self.back - self.front >= 21;
        let tier = if deep {
            CorrugatedTier::Extended
        } else {
            CorrugatedTier::Compact
        };
        let (sheets, cases, offcuts) = if deep { (20, 12, 5) } else { (12, 8, 3) };
        let station = |x, row, dx, dy, capacity| {
            signed(
                self.frontage(x, row),
                self.frontage(x + dx, row + dy),
                capacity,
            )
        };
        let [trim_x, trim_row] = trim(tier);
        let result = Converter {
            site: Self {
                corrugated: Some(CorrugatedFit::Converter(tier)),
                ..self
            },
            tier,
            intake: station(-10, 4, 0, -1, sheets),
            line: station(5, 10, 2, 0, 4),
            dispatch: station(7, 6, 0, -1, cases),
            trim: station(trim_x, trim_row, 0, -1, offcuts),
        };
        let floor = result.site.floor(0);
        let walk = FactoryWalk::new(&floor);
        let stands = [
            result.intake.stand,
            result.line.stand,
            result.dispatch.stand,
            result.trim.stand,
        ];
        for door in [self.id, self.loading_door, self.stockroom_door] {
            let paths = walk.distances_from(door)?;
            if !stands
                .iter()
                .all(|&p| walk.distance_to(&paths, p).is_some())
            {
                return None;
            }
        }
        Some(result)
    }

    pub(in crate::regional) fn fit_corrugated_packing(
        self,
        tier: CorrugatedTier,
    ) -> Option<Packing> {
        if self.factory != Some(FactorySector::FoodProcessing) || self.corrugated.is_some() {
            return None;
        }

        let floor = self.floor(0);
        let walk = FactoryWalk::new(&floor);
        let filler = self
            .machines()
            .find(|machine| machine.kind == FactoryMachineKind::FillingLine)?;
        let loading = walk.distances_from(self.loading_door)?;
        let filled = walk.distances_from(filler.operator)?;
        let mut roots = vec![
            self.id,
            self.loading_door,
            self.stockroom_door,
            self.stair().lower.point,
        ];
        roots.extend(self.machines().map(|machine| machine.operator));
        let stocks: Vec<_> = floor
            .props
            .iter()
            .filter_map(|slot| {
                (slot.role == PropRole::Shelf)
                    .then_some((slot.point, side(slot.point, slot.facing)))
            })
            .filter(|&(_, stand)| walk.distance_to(&loading, stand).is_some())
            .collect();
        let mut shelves: Vec<_> = stocks
            .iter()
            .filter_map(|&(p, stand)| {
                (floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Storage)))
                    .then(|| {
                        walk.distance_to(&filled, stand)
                            .map(|distance| (distance, p, stand))
                    })
                    .flatten()
            })
            .collect();
        shelves.sort_unstable();
        let mut protected: Vec<_> = stocks.iter().map(|&(_, stand)| stand).collect();
        protected.extend(&roots);
        let (cartons, sealed) = match tier {
            CorrugatedTier::Compact => (6, 4),
            CorrugatedTier::Extended => (10, 6),
        };

        // Keep the existing jar shelf and give it a neighboring dedicated
        // packing bench whose contact is that shelf's original working square.
        for (_, preserves, stand) in shelves {
            let to_bench = walk.distances_from(stand)?;
            let mut receiving: Vec<_> = floor
                .cells
                .iter()
                .filter_map(|cell| {
                    let p = cell.point;
                    if self.department_at(p) != Some(FactoryDepartment::Packing)
                        || protected.contains(&p)
                        || walk.distance_to(&loading, p).is_none()
                    {
                        return None;
                    }
                    let (x, y) = self.local(p);
                    if self.stockist_lane(x, y - self.front) {
                        return None;
                    }
                    DIRS.into_iter()
                        .filter_map(|[dx, dy]| {
                            let receiver_stand = Point::new(p.x + dx, p.y + dy);
                            let from_loading = walk.distance_to(&loading, receiver_stand)?;
                            let to_bench = walk.distance_to(&to_bench, receiver_stand)?;
                            Some((from_loading + to_bench, p, receiver_stand))
                        })
                        .min()
                })
                .collect();
            receiving.sort_unstable();
            for [dx, dy] in DIRS {
                let bench = Point::new(stand.x + dx, stand.y + dy);
                if !matches!(
                    floor.cell(bench),
                    Some(FloorCellKind::Room(RoomKind::Storage))
                ) || protected.contains(&bench)
                    || walk.distance_to(&to_bench, bench).is_none()
                {
                    continue;
                }
                for &(_, rack, receiver_stand) in &receiving {
                    if receiver_stand == bench
                        || !walk.keeps_access(&[rack, bench], &roots, &protected)
                    {
                        continue;
                    }
                    let receiver = signed(rack, receiver_stand, cartons);
                    let packing = signed(bench, stand, sealed);
                    return Some(Packing {
                        site: Self {
                            corrugated: Some(CorrugatedFit::Packing {
                                receiver: self.corrugated_fixture(receiver)?,
                                bench: self.corrugated_fixture(packing)?,
                            }),
                            ..self
                        },
                        receiver,
                        packing,
                        preserves,
                    });
                }
            }
        }
        None
    }

    fn corrugated_fixture(self, s: GrainStation) -> Option<LocalFixture> {
        let (x, y) = self.local(s.point);
        Some(LocalFixture {
            x: i8::try_from(x).ok()?,
            row: i8::try_from(y - self.front).ok()?,
            facing: s.facing,
        })
    }

    pub(super) fn corrugated_room(self, x: i32, y: i32) -> bool {
        matches!(self.corrugated, Some(CorrugatedFit::Converter(_)))
            && (4..=7).contains(&x)
            && (8..=13).contains(&(y - self.front))
    }

    pub(super) fn corrugated_slot(self, x: i32, y: i32) -> Option<u8> {
        let row = y - self.front;
        match self.corrugated? {
            CorrugatedFit::Converter(tier) => {
                let default = facing(self.forward.map(|axis| -axis));
                if (4..=6).contains(&x) && (8..=13).contains(&row) {
                    Some(facing([self.forward[1], -self.forward[0]]))
                } else if matches!((x, row), (-10, 4) | (7, 6)) || [x, row] == trim(tier) {
                    Some(default)
                } else {
                    None
                }
            }
            CorrugatedFit::Packing { receiver, bench } => {
                [receiver, bench].into_iter().find_map(|fixture| {
                    (i32::from(fixture.x) == x && i32::from(fixture.row) == row)
                        .then_some(fixture.facing)
                })
            }
        }
    }

    /// Between the retained gateway centerline and a bay's loading head.
    /// Parking centers four metres outside the door, on the flat apron.
    pub(in crate::regional) fn corrugated_drive(self, centerline: Point) -> Vec<Point> {
        let (x, y) = self.local(centerline);
        let mut local = vec![Point::new(x, y)];
        append_line(&mut local, Point::new(0, self.front - 7));
        append_line(&mut local, Point::new(LOAD_X, self.front - 7));
        append_line(&mut local, Point::new(LOAD_X, self.front - 4));
        project(
            Frame {
                origin: self.access,
                inward: self.forward,
            },
            local,
        )
    }
}

fn trim(tier: CorrugatedTier) -> [i32; 2] {
    match tier {
        CorrugatedTier::Compact => [7, 13],
        CorrugatedTier::Extended => [6, 15],
    }
}

fn signed(point: Point, stand: Point, capacity: u16) -> GrainStation {
    let direction = [(stand.x - point.x).signum(), (stand.y - point.y).signum()];
    GrainStation {
        point,
        stand,
        facing: facing(direction),
        capacity,
    }
}

fn facing(direction: [i32; 2]) -> u8 {
    DIRS.into_iter().position(|d| d == direction).unwrap_or(0) as u8
}

fn side(point: Point, facing: u8) -> Point {
    let [dx, dy] = DIRS[usize::from(facing) & 3];
    Point::new(point.x + dx, point.y + dy)
}
