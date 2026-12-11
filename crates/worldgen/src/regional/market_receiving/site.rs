use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

use crate::{Point, Terrain, region::Settlement, sample};

use super::{
    MarketCartRoute, MarketReceiving, MarketReceivingAtlas, MarketReceivingKind,
    MarketReceivingStation, MarketReceivingTile, MarketStaffWash, RegionalWorld,
};
use crate::regional::{
    MARKET_PORTER_REGION_GENERATOR_VERSION, MarketPavilion, MarketPavilionKind, MarketStallKind,
    PrimaryCrop, PrimaryPlot,
};

const SITE_SALT: u64 = 0xf9d3_520b_b829_f5d1;
const CATCHMENT_METRES: u32 = 36_000;
const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Copy)]
struct Frame {
    origin: Point,
    inward: i32,
    along: i32,
}

impl Frame {
    fn at(self, inward: i32, along: i32) -> Point {
        Point::new(
            self.origin.x + self.inward * inward,
            self.origin.y + self.along * along,
        )
    }
}

#[derive(Clone, Copy)]
struct Program {
    kind: MarketReceivingKind,
    length: i32,
    width: i32,
    dock_capacity: u16,
    reserve_capacity: u16,
}

const COMPACT: Program = Program {
    kind: MarketReceivingKind::Compact,
    length: 6,
    width: 6,
    dock_capacity: 8,
    reserve_capacity: 12,
};

const EXTENDED: Program = Program {
    kind: MarketReceivingKind::Extended,
    length: 8,
    width: 7,
    dock_capacity: 12,
    reserve_capacity: 18,
};

pub(super) fn fit(
    world: &RegionalWorld,
    market: &MarketPavilion,
    accepted: &MarketReceivingAtlas,
) -> Option<MarketReceiving> {
    let anchor = world.atlas().sample(market.court.id)?.settlement?;
    let rank = sample(
        world.seed(),
        SITE_SALT,
        market.court.id.x,
        market.court.id.y,
    );
    let mut sides = [0, 1];
    let mut signs = [-1, 1];
    if rank & 1 != 0 {
        sides.reverse();
    }
    if rank & 2 != 0 {
        signs.reverse();
    }
    let programs: &[Program] = if market.kind == MarketPavilionKind::Extended {
        &[EXTENDED, COMPACT]
    } else {
        &[COMPACT]
    };
    for &program in programs {
        for side in sides {
            for along in signs {
                let frame = Frame {
                    origin: market.court.entrances[side],
                    inward: if side == 0 { 1 } else { -1 },
                    along,
                };
                let context = Fit {
                    world,
                    market,
                    accepted,
                    anchor,
                    frame,
                };
                for bay in [12, 17, 22, 27] {
                    if let Some(receiving) = context.annex(program, bay) {
                        return Some(receiving);
                    }
                }
            }
        }
    }
    None
}

struct Fit<'a> {
    world: &'a RegionalWorld,
    market: &'a MarketPavilion,
    accepted: &'a MarketReceivingAtlas,
    anchor: Settlement,
    frame: Frame,
}

