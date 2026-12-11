//! Measure ordinary registered banks against adjacent room, road and parking squares.
//! The indoor union excludes cell-model wall/door thickness. Every distance is
//! Euclidean, edge to edge between closed unit squares. Neighbors use all registered
//! buildings within 150 tiles, counted once per entrance. Set BANK_VERSION for archives.
#[path = "common/indoor.rs"]
mod indoor_geometry;
use indoor_geometry::{Shape, indoor};
use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, ChunkCoord, Point, RoomKind, Terrain,
    regional::{CivicVenue, REGION_GENERATOR_VERSION, RegionalWorld},
};

fn main() {
    let mut seeds: Vec<u64> = std::env::args()
        .skip(1)
        .map(|s| s.parse().expect("integer seed"))
        .collect();
    if seeds.is_empty() {
        seeds.extend([42, 191, 170219]);
    }
    let version =
        std::env::var("BANK_VERSION").map_or(REGION_GENERATOR_VERSION, |v| v.parse().unwrap());
    println!(
        "version\tseed\tx\ty\tdistrict\tprogram\tindoor_w\tindoor_h\tindoor_union\tpublic_service\tstaff\tstorage\tstreet_gap\tparking_gap_150\tbank_parking_gap\tbank_bays\tneighbors50\tneighbors150\tnearest_3_uses\tcounter_run\twaiting\tplants\tart\tshops50"
    );
    for seed in seeds {
        let w = RegionalWorld::with_version(seed, version).unwrap();
        for p in w
            .public_venues()
            .filter(|b| b.civic_venue() == Some(CivicVenue::Bank))
        {
            let rooms = indoor(p);
            let shape = Shape::of(&rooms);
            let branch = w.bank_branch(p.id);
            let name = if w.urban_district_at(p.id).is_some() {
                "urban loop"
            } else {
                "tract street"
            };
            let near = Point::new(shape.min.x - 151, shape.min.y - 151).chunk();
            let far = Point::new(shape.max.x + 151, shape.max.y + 151).chunk();
            let mut seen = BTreeSet::from([p.id]);
            let mut neighbors: Vec<(u32, Point, BuildingKind)> = Vec::new();
            let mut seen_bays = BTreeSet::new();
            let mut parking = None;
            let mut own_parking = None;
            let mut own_bays = 0;
            for x in near.x..=far.x {
                for y in near.y..=far.y {
                    let c = ChunkCoord::new(x, y);
                    for b in w.buildings_in_chunk(c) {
                        if seen.insert(b.id)
                            && let Some(gap) = indoor(&b).into_iter().map(|q| shape.gap(q)).min()
                            && gap <= 150 * 150
                        {
                            neighbors.push((gap, b.id, b.kind));
                        }
                    }
                    for bay in w.parking_bays_in_chunk(c) {
                        if !seen_bays.insert((bay.center, bay.site)) {
                            continue;
                        }
                        let [dx, dy] = bay.forward;
                        let gap = (-1..=1)
                            .flat_map(|s| {
                                (-2..=2).map(move |a| {
                                    Point::new(
                                        bay.center.x + dx * a + dy * s,
                                        bay.center.y + dy * a - dx * s,
                                    )
                                })
                            })
                            .map(|q| shape.gap(q))
                            .min()
                            .unwrap();
                        if gap <= 150 * 150 {
                            parking = Some(parking.map_or(gap, |v: u32| v.min(gap)));
                        }
                        if bay.site == p.id {
                            own_bays += 1;
                            own_parking = Some(own_parking.map_or(gap, |v: u32| v.min(gap)));
                        }
                    }
                }
            }
            neighbors.sort_by_key(|r| (r.0, r.1));
            let uses = neighbors
                .iter()
                .take(3)
                .map(|(gap, id, k)| {
                    let name = if w.pottery_shop(*id).is_some() {
                        "Pottery".to_owned()
                    } else if *k == BuildingKind::Shop {
                        format!("{:?}", worldgen::regional::ShopGoods::at(seed, *id))
                    } else {
                        format!("{k:?}")
                    };
                    format!("{name}@{:.1}({},{})", f64::from(*gap).sqrt(), id.x, id.y)
                })
                .collect::<Vec<_>>()
                .join(",");
            let mut road = u32::MAX;
            for y in shape.min.y - 16..=shape.max.y + 16 {
                for x in shape.min.x - 16..=shape.max.x + 16 {
                    let q = Point::new(x, y);
                    let gap = shape.gap(q);
                    if gap < road && matches!(w.tile(q).terrain, Terrain::Road | Terrain::Bridge) {
                        road = gap;
                    }
                }
            }
            let cnt = |k| p.room_tiles.iter().filter(|(_, r)| *r == k).count();
            let fmt = |o: Option<u32>| {
                o.map_or_else(|| "-".into(), |v| format!("{:.2}", f64::from(v).sqrt()))
            };
            let n50 = neighbors.iter().filter(|r| r.0 <= 2500).count();
            let trade = neighbors
                .iter()
                .filter(|(gap, _, k)| *gap <= 2500 && *k == BuildingKind::Shop)
                .map(|(gap, id, _)| {
                    format!(
                        "{}@{:.1}({},{})",
                        if w.pottery_shop(*id).is_some() {
                            "Pottery".to_owned()
                        } else {
                            format!("{:?}", worldgen::regional::ShopGoods::at(seed, *id))
                        },
                        f64::from(*gap).sqrt(),
                        id.x,
                        id.y
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            println!(
                "{version}\t{seed}\t{}\t{}\t{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{own_bays}\t{n50}\t{}\t{uses}\t{}\t{}\t{}\t{}\t{trade}",
                p.id.x,
                p.id.y,
                branch.map_or_else(|| "legacy".to_owned(), |b| format!("{:?}", b.program)),
                shape.max.x - shape.min.x + 1,
                shape.max.y - shape.min.y + 1,
                rooms.len(),
                cnt(RoomKind::Service),
                cnt(RoomKind::Staff),
                cnt(RoomKind::Storage),
                fmt((road != u32::MAX).then_some(road)),
                fmt(parking),
                fmt(own_parking),
                neighbors.len(),
                branch.map_or(0, |b| b.counter_run.len()),
                branch.map_or(0, |b| b.waiting.len()),
                branch.map_or(0, |b| b.plants.len()),
                branch.map_or(0, |b| b.wall_art.len())
            );
        }
    }
}
