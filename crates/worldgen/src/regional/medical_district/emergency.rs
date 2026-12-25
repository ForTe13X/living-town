//! Admit a connected clinical arrival only after the old hospital approaches are fixed.
mod sweep;

use super::{
    MedicalApproach, MedicalCampus, MedicalStretcherTransfer, RegionalWorld, Site,
    approaches::adjacent, buildable,
};
use crate::{Point, RoomKind, Terrain, sample, storeys::FloorCellKind};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const AISLE_WIDTH: u8 = 8;
const BAY_FRONTAGE: u8 = 3;
const BAY_PITCH: u8 = 4;
const BAY_DEPTH: u8 = 5;
const LOW_SIDE: i32 = -3;
const BAY_EDGE: i32 = LOW_SIDE + AISLE_WIDTH as i32;
const CANOPY_EDGE: i32 = BAY_EDGE + BAY_DEPTH as i32;
const MAX_WALK: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MedicalEmergencySurface {
    RoadMouth,
    Drive,
    Aisle,
    StallBuffer,
    Bay(u8),
    Canopy,
    Staging,
    Walk,
    CanopyPost,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalEmergencyRect {
    pub origin: Point,
    pub along: [i32; 2],
    pub across: [i32; 2],
    pub length: u8,
    pub width: u8,
}

impl MedicalEmergencyRect {
    pub fn cells(&self) -> impl Iterator<Item = Point> + '_ {
        (0..self.length).flat_map(move |a| {
            (0..self.width).map(move |b| {
                offset(
                    offset(self.origin, self.along, i32::from(a)),
                    self.across,
                    i32::from(b),
                )
            })
        })
    }

    pub fn contains(&self, p: Point) -> bool {
        let x = p.x - self.origin.x;
        let y = p.y - self.origin.y;
        let a = x * self.along[0] + y * self.along[1];
        let b = x * self.across[0] + y * self.across[1];
        (0..i32::from(self.length)).contains(&a) && (0..i32::from(self.width)).contains(&b)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalEmergencyBay {
    pub id: u8,
    pub center: Point,
    /// Nose toward the vehicle aisle, with rear access from its own staging square.
    pub forward: [i32; 2],
    pub staging: Point,
    pub footprint: MedicalEmergencyRect,
    pub parked: bool,
    swept: Vec<Point>,
}

impl MedicalEmergencyBay {
    /// Cells conservatively covered by the static vehicle envelope from the road mouth.
    pub fn vehicle_sweep(&self) -> &[Point] {
        &self.swept
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalEmergencyCourt {
    pub door: Point,
    pub outside: Point,
    pub inside: Point,
    pub clinical: Point,
    pub road: Point,
    pub road_mouth: Vec<Point>,
    pub driveway: Vec<Point>,
    pub aisle: MedicalEmergencyRect,
    pub bays: Vec<MedicalEmergencyBay>,
    /// Three-metre covered unloading run on the rear side of the bays.
    pub canopy: MedicalEmergencyRect,
    pub canopy_posts: [Point; 2],
    /// From the signed covered staging spine to the existing clinical door.
    pub walk_to_door: Vec<Point>,
    /// The optional shared gurney and handler route from an occupied bay.
    pub transfer: Option<MedicalStretcherTransfer>,
    surfaces: BTreeMap<Point, MedicalEmergencySurface>,
}

impl MedicalEmergencyCourt {
    pub fn surface_at(&self, p: Point) -> Option<MedicalEmergencySurface> {
        self.surfaces.get(&p).copied()
    }

    pub fn surfaces(&self) -> impl Iterator<Item = (Point, MedicalEmergencySurface)> + '_ {
        self.surfaces.iter().map(|(&p, &surface)| (p, surface))
    }

    pub(super) fn attach_transfer(&mut self, transfer: MedicalStretcherTransfer) {
        self.surfaces.extend(
            transfer
                .new_pavement()
                .iter()
                .copied()
                .map(|p| (p, MedicalEmergencySurface::Walk)),
        );
        self.transfer = Some(transfer);
    }

    pub(super) fn parked_vehicle_at(&self, p: Point) -> bool {
        let Some(MedicalEmergencySurface::Bay(id)) = self.surface_at(p) else {
            return false;
        };
        self.bays[usize::from(id)].parked
    }
}

pub(super) fn fit(world: &RegionalWorld, campus: &MedicalCampus) -> Option<MedicalEmergencyCourt> {
    let mut doors: Vec<_> = campus
        .approaches
        .iter()
        .filter_map(|approach| {
            if approach.receiving || approach.door == campus.entrance {
                return None;
            }
            let outside = approach.points[approach.points.len() - 2];
            let inside = Point::new(
                2 * approach.door.x - outside.x,
                2 * approach.door.y - outside.y,
            );
            let clinical = reached_clinical_cell(campus, inside)?;
            Some((approach, outside, inside, clinical))
        })
        .collect();
    doors.sort_unstable_by_key(|(a, ..)| (a.points.len(), a.door));
    let occupied_mouths = old_mouths(world, campus);
    let mut terrain = BTreeMap::new();
    for (approach, outside, inside, clinical) in doors {
        let curb = approach.points[0];
        let first = approach.points[1];
        let frame = Site {
            entrance: curb,
            inward: [first.x - curb.x, first.y - curb.y],
        };
        let keep_walks: BTreeSet<_> = campus
            .approaches
            .iter()
            .filter(|p| p.door != approach.door)
            .flat_map(|a| a.points.iter().copied())
            .chain(
                campus
                    .parking
                    .iter()
                    .flat_map(|p| p.walk_to_entrance.iter().copied()),
            )
            .collect();
        for count in (2..=4).rev() {
            for distance in [14, 18, 22, 27, 32, 38] {
                for hand in [-1, 1] {
                    for side in [-hand, hand] {
                        let row = Row {
                            world,
                            campus,
                            approach,
                            outside,
                            inside,
                            clinical,
                            road_frame: Frame {
                                base: Site {
                                    entrance: frame.at(hand * distance, 0),
                                    ..frame
                                },
                                side,
                            },
                            occupied_mouths: &occupied_mouths,
                            keep_walks: &keep_walks,
                        };
                        if let Some(court) = row.fit(count, &mut terrain) {
                            return Some(court);
                        }
                    }
                }
            }
        }
    }
    None
}

fn old_mouths(world: &RegionalWorld, campus: &MedicalCampus) -> BTreeSet<Point> {
    let mut mouths: BTreeSet<_> = campus
        .approaches
        .iter()
        .flat_map(|a| std::iter::once(a.points[0]).chain(adjacent(a.points[0])))
        .collect();
    if let Some(court) = &campus.parking {
        // Include the real skewed edges of the old five-wide mouth.
        let [a, b] = campus.road_link;
        for p in court.pavement() {
            mouths.extend(
                adjacent(p)
                    .into_iter()
                    .filter(|&q| world.road_link_covers(a, b, q)),
            );
        }
    }
    mouths
}

fn reached_clinical_cell(campus: &MedicalCampus, start: Point) -> Option<Point> {
    let floor = campus.building().resolved_storeys.as_ref()?.floor(0)?;
    if !matches!(
        floor.cell(start),
        Some(FloorCellKind::Room(
            RoomKind::Circulation | RoomKind::Examination | RoomKind::Nursing
        ))
    ) {
        return None;
    }
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([(start, 0)]);
    while let Some((p, depth)) = queue.pop_front() {
        if matches!(
            floor.cell(p),
            Some(FloorCellKind::Room(
                RoomKind::Examination | RoomKind::Nursing
            ))
        ) {
            return Some(p);
        }
        if depth == 16 {
            continue;
        }
        for next in adjacent(p) {
            if matches!(
                floor.cell(next),
                Some(FloorCellKind::Room(_) | FloorCellKind::Door)
            ) && !campus.blocks_ground(next)
                && seen.insert(next)
            {
                queue.push_back((next, depth + 1));
            }
        }
    }
    None
}

#[derive(Clone, Copy)]
struct Frame {
    base: Site,
    side: i32,
}

impl Frame {
    fn at(self, x: i32, y: i32) -> Point {
        self.base.at(x * self.side, y)
    }

    fn rect(self, x: i32, y: i32, width: u8, length: u8) -> MedicalEmergencyRect {
        let [dx, dy] = self.base.inward;
        MedicalEmergencyRect {
            origin: self.at(x, y),
            along: self.base.inward,
            across: [dy * self.side, -dx * self.side],
            length,
            width,
        }
    }
}

struct Row<'a> {
    world: &'a RegionalWorld,
    campus: &'a MedicalCampus,
    approach: &'a MedicalApproach,
    outside: Point,
    inside: Point,
    clinical: Point,
    road_frame: Frame,
    occupied_mouths: &'a BTreeSet<Point>,
    keep_walks: &'a BTreeSet<Point>,
}

impl Row<'_> {
    fn is_road(&self, p: Point) -> bool {
        let [a, b] = self.campus.road_link;
        self.world.road_link_covers(a, b, p) && self.world.tile(p).terrain == Terrain::Road
    }

    fn fit(
        &self,
        count: u8,
        ground: &mut BTreeMap<Point, Option<u16>>,
    ) -> Option<MedicalEmergencyCourt> {
        use MedicalEmergencySurface::{
            Aisle, Bay, Canopy, CanopyPost, Drive, RoadMouth, Staging, StallBuffer, Walk,
        };
        let f = self.road_frame;
        let high_side = BAY_EDGE - 1;
        let depths: Vec<_> = (LOW_SIDE..=high_side)
            .map(|x| (-24..=28).rev().find(|&y| self.is_road(f.at(x, y))))
            .collect::<Option<_>>()?;
        if depths.windows(2).any(|pair| pair[0].abs_diff(pair[1]) > 1) {
            return None;
        }
        let road_mouth: Vec<_> = (LOW_SIDE..=high_side)
            .zip(&depths)
            .map(|(x, &y)| f.at(x, y))
            .collect();
        if road_mouth
            .iter()
            .any(|p| self.occupied_mouths.contains(p) || !self.world.atlas.is_dry_ground(*p))
        {
            return None;
        }
        let center_depth = depths[(-LOW_SIDE) as usize];
        let first_aisle = depths.iter().max()? + 1;
        let row_start = first_aisle + 6;
        let frontage = count * BAY_PITCH;
        let aisle = f.rect(LOW_SIDE, first_aisle, AISLE_WIDTH, frontage + 8);
        let canopy = f.rect(CANOPY_EDGE, row_start, 3, frontage);
        let posts = [
            f.at(CANOPY_EDGE + 2, row_start),
            f.at(CANOPY_EDGE + 2, row_start + i32::from(frontage) - 1),
        ];
        if canopy
            .cells()
            .all(|p| manhattan(p, self.outside) > MAX_WALK as u32)
        {
            return None;
        }
        let mut surfaces: BTreeMap<_, _> =
            road_mouth.iter().copied().map(|p| (p, RoadMouth)).collect();
        for (x, depth) in (LOW_SIDE..=high_side).zip(depths) {
            surfaces.extend((depth + 1..first_aisle).map(|y| (f.at(x, y), Drive)));
        }
        surfaces.extend(aisle.cells().map(|p| (p, Aisle)));
        surfaces.extend(canopy.cells().map(|p| (p, Canopy)));
        surfaces.extend(posts.map(|p| (p, CanopyPost)));
        let salt = 0x6fed_c883_1cd0_ab4a;
        let parked_id = (sample(
            self.world.seed,
            salt,
            self.approach.door.x,
            self.approach.door.y,
        ) % u64::from(count)) as u8;
        let free_id = (parked_id + 1) % count;
        let mut bays = Vec::new();
        for id in 0..count {
            let start = row_start + i32::from(id * BAY_PITCH);
            let center = start + 1;
            let footprint = f.rect(BAY_EDGE, start, BAY_DEPTH, BAY_FRONTAGE);
            surfaces.extend(footprint.cells().map(|p| (p, Bay(id))));
            surfaces.extend(
                f.rect(BAY_EDGE, start + 3, BAY_DEPTH, 1)
                    .cells()
                    .map(|p| (p, StallBuffer)),
            );
            let center = f.at(BAY_EDGE + 2, center);
            let staging = offset(center, footprint.across, 3);
            surfaces.insert(staging, Staging);
            bays.push(MedicalEmergencyBay {
                id,
                center,
                forward: footprint.across.map(|v| -v),
                staging,
                footprint,
                parked: id == parked_id
                    || (id != free_id
                        && sample(self.world.seed, salt, center.x, center.y).is_multiple_of(3)),
                swept: Vec::new(),
            });
        }
        let mut min = u16::MAX;
        let mut max = 0;
        let mut height = |p| *ground.entry(p).or_insert_with(|| buildable(self.world, p));
        for (&p, &surface) in &surfaces {
            let z = if surface == RoadMouth {
                self.world.atlas.sample(p)?.elevation_m
            } else {
                if self.campus.paved.contains(&p)
                    || self.campus.blocks_ground(p)
                    || self.campus.grade_cell(p).is_some()
                    || self.keep_walks.contains(&p)
                {
                    return None;
                }
                height(p)?
            };
            min = min.min(z);
            max = max.max(z);
            if max - min > 1 {
                return None;
            }
        }
        for bay in &mut bays {
            let center = row_start + i32::from(bay.id * BAY_PITCH) + 1;
            let cells = sweep::cells(first_aisle, center);
            for (x, y) in cells {
                let p = f.at(x, y);
                match surfaces.get(&p).copied() {
                    Some(RoadMouth | Drive | Aisle) => (),
                    Some(Bay(id)) if id == bay.id => (),
                    None if y < first_aisle && self.is_road(p) => (),
                    _ => return None,
                }
                bay.swept.push(p);
            }
        }
        let walk = self.walk(&surfaces, &mut height)?;
        for &p in &walk {
            surfaces.entry(p).or_insert(Walk);
        }
        let mut walk_to_door = walk;
        walk_to_door.push(self.approach.door);
        Some(MedicalEmergencyCourt {
            door: self.approach.door,
            outside: self.outside,
            inside: self.inside,
            clinical: self.clinical,
            road: f.at(0, center_depth),
            road_mouth,
            driveway: (center_depth..first_aisle + i32::from(aisle.length))
                .map(|y| f.at(0, y))
                .collect(),
            aisle,
            bays,
            canopy,
            canopy_posts: posts,
            walk_to_door,
            transfer: None,
            surfaces,
        })
    }

    fn walk(
        &self,
        surfaces: &BTreeMap<Point, MedicalEmergencySurface>,
        height: &mut impl FnMut(Point) -> Option<u16>,
    ) -> Option<Vec<Point>> {
        let mut trail = BTreeMap::from([(self.outside, self.outside)]);
        let mut queue = VecDeque::from([(self.outside, 0)]);
        while let Some((p, depth)) = queue.pop_front() {
            if surfaces.get(&p) == Some(&MedicalEmergencySurface::Staging) {
                let mut route = vec![p];
                while *route.last()? != self.outside {
                    route.push(trail[route.last()?]);
                }
                return Some(route);
            }
            if depth == MAX_WALK {
                continue;
            }
            let z = height(p)?;
            for next in adjacent(p) {
                if trail.contains_key(&next)
                    || self.keep_walks.contains(&next)
                    || self.campus.grade_cell(next).is_some()
                    || self.campus.blocks_ground(next)
                    || surfaces.get(&next).is_some_and(|s| {
                        !matches!(
                            s,
                            MedicalEmergencySurface::Canopy | MedicalEmergencySurface::Staging
                        )
                    })
                    || height(next).is_none_or(|h| h.abs_diff(z) > 1)
                {
                    continue;
                }
                trail.insert(next, p);
                queue.push_back((next, depth + 1));
            }
        }
        None
    }
}

fn offset(p: Point, [x, y]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + x * n, p.y + y * n)
}

fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