impl Fit<'_> {
    fn annex(&self, program: Program, bay: i32) -> Option<MarketReceiving> {
        use MarketReceivingTile::*;

        let at = |inward, along| self.frame.at(inward, along);
        let frontage = 2;
        let rear = frontage + program.length - 1;
        let low = bay - (program.width - 1) / 2;
        let high = low + program.width - 1;
        let dock_door = at(frontage, bay);
        let cart_door = at(rear, bay);
        let cooler = (program.kind == MarketReceivingKind::Extended).then_some(frontage + 3);
        let cooler_door = cooler.map(|column| at(column, bay));
        let grade = self.grade(dock_door)?;
        let mut cells = BTreeMap::new();
        for x in frontage..=rear {
            for y in low..=high {
                let p = at(x, y);
                if self.market.court.tile(p).is_some() || self.lot_grade(p) != Some(grade) {
                    return None;
                }
                let role = if p == dock_door || p == cart_door || cooler_door == Some(p) {
                    Door
                } else if x == frontage || x == rear || y == low || y == high || cooler == Some(x) {
                    Wall
                } else if cooler.is_some_and(|column| x > column) {
                    ColdFloor
                } else {
                    Floor
                };
                cells.insert(p, role);
            }
        }

        let facing = if self.frame.along > 0 { 2 } else { 0 };
        let station = |x, capacity| MarketReceivingStation {
            point: at(x, bay - 1),
            stand: at(x, bay),
            facing,
            capacity,
        };
        let receiving = station(frontage + 1, program.dock_capacity);
        let sort = station(frontage + 2, 0);
        let reserve = station(rear - 2, program.reserve_capacity);
        cells.insert(receiving.point, Receiving);
        cells.insert(sort.point, Sort);
        cells.insert(reserve.point, Reserve);

        let staff_wash = if self.world.version() >= MARKET_PORTER_REGION_GENERATOR_VERSION {
            // The staff alcove opens off the axle aisle, directly across from intake.
            let wash = MarketStaffWash {
                point: at(frontage + 1, bay + 2),
                stand: at(frontage + 1, bay + 1),
                backing: at(frontage + 1, bay + 3),
                facing: (facing + 2) % 4,
            };
            let fits = cells.get(&wash.point) == Some(&Floor)
                && cells.get(&wash.stand) == Some(&Floor)
                && cells.get(&wash.backing) == Some(&Wall);
            if fits {
                cells.insert(wash.point, StaffWash);
            }
            fits.then_some(wash)
        } else {
            None
        };

        if !(0..frontage).all(|x| self.original_pavement(at(x, bay), grade)) {
            return None;
        }
        let route: Vec<_> = (bay - 6..=bay + 6).map(|y| at(-2, y)).collect();
        let vehicle_bay = at(-2, bay);
        if !self.street_fits(bay, grade) {
            return None;
        }
        // Mark only the stopped bay, leaving the original transport surface
        // and every other through street cell untouched.
        for y in bay - 3..=bay + 3 {
            for x in -3..=-1 {
                cells.insert(at(x, y), Vehicle);
            }
        }

        let outside = at(rear + 1, bay);
        if self
            .lot_grade(outside)
            .is_none_or(|outside_grade| outside_grade.abs_diff(grade) > 1)
        {
            return None;
        }
        let mut carts = Vec::new();
        for stall in self
            .market
            .stalls
            .iter()
            .filter(|stall| stall.kind == MarketStallKind::Produce)
        {
            // The two vendor rows sit on opposite sides of an uninterrupted
            // public passage. A marked perpendicular crossing serves the far
            // row before the cart reaches the roof and never shares that aisle.
            let mut traversable = |p| self.cart_grade(&cells, at(rear + 3, 0).x, p);
            let trail = cart_path(outside, stall.back, &mut traversable)?;
            let mut path: Vec<_> = (rear - 2..=rear).map(|x| at(x, bay)).collect();
            path.extend(trail);
            carts.push(MarketCartRoute {
                stall: stall.point,
                path,
            });
        }
        for cart in &carts {
            for &p in &cart.path {
                if cells.contains_key(&p) {
                    continue;
                }
                if self.market.tile(p).is_none() && self.world.tile(p).terrain == Terrain::Grass {
                    cells.insert(p, Walk);
                } else if self.in_passage(p) {
                    cells.insert(p, Crossing);
                }
            }
        }

        let delivery_road = route[0];
        let (source, source_shed, source_access) = orchard(self.world, delivery_road)?;
        let a = at(frontage, low);
        let b = at(rear, high);
        Some(MarketReceiving {
            court: self.market.court.id,
            source,
            source_shed,
            source_access,
            kind: program.kind,
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
            delivery_road,
            vehicle_bay,
            truck_route: route,
            dock_door,
            cart_door,
            cooler_door,
            receiving,
            sort,
            reserve,
            staff_wash,
            cart_routes: carts,
            cells,
        })
    }

    fn grade(&self, p: Point) -> Option<u16> {
        let sample = self.world.atlas().sample(p)?;
        (!sample.water && sample.settlement?.id == self.anchor.id).then_some(sample.elevation_m)
    }

    fn original_pavement(&self, p: Point, grade: u16) -> bool {
        let tile = self.world.tile(p);
        tile.terrain == Terrain::Pavement
            && tile.feature.is_none()
            && self
                .grade(p)
                .is_some_and(|elevation| elevation.abs_diff(grade) <= 1)
            && self.world.building_id_at(p).is_none()
            && !self.world.ground_detail_blocks_at(p)
    }

    fn lot_grade(&self, p: Point) -> Option<u16> {
        let grade = self.grade(p)?;
        let tile = self.world.tile(p);
        (tile.terrain == Terrain::Grass
            && tile.feature.is_none()
            && self.accepted.at(p).is_none()
            && self.world.projected_site_tile(p, grade).is_none()
            && self.world.building_id_at(p).is_none()
            && self.world.urban_verge_plant_at(p).is_none()
            && !self.world.ground_detail_blocks_at(p))
        .then_some(grade)
    }

    fn street_fits(&self, bay: i32, grade: u16) -> bool {
        // Raster includes the whole 1.9 × 4.5m van (plus at least
        // 0.25m clearance) at all interpolated positions along the straight
        // arrival and departure segment. Keep two more roadway tiles open.
        for y in bay - 9..=bay + 9 {
            for x in -5..=-1 {
                let p = self.frame.at(x, y);
                let tile = self.world.tile(p);
                if tile.terrain != Terrain::Road
                    || tile.feature.is_some()
                    || self
                        .grade(p)
                        .is_none_or(|elevation| elevation.abs_diff(grade) > 1)
                    || self.accepted.at(p).is_some()
                {
                    return false;
                }
            }
        }
        super::super::feed_mills::site::valid_grade(
            self.world,
            &(bay - 6..=bay + 6)
                .map(|y| self.frame.at(-2, y))
                .collect::<Vec<_>>(),
        )
    }

    fn in_passage(&self, p: Point) -> bool {
        p.y.abs_diff(self.market.court.id.y) <= 1 && self.market.court.tile(p).is_some()
    }

    fn cart_grade(
        &self,
        annex: &BTreeMap<Point, MarketReceivingTile>,
        crossing_x: i32,
        p: Point,
    ) -> Option<u16> {
        if annex.contains_key(&p)
            || (self.in_passage(p) && (p.x != crossing_x || self.market.contains_roof(p)))
        {
            return None;
        }
        let grade = self.grade(p)?;
        if self.market.tile(p).is_some_and(|role| !role.solid()) {
            let tile = self.world.tile(p);
            return (tile.terrain == Terrain::Pavement && tile.feature.is_none()).then_some(grade);
        }
        self.lot_grade(p)
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn orchard(world: &RegionalWorld, door: Point) -> Option<(PrimaryPlot, Point, Point)> {
    let mut farms: Vec<_> = world
        .farmsteads()
        .iter()
        .filter(|farm| distance(farm.access, door) <= CATCHMENT_METRES)
        .collect();
    farms.sort_unstable_by_key(|farm| (distance(farm.access, door), farm.id));
    farms.into_iter().find_map(|farm| {
        let at = world.tile(farm.access);
        if at.terrain != Terrain::Road
            || at.feature.is_some()
            || !world.atlas().county_road(farm.access)
        {
            return None;
        }
        let plot = world.primary_plot(*farm, PrimaryCrop::Orchard)?;
        Some((plot, farm.shed, farm.access))
    })
}

fn cart_path(
    start: Point,
    goal: Point,
    mut terrain: impl FnMut(Point) -> Option<u16>,
) -> Option<Vec<Point>> {
    let reach = distance(start, goal) + 20;
    let start_grade = terrain(start)?;
    let mut scores = BTreeMap::from([(start, (0, start))]);
    let mut pending = BinaryHeap::from([Reverse((distance(start, goal), 0, start, start_grade))]);
    while let Some(Reverse((_, cost, here, grade))) = pending.pop() {
        if cost != scores[&here].0 {
            continue;
        }
        if here == goal {
            let mut path = vec![goal];
            let mut p = goal;
            while p != start {
                p = scores[&p].1;
                path.push(p);
            }
            path.reverse();
            return Some(path);
        }
        for (dx, dy) in DIRECTIONS {
            let next = Point::new(here.x + dx, here.y + dy);
            let next_cost = cost + 1;
            let score = next_cost + distance(next, goal);
            if score > reach
                || scores
                    .get(&next)
                    .is_some_and(|&(known, _)| known <= next_cost)
            {
                continue;
            }
            if let Some(next_grade) = terrain(next)
                && next_grade.abs_diff(grade) <= 1
            {
                scores.insert(next, (next_cost, here));
                pending.push(Reverse((score, next_cost, next, next_grade)));
            }
        }
    }
    None
}
