//! Census the generated bays and save ordinary player starts in their open aisles.
use sandbox_world::Sandbox;
use std::{collections::BTreeMap, env, fs, path::PathBuf};
use worldgen::{
    BuildingKind, ChunkCoord, Feature, Point,
    region::SettlementKind,
    regional::{ParkingUse, RegionalWorld},
};

fn squared(a: Point, b: Point) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

fn town_courts(world: &RegionalWorld, seed: u64) -> Vec<worldgen::regional::ParkingBay> {
    let Some(town) = world
        .atlas()
        .settlements()
        .iter()
        .filter(|t| t.kind == SettlementKind::Town)
        .filter(|t| {
            world
                .civic_sites()
                .iter()
                .any(|s| squared(s.access, t.center) <= i64::from(t.radius + 210).pow(2))
        })
        .filter(|t| {
            world
                .industrial_sites()
                .iter()
                .any(|s| squared(s.access, t.center) <= i64::from(t.radius + 850).pow(2))
        })
        .min_by_key(|t| t.id)
    else {
        return Vec::new();
    };
    let min = Point::new(town.center.x - 250, town.center.y - 250);
    let max = Point::new(town.center.x + 250, town.center.y + 250);
    let lo = Point::new(min.x - 48, min.y - 48).chunk();
    let hi = Point::new(max.x + 48, max.y + 48).chunk();
    let mut bays = Vec::new();
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            bays.extend(world.parking_bays_in_chunk(ChunkCoord::new(x, y)));
        }
    }
    let mut groups = BTreeMap::new();
    for address in world.frontage_buildings_in(min, max) {
        let near = bays
            .iter()
            .any(|b| squared(b.center, address.center) <= 48 * 48);
        for (active, name) in [
            (address.contains_dwellings, "dwelling"),
            (address.contains_retail, "retail"),
            (address.contains_civic, "civic"),
            (address.kind == BuildingKind::Workshop, "works"),
        ] {
            if active {
                let counts = groups.entry(name).or_insert([0, 0]);
                counts[0] += 1;
                counts[1] += usize::from(near);
            }
        }
    }
    println!(
        "seed={seed} 500m town centre {:?}: properties,with bay within 48m {groups:?}",
        town.center
    );
    bays
}

fn walk_to_parked_body(sandbox: &mut Sandbox, bay: worldgen::regional::ParkingBay) -> usize {
    use std::collections::{BTreeMap, VecDeque};
    let start = sandbox.player();
    let mut seen = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if bay.blocks(q) {
                let mut path = Vec::new();
                let mut back = p;
                while back != start {
                    path.push(back);
                    back = seen[&back];
                }
                let steps = path.len();
                for next in path.into_iter().rev() {
                    let a = sandbox.player();
                    assert!(sandbox.step(next.x - a.x, next.y - a.y));
                }
                assert!(!sandbox.step(dx, dy));
                assert_eq!(sandbox.player(), p);
                return steps;
            }
            if squared(q, start) <= 10 * 10 && !seen.contains_key(&q) && sandbox.is_walkable(q) {
                seen.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    panic!("no pedestrian route from aisle to parked body at {bay:?}")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let output = PathBuf::from(args.next().ok_or("expected output directory and seeds")?);
    fs::create_dir_all(&output)?;
    for arg in args {
        let seed = arg.parse::<u64>()?;
        let world = RegionalWorld::new(seed).ok_or("invalid region")?;
        let mut bays: Vec<_> = world.catalogued_parking_bays().collect();
        bays.extend(town_courts(&world, seed));
        bays.sort_by_key(|b| (b.site, b.center));
        bays.dedup_by_key(|b| (b.site, b.center));
        let mut totals = BTreeMap::new();
        let mut sites = BTreeMap::new();
        let mut sampled = std::collections::BTreeSet::new();
        for bay in &bays {
            let name = match bay.use_kind {
                ParkingUse::Residential => "residential",
                ParkingUse::Retail => "retail",
                ParkingUse::Medical => "medical",
                ParkingUse::Cinema => "cinema",
                ParkingUse::Bank => "bank",
                ParkingUse::Workplace => "work",
                ParkingUse::Lodging => "lodging",
            };
            let count = totals.entry(name).or_insert([0, 0]);
            count[0] += 1;
            if bay.vehicle.is_some() {
                count[1] += 1;
            }
            for x in -2..=2 {
                for y in -2..=2 {
                    let q = Point::new(bay.center.x + x, bay.center.y + y);
                    if bay.blocks(q) {
                        assert_eq!(
                            world.tile(q).feature,
                            Some(Feature::ParkedVehicle),
                            "lost collision at {q:?}, {bay:?}"
                        );
                        if sampled.len() < 8 && sampled.insert(q.chunk()) {
                            assert_eq!(world.chunk(q.chunk()).tile(q), Some(world.tile(q)));
                        }
                    }
                }
            }
            if bay.vehicle.is_some() && world.tile(bay.aisle_point()).walkable() {
                let weight = bays
                    .iter()
                    .filter(|other| other.site == bay.site && other.vehicle.is_some())
                    .count();
                let entry = sites.entry(name).or_insert((0usize, *bay));
                if weight > entry.0 {
                    *entry = (weight, *bay);
                }
            }
        }
        println!("seed={seed} bay,vehicle counts {totals:?}");
        for (label, (n, b)) in sites {
            let p = b.aisle_point();
            let mut sandbox = Sandbox::from_region_at(RegionalWorld::new(seed).unwrap(), p)
                .ok_or("invalid aisle")?;
            assert!(sandbox.is_walkable(p));
            assert!(!sandbox.is_walkable(b.center));
            let path = output.join(format!("{seed}-{label}.json"));
            fs::write(&path, sandbox.to_json()?)?;
            let steps = walk_to_parked_body(&mut sandbox, b);
            if label == "work" {
                let restored = Sandbox::from_json(&sandbox.to_json()?)?;
                assert_eq!(restored.player(), sandbox.player());
                assert!(!restored.is_walkable(b.center));
            }
            println!("normal movement: {steps} steps from aisle to body, collision held position");
            println!(
                "{} player={p:?} owner={:?} cars={n} body={:?}",
                path.display(),
                b.site,
                b.vehicle
            );
        }
    }
    Ok(())
}
