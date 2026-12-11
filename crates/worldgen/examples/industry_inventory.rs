//! Count industrial gateway estates from the exact catalogue.
//! Pass `--sectors` to separate active factory programs and unassigned halls.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
};
use worldgen::{IndustryKind, IndustryTile, regional::RegionalWorld, storeys::FloorCellKind};

#[derive(Default)]
struct Counts {
    sites: usize,
    hall_m2: usize,
    upper_room_m2: usize,
    drive_m2: usize,
    yard_m2: usize,
    pallet_m2: usize,
    access_metres: u32,
    cross_chunk_halls: usize,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut by_sector = false;
    let seeds = env::args()
        .skip(1)
        .filter(|arg| {
            if arg == "--sectors" {
                by_sector = true;
                false
            } else {
                true
            }
        })
        .map(|seed| seed.parse())
        .collect::<Result<BTreeSet<u64>, _>>()?;
    let seeds = if seeds.is_empty() {
        BTreeSet::from([42, 731, 20261117])
    } else {
        seeds
    };
    println!(
        "generator_version,seed,family,sites,hall_m2,upper_room_m2,drive_m2,yard_m2,pallet_m2,access_metres,cross_chunk_halls"
    );
    for seed in seeds {
        let world = RegionalWorld::new(seed).ok_or("invalid regional seed")?;
        let mut families: BTreeMap<_, Counts> = BTreeMap::new();
        for &site in world.industrial_sites() {
            let family = match (site.kind, by_sector, site.factory) {
                (IndustryKind::Warehouse, _, _) => (0, "Warehouse"),
                (IndustryKind::Fabrication, false, _) => (1, "Fabrication"),
                (IndustryKind::Fabrication, true, None) => (1, "unassigned-fabrication"),
                (IndustryKind::Fabrication, true, Some(sector)) => (2, sector.slug()),
            };
            let count = families.entry(family).or_default();
            count.sites += 1;
            let plan = site.plan();
            count.hall_m2 += plan.tiles.len();
            count.upper_room_m2 += plan
                .resolved_storeys
                .as_ref()
                .and_then(|plan| plan.floor(1))
                .map_or(0, |floor| {
                    floor
                        .cells
                        .iter()
                        .filter(|cell| matches!(cell.kind, FloorCellKind::Room(_)))
                        .count()
                });
            count.access_metres +=
                site.access.x.abs_diff(site.apron.x) + site.access.y.abs_diff(site.apron.y);
            count.cross_chunk_halls += usize::from(
                plan.tiles
                    .iter()
                    .any(|point| point.chunk() != site.id.chunk()),
            );
            for (_, tile) in site.tiles() {
                match tile {
                    IndustryTile::Drive => count.drive_m2 += 1,
                    IndustryTile::Yard => count.yard_m2 += 1,
                    IndustryTile::Pallets => count.pallet_m2 += 1,
                    IndustryTile::Wall | IndustryTile::Door | IndustryTile::Room(_) => {}
                }
            }
        }
        if !by_sector {
            for family in [(0, "Warehouse"), (1, "Fabrication")] {
                families.entry(family).or_default();
            }
        }
        for ((_, family), count) in families {
            println!(
                "{},{seed},{family},{},{},{},{},{},{},{},{}",
                world.version(),
                count.sites,
                count.hall_m2,
                count.upper_room_m2,
                count.drive_m2,
                count.yard_m2,
                count.pallet_m2,
                count.access_metres,
                count.cross_chunk_halls,
            );
        }
    }
    Ok(())
}
