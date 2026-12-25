//! Farmyard work space attached to the original shed apron.
use super::{FarmParcel, Frame, LandUse, Leg, RegionAtlas, RegionalWorld, contains, points, rect};
use crate::{Point, district::Rect, sample};

const PROGRAM: u64 = 0xa10e_7c94_b520_4e87;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum FarmWorkCourtKind {
    Packing,
    Utility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FarmWorkCourtZone {
    Branch,
    Handling,
    Bench,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FarmWorkCourt {
    pub farm: Point,
    pub kind: FarmWorkCourtKind,
    /// Original paved apron cell beside the new two-cell-wide branch.
    pub apron: Point,
    /// The first new branch cell along the apron approach.
    pub join: Point,
    pub bench: Point,
    pub stand: Point,
    /// Clockwise turns from north, from bench to working position.
    pub facing: u8,
    pub width: u8,
    pub depth: u8,
    area: Rect,
    frame: Frame,
}

impl FarmWorkCourt {
    pub fn cells(&self) -> impl Iterator<Item = (Point, FarmWorkCourtZone)> + '_ {
        points(self.area).map(|local| self.cell(local))
    }

    pub fn zone_at(&self, point: Point) -> Option<FarmWorkCourtZone> {
        let local = self.frame.local(point);
        contains(self.area, local).then(|| self.cell(local).1)
    }

    fn cell(&self, local: Point) -> (Point, FarmWorkCourtZone) {
        let point = self.frame.world(local);
        let kind = if point == self.bench {
            FarmWorkCourtZone::Bench
        } else if (self.area.min.x + 1..=self.area.min.x + 2).contains(&local.x)
            && local.y >= self.area.min.y + 2
        {
            FarmWorkCourtZone::Branch
        } else {
            FarmWorkCourtZone::Handling
        };
        (point, kind)
    }
}

impl RegionalWorld {
    pub fn farm_work_courts(&self) -> &[FarmWorkCourt] {
        self.farmsteads.as_ref().map_or(&[], |farms| &farms.courts)
    }

    pub fn farm_work_court(&self, farm: Point) -> Option<&FarmWorkCourt> {
        let farms = self.farmsteads.as_ref()?;
        let parcel = farms
            .local_parcels(farm)
            .find(|parcel| parcel.site().id == farm)?;
        farms.courts.get(parcel.court?)
    }

    pub fn farm_work_court_at(&self, point: Point) -> Option<&FarmWorkCourt> {
        let farms = self.farmsteads.as_ref()?;
        farms.local_parcels(point).find_map(|parcel| {
            let court = farms.courts.get(parcel.court?)?;
            court.zone_at(point).map(|_| court)
        })
    }
}

pub(super) fn fit(
    parcel: &FarmParcel,
    atlas: &RegionAtlas,
    road_is_reserved: &impl Fn(Point) -> bool,
    county_roads: &[Leg],
) -> Option<FarmWorkCourt> {
    let site = parcel.site();
    let frame = parcel.frame;
    let grade = atlas.sample(site.yard)?.elevation_m;
    let kind = if sample(atlas.seed(), PROGRAM, site.access.x, site.access.y).is_multiple_of(2) {
        FarmWorkCourtKind::Packing
    } else {
        FarmWorkCourtKind::Utility
    };
    let shapes: &[(u8, u8)] = match kind {
        FarmWorkCourtKind::Packing => &[(7, 5), (6, 4)],
        FarmWorkCourtKind::Utility => &[(5, 4)],
    };
    for &(width, depth) in shapes {
        // The unpaved verge between the original drive and new court remains.
        for left in parcel.drive.max.x + 1..=parcel.drive.max.x + 3 {
            let back = parcel.apron.min.y;
            let front = back - i32::from(depth);
            let area = rect(left, front, left + i32::from(width), back);
            let apron_cells = [Point::new(left + 1, back), Point::new(left + 2, back)];
            if !apron_cells.iter().all(|&p| contains(parcel.apron, p)) {
                continue;
            }
            let mut lowest = u16::MAX;
            let mut highest = 0;
            if !points(area).chain(apron_cells).all(|local| {
                let point = frame.world(local);
                let Some(land) = atlas.sample(point) else {
                    return false;
                };
                lowest = lowest.min(land.elevation_m);
                highest = highest.max(land.elevation_m);
                !land.water
                    && land.settlement.is_none()
                    && matches!(land.land_use, LandUse::Cropland | LandUse::Pasture)
                    && land.elevation_m.abs_diff(grade) <= 3
                    && contains(parcel.bounds, point)
                    && !road_is_reserved(point)
                    && !county_roads.iter().any(|leg| leg.covers(point))
                    // Primary plots start 24 m from the producing shed and
                    // are at most five further Manhattan steps from their
                    // anchor. A changed cell this close to our original shed
                    // cannot be on a plot that any farm could have owned.
                    && point.x.abs_diff(site.shed.x) + point.y.abs_diff(site.shed.y) <= 18
                    && (!contains(area, local) || parcel.local_tile(local).is_none())
            }) || highest.abs_diff(lowest) > 1
            {
                continue;
            }
            let bench_column = left + i32::from(width) - 2;
            return Some(FarmWorkCourt {
                farm: site.id,
                kind,
                apron: frame.world(apron_cells[0]),
                join: frame.world(Point::new(left + 1, back - 1)),
                bench: frame.world(Point::new(bench_column, front)),
                stand: frame.world(Point::new(bench_column, front + 1)),
                facing: (frame.facing + 2) % 4,
                width,
                depth,
                area,
                frame,
            });
        }
    }
    None
}
