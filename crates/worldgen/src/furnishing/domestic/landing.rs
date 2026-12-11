//! Upper domestic displays set against a wall reached from the signed stair.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    design::DesignSchool,
    furnishing::{
        dressing::{DressingMount, room_dressings},
        upper_home::UpperProgram,
    },
    regional::{RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION as SINCE, RegionalWorld},
    sample,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorPlan},
};

use super::{DIRECTIONS, Reservations, aperture, backed_by_wall, neighbors, step};

const DISPLAY: u64 = 0x81bd_781a_3d92_daef;
const MAX_STAIR_STEPS: u8 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingArt {
    /// Centre lateral from the wall bay and height above the floor.
    pub center_mm: [i16; 2],
    pub size_mm: [u16; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingSconce {
    /// Centre lateral from the wall bay and height above the floor.
    pub center_mm: [i16; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandingPropKind {
    Ceramics,
    Books,
    SmallPlant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingPropSocket {
    pub kind: LandingPropKind,
    /// Lateral from the wall bay and depth from the finished wall face.
    pub offset_mm: [i16; 2],
    pub variant: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingLedge {
    pub width_mm: u16,
    pub depth_mm: u16,
    /// Finished top above the floor.
    pub height_mm: u16,
    pub props: [LandingPropSocket; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandingDisplay {
    pub inside: Point,
    /// Adjacent backing tile of the signed wall edge or wall cell.
    pub wall: Point,
    /// Clockwise quarter turns from north, from the wall into the landing.
    pub facing: u8,
    pub school: DesignSchool,
    pub variant: u8,
    pub art: LandingArt,
    pub sconce: LandingSconce,
    /// An optional decorative ledge with no collision or inventory cells.
    pub ledge: Option<LandingLedge>,
}

impl RegionalWorld {
    /// Resolve a display on the finished domestic upper floor.
    pub fn domestic_landing_display(
        &self,
        building: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Option<LandingDisplay> {
        fit(self.seed(), self.version(), building, floor, || {
            self.design_school_at(building.id)
        })
    }
}

fn fit(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
    school: impl FnOnce() -> DesignSchool,
) -> Option<LandingDisplay> {
    if version < SINCE || floor.level <= 0 || building.kind != BuildingKind::House {
        return None;
    }
    let storeys = building.resolved_storeys.as_deref()?;
    let own_floor = storeys.floor(floor.level)?;
    if !std::ptr::eq(own_floor, floor) && own_floor != floor {
        return None;
    }
    let signed_landing = storeys
        .upper_home
        .get(&floor.level)
        .into_iter()
        .flatten()
        .find(|room| room.program == UpperProgram::StairLanding);
    let is_hall = |point| {
        floor.cell(point) == Some(Cell::Room(RoomKind::Circulation))
            || signed_landing.is_some_and(|room| room.cells.binary_search(&point).is_ok())
    };
    let mut reserved = Reservations::new(building, storeys, floor);
    for room in building.domestic_rooms(floor.level) {
        for fixture in &room.fixtures {
            reserved.occupied.extend(fixture.footprint.iter().copied());
            reserved.approaches.extend(fixture.working.iter().copied());
        }
        if let Some(bedroom) = &room.bedroom {
            reserved
                .occupied
                .extend(bedroom.storage.iter().map(|s| s.slot.point));
            reserved
                .approaches
                .extend(bedroom.storage.iter().map(|s| s.stand));
        }
    }
    let stairs: Vec<_> = storeys
        .stairs
        .iter()
        .filter(|flight| flight.upper.level == floor.level)
        .map(|flight| flight.upper.point)
        .collect();
    let hall = hall_distances(floor, &stairs, |p| {
        is_hall(p) && !reserved.occupied.contains(&p)
    });
    if hall.is_empty() {
        return None;
    }
    // The original fallback hall has only circulation cells. A v66 landing
    // may instead be signed as Living, so check its extant wall dressing.
    let dressed_walls: BTreeSet<_> = if signed_landing.is_some() {
        room_dressings(seed, version, building, floor)
            .into_iter()
            .filter(|mark| mark.mount == DressingMount::Wall)
            .map(|mark| (mark.anchor, (mark.facing + 2) % 4))
            .collect()
    } else {
        BTreeSet::new()
    };
    let clear = |point| !reserved.protects_body(point) && !reserved.occupied.contains(&point);
    let draw = sample(
        seed,
        DISPLAY ^ u64::from(floor.level as u8),
        building.id.x,
        building.id.y,
    );
    let mut best = None;
    for (&inside, &distance) in &hall {
        if distance < 2 || !clear(inside) || near_stair_opening(storeys, floor.level, inside) {
            continue;
        }
        for facing in 0..4 {
            let outward = DIRECTIONS[usize::from((facing + 2) % 4)];
            if dressed_walls.contains(&(inside, facing))
                || !backed_by_wall(floor, inside, outward)
                || aperture(floor, seed, building, inside, outward)
            {
                continue;
            }
            let wall = step(inside, facing + 2);
            let internal = if floor.edge_between(inside, wall).is_some() {
                floor.cell(wall).is_some_and(|c| c != Cell::Opening)
            } else {
                floor
                    .cell(step(wall, facing + 2))
                    .is_some_and(|c| c != Cell::Opening)
            };
            let approach = step(inside, facing);
            let deep = hall.contains_key(&approach)
                && clear(approach)
                && floor.edge_between(inside, approach).is_none()
                && !near_stair_opening(storeys, floor.level, approach)
                && [step(inside, facing + 1), step(inside, facing + 3)]
                    .into_iter()
                    .all(|p| !reserved.protects_opening(p));
            let rank = sample(draw, DISPLAY ^ u64::from(facing), inside.x, inside.y);
            let score = (internal, deep, std::cmp::Reverse(distance), rank);
            if best.is_none_or(|(old, _, _, _)| score > old) {
                best = Some((score, inside, wall, facing));
            }
        }
    }
    let ((_, deep, _, rank), inside, wall, facing) = best?;
    Some(finish(inside, wall, facing, deep, school(), rank))
}

fn hall_distances(
    floor: &FloorPlan,
    stairs: &[Point],
    hall: impl Fn(Point) -> bool,
) -> BTreeMap<Point, u8> {
    use std::collections::btree_map::Entry;

    let mut reached = BTreeMap::new();
    let mut pending = VecDeque::new();
    for &start in stairs {
        if hall(start) && reached.insert(start, 0).is_none() {
            pending.push_back((start, 0));
        }
    }
    while let Some((point, steps)) = pending.pop_front() {
        if steps >= MAX_STAIR_STEPS {
            continue;
        }
        for next in neighbors(point) {
            if hall(next)
                && floor.edge_between(point, next).is_none()
                && let Entry::Vacant(entry) = reached.entry(next)
            {
                entry.insert(steps + 1);
                pending.push_back((next, steps + 1));
            }
        }
    }
    reached
}

fn near_stair_opening(storeys: &BuildingStoreys, level: i8, point: Point) -> bool {
    storeys
        .stairs
        .iter()
        .filter(|s| level == s.upper.level || level == s.lower.level)
        .flat_map(|s| s.treads.into_iter().chain([s.upper.point, s.lower.point]))
        .any(|p| p.x.abs_diff(point.x) + p.y.abs_diff(point.y) <= 1)
}

fn finish(
    inside: Point,
    wall: Point,
    facing: u8,
    deep: bool,
    school: DesignSchool,
    rank: u64,
) -> LandingDisplay {
    use LandingPropKind::{Books, Ceramics, SmallPlant};

    let variant = rank as u8;
    let sign = if variant & 1 == 0 { 1 } else { -1 };
    let (size_mm, width_mm, depth_mm, kinds) = match school {
        DesignSchool::ArtsAndCrafts => ([520, 416], 788, 185, [Ceramics, SmallPlant]),
        DesignSchool::ArtDeco => ([480, 460], 758, 176, [Ceramics, Books]),
        DesignSchool::Bauhaus => ([460, 390], 738, 165, [Books, SmallPlant]),
    };
    let art = LandingArt {
        center_mm: [-140 * sign, if deep { 1550 } else { 1490 }],
        size_mm,
    };
    let sconce = LandingSconce {
        center_mm: [288 * sign, 1740],
    };
    let ledge = deep.then(|| LandingLedge {
        width_mm,
        depth_mm,
        height_mm: 940,
        props: std::array::from_fn(|i| LandingPropSocket {
            kind: kinds[i],
            offset_mm: [(-182 + 364 * i as i16) * sign, (depth_mm / 2) as i16],
            variant: (rank >> (24 + 8 * i)) as u8,
        }),
    });
    LandingDisplay {
        inside,
        wall,
        facing,
        school,
        variant,
        art,
        sconce,
        ledge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storeys::{FloorCell, FloorEdge, FloorEdgeKind, StairFlight, StoreyPosition};

    fn fixture(wide: bool, exposed_to_door: bool, wall: FloorEdgeKind) -> BuildingPlan {
        let at = |x, y| Point::new(-7 + x, -9 + y);
        let stair = StairFlight {
            lower: StoreyPosition {
                point: at(0, -4),
                level: 0,
            },
            upper: StoreyPosition {
                point: at(0, 0),
                level: 1,
            },
            treads: [at(0, -3), at(0, -2), at(0, -1)],
        };
        let inside = at(0, 2);
        let mut cells: Vec<_> = (0..=3)
            .map(|y| FloorCell {
                point: at(0, y),
                kind: if y == 3 && exposed_to_door {
                    Cell::Door
                } else {
                    Cell::Room(RoomKind::Circulation)
                },
            })
            .chain(wide.then_some(FloorCell {
                point: at(1, 2),
                kind: Cell::Room(RoomKind::Circulation),
            }))
            .chain([FloorCell {
                point: at(-1, 2),
                kind: Cell::Room(RoomKind::Rest),
            }])
            .collect();
        cells.sort_by_key(|cell| cell.point);
        let floor = FloorPlan {
            edges: vec![FloorEdge::new(inside, at(-1, 2), wall)],
            level: 1,
            cells,
            props: Vec::new(),
        };
        BuildingPlan {
            id: at(0, -5),
            kind: BuildingKind::House,
            storeys: 2,
            door: at(0, -5),
            supply: at(1, -4),
            tiles: Vec::new(),
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: BTreeMap::new(),
                lodging: BTreeMap::new(),
                kitchen_runs: BTreeMap::new(),
                domestic_rooms: BTreeMap::new(),
                seating: BTreeMap::new(),
                id: at(0, -5),
                floors: vec![floor],
                stairs: vec![stair],
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        }
    }

    fn display(
        building: &BuildingPlan,
        version: u32,
        school: DesignSchool,
    ) -> Option<LandingDisplay> {
        fit(
            42,
            version,
            building,
            building.resolved_storeys.as_ref()?.floor(1)?,
            || school,
        )
    }

    #[test]
    fn narrow_landing_keeps_wall_only_and_archives_stay_clear() {
        let building = fixture(false, false, FloorEdgeKind::Wall);
        assert!(display(&building, SINCE - 1, DesignSchool::ArtDeco).is_none());
        let fitted = display(&building, SINCE, DesignSchool::ArtDeco).unwrap();
        assert_eq!(fitted.inside, Point::new(-7, -7));
        assert_eq!(fitted.wall, Point::new(-8, -7));
        assert_eq!(fitted.facing, 1);
        assert!(fitted.ledge.is_none());
        assert!(
            display(
                &fixture(false, true, FloorEdgeKind::Wall),
                SINCE,
                DesignSchool::ArtDeco
            )
            .is_none()
        );
        assert!(
            display(
                &fixture(false, false, FloorEdgeKind::Window),
                SINCE,
                DesignSchool::ArtDeco
            )
            .is_none()
        );
    }

    #[test]
    fn signed_landing_shelf_keeps_its_only_supported_bay() {
        use crate::furnishing::upper_home::{UpperRoom, WallShelf};

        let mut building = fixture(true, false, FloorEdgeKind::Wall);
        let storeys = building.resolved_storeys.as_mut().unwrap();
        let shelf = WallShelf {
            anchor: Point::new(-7, -7),
            wall: Point::new(-8, -7),
            facing: 1,
            approach: Point::new(-6, -7),
        };
        storeys.upper_home.insert(
            1,
            vec![UpperRoom {
                program: UpperProgram::StairLanding,
                building: building.id,
                level: 1,
                entrance: StoreyPosition {
                    point: building.door,
                    level: 0,
                },
                landing: storeys.stairs[0].upper,
                cells: storeys.floors[0]
                    .cells
                    .iter()
                    .filter(|c| c.kind == Cell::Room(RoomKind::Circulation))
                    .map(|c| c.point)
                    .collect(),
                shelves: vec![shelf],
                activities: Vec::new(),
                pantry: None,
                frontage: None,
                walls: Vec::new(),
            }],
        );
        assert!(display(&building, SINCE, DesignSchool::ArtsAndCrafts).is_none());
        assert_eq!(
            building.resolved_storeys.as_ref().unwrap().upper_home[&1][0].shelves,
            vec![shelf],
        );
    }

    #[test]
    fn wide_landing_seats_both_signed_props_and_school_fits_within_its_bay() {
        let building = fixture(true, false, FloorEdgeKind::Wall);
        let mut designs = BTreeSet::new();
        for school in DesignSchool::ALL {
            let fitted = display(&building, SINCE, school).unwrap();
            let ledge = fitted.ledge.unwrap();
            let [left, right] = ledge.props;
            assert_eq!(fitted.school, school);
            assert!(designs.insert(fitted.art.size_mm));
            assert!(fitted.art.center_mm[0].unsigned_abs() + fitted.art.size_mm[0] / 2 <= 400);
            assert!(fitted.sconce.center_mm[0].unsigned_abs() + 100 <= 400);
            assert_ne!(left.kind, right.kind);
            assert!(left.offset_mm[0].abs_diff(right.offset_mm[0]) >= 320);
            for prop in ledge.props {
                assert!(prop.offset_mm[0].unsigned_abs() + 112 <= ledge.width_mm / 2);
                assert!(prop.offset_mm[1].unsigned_abs() + 63 <= ledge.depth_mm);
                assert!(prop.offset_mm[1] >= 63);
            }
            assert!(ledge.depth_mm <= 185);
        }
    }
}
