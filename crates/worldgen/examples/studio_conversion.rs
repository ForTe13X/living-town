//! Read-only, fixed-stock counterfactual. Transfer whole ordinary 5–9-unit apartment
//! buildings to vacant, unbudgeted studio frontages reachable within a public street walk.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
use worldgen::{
    BuildingKind, CHUNK_SIZE, ChunkCoord, Point, Terrain, Tile,
    regional::{RegionalWorld, STUDIO_REGION_GENERATOR_VERSION},
    studio::StudioSite,
};

const SIDE: i32 = 1000;
const RANGE: u16 = 600;
const N: usize = (SIDE * SIDE) as usize;
const STEPS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
fn plus(p: Point, x: i32, y: i32) -> Point {
    Point::new(p.x + x, p.y + y)
}
fn metres(a: Point, b: Point) -> u16 {
    (a.x.abs_diff(b.x) + a.y.abs_diff(b.y)) as u16
}
fn output(d: &Path, n: &str, head: &str) -> std::io::Result<BufWriter<File>> {
    let mut w = BufWriter::new(File::create(d.join(n))?);
    writeln!(w, "{head}")?;
    Ok(w)
}

struct Roads {
    min: Point,
    tiles: Vec<Tile>,
    height: Vec<u16>,
    land: usize,
}
impl Roads {
    fn index(&self, p: Point) -> Option<usize> {
        let x = p.x - self.min.x;
        let y = p.y - self.min.y;
        ((0..SIDE).contains(&x) && (0..SIDE).contains(&y)).then_some((y * SIDE + x) as usize)
    }
    fn read(w: &RegionalWorld, min: Point) -> Self {
        let mut r = Self {
            min,
            tiles: vec![w.tile(min); N],
            height: vec![0; N],
            land: 0,
        };
        let lo = min.chunk();
        let hi = plus(min, SIDE - 1, SIDE - 1).chunk();
        for cy in lo.y..=hi.y {
            for cx in lo.x..=hi.x {
                let cc = ChunkCoord::new(cx, cy);
                let origin = cc.origin();
                for (k, t) in w.chunk(cc).tiles.into_iter().enumerate() {
                    let p = plus(origin, k as i32 % CHUNK_SIZE, k as i32 / CHUNK_SIZE);
                    if let Some(i) = r.index(p) {
                        let s = w.atlas().sample(p).unwrap();
                        r.land += usize::from(!s.water);
                        r.tiles[i] = t;
                        r.height[i] = s.elevation_m;
                    }
                }
            }
        }
        r
    }
    // Straight, currently clear walk from the old front door to its pavement.
    fn access(&self, door: Point) -> Option<Point> {
        let mut sidewalks = vec![];
        for (dx, dy) in STEPS {
            let mut h = self.height[self.index(door)?];
            for dist in 1..=24 {
                let p = plus(door, dx * dist, dy * dist);
                let Some(i) = self.index(p) else {
                    break;
                };
                let t = self.tiles[i];
                if !t.walkable() || t.feature.is_some() || self.height[i].abs_diff(h) > 1 {
                    break;
                }
                h = self.height[i];
                if t.terrain == Terrain::Pavement {
                    sidewalks.push((dist, p));
                    break;
                }
                if !matches!(t.terrain, Terrain::Grass | Terrain::Field) {
                    break;
                }
            }
        }
        sidewalks.into_iter().min().map(|x| x.1)
    }
    fn distances(&self, street: Point) -> Vec<u16> {
        let mut result = vec![u16::MAX; N];
        let mut queue = VecDeque::from([street]);
        result[self.index(street).unwrap()] = 0;
        while let Some(p) = queue.pop_front() {
            let i = self.index(p).unwrap();
            let d = result[i];
            if d == RANGE {
                continue;
            }
            for (dx, dy) in STEPS {
                let q = plus(p, dx, dy);
                let Some(j) = self.index(q) else {
                    continue;
                };
                let t = self.tiles[j];
                if result[j] == u16::MAX
                    && t.walkable()
                    && t.feature.is_none()
                    && matches!(
                        t.terrain,
                        Terrain::Pavement | Terrain::Road | Terrain::Bridge
                    )
                    && self.height[i].abs_diff(self.height[j]) <= 1
                {
                    result[j] = d + 1;
                    queue.push_back(q);
                }
            }
        }
        result
    }
}

struct Donor {
    door: Point,
    units: usize,
    sidewalk: Point,
}
struct Receiver {
    site: StudioSite,
    street: Point,
    distances: Vec<(u16, usize)>,
}
#[derive(Default)]
struct Stock {
    all: usize,
    small: usize,
    large: usize,
    donors: Vec<Donor>,
}

