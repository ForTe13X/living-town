//! Fit a staff entrance into the existing side court of a service office.
use super::{
    Block, BlockCache, CommercialBlocks, CommercialUse, District, Point, RegionalWorld,
    ServiceSite, Settlement, Terrain,
};
use crate::{Feature, RoomKind, district::Ground, storeys::FloorCellKind};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OfficeStaffAccess {
    pub door: Point,
    pub inside: Point,
    pub outside: Point,
    /// The clear staff-room position facing an existing fitted work fixture.
    pub working: Point,
    connector: Arc<[Point]>,
}

impl OfficeStaffAccess {
    /// The court path from the outside stand to existing pavement, including both ends.
    pub fn connector(&self) -> &[Point] {
        &self.connector
    }
}

pub(in crate::regional) struct StaffSite {
    pub(in crate::regional) entrance: Point,
    pub(in crate::regional) access: OfficeStaffAccess,
}

#[derive(Default)]
pub(super) struct StaffAccesses(BlockCache<Arc<Vec<StaffSite>>>);

impl StaffAccesses {
    pub(super) fn block(
        &self,
        world: &RegionalWorld,
        commercial: &CommercialBlocks,
        district: District,
        block: Block,
        town: Settlement,
    ) -> Option<Arc<Vec<StaffSite>>> {
        self.0.fit((town.id, block.key), || {
            let sites = commercial.block(world, district, block, town)?;
            let mut offices = sites
                .iter()
                .filter(|site| site.detail.purpose == CommercialUse::ServiceOffice)
                .peekable();
            offices.peek()?;
            let prior = world.side_streets.as_ref()?;
            let originals = prior.original_frontages(world, district, block, town);
            let cottages = prior.cottages(world, district, block, town);
            let yards = world.zoning.as_ref()?.yards(world, district, town, block);
            let mut staff = Vec::new();
            for site in offices {
                let clear = |p: Point| {
                    district.ground(block, p) == Ground::Yard
                        && !originals
                            .iter()
                            .chain(cottages.iter().flat_map(|lots| lots.iter()))
                            .any(|lot| lot.door != site.lot.door && lot.contains(p))
                        && !yards
                            .as_ref()
                            .is_some_and(|yards| yards.iter().any(|yard| yard.surface(p).is_some()))
                        && !sites
                            .iter()
                            .any(|other| other.lot.door != site.lot.door && other.paved(p))
                };
                if let Some(access) = fit(world, town, site, clear) {
                    staff.push(StaffSite {
                        entrance: site.lot.door,
                        access,
                    });
                }
            }
            (!staff.is_empty()).then(|| Arc::new(staff))
        })
    }
}

