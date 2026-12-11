//! Measure hypothetical apartment envelopes against occupied, generated v26 housing blocks.
//! Writes one CSV witness per feasible acquisition class, block and shell size.
//! Alternatives overlap. A zero-fit block still gets a row for each tested size.
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, Terrain,
    regional::{COMPACT_ATTACHED_REGION_GENERATOR_VERSION, HousingMixPair, RegionalWorld},
};

const AREAS: [(u64, &str, Point); 3] = [
    (42, "metro", Point::new(51766, -213394)),
    (101, "metro", Point::new(43159, -205622)),
    (101, "regional", Point::new(-118977, 289669)),
];

fn offset(p: Point, dx: i32, dy: i32) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

#[derive(Clone, Copy)]
struct Rect {
    lo: Point,
    hi: Point,
} // hi is exclusive
impl Rect {
    fn contains(self, p: Point) -> bool {
        (self.lo.x..self.hi.x).contains(&p.x) && (self.lo.y..self.hi.y).contains(&p.y)
    }
    fn points(self) -> impl Iterator<Item = Point> {
        (self.lo.y..self.hi.y)
            .flat_map(move |y| (self.lo.x..self.hi.x).map(move |x| Point::new(x, y)))
    }
    fn index(self, p: Point) -> usize {
        assert!(self.contains(p));
        ((p.y - self.lo.y) * (self.hi.x - self.lo.x) + p.x - self.lo.x) as usize
    }
}

#[derive(Clone, Copy)]
struct Cell {
    terrain: Terrain,
    shell: bool,
    clear: bool,
    height: u16,
}

struct Building {
    door: Point,
    kind: BuildingKind,
    units: usize,
    projection: BTreeSet<Point>,
    approach: Vec<Point>,
    donor: bool,
}

struct Block {
    bounds: Rect,
    cells: Vec<Cell>,
    buildings: Vec<Building>,
}

fn protected_site(world: &RegionalWorld, p: Point) -> bool {
    world.industrial_site_at(p).is_some()
        || world.civic_site_at(p).is_some()
        || world.fringe_site_at(p).is_some()
        || world.employment_estate_at(p).is_some()
        || world.settlement_tract_at(p).is_some()
        || world.urban_district_at(p).is_some()
        || world.tract_donor_at(p).is_some()
        || world.urban_donor_at(p).is_some()
        || world.fringe_donor_at(p).is_some()
}

impl Block {
    fn cell(&self, p: Point) -> Cell {
        self.cells[self.bounds.index(p)]
    }

    fn read(world: &RegionalWorld, pair: &HousingMixPair) -> Self {
        let bounds = Rect {
            lo: pair.min,
            hi: offset(pair.max, 1, 1),
        };
        let first = pair.min.chunk();
        let last = pair.max.chunk();
        let mut chunks = BTreeMap::new();
        let mut plans = BTreeMap::new();
        let mut protected: BTreeSet<_> = pair.street_route().into_iter().collect();
        for b in &pair.buildings {
            assert_eq!(b.door.x, b.sidewalk.x);
            for y in b.door.y.min(b.sidewalk.y)..=b.door.y.max(b.sidewalk.y) {
                protected.insert(Point::new(b.door.x, y));
            }
        }
        let mut courts = BTreeSet::new();
        for cy in first.y..=last.y {
            for cx in first.x..=last.x {
                let coord = ChunkCoord::new(cx, cy);
                chunks.insert(coord, world.chunk(coord));
                for plan in world.buildings_in_chunk(coord) {
                    plans.entry(plan.door).or_insert(plan);
                }
                for court in world.courts_in_chunk(coord) {
                    courts.extend(court.tiles().map(|(p, _)| p));
                }
            }
        }
        let farm_buildings: BTreeSet<_> = world
            .farmsteads()
            .iter()
            .flat_map(|f| [f.house, f.shed])
            .collect();
        let cells = bounds
            .points()
            .map(|p| {
                let tile = chunks[&p.chunk()].tile(p).unwrap();
                let sample = world.atlas().sample(p).unwrap();
                let reserved = sample.settlement.is_none_or(|s| s.id != pair.settlement)
                    || sample.water
                    || tile.feature.is_some_and(|_| tile.terrain != Terrain::Floor)
                    || courts.contains(&p)
                    || protected_site(world, p);
                let shell = !reserved
                    && sample.road.is_none()
                    && !protected.contains(&p)
                    && matches!(
                        tile.terrain,
                        Terrain::Grass | Terrain::Field | Terrain::Floor
                    );
                // Outdoors only. Existing building walls and doors are never used as an approach.
                let clear = !reserved
                    && tile.walkable()
                    && tile.feature.is_none()
                    && matches!(
                        tile.terrain,
                        Terrain::Grass | Terrain::Field | Terrain::Pavement | Terrain::Road
                    )
                    && !world.ground_detail_blocks_at(p);
                Cell {
                    terrain: tile.terrain,
                    shell,
                    clear,
                    height: sample.elevation_m,
                }
            })
            .collect();
        let mut block = Self {
            bounds,
            cells,
            buildings: vec![],
        };
        for plan in plans.into_values() {
            let BuildingPlan {
                door,
                kind,
                tiles,
                resolved_storeys,
                dwellings,
                ..
            } = plan;
            let mut projection: BTreeSet<_> = tiles.into_iter().collect();
            if let Some(stack) = resolved_storeys {
                projection.extend(
                    stack
                        .floors
                        .iter()
                        .flat_map(|f| f.cells.iter().map(|c| c.point)),
                );
            }
            if !projection.iter().any(|&p| bounds.contains(p)) {
                continue;
            }
            let units = dwellings.len();
            let donor = matches!(kind, BuildingKind::House | BuildingKind::Apartment)
                && units > 0
                && door != world.first_outpost()
                && !farm_buildings.contains(&door)
                && !pair.buildings.iter().any(|b| b.door == door)
                && world.attached_bay_at(door).is_none()
                && projection
                    .iter()
                    .all(|&p| bounds.contains(p) && block.cell(p).shell);
            let mut approach = block.existing_approach(door);
            if kind == BuildingKind::Shop
                && let Some(shop) = world.shop_access_at(door)
            {
                approach.extend(shop.resident_approach);
            }
            block.buildings.push(Building {
                door,
                kind,
                units,
                projection,
                approach,
                donor,
            });
        }
        block
    }