fn stock(w: &RegionalWorld, r: &Roads) -> Stock {
    let mut s = Stock::default();
    let lo = r.min.chunk();
    let hi = plus(r.min, SIDE - 1, SIDE - 1).chunk();
    for cy in lo.y..=hi.y {
        for cx in lo.x..=hi.x {
            let cc = ChunkCoord::new(cx, cy);
            for b in w.buildings_in_chunk(cc) {
                if b.door.chunk() != cc || r.index(b.door).is_none() {
                    continue;
                }
                let units = b
                    .dwellings
                    .len()
                    .max(usize::from(b.kind == BuildingKind::House));
                s.all += units;
                if units >= 50 {
                    s.large += units;
                }
                if !(5..=9).contains(&units) {
                    continue;
                }
                s.small += units;
                if b.kind != BuildingKind::Apartment
                    || b.door == w.first_outpost()
                    || w.housing_mix_building_at(b.door).is_some()
                    || w.urban_district_at(b.door).is_some()
                    || w.settlement_tract_at(b.door).is_some()
                    || w.employment_estate_at(b.door).is_some()
                    || w.fringe_site_at(b.door).is_some()
                    || w.civic_site_at(b.door).is_some()
                    || w.industrial_site_at(b.door).is_some()
                    || w.studio_building_at(b.door).is_some()
                    || w.attached_bay_at(b.door).is_some()
                    || b.tiles.iter().any(|&p| r.index(p).is_none())
                    || b.resolved_storeys.as_ref().is_some_and(|s| {
                        s.floors
                            .iter()
                            .any(|f| f.cells.iter().any(|c| r.index(c.point).is_none()))
                    })
                {
                    continue;
                }
                if let Some(sidewalk) = r.access(b.door) {
                    s.donors.push(Donor {
                        door: b.door,
                        units,
                        sidewalk,
                    });
                }
            }
        }
    }
    s.donors.sort_by_key(|d| d.door);
    s
}

fn receivers(w: &RegionalWorld, r: &Roads, donors: &[Donor]) -> Vec<Receiver> {
    let mut blocks = BTreeMap::new();
    for y in (r.min.y..r.min.y + SIDE).step_by(48) {
        for x in (r.min.x..r.min.x + SIDE).step_by(48) {
            let p = Point::new(x, y);
            if let Some(pair) = w.housing_mix_at(p) {
                blocks.insert((pair.settlement, pair.block), p);
            }
        }
    }
    let mut selected = vec![];
    for p in blocks.into_values() {
        let Some((site, street, _)) = w.vacant_studio_frontage(p, 52) else {
            continue;
        };
        let (min, max) = site.bounds();
        if r.index(street).is_none()
            || r.index(min).is_none()
            || r.index(plus(max, -1, -1)).is_none()
        {
            continue;
        }
        let dist = r.distances(street);
        let mut distances: Vec<_> = donors
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let walk = dist[r.index(d.sidewalk)?]
                    .saturating_add(metres(d.sidewalk, d.door))
                    .saturating_add(metres(street, site.entrance));
                (walk <= RANGE).then_some((walk, i))
            })
            .collect();
        distances.sort_unstable();
        selected.push(Receiver {
            site,
            street,
            distances,
        });
    }
    selected
}

// Add whole buildings in order of sidewalk distance. The first exact solution
// minimizes the farthest donor walk among all whole-building solutions.
fn bundle(
    units: usize,
    receiver: &Receiver,
    donors: &[Donor],
    used: &BTreeSet<usize>,
) -> Option<Vec<(u16, usize)>> {
    let mut dp = vec![None; units + 1];
    dp[0] = Some(vec![]);
    for &(distance, id) in &receiver.distances {
        if used.contains(&id) {
            continue;
        }
        let n = donors[id].units;
        for total in (n..=units).rev() {
            if dp[total].is_none()
                && let Some(old) = &dp[total - n]
            {
                let mut subset = old.clone();
                subset.push((distance, id));
                dp[total] = Some(subset);
            }
        }
        if dp[units].is_some() {
            break;
        }
    }
    dp.pop().flatten()
}

// Observed fractional dwelling counts from Illinois ACS 2020-2024 B25024, grouped
// by tract homes per land km² (local report illinois-tract-density-structure-v24).
fn targets(units: usize, land: usize) -> (usize, usize) {
    let density = units * 1_000_000 / land;
    let (all, large, small) = match density {
        0..150 => (1372265, 16951, 28634),
        150..600 => (1567930, 65755, 72220),
        600..1500 => (1269612, 72916, 85045),
        1500..3000 => (520190, 48493, 54624),
        _ => (727455, 224438, 102378),
    };
    ((units * large).div_ceil(all), (units * small).div_ceil(all))
}

struct Writers {
    windows: BufWriter<File>,
    donors: BufWriter<File>,
    receivers: BufWriter<File>,
    transfers: BufWriter<File>,
}

// Look ahead only at integer project sizes. Geography and donor availability are
// tested on every actual choice. Report the resulting feasible allocation.
fn forecast(need: usize, first: usize, remaining: usize) -> (usize, usize, usize) {
    let count = remaining.min(need.div_ceil(52));
    (0..=count)
        .flat_map(|n| (0..=count - n).map(move |m| (first + n * 52 + m * 66, n + m + 1)))
        .map(|(homes, projects)| {
            (
                need.saturating_sub(homes),
                homes.saturating_sub(need),
                projects,
            )
        })
        .min()
        .unwrap()
}

