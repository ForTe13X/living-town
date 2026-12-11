//! One-metre admission probe for seed 731, village 410, from the v20 edge survey.
//! Run with `cargo run --offline --locked --release -p worldgen --example settlement_edge_fit`.
//! The experiment borrows an existing road approach and checks the full ownership
//! mask for 56 m square blocks on either side of a proposed 7 m access street.
//! A positive result is an exact ground and road fit for this mask. Building
//! programs and junction engineering remain outside the experiment.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;

use worldgen::{
    CivicTile, CourtTile, FringeTile, Point, Terrain,
    region::{LandUse, REGION_MIN_X, REGION_MIN_Y, Settlement},
    regional::{ESTATE_REGION_GENERATOR_VERSION, EstateTile, RegionalWorld},
};

const SEED: u64 = 731;
const VILLAGE: u32 = 410;
const NEIGHBOR: u32 = 409;
const WITNESSES: [Point; 2] = [Point::new(-11_700, -52_020), Point::new(-11_640, -51_960)];
const BLOCK: i32 = 56;
const HALF_STREET: i32 = 3;
const OUTER_BAND: i32 = 1_200;
const MAX_APPROACH: i32 = 120;
const MAX_ELEVATION_RANGE: u16 = 6;

fn squared(a: Point, b: Point) -> i64 {
    (i64::from(a.x) - i64::from(b.x)).pow(2) + (i64::from(a.y) - i64::from(b.y)).pow(2)
}

#[derive(Clone, Copy)]
struct Alignment {
    road: Point,
    forward: [i32; 2],
}

impl Alignment {
    fn at(self, across: i32, ahead: i32) -> Point {
        let [x, y] = self.forward;
        Point::new(
            self.road.x + y * across + x * ahead,
            self.road.y - x * across + y * ahead,
        )
    }

    fn coordinates(self, point: Point) -> (i32, i32) {
        let [x, y] = self.forward;
        let dx = point.x - self.road.x;
        let dy = point.y - self.road.y;
        (y * dx - x * dy, x * dx + y * dy)
    }
}

#[derive(Clone, Copy)]
struct Block {
    across: i32,
    ahead: i32,
}

impl Block {
    fn tiles(self, alignment: Alignment) -> impl Iterator<Item = Point> {
        (self.ahead..self.ahead + BLOCK).flat_map(move |ahead| {
            (self.across..self.across + BLOCK).map(move |across| alignment.at(across, ahead))
        })
    }

    fn bounds(self, alignment: Alignment) -> (Point, Point) {
        let first = alignment.at(self.across, self.ahead);
        let last = alignment.at(self.across + BLOCK - 1, self.ahead + BLOCK - 1);
        (
            Point::new(first.x.min(last.x), first.y.min(last.y)),
            Point::new(first.x.max(last.x) + 1, first.y.max(last.y) + 1),
        )
    }

    fn witness_distance_squared(self, alignment: Alignment, point: Point) -> i64 {
        let (across, ahead) = alignment.coordinates(point);
        squared(
            point,
            alignment.at(
                across.clamp(self.across, self.across + BLOCK - 1),
                ahead.clamp(self.ahead, self.ahead + BLOCK - 1),
            ),
        )
    }
}

struct Fit {
    alignment: Alignment,
    route_steps: usize,
    blocks: Vec<Block>,
    street: Vec<Point>,
    shoulders: [i32; 7],
    grade: (u16, u16),
}

fn occupied_grass(world: &RegionalWorld, point: Point) -> bool {
    world.fringe_tile_at(point).is_some()
        || world.fringe_donor_at(point).is_some()
        || world.civic_site_at(point).is_some()
        || world.industrial_site_at(point).is_some()
        || world.employment_estate_tile_at(point).is_some()
        || world
            .courts_in_chunk(point.chunk())
            .iter()
            .any(|court| court.tile(point).is_some())
}

fn admissible(world: &RegionalWorld, village: Settlement, point: Point) -> Option<u16> {
    let edge_distance = squared(point, village.center).isqrt() as i32 - village.radius;
    let sample = world.atlas().sample(point)?;
    if sample.settlement.is_some()
        || !(0..OUTER_BAND).contains(&edge_distance)
        || sample.land_use != LandUse::Pasture
        || !world.atlas().is_dry_ground(point)
    {
        return None;
    }
    let tile = world.tile(point);
    (tile.terrain == Terrain::Grass && tile.feature.is_none() && !occupied_grass(world, point))
        .then_some(sample.elevation_m)
}

fn shoulders(world: &RegionalWorld, alignment: Alignment) -> Option<[i32; 7]> {
    let dry_road =
        |point| world.tile(point).terrain == Terrain::Road && world.atlas().is_dry_ground(point);
    let mut edges = [0; 7];
    for (offset, across) in (-HALF_STREET..=HALF_STREET).enumerate() {
        if !dry_road(alignment.at(across, 0)) {
            return None;
        }
        let first_ground = (1..=32).find(|&ahead| !dry_road(alignment.at(across, ahead)))?;
        let shoulder = world
            .atlas()
            .sample(alignment.at(across, first_ground - 1))?;
        let ground = world.atlas().sample(alignment.at(across, first_ground))?;
        if ground.elevation_m.abs_diff(shoulder.elevation_m) > 1 {
            return None;
        }
        edges[offset] = first_ground - 1;
    }
    Some(edges)
}