    // Preserve one existing straight walk to pavement for each surviving building where
    // that walk exists. The housing-mix pair's published approaches are also reserved.
    fn existing_approach(&self, door: Point) -> Vec<Point> {
        let mut paths = vec![];
        for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            let mut path = vec![];
            for distance in 1..=24 {
                let p = offset(door, dx * distance, dy * distance);
                if !self.bounds.contains(p) || !self.cell(p).clear {
                    break;
                }
                path.push(p);
                if self.cell(p).terrain == Terrain::Pavement {
                    paths.push(path);
                    break;
                }
            }
        }
        paths.into_iter().min_by_key(Vec::len).unwrap_or_default()
    }

    // Walk from a real street centreline through contiguous asphalt and sidewalk.
    fn sidewalk(&self, street: Point, inward: Point) -> Option<Point> {
        let at = |d| offset(street, inward.x * d, inward.y * d);
        if self.cell(street).terrain != Terrain::Road {
            return None;
        }
        let mut pavement = None;
        let mut height = self.cell(street).height;
        for d in 0..=16 {
            let p = at(d);
            if !self.bounds.contains(p) {
                return None;
            }
            let c = self.cell(p);
            if !c.clear || height.abs_diff(c.height) > 1 {
                return None;
            }
            height = c.height;
            match c.terrain {
                Terrain::Road if pavement.is_none() => {}
                Terrain::Pavement => pavement = Some(p),
                Terrain::Grass | Terrain::Field => return pavement,
                _ => return None,
            }
        }
        None
    }
}

struct Fit {
    street: Point,
    walk: Point,
    door: Point,
    shell: Rect,
    units: usize,
    acquired: Vec<(usize, usize)>,
}

impl Block {
    fn fit(
        &self,
        street: Point,
        walk: Point,
        inward: Point,
        setback: i32,
        frontage: i32,
        depth: i32,
    ) -> Option<Fit> {
        let at = |d| offset(walk, inward.x * d, inward.y * d);
        let door = at(setback);
        let mut height = self.cell(walk).height;
        for d in 1..=setback {
            let p = at(d);
            if !self.bounds.contains(p) {
                return None;
            }
            let c = self.cell(p);
            if height.abs_diff(c.height) > 1
                || (d < setback
                    && (!c.clear || !matches!(c.terrain, Terrain::Grass | Terrain::Field)))
            {
                return None;
            }
            height = c.height;
        }
        let (width, height) = if inward.x == 0 {
            (frontage, depth)
        } else {
            (depth, frontage)
        };
        let lo = if inward.x == 0 {
            offset(
                door,
                -frontage / 2,
                if inward.y < 0 { 1 - depth } else { 0 },
            )
        } else {
            offset(
                door,
                if inward.x < 0 { 1 - depth } else { 0 },
                -frontage / 2,
            )
        };
        let shell = Rect {
            lo,
            hi: offset(lo, width, height),
        };
        if !self.bounds.contains(lo) || !self.bounds.contains(offset(shell.hi, -1, -1)) {
            return None;
        }
        if shell.points().any(|p| !self.cell(p).shell) {
            return None;
        }
        let mut units = 0;
        let mut acquired = vec![];
        let mut covered_floor = 0;
        for (i, b) in self.buildings.iter().enumerate() {
            let overlap = b.projection.iter().filter(|&&p| shell.contains(p)).count();
            if overlap == 0 {
                if b.approach.iter().any(|&p| shell.contains(p)) {
                    return None;
                }
                continue;
            }
            if !b.donor {
                return None;
            }
            covered_floor += b
                .projection
                .iter()
                .filter(|&&p| shell.contains(p) && self.cell(p).terrain == Terrain::Floor)
                .count();
            acquired.push((i, overlap));
            units += b.units;
        }
        // Every old floor metre in the shell must belong to an inventoried donor.
        if shell
            .points()
            .filter(|&p| self.cell(p).terrain == Terrain::Floor)
            .count()
            != covered_floor
        {
            return None;
        }
        Some(Fit {
            street,
            walk,
            door,
            shell,
            units,
            acquired,
        })
    }