fn study(w: &RegionalWorld, name: &str, min: Point, out: &mut Writers) -> std::io::Result<()> {
    let seed = w.seed();
    let roads = Roads::read(w, min);
    let stock = stock(w, &roads);
    let sites = receivers(w, &roads, &stock.donors);
    let (goal, small_reference) = targets(stock.all, roads.land);
    let needed = goal.saturating_sub(stock.large);
    let reachable: BTreeSet<_> = sites
        .iter()
        .flat_map(|s| s.distances.iter().map(|x| x.1))
        .collect();
    for (i, d) in stock.donors.iter().enumerate() {
        writeln!(
            out.donors,
            "{seed},{name},{},{},{},{},{},{}",
            d.door.x,
            d.door.y,
            d.sidewalk.x,
            d.sidewalk.y,
            d.units,
            usize::from(reachable.contains(&i))
        )?;
    }
    for s in &sites {
        writeln!(
            out.receivers,
            "{seed},{name},{},{},{},{},{},{},{},{}",
            s.site.entrance.x,
            s.site.entrance.y,
            s.site.inward.x,
            s.site.inward.y,
            s.street.x,
            s.street.y,
            s.distances.len(),
            s.distances
                .iter()
                .map(|x| stock.donors[x.1].units)
                .sum::<usize>()
        )?;
    }
    let mut used = BTreeSet::new();
    let mut taken = BTreeSet::new();
    let mut promoted = 0;
    while promoted < needed && taken.len() < sites.len() {
        let mut options = vec![];
        for (i, s) in sites.iter().enumerate().filter(|(i, _)| !taken.contains(i)) {
            for capacity in [52, 66] {
                if let Some(group) = bundle(capacity, s, &stock.donors, &used) {
                    let look = forecast(needed - promoted, capacity, sites.len() - taken.len() - 1);
                    let farthest = group.last().unwrap().0;
                    let total_walk: usize = group.iter().map(|x| usize::from(x.0)).sum();
                    options.push(((look, farthest, total_walk, i, capacity), group));
                }
            }
        }
        let Some(((_, _, _, i, capacity), group)) = options.into_iter().min_by_key(|x| x.0) else {
            break;
        };
        let site = &sites[i];
        assert!(taken.insert(i));
        let mut paid = 0;
        for (distance, j) in group {
            assert!(used.insert(j));
            let d = &stock.donors[j];
            paid += d.units;
            writeln!(
                out.transfers,
                "{seed},{name},{},{},{capacity},{},{},{},{}",
                site.site.entrance.x, site.site.entrance.y, d.door.x, d.door.y, d.units, distance
            )?;
        }
        assert_eq!(paid, capacity);
        promoted += capacity;
    }
    writeln!(
        out.windows,
        "{seed},{name},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        min.x,
        min.y,
        roads.land,
        stock.all,
        stock.small,
        stock.large,
        small_reference,
        goal,
        needed,
        needed.div_ceil(66),
        sites.len(),
        stock.donors.len(),
        stock.donors.iter().map(|d| d.units).sum::<usize>(),
        reachable.len(),
        reachable
            .iter()
            .map(|&i| stock.donors[i].units)
            .sum::<usize>(),
        taken.len(),
        used.len(),
        promoted,
        stock.small - promoted,
        stock.large + promoted
    )?;
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let dir = env::args().nth(1).ok_or("supply an output directory")?;
    let d = Path::new(&dir);
    fs::create_dir_all(d)?;
    let mut out = Writers {
        windows: output(
            d,
            "windows.csv",
            "seed,window,min_x,min_y,land_m2,total_units,old_5_9,old_50_plus,reference_5_9,reference_50_plus,needed_50_plus,min_projects_by_capacity,vacant_nonoverlapping_sites,ordinary_whole_donors,ordinary_whole_units,reachable_donors,reachable_units,selected_projects,donors_removed,units_transferred,new_5_9,new_50_plus",
        )?,
        donors: output(
            d,
            "donors.csv",
            "seed,window,door_x,door_y,pavement_x,pavement_y,units,accessible_to_project",
        )?,
        receivers: output(
            d,
            "sites.csv",
            "seed,window,entrance_x,entrance_y,inward_x,inward_y,street_x,street_y,reachable_donors,reachable_units",
        )?,
        transfers: output(
            d,
            "transfers.csv",
            "seed,window,receiver_x,receiver_y,capacity,donor_x,donor_y,donor_units,door_to_door_public_walk_m",
        )?,
    };
    for seed in [42, 101] {
        let w = RegionalWorld::with_version(seed, STUDIO_REGION_GENERATOR_VERSION).unwrap();
        if seed == 42 {
            study(&w, "metro_preflight", Point::new(51766, -213394), &mut out)?;
        } else {
            study(&w, "metro_preflight", Point::new(43159, -205622), &mut out)?;
            study(
                &w,
                "regional_preflight",
                Point::new(-118977, 289669),
                &mut out,
            )?;
        }
    }
    out.windows.flush()?;
    out.donors.flush()?;
    out.receivers.flush()?;
    out.transfers.flush()?;
    Ok(())
}
