//! An ordinary four-bay public court connected to a verified campus street and entrance.
mod islands;
pub(super) use islands::fit as fit_islands;
pub use islands::{MedicalParkingIsland, MedicalParkingIslandKind};

use super::{MedicalCampus, RegionalWorld, Site, buildable};
use crate::{
    Point, Terrain,
    regional::{ParkingBay, ParkingUse},
    sample,
    storeys::FloorCellKind,
};
use std::collections::BTreeSet;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct MedicalParking {
    /// Each row is twelve metres long, with four three-by-five-metre perpendicular bays.
    pub bays: [ParkingBay; 4],
    /// Center of the five-wide drive, from the classified road to the end of the aisle.
    pub driveway: Vec<Point>,
    /// Walking route from the end of the aisle to the public hospital door, inclusive.
    pub walk_to_entrance: Vec<Point>,
    /// Optional raised beds beside the court's finalized pavement.
    pub islands: Vec<MedicalParkingIsland>,
    pub(in crate::regional) asphalt: BTreeSet<Point>,
}

impl MedicalParking {
    pub fn pavement(&self) -> impl Iterator<Item = Point> + '_ {
        self.asphalt.iter().copied()
    }
}

pub(super) fn fit(world: &RegionalWorld, campus: &MedicalCampus) -> Option<MedicalParking> {
    let public = &campus
        .approaches
        .iter()
        .find(|a| a.door == campus.entrance)?
        .points;
    let curb = public[0];
    let frame = Site {
        entrance: curb,
        inward: [public[1].x - curb.x, public[1].y - curb.y],
    };
    let switch = if sample(
        world.seed,
        0x951f_427c,
        campus.entrance.x,
        campus.entrance.y,
    ) & 1
        == 0
    {
        1
    } else {
        -1
    };
    // Work next to the public walk. Reserve existing paths in full, including their shoulders.
    let mut closest = None;
    for offset in [12, 20, 28] {
        for side in [switch, -switch] {
            for start in [8, 15, 22] {
                let location = Row {
                    campus,
                    world,
                    frame,
                    across: offset * side,
                    side,
                    start,
                };
                if let Some(court) = location.fit(public) {
                    // The smaller reference hospital's ordinary parking rows begin
                    // roughly 27–49 metres from named ground-floor space.
                    let gap = room_gap_squared(campus, &court.bays);
                    let mismatch = gap.abs_diff(gap.clamp(27 * 27, 49 * 49));
                    if mismatch == 0 {
                        return Some(court);
                    }
                    if closest.as_ref().is_none_or(|(score, _)| mismatch < *score) {
                        closest = Some((mismatch, court));
                    }
                }
            }
        }
    }
    closest.map(|(_, court)| court)
}

fn room_gap_squared(campus: &MedicalCampus, bays: &[ParkingBay]) -> u32 {
    let Some(floor) = campus
        .plan
        .resolved_storeys
        .as_ref()
        .and_then(|storeys| storeys.floor(0))
    else {
        return u32::MAX;
    };
    floor
        .cells
        .iter()
        .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
        .flat_map(|c| {
            bays.iter().map(move |b| {
                let dx = c
                    .point
                    .x
                    .abs_diff(b.center.x)
                    .saturating_sub(2 + b.forward[0].unsigned_abs());
                let dy = c
                    .point
                    .y
                    .abs_diff(b.center.y)
                    .saturating_sub(2 + b.forward[1].unsigned_abs());
                dx * dx + dy * dy
            })
        })
        .min()
        .unwrap_or(u32::MAX)
}

struct Row<'a> {
    campus: &'a MedicalCampus,
    world: &'a RegionalWorld,
    frame: Site,
    across: i32,
    side: i32,
    start: i32,
}

impl Row<'_> {
    fn at(&self, x: i32, y: i32) -> Point {
        self.frame.at(self.across + x * self.side, y)
    }

    fn vacant(&self, p: Point) -> Option<u16> {
        if self.campus.grade_cell(p).is_some() || self.campus.paved.contains(&p) {
            return None;
        }
        buildable(self.world, p)
    }

    fn fit(&self, public: &[Point]) -> Option<MedicalParking> {
        let end = self.start + 12;
        let mut asphalt = BTreeSet::new();
        let mut driveway = Vec::new();
        let link = self.campus.road_link;
        let mut low = u16::MAX;
        let mut high = 0;
        for x in -2..=7 {
            // A separately checked curb on each aisle square retains the real road's angle.
            let road = if x <= 2 {
                let d = (-32..self.start)
                    .rev()
                    .find(|&d| self.world.road_link_covers(link[0], link[1], self.at(x, d)))?;
                let p = self.at(x, d);
                if self.world.tile(p).terrain != Terrain::Road
                    || !self.world.atlas.is_dry_ground(p)
                    || self.start - d > 48
                {
                    return None;
                }
                let height = self.world.atlas.sample(p)?.elevation_m;
                low = low.min(height);
                high = high.max(height);
                if x == 0 {
                    driveway.extend((d..=end + 1).map(|y| self.at(0, y)))
                }
                d + 1
            } else {
                self.start
            };
            let last = if x <= 2 { end + 1 } else { end - 1 };
            for y in road..=last {
                let p = self.at(x, y);
                let z = self.vacant(p)?;
                low = low.min(z);
                high = high.max(z);
                if high - low > 2 {
                    return None;
                }
                asphalt.insert(p);
            }
        }
        let [dx, dy] = self.frame.inward;
        let facing = [dy * self.side, -dx * self.side];
        let bays = std::array::from_fn(|i| {
            ParkingBay::new(
                self.world.seed,
                self.campus.entrance,
                self.at(5, self.start + 1 + 3 * i as i32),
                facing,
                ParkingUse::Medical,
                true,
            )
        });
        let aisle = *driveway.last()?;
        let walk_to_entrance = self.connect(aisle, public, &bays)?;
        Some(MedicalParking {
            bays,
            driveway,
            walk_to_entrance,
            islands: Vec::new(),
            asphalt,
        })
    }

    fn connect(&self, aisle: Point, public: &[Point], bays: &[ParkingBay]) -> Option<Vec<Point>> {
        let mut joints: Vec<_> = public
            .iter()
            .enumerate()
            .skip(1)
            .take(public.len() - 2)
            .filter_map(|(i, &p)| {
                let d = aisle.x.abs_diff(p.x) + aisle.y.abs_diff(p.y);
                (d <= 38).then_some((d, i, p))
            })
            .collect();
        joints.sort_unstable();
        for (_, i, target) in joints {
            for corner in [Point::new(aisle.x, target.y), Point::new(target.x, aisle.y)] {
                let mut path = vec![aisle];
                for end in [corner, target] {
                    let mut p = *path.last()?;
                    while p != end {
                        p = Point::new(p.x + (end.x - p.x).signum(), p.y + (end.y - p.y).signum());
                        path.push(p);
                    }
                }
                // Keep the visitor walk usable for every possible vehicle occupancy.
                // Bay rectangles stay separate from the public path even for an empty row.
                if path.iter().any(|&p| {
                    self.campus.grade_cell(p).is_some()
                        || buildable(self.world, p).is_none()
                        || bays.iter().any(|bay| {
                            let x = p.x - bay.center.x;
                            let y = p.y - bay.center.y;
                            let [dx, dy] = bay.forward;
                            (x * dx + y * dy).abs() <= 2 && (x * dy - y * dx).abs() <= 1
                        })
                }) {
                    continue;
                }
                path.extend_from_slice(&public[i + 1..]);
                return Some(path);
            }
        }
        None
    }
}