    fn survey(&self, seed: u64, window: &str, pair: &HousingMixPair, nominal: (i32, i32)) {
        let mut counts = [0usize; 3];
        let mut witnesses: [Option<Fit>; 3] = [None, None, None];
        for (inward, n) in [
            (Point::new(0, 1), self.bounds.hi.x - self.bounds.lo.x),
            (Point::new(0, -1), self.bounds.hi.x - self.bounds.lo.x),
            (Point::new(1, 0), self.bounds.hi.y - self.bounds.lo.y),
            (Point::new(-1, 0), self.bounds.hi.y - self.bounds.lo.y),
        ] {
            for t in 0..n {
                let street = Point::new(
                    match inward.x {
                        0 => pair.min.x + t,
                        1 => pair.min.x,
                        _ => pair.max.x,
                    },
                    match inward.y {
                        0 => pair.min.y + t,
                        1 => pair.min.y,
                        _ => pair.max.y,
                    },
                );
                let Some(walk) = self.sidewalk(street, inward) else {
                    continue;
                };
                for (front, depth) in [nominal, (nominal.1, nominal.0)] {
                    for setback in [2, 4, 6] {
                        let Some(fit) = self.fit(street, walk, inward, setback, front, depth)
                        else {
                            continue;
                        };
                        let class = if fit.acquired.is_empty() {
                            0
                        } else if fit
                            .acquired
                            .iter()
                            .all(|&(i, k)| k == self.buildings[i].projection.len())
                        {
                            1
                        } else {
                            2
                        };
                        counts[class] += 1;
                        let rank = |f: &Fit| (f.units, f.acquired.len(), f.door, f.shell.lo);
                        if witnesses[class]
                            .as_ref()
                            .is_none_or(|old| rank(&fit) < rank(old))
                        {
                            witnesses[class] = Some(fit);
                        }
                    }
                }
            }
        }
        let prefix = format!(
            "{seed},{window},{},{},{},{},{},{},{},{},{},{},{}",
            pair.settlement,
            xy(pair.block),
            xy(pair.min),
            xy(pair.max),
            nominal.0,
            nominal.1,
            counts[0],
            counts[1],
            counts[2],
            self.buildings.len(),
            self.buildings.iter().filter(|b| b.donor).count()
        );
        if counts == [0; 3] {
            println!("{prefix},none,,,,,,,,,,,,,,");
        }
        for (c, fit) in witnesses.into_iter().enumerate() {
            if let Some(f) = fit {
                let ledger = f
                    .acquired
                    .iter()
                    .map(|&(i, inside)| {
                        let b = &self.buildings[i];
                        format!(
                            "{}:{}:{:?}:{}:{}:{}",
                            b.door.x,
                            b.door.y,
                            b.kind,
                            b.units,
                            b.projection.len(),
                            inside
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                let terrain_range = f
                    .shell
                    .points()
                    .map(|p| self.cell(p).height)
                    .fold((u16::MAX, 0u16), |(lo, hi), h| (lo.min(h), hi.max(h)));
                println!(
                    "{prefix},{},{},{},{},{},{},{},{},{},{}",
                    ["vacant", "enclosed", "extend"][c],
                    xy(f.street),
                    xy(f.walk),
                    xy(f.door),
                    xy(f.shell.lo),
                    xy(f.shell.hi),
                    f.units,
                    ledger,
                    terrain_range.0,
                    terrain_range.1
                );
            }
        }
    }
}

fn xy(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

fn main() {
    println!(
        "seed,window,settlement,block_x,block_y,street_min_x,street_min_y,street_max_x,street_max_y,size_a,size_b,vacant_proposals,enclosed_proposals,extend_proposals,buildings,eligible_donors,class,road_x,road_y,pavement_x,pavement_y,entrance_x,entrance_y,shell_min_x,shell_min_y,shell_end_x,shell_end_y,displaced_units,whole_donor_ledger,elevation_min_m,elevation_max_m"
    );
    for seed in [42, 101] {
        let world =
            RegionalWorld::with_version(seed, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
        for (_, name, min) in AREAS.iter().copied().filter(|w| w.0 == seed) {
            let mut pairs = BTreeMap::new();
            for y in (min.y..min.y + 1000).step_by(48) {
                for x in (min.x..min.x + 1000).step_by(48) {
                    if let Some(pair) = world.housing_mix_at(Point::new(x, y)) {
                        pairs.insert((pair.settlement, pair.block), pair);
                    }
                }
            }
            eprintln!(
                "seed {seed} {name} min {}: {} sampled housing blocks",
                xy(min),
                pairs.len()
            );
            for pair in pairs.into_values() {
                let block = Block::read(&world, &pair);
                for shell in [(28, 32), (36, 62)] {
                    block.survey(seed, name, &pair, shell);
                }
            }
        }
    }
}
