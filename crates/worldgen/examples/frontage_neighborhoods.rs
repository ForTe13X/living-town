//! Compare all building programs in the same complete town and outlying fringe.
//! Select a freight-served town with a library before inspecting generated lots.
use std::collections::BTreeMap;
use worldgen::{
    BuildingKind, ChunkCoord, Point,
    region::{Settlement, SettlementKind},
    regional::{
        FRONTAGE_ZONE_REGION_GENERATOR_VERSION, FrontageBuilding, FrontageZone,
        PUBLIC_VENUE_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

fn squared(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

fn sample_town(world: &RegionalWorld) -> Settlement {
    *world
        .atlas()
        .settlements()
        .iter()
        .filter(|town| town.kind == SettlementKind::Town)
        .filter(|town| {
            world
                .civic_sites()
                .iter()
                .any(|s| squared(town.center, s.access) <= i64::from(town.radius + 210).pow(2))
        })
        .filter(|town| {
            world
                .industrial_sites()
                .iter()
                .any(|s| squared(town.center, s.access) <= i64::from(town.radius + 850).pow(2))
        })
        .min_by_key(|s| s.id)
        .expect("town with civic and goods access")
}

fn median(values: &mut [usize]) -> f32 {
    if values.is_empty() {
        return f32::NAN;
    }
    values.sort_unstable();
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) as f32 / 2.0
}

fn quartiles(values: &mut [usize]) -> [f32; 3] {
    values.sort_unstable();
    [1, 2, 3].map(|q| {
        let index = (values.len() - 1) * q;
        let a = values[index / 4] as f32;
        let b = values[index.div_ceil(4)] as f32;
        a + (b - a) * (index % 4) as f32 / 4.0
    })
}

fn print_counts(
    seed: u64,
    version: u32,
    new: &RegionalWorld,
    buildings: &[FrontageBuilding],
    min: Point,
    max: Point,
) {
    let mut cells: BTreeMap<_, Vec<&FrontageBuilding>> = BTreeMap::new();
    for b in buildings {
        cells
            .entry((b.center.x.div_euclid(100), b.center.y.div_euclid(100)))
            .or_default()
            .push(b);
    }
    let mut by_zone = BTreeMap::<_, [usize; 4]>::new();
    let mut neighbors = BTreeMap::<_, (Vec<usize>, Vec<usize>)>::new();
    let mut landmarks = BTreeMap::<_, (usize, Point)>::new();
    let mut spacing = BTreeMap::<_, [Vec<usize>; 6]>::new();
    let mut commercial_mix = BTreeMap::<_, [Vec<usize>; 3]>::new();
    let mut premises = BTreeMap::new();
    for b in buildings {
        if !(min.x..max.x).contains(&b.center.x) || !(min.y..max.y).contains(&b.center.y) {
            continue;
        }
        let zone = new.frontage_zone_at(b.door);
        let group = by_zone.entry(zone).or_default();
        group[0] += 1;
        group[1] += usize::from(b.contains_dwellings);
        group[2] += usize::from(b.contains_retail);
        group[3] += usize::from(b.kind == BuildingKind::Workshop);
        let bx = b.center.x.div_euclid(100);
        let by = b.center.y.div_euclid(100);
        let mut uses = [0usize; 4];
        let mut nonretail_nonsleeping = 0;
        let mut near = [0usize; 2];
        let mut nearest = None::<i64>;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for other in cells.get(&(bx + dx, by + dy)).into_iter().flatten() {
                    if b.door != other.door && squared(b.center, other.center) <= 100 * 100 {
                        if other.contains_dwellings {
                            let dist = squared(b.center, other.center);
                            nearest = Some(nearest.map_or(dist, |prior| prior.min(dist)));
                            near[0] += usize::from(dist <= 35 * 35);
                            near[1] += usize::from(dist <= 70 * 70);
                        }
                        uses[0] += usize::from(other.contains_dwellings);
                        uses[1] += usize::from(other.contains_retail);
                        uses[2] += usize::from(other.kind == BuildingKind::Workshop);
                        uses[3] += usize::from(other.contains_civic);
                        nonretail_nonsleeping +=
                            usize::from(!other.contains_retail && !other.contains_dwellings);
                    }
                }
            }
        }
        for (i, (label, enabled)) in [
            ("residential", b.contains_dwellings),
            ("retail", b.contains_retail),
            ("industry", b.kind == BuildingKind::Workshop),
            ("civic", b.contains_civic),
        ]
        .into_iter()
        .enumerate()
        {
            if enabled {
                let counts = neighbors.entry(label).or_default();
                counts.0.push(uses[0]);
                counts.1.push(uses[i]);
            }
        }
        for (label, include) in [
            ("sleeping", b.contains_dwellings),
            ("retail", b.contains_retail),
            ("mixed", b.contains_retail && b.contains_dwellings),
            ("retail_only", b.contains_retail && !b.contains_dwellings),
        ] {
            if include {
                let mix = commercial_mix.entry(label).or_default();
                for (v, count) in mix
                    .iter_mut()
                    .zip([uses[0], uses[1], nonretail_nonsleeping])
                {
                    v.push(count);
                }
                let group = spacing.entry(label).or_default();
                let [w, d] = b.grade_size;
                for (idx, value) in [
                    w.min(d) as usize,
                    w.max(d) as usize,
                    near[0],
                    near[1],
                    uses[0],
                ]
                .into_iter()
                .enumerate()
                {
                    group[idx].push(value);
                }
                if let Some(dist) = nearest {
                    group[5].push(((dist as f64).sqrt() * 100.).round() as usize);
                }
            }
        }
        if version == new.version()
            && let Some(p) = new.commercial_service_at(b.door)
        {
            let group = premises.entry(format!("{:?}", p.purpose)).or_insert((0, p));
            group.0 += 1;
        }
        let Some(zone) = zone else {
            continue;
        };
        if (zone == FrontageZone::Works && b.kind == BuildingKind::Workshop)
            || (zone == FrontageZone::HighStreet && b.contains_retail)
            || (zone == FrontageZone::Civic && b.contains_retail)
        {
            let affinity = if zone == FrontageZone::Works {
                uses[2]
            } else {
                uses[1]
            };
            let landmark = landmarks.entry(zone).or_insert((0, b.door));
            if affinity > landmark.0 {
                *landmark = (affinity, b.door);
            }
        }
    }
    for (zone, counts) in by_zone {
        println!(
            "zone,{seed},{version},{zone:?},addresses={},sleeping={},retail={},works={}",
            counts[0], counts[1], counts[2], counts[3]
        );
    }
    for (label, (mut sleeping, mut same)) in neighbors {
        println!(
            "nearby,{seed},{version},{label},addresses={},median_sleeping={},median_same={},at_least_one_same={}",
            sleeping.len(),
            median(&mut sleeping),
            median(&mut same),
            same.iter().filter(|&&n| n > 0).count()
        );
    }
    for (use_name, mut metrics) in spacing {
        let n = metrics[0].len();
        let medians = metrics.each_mut().map(|v| median(v));
        println!(
            "spacing,{seed},{version},{use_name},n={n},short={},long={},sleep35={},sleep70={},sleep100={},nearest={}",
            medians[0],
            medians[1],
            medians[2],
            medians[3],
            medians[4],
            medians[5] / 100.
        );
    }
    for (label, mut metrics) in commercial_mix {
        let [beds, retail, other] = metrics.each_mut().map(|v| quartiles(v));
        println!(
            "mix,{seed},{version},{label},sleeping={beds:?},retail={retail:?},other={other:?}"
        );
    }
    for (label, (count, p)) in premises {
        println!(
            "premises,{seed},{version},{label},n={count},door={},shop={},court={}..{},street={}",
            xy(p.entrance),
            xy(p.shop),
            xy(p.court_min),
            xy(p.court_max),
            xy(p.road_route[0])
        );
    }
    for (zone, (n, p)) in landmarks {
        println!(
            "example,{seed},{version},{zone:?},x={},y={},same_use_neighbors={n}",
            p.x, p.y
        );
        if version != new.version() || zone == FrontageZone::Civic {
            continue;
        }
        let low = Point::new(p.x - 90, p.y - 30).chunk();
        let high = Point::new(p.x + 90, p.y + 30).chunk();
        let nearest = (low.y..=high.y)
            .flat_map(|y| (low.x..=high.x).map(move |x| ChunkCoord::new(x, y)))
            .flat_map(|chunk| new.frontage_yards_in_chunk(chunk))
            .filter(|yard| new.frontage_zone_at(yard.operator) == Some(zone))
            .min_by_key(|yard| (squared(yard.operator, p), yard.entrance));
        if let Some(yard) = nearest {
            println!(
                "yard,{seed},{version},{:?},entrance={},operator={},curb={},street={}",
                yard.kind,
                xy(yard.entrance),
                xy(yard.operator),
                xy(yard.curb),
                xy(yard.street)
            );
        }
    }
}