fn fit(
    world: &RegionalWorld,
    town: Settlement,
    site: &ServiceSite,
    unclaimed: impl Fn(Point) -> bool,
) -> Option<OfficeStaffAccess> {
    let grade = |p| {
        let s = world.atlas.sample(p)?;
        if s.water
            || s.settlement?.id != town.id
            || world.studio_at_envelope(p).is_some()
            || world.projected_site_tile(p, s.elevation_m).is_some()
        {
            return None;
        }
        Some(s)
    };
    let mut court = BTreeMap::new();
    for y in site.court.min.y..site.court.max.y {
        for x in site.court.min.x..site.court.max.x {
            let p = Point::new(x, y);
            if !unclaimed(p) {
                continue;
            }
            let Some(s) = grade(p) else {
                continue;
            };
            let tile = world.compose(p, s, None);
            if tile.feature.is_none()
                && matches!(tile.terrain, Terrain::Grass | Terrain::Pavement)
                && world.driveway_tile(p, s, tile).is_none()
            {
                court.insert(p, s.elevation_m);
            }
        }
    }

    let court_step =
        |a: Point, b: Point| court.get(&b).is_some_and(|h| court[&a].abs_diff(*h) <= 1);
    let center = (site.court.min.x + site.court.max.x - 1) / 2;
    let court_entry = Point::new(center, site.lot.door.y);
    if !court.contains_key(&court_entry) {
        return None;
    }
    let existing_pavement = search(court_entry, |a, b| site.paved(b) && court_step(a, b));
    let plan = site.lot.plan();
    let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
    let staff = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Room(RoomKind::Staff)
                && cell.point != site.lot.service
                && !plan.props.iter().any(|prop| prop.point == cell.point)
        })
        .filter_map(|cell| Some((cell.point, grade(cell.point)?.elevation_m)))
        .collect::<BTreeMap<_, _>>();
    let working = plan
        .props
        .iter()
        .filter(|prop| floor.cell(prop.point) == Some(FloorCellKind::Room(RoomKind::Staff)))
        .map(|prop| adjacent(prop.point, SIDES[usize::from(prop.facing)]))
        .filter(|p| staff.contains_key(p))
        .collect::<BTreeSet<_>>();

    let body = site.lot.rect();
    let (wall_x, dx) = if site.court.max.x == body.min.x {
        (body.min.x, -1)
    } else {
        (body.max.x - 1, 1)
    };
    let mut best: Option<((usize, usize, Point), OfficeStaffAccess)> = None;
    for y in site.court.min.y..site.court.max.y {
        let door = Point::new(wall_x, y);
        let inside = adjacent(door, (-dx, 0));
        let outside = adjacent(door, (dx, 0));
        if site.lot.feature(door) != Some(Feature::Wall) || working.contains(&inside) {
            continue;
        }
        let (Some(inside_height), Some(outside_height), Some(threshold)) =
            (staff.get(&inside), court.get(&outside), grade(door))
        else {
            continue;
        };
        if [inside_height, outside_height]
            .into_iter()
            .any(|h| h.abs_diff(threshold.elevation_m) > 1)
        {
            continue;
        }
        let Some(connector) = shortest(outside, |p| existing_pavement.contains(&p), court_step)
        else {
            continue;
        };
        let Some(staff_path) = shortest(
            inside,
            |p| working.contains(&p),
            |a, b| staff.get(&b).is_some_and(|h| staff[&a].abs_diff(*h) <= 1),
        ) else {
            continue;
        };
        let key = (connector.len(), staff_path.len(), door);
        if best.as_ref().is_none_or(|(old, _)| key < *old) {
            best = Some((
                key,
                OfficeStaffAccess {
                    door,
                    inside,
                    outside,
                    working: *staff_path.last()?,
                    connector: connector.into(),
                },
            ));
        }
    }
    best.map(|(_, access)| access)
}

fn adjacent(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn search(start: Point, step: impl Fn(Point, Point) -> bool) -> BTreeSet<Point> {
    let mut reached = BTreeSet::from([start]);
    let mut frontier = VecDeque::from([start]);
    while let Some(current) = frontier.pop_front() {
        for next in SIDES.map(|side| adjacent(current, side)) {
            if step(current, next) && reached.insert(next) {
                frontier.push_back(next);
            }
        }
    }
    reached
}

fn shortest(
    start: Point,
    goal: impl Fn(Point) -> bool,
    step: impl Fn(Point, Point) -> bool,
) -> Option<Vec<Point>> {
    let mut previous = BTreeMap::from([(start, start)]);
    let mut frontier = VecDeque::from([start]);
    while let Some(current) = frontier.pop_front() {
        if goal(current) {
            let mut p = current;
            let mut path = vec![p];
            while p != start {
                p = previous[&p];
                path.push(p);
            }
            path.reverse();
            return Some(path);
        }
        for next in SIDES.map(|side| adjacent(current, side)) {
            if let std::collections::btree_map::Entry::Vacant(entry) = previous.entry(next)
                && step(current, next)
            {
                entry.insert(current);
                frontier.push_back(next);
            }
        }
    }
    None
}