fn street(alignment: Alignment, shoulders: [i32; 7], end: i32) -> impl Iterator<Item = Point> {
    (-HALF_STREET..=HALF_STREET)
        .zip(shoulders)
        .flat_map(move |(across, edge)| {
            (edge + 1..end).map(move |ahead| alignment.at(across, ahead))
        })
}

fn fit(world: &RegionalWorld, village: Settlement, route: &[Point]) -> (Option<Fit>, [usize; 3]) {
    let mut road_points: Vec<_> = route
        .iter()
        .enumerate()
        .filter(|(_, point)| squared(**point, WITNESSES[0]) <= 300 * 300)
        .collect();
    road_points.sort_unstable_by_key(|&(index, point)| (squared(*point, WITNESSES[0]), index));
    let mut land = HashMap::new();
    let mut observed = [0; 3];
    for count in [4, 3] {
        for &(index, &road) in &road_points {
            for forward in [[1, 0], [0, 1], [-1, 0], [0, -1]] {
                let alignment = Alignment { road, forward };
                let Some(edges) = shoulders(world, alignment) else {
                    continue;
                };
                observed[0] += 1;
                let shoulder = *edges.iter().max().expect("seven lanes");
                for approach in (6..=MAX_APPROACH).step_by(2) {
                    let start = shoulder + approach;
                    let left = -HALF_STREET - BLOCK;
                    let right = HALF_STREET + 1;
                    let first = [
                        Block {
                            across: left,
                            ahead: start,
                        },
                        Block {
                            across: right,
                            ahead: start,
                        },
                    ];
                    let rear = [left, right].map(|across| Block {
                        across,
                        ahead: start + BLOCK,
                    });
                    let three_block_variants = if count == 4 { 1 } else { 2 };
                    for variant in 0..three_block_variants {
                        let blocks = first
                            .into_iter()
                            .chain(
                                if count == 4 {
                                    &rear[..]
                                } else {
                                    &rear[variant..variant + 1]
                                }
                                .iter()
                                .copied(),
                            )
                            .collect::<Vec<_>>();
                        let witness_distance = |witness| {
                            blocks
                                .iter()
                                .map(|block| block.witness_distance_squared(alignment, witness))
                                .min()
                                .expect("blocks")
                        };
                        if witness_distance(WITNESSES[0]) != 0
                            || witness_distance(WITNESSES[1]) > 60 * 60
                        {
                            continue;
                        }
                        observed[1] += 1;
                        let street: Vec<_> = street(alignment, edges, start + 2 * BLOCK).collect();
                        let mut lowest = u16::MAX;
                        let mut highest = 0;
                        let points = street
                            .iter()
                            .copied()
                            .chain(blocks.iter().flat_map(|block| block.tiles(alignment)));
                        let clear = points.into_iter().all(|point| {
                            let Some(elevation) = *land
                                .entry(point)
                                .or_insert_with(|| admissible(world, village, point))
                            else {
                                return false;
                            };
                            lowest = lowest.min(elevation);
                            highest = highest.max(elevation);
                            highest - lowest <= MAX_ELEVATION_RANGE
                        });
                        if !clear {
                            continue;
                        }
                        observed[2] += 1;
                        if route[..=index].iter().all(|&p| {
                            matches!(world.tile(p).terrain, Terrain::Road | Terrain::Bridge)
                        }) && route[..=index]
                            .windows(2)
                            .all(|pair| squared(pair[0], pair[1]) == 1)
                        {
                            return (
                                Some(Fit {
                                    alignment,
                                    route_steps: index,
                                    blocks,
                                    street,
                                    shoulders: edges,
                                    grade: (lowest, highest),
                                }),
                                observed,
                            );
                        }
                    }
                }
            }
        }
    }
    (None, observed)
}

fn format(point: Point) -> String {
    format!("({}, {})", point.x, point.y)
}

fn connected(owned: &BTreeSet<Point>) -> bool {
    let mut unseen = owned.clone();
    let mut stack = unseen.pop_first().into_iter().collect::<Vec<_>>();
    while let Some(point) = stack.pop() {
        for (x, y) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let next = Point::new(point.x + x, point.y + y);
            if unseen.remove(&next) {
                stack.push(next);
            }
        }
    }
    unseen.is_empty()
}

