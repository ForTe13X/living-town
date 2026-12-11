//! Count the complete catalogue of admitted public spaces by settlement tier.
//! Run with `cargo run --release --locked -p worldgen --example public_court_inventory`.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
};
use worldgen::{CourtKind, CourtTile, region::SettlementKind, regional::RegionalWorld};

#[derive(Default)]
struct Totals {
    settlements: BTreeSet<u32>,
    gardens: usize,
    markets: usize,
    through_metres: u32,
    walk_m2: usize,
    lawn_m2: usize,
    solid_m2: usize,
    seam_spanning: usize,
}

fn main() -> Result<(), Box<dyn Error>> {
    let explicit = env::args()
        .skip(1)
        .map(|seed| seed.parse::<u64>())
        .collect::<Result<BTreeSet<_>, _>>()?;
    let seeds = if explicit.is_empty() {
        BTreeSet::from([42, 731, 20261117])
    } else {
        explicit
    };

    println!(
        "generator_version,seed,tier,settlements,gardens,markets,through_metres,walk_m2,lawn_m2,solid_m2,seam_spanning"
    );
    for seed in seeds {
        let world = RegionalWorld::new(seed).ok_or("regional seed admission failed")?;
        let mut tiers = BTreeMap::<SettlementKind, Totals>::new();
        for court in world.public_courts() {
            let settlement = world
                .atlas()
                .sample(court.id)
                .and_then(|sample| sample.settlement)
                .ok_or("public court is outside a settlement")?;
            let totals = tiers.entry(settlement.kind).or_default();
            totals.settlements.insert(settlement.id);
            totals.gardens += usize::from(court.kind == CourtKind::Garden);
            totals.markets += usize::from(court.kind == CourtKind::Market);
            let [west, east] = court.entrances;
            totals.through_metres += west.x.abs_diff(east.x);
            totals.seam_spanning += usize::from(west.chunk() != east.chunk());
            for (_, tile) in court.tiles() {
                match tile {
                    CourtTile::Walk => totals.walk_m2 += 1,
                    CourtTile::Lawn => totals.lawn_m2 += 1,
                    CourtTile::Planter | CourtTile::Bench | CourtTile::Stall => {
                        totals.solid_m2 += 1
                    }
                }
            }
        }
        for (kind, totals) in tiers {
            println!(
                "{},{seed},{kind:?},{},{},{},{},{},{},{},{}",
                world.version(),
                totals.settlements.len(),
                totals.gardens,
                totals.markets,
                totals.through_metres,
                totals.walk_m2,
                totals.lawn_m2,
                totals.solid_m2,
                totals.seam_spanning,
            );
        }
    }
    Ok(())
}
