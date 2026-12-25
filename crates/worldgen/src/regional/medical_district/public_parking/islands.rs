use super::{MedicalCampus, MedicalParking, Point, RegionalWorld, buildable};
use crate::{
    regional::{MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION, ParkPlant, ParkPlantKind},
    sample,
};
use std::{cmp::Reverse, collections::BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MedicalParkingIslandKind {
    End,
    Outer,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalParkingIsland {
    /// Center of the first square, and the signed streaming address.
    pub origin: Point,
    /// Orthogonal cardinal axes. Across points outward from the pavement.
    pub along: [i32; 2],
    pub across: [i32; 2],
    pub length: u8,
    pub width: u8,
    pub kind: MedicalParkingIslandKind,
    pub elevation_m: u16,
    /// One optional marker per court, centered within the signed raised bed.
    /// Marker geometry has at most 45 cm of horizontal reach from this center.
    pub sign: Option<Point>,
    /// Fitted planting in v94 and later. Older saves retain their original dressing.
    pub plants: Option<Vec<ParkPlant>>,
}

impl MedicalParkingIsland {
    const CURB_WIDTH_MM: i32 = 106;
    pub const CURB_WIDTH_M: f32 = Self::CURB_WIDTH_MM as f32 / 1000.0;

    pub fn cells(&self) -> impl Iterator<Item = Point> + '_ {
        (0..i32::from(self.length)).flat_map(move |n| {
            (0..i32::from(self.width))
                .map(move |m| shift(shift(self.origin, self.along, n), self.across, m))
        })
    }

    pub fn contains(&self, p: Point) -> bool {
        let [along, across] = self.coordinates(p);
        (0..i32::from(self.length)).contains(&along) && (0..i32::from(self.width)).contains(&across)
    }

    pub fn sign_facing(&self) -> Option<[i32; 2]> {
        self.sign.map(|_| self.across.map(|v| -v))
    }

    pub fn guard(&self) -> Option<Point> {
        (self.kind == MedicalParkingIslandKind::End)
            .then(|| shift(self.origin, self.along, i32::from(self.length) - 1))
    }

    fn coordinates(&self, p: Point) -> [i32; 2] {
        let x = p.x - self.origin.x;
        let y = p.y - self.origin.y;
        [self.along, self.across].map(|[dx, dy]| x * dx + y * dy)
    }

    fn fits_crown(&self, p: Point, radius_dm: u8) -> bool {
        let [lengthwise, across] = self.coordinates(p);
        let edge = |index: i32, count: u8| index.min(i32::from(count) - 1 - index);
        let setback = edge(lengthwise, self.length).min(edge(across, self.width));
        let clearance_mm = 1000 * setback + 500 - Self::CURB_WIDTH_MM;
        i32::from(radius_dm) * 100 <= clearance_mm
    }

    fn fit_plants(&self, seed: u64) -> Vec<ParkPlant> {
        use ParkPlantKind::{Flowers, GroundCover, Shrub};

        let key = sample(seed, 0x4c28_246a_e641_d0bf, self.origin.x, self.origin.y);
        let reserved = [self.sign, self.guard()];
        let mut slots: Vec<_> = self
            .cells()
            .filter(|&cell| !reserved.contains(&Some(cell)) && self.fits_crown(cell, 3))
            .collect();
        let center_cost = |along: i32| (2 * along + 1 - i32::from(self.length)).abs();
        let slot_key = |at: Point| sample(key, 0x1b28_f8ad_20b6_a839, at.x, at.y);
        // Keep the tallest plants against the back of the curb. Along the bed,
        // prefer the centre and leave a gap of at least one square between shrubs.
        slots.sort_unstable_by_key(|&p| {
            let [along, across] = self.coordinates(p);
            (Reverse(across), center_cost(along), slot_key(p), p)
        });
        let mut shrubs = Vec::new();
        let shrub_limit = if slots.len() >= 6 { 2 } else { 1 };
        for &p in &slots {
            let [along, _] = self.coordinates(p);
            if shrubs.len() == shrub_limit {
                break;
            }
            if shrubs
                .iter()
                .all(|&other| (along - self.coordinates(other)[0]).abs() >= 2)
            {
                shrubs.push(p);
            }
        }

        // One coherent group of blooms along the public edge. Lower foliage
        // fills the remainder, with one palette per bed and independent yaws.
        let flower_focus = slots
            .iter()
            .copied()
            .filter(|p| !shrubs.contains(p))
            .min_by_key(|&p| {
                let [along, across] = self.coordinates(p);
                (across, center_cost(along), slot_key(p), p)
            })
            .map(|p| self.coordinates(p));
        slots.sort_unstable();
        slots
            .into_iter()
            .map(|at| {
                let [along, across] = self.coordinates(at);
                let shape = sample(key, 0xfe1d_5970_c7c3_ab56, at.x, at.y);
                let (kind, radius_dm, height_dm) = if shrubs.contains(&at) {
                    (Shrub, 3, 6 + (shape & 1) as u8)
                } else if flower_focus
                    .is_some_and(|[focal, row]| across == row && (along - focal).abs() <= 1)
                {
                    (Flowers, 3, 3 + (shape & 1) as u8)
                } else {
                    (GroundCover, 2 + ((shape >> 1) & 1) as u8, 2)
                };
                ParkPlant {
                    at,
                    kind,
                    variant: if kind == Flowers {
                        (key >> 56) as u8
                    } else {
                        (shape >> 56) as u8
                    },
                    yaw: (sample(key, 0x72cb_ed87_0673_3435, at.x, at.y) >> 56) as u8,
                    radius_dm,
                    height_dm,
                }
            })
            .collect()
    }
}

pub(in crate::regional::medical_district) fn fit(
    world: &RegionalWorld,
    campus: &MedicalCampus,
    court: &MedicalParking,
) -> Vec<MedicalParkingIsland> {
    let walk_clearance: BTreeSet<_> = campus
        .approaches
        .iter()
        .flat_map(|approach| &approach.points)
        .chain(&court.walk_to_entrance)
        .flat_map(|&p| std::iter::once(p).chain(super::super::approaches::adjacent(p)))
        .collect();
    let available = |p| {
        if !campus.contains(p)
            || campus.paved.contains(&p)
            || walk_clearance.contains(&p)
            || campus.grade_cell(p).is_some()
        {
            return None;
        }
        buildable(world, p)
    };
    let mut fitted = fit_court(court, available);
    if world.version >= MEDICAL_COURT_PLANTING_REGION_GENERATOR_VERSION {
        for island in &mut fitted {
            island.plants = Some(island.fit_plants(world.seed));
        }
    }
    fitted
}

fn fit_court(
    court: &MedicalParking,
    available: impl Fn(Point) -> Option<u16>,
) -> Vec<MedicalParkingIsland> {
    use MedicalParkingIslandKind::{End, Outer};

    // The bay axis points away from the aisle. The last segment of the actual
    // drive supplies the axis of the parking row, including mirrored courts.
    let [.., before, end] = court.driveway.as_slice() else {
        return Vec::new();
    };
    let inward = [end.x - before.x, end.y - before.y];
    let outward = court.bays[0].forward;
    // The three-metre bay width extends one square beyond either end center.
    // The five-metre depth extends two squares beyond the outer side centers.
    let end_start = shift(shift(court.bays[3].center, inward, 2), outward, -2);
    let outer_start = shift(shift(court.bays[0].center, outward, 3), inward, -1);
    let mut fitted = Vec::new();
    for (kind, first, along, across, span) in [
        (End, end_start, outward, inward, 5),
        (Outer, outer_start, inward, outward, 12),
    ] {
        let candidate = [(4, 2), (4, 1), (3, 2), (3, 1)]
            .into_iter()
            .find_map(|(length, width)| {
                (0..=span - length).find_map(|offset| {
                    // Keep the outer island back from the driveway mouth.
                    let offset = if kind == Outer {
                        span - length - offset
                    } else {
                        offset
                    };
                    let origin = shift(first, along, i32::from(offset));
                    let elevation_m = available(origin)?;
                    let island = MedicalParkingIsland {
                        origin,
                        along,
                        across,
                        length,
                        width,
                        kind,
                        elevation_m,
                        sign: None,
                        plants: None,
                    };
                    let fits = island
                        .cells()
                        .all(|p| !court.asphalt.contains(&p) && available(p) == Some(elevation_m));
                    fits.then_some(island)
                })
            });
        if let Some(candidate) = candidate {
            fitted.push(candidate);
        }
    }
    if let Some(first) = fitted.first_mut() {
        first.sign = Some(first.origin);
    }
    fitted
}

fn shift(p: Point, [dx, dy]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + dx * n, p.y + dy * n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::{ParkingBay, ParkingUse};

    #[test]
    fn clipped_signed_edge_fits_only_the_clear_flat_strip() {
        let court = MedicalParking {
            bays: std::array::from_fn(|i| {
                ParkingBay::new(
                    42,
                    Point::new(-37, -33),
                    Point::new(-50 + 3 * i as i32, -28),
                    [0, 1],
                    ParkingUse::Medical,
                    true,
                )
            }),
            driveway: vec![Point::new(-40, -33), Point::new(-39, -33)],
            walk_to_entrance: Vec::new(),
            islands: Vec::new(),
            asphalt: BTreeSet::new(),
        };
        let strip = [
            Point::new(-49, -25),
            Point::new(-48, -25),
            Point::new(-47, -25),
        ];
        let fitted = fit_court(&court, |p| strip.contains(&p).then_some(104));
        let [island] = fitted.as_slice() else {
            panic!("only the signed three-square outer strip fits");
        };
        assert_eq!(island.kind, MedicalParkingIslandKind::Outer);
        assert_eq!(
            (island.length, island.width, island.elevation_m),
            (3, 1, 104)
        );
        assert_eq!(island.sign_facing(), Some([0, -1]));
        assert_eq!(island.cells().collect::<Vec<_>>(), strip);
        assert_ne!(strip[0].chunk(), strip[1].chunk());
        assert!(strip.iter().all(|&p| island.contains(p)));
        assert!(fit_court(&court, |_| None).is_empty());
        assert!(
            fit_court(&court, |p| strip.contains(&p).then_some(if p == strip[1] {
                105
            } else {
                104
            }))
            .is_empty()
        );
    }
}