fn baseline(world: &RegionalWorld, owned: &BTreeSet<Point>) {
    const PIXEL: i32 = 30;
    let origins: BTreeSet<_> = owned
        .iter()
        .map(|p| {
            Point::new(
                REGION_MIN_X + (p.x - REGION_MIN_X).div_euclid(PIXEL) * PIXEL,
                REGION_MIN_Y + (p.y - REGION_MIN_Y).div_euclid(PIXEL) * PIXEL,
            )
        })
        .collect();
    let mut intensity = [0; 5];
    let mut total_hard = 0;
    for min in &origins {
        let mut hard = 0;
        let mut floor = 0;
        let mut lawn = 0;
        let mut grass = 0;
        for y in min.y..min.y + PIXEL {
            for x in min.x..min.x + PIXEL {
                let point = Point::new(x, y);
                let terrain = world.tile(point).terrain;
                floor += usize::from(terrain == Terrain::Floor);
                hard += usize::from(matches!(
                    terrain,
                    Terrain::Floor | Terrain::Pavement | Terrain::Road | Terrain::Bridge
                ));
                if terrain == Terrain::Grass {
                    grass += usize::from(world.atlas().is_dry_ground(point));
                    lawn += usize::from(
                        world.fringe_tile_at(point) == Some(FringeTile::Lawn)
                            || world.employment_estate_tile_at(point) == Some(EstateTile::Lawn),
                    );
                }
                lawn += usize::from(
                    world
                        .civic_site_at(point)
                        .is_some_and(|site| site.tile(point) == Some(CivicTile::Lawn))
                        || world
                            .courts_in_chunk(point.chunk())
                            .iter()
                            .any(|site| site.tile(point) == Some(CourtTile::Lawn)),
                );
            }
        }
        total_hard += hard;
        let class = match hard {
            720.. => 4,
            450.. => 3,
            180.. => 2,
            _ if grass >= 450 && (floor >= 9 || lawn >= 45) => 1,
            _ => 0,
        };
        intensity[class] += 1;
    }
    println!(
        "Baseline covers {} complete 30 m pixels touching the mask and includes {total_hard} m² of surrounding hard surface. Unclassified, open, low, medium and high pixel counts are {intensity:?}.",
        origins.len()
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let world = RegionalWorld::with_version(SEED, ESTATE_REGION_GENERATOR_VERSION)
        .ok_or("missing region")?;
    let village = world
        .atlas()
        .settlements()
        .iter()
        .find(|site| site.id == VILLAGE)
        .copied()
        .ok_or("missing village")?;
    let route = world
        .road_link_route(VILLAGE, NEIGHBOR)
        .ok_or("missing stitched approach")?;
    if route.first() != Some(&village.center) {
        return Err("unexpected stitched origin".into());
    }
    let (fitted, [frontages, placements, land_fits]) = fit(&world, village, &route);
    println!("# Village 410 land admission experiment");
    println!();
    println!(
        "Seed {SEED}, version {}, settlement center {}, and radius {} m. Survey witness points are {} and {}.",
        world.version(),
        format(village.center),
        village.radius,
        format(WITNESSES[0]),
        format(WITNESSES[1])
    );
    println!();
    println!(
        "The search encountered {frontages} dry seven-lane probe orientations, {placements} masks meeting the witness-distance screen, and {land_fits} passing full ground and elevation checks before stopping."
    );
    let Some(fit) = fitted else {
        println!(
            "No three- or four-block mask passed the owned exterior pasture, local grade, and connected frontage constraints within the searched window."
        );
        return Ok(());
    };
    let alignment = fit.alignment;
    let mut owned: BTreeSet<_> = fit.street.iter().copied().collect();
    let [min, max] = [
        fit.shoulders.iter().min().unwrap(),
        fit.shoulders.iter().max().unwrap(),
    ];
    let edge = alignment.at(0, fit.shoulders[HALF_STREET as usize]);
    println!();
    println!(
        "A continuous {} m road-or-bridge path on stitched link {VILLAGE}–{NEIGHBOR} runs from the village center to {}. The center shoulder is {}. The proposed street heads {:?}. The seven shoulder lanes end {min}–{max} m from the link centerline and each steps at most 1 m in elevation onto new ground. The first block is {} m beyond the furthest shoulder and the street covers {} m² of new ground.",
        fit.route_steps,
        format(alignment.road),
        format(edge),
        alignment.forward,
        fit.blocks[0].ahead - max,
        fit.street.len()
    );
    println!();
    println!("| Block | Minimum coordinate | Exclusive maximum | Area |");
    println!("|---|---|---|---:|");
    for (index, block) in fit.blocks.iter().enumerate() {
        let (min, max) = block.bounds(alignment);
        for point in block.tiles(alignment) {
            assert!(owned.insert(point));
        }
        println!(
            "| {} | {} | {} | {} m² |",
            index + 1,
            format(min),
            format(max),
            BLOCK * BLOCK
        );
    }
    assert!(
        connected(&owned),
        "street and blocks must share cardinal access"
    );
    println!();
    println!(
        "The contiguous mask contains {} checked cells and ranges from {} to {} m elevation. Every owned cell is outside current catchments, within the original 1,200 m exterior band, and on dry, feature-free projected pasture outside the registered managed plots.",
        owned.len(),
        fit.grade.0,
        fit.grade.1
    );
    println!();
    for point in WITNESSES {
        let distance = fit
            .blocks
            .iter()
            .map(|block| block.witness_distance_squared(alignment, point))
            .min()
            .unwrap();
        println!(
            "The witness {} is {:.2} m from the nearest block cell.",
            format(point),
            (distance as f64).sqrt()
        );
    }
    println!();
    baseline(&world, &owned);
    Ok(())
}