fn xy(p: Point) -> String {
    format!("{}:{}", p.x, p.y)
}

fn core_counts(world: &RegionalWorld) {
    for tier in [
        SettlementKind::Village,
        SettlementKind::Town,
        SettlementKind::Regional,
        SettlementKind::Metro,
    ] {
        let town = world
            .atlas()
            .settlements()
            .iter()
            .filter(|s| s.kind == tier)
            .min_by_key(|s| s.id)
            .unwrap();
        let min = Point::new(town.center.x - 150, town.center.y - 150);
        let max = Point::new(town.center.x + 150, town.center.y + 150);
        let buildings = world.frontage_buildings_in(min, max);
        println!(
            "core,{},{},{tier:?},id={},addresses={},sleeping={},retail={},industry={}",
            world.seed(),
            world.version(),
            town.id,
            buildings.len(),
            buildings.iter().filter(|b| b.contains_dwellings).count(),
            buildings.iter().filter(|b| b.contains_retail).count(),
            buildings
                .iter()
                .filter(|b| b.kind == BuildingKind::Workshop)
                .count()
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let cores = args.next_if(|arg| arg == "--cores").is_some();
    let side_streets = args.next_if(|arg| arg == "--side-streets").is_some();
    let commercial = args.next_if(|arg| arg == "--commercial").is_some();
    let (current_version, archive_version) = if commercial {
        (
            worldgen::regional::COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION,
            worldgen::regional::SIDE_STREET_REGION_GENERATOR_VERSION,
        )
    } else if side_streets {
        (
            worldgen::regional::SIDE_STREET_REGION_GENERATOR_VERSION,
            FRONTAGE_ZONE_REGION_GENERATOR_VERSION,
        )
    } else {
        (
            FRONTAGE_ZONE_REGION_GENERATOR_VERSION,
            PUBLIC_VENUE_REGION_GENERATOR_VERSION,
        )
    };
    let seeds: Vec<u64> = args.map(|s| s.parse().expect("integer seed")).collect();
    for seed in seeds {
        let new = RegionalWorld::with_version(seed, current_version).unwrap();
        if cores {
            core_counts(&new);
            core_counts(&RegionalWorld::with_version(seed, archive_version).unwrap());
            continue;
        }
        let town = sample_town(&new);
        // Include peripheral factories, hotels, farms and tract catalogues. A
        // further halo covers nearby building centers on both sides of the cut.
        let reach = town.radius + 1100;
        let min = Point::new(town.center.x - reach, town.center.y - reach);
        let max = Point::new(town.center.x + reach + 1, town.center.y + reach + 1);
        let halo_min = Point::new(min.x - 200, min.y - 200);
        let halo_max = Point::new(max.x + 200, max.y + 200);
        println!(
            "town,{seed},id={},x={},y={},radius={}",
            town.id, town.center.x, town.center.y, town.radius
        );
        let current = new.frontage_buildings_in(halo_min, halo_max);
        print_counts(seed, current_version, &new, &current, min, max);
        let old = RegionalWorld::with_version(seed, archive_version).unwrap();
        let archived = old.frontage_buildings_in(halo_min, halo_max);
        print_counts(seed, archive_version, &new, &archived, min, max);
        let original: BTreeMap<_, _> = archived.iter().map(|b| (b.door, b.kind)).collect();
        if side_streets && let Some(c) = current.iter().find(|b| !original.contains_key(&b.door)) {
            println!(
                "cottage,{seed},{current_version},door={},size={}x{}",
                xy(c.door),
                c.grade_size[0],
                c.grade_size[1]
            );
        }
        println!(
            "pairs,{seed},old={},new={},shared={},changed={}",
            archived.len(),
            current.len(),
            current
                .iter()
                .filter(|b| original.contains_key(&b.door))
                .count(),
            current
                .iter()
                .filter(|b| original.get(&b.door).is_some_and(|&k| k != b.kind))
                .count()
        );
    }
}
