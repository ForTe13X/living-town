//! Run with one or more seeds. Distances are minimum Euclidean edge gaps of
//! closed grade room squares; repeated chunk entries count as one property.
#[path = "common/indoor.rs"]
mod indoor_geometry;
use indoor_geometry::{Shape, indoor};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, ChunkCoord, Point, PropSlot, RoomKind, Terrain,
    regional::{RegionalWorld, SettlementTract, ShopGoods, TractTile},
    storeys::FloorCellKind,
};

struct DistrictCount {
    near: usize,
    all: usize,
    road: f64,
    parking: Option<f64>,
    own_bays: usize,
}
fn district(w: &RegionalWorld, p: &BuildingPlan) -> DistrictCount {
    let shape = Shape::of(&indoor(p));
    let a = Point::new(shape.min.x - 151, shape.min.y - 151).chunk();
    let b = Point::new(shape.max.x + 151, shape.max.y + 151).chunk();
    let mut buildings = BTreeSet::from([p.id]);
    let mut bays = BTreeSet::new();
    let mut near = 0;
    let mut all = 0;
    let mut parking = None;
    let mut own_bays = 0;
    for x in a.x..=b.x {
        for y in a.y..=b.y {
            let c = ChunkCoord::new(x, y);
            for n in w.buildings_in_chunk(c) {
                if buildings.insert(n.id) {
                    let gap = indoor(&n).into_iter().map(|q| shape.gap(q)).min();
                    near += usize::from(gap.is_some_and(|d| d <= 2500));
                    all += usize::from(gap.is_some_and(|d| d <= 22500));
                }
            }
            for bay in w.parking_bays_in_chunk(c) {
                if !bays.insert((bay.site, bay.center)) {
                    continue;
                }
                own_bays += usize::from(bay.site == p.id);
                let [dx, dy] = bay.forward;
                for u in -1..=1 {
                    for v in -2..=2 {
                        let q = Point::new(
                            bay.center.x + u * dy + v * dx,
                            bay.center.y - u * dx + v * dy,
                        );
                        let gap = shape.gap(q);
                        if gap <= 22500 {
                            parking = Some(parking.map_or(gap, |old: u32| old.min(gap)));
                        }
                    }
                }
            }
        }
    }
    let mut road = u32::MAX;
    for y in shape.min.y - 32..=shape.max.y + 32 {
        for x in shape.min.x - 32..=shape.max.x + 32 {
            let q = Point::new(x, y);
            let d = shape.gap(q);
            if d < road && matches!(w.tile(q).terrain, Terrain::Road | Terrain::Bridge) {
                road = d;
            }
        }
    }
    DistrictCount {
        near,
        all,
        road: f64::from(road).sqrt(),
        parking: parking.map(|d| f64::from(d).sqrt()),
        own_bays,
    }
}
fn pavement_walk(w: &RegionalWorld, t: &SettlementTract, a: Point, b: Point) -> Option<u32> {
    let mut distances = BTreeMap::from([(a, 0)]);
    let mut frontier = VecDeque::from([a]);
    while let Some(p) = frontier.pop_front() {
        let d = distances[&p];
        if p == b {
            return Some(d);
        }
        for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = Point::new(p.x + x, p.y + y);
            if !distances.contains_key(&q)
                && matches!(
                    t.tile(q),
                    Some(TractTile::Path | TractTile::Sidewalk | TractTile::Street)
                )
                && w.tile(q).walkable()
            {
                distances.insert(q, d + 1);
                frontier.push_back(q);
            }
        }
    }
    None
}
fn longest_run<'a>(slots: impl IntoIterator<Item = &'a PropSlot>) -> usize {
    let cells: BTreeSet<_> = slots.into_iter().map(|s| s.point).collect();
    cells
        .iter()
        .flat_map(|p| {
            [(1, 0), (0, 1)].map(|(dx, dy)| {
                (0..)
                    .map(|i| Point::new(p.x + i * dx, p.y + i * dy))
                    .take_while(|q| cells.contains(q))
                    .count()
            })
        })
        .max()
        .unwrap_or(0)
}

fn main() {
    let mut seeds = std::env::args()
        .skip(1)
        .map(|s| s.parse::<u64>().unwrap())
        .collect::<Vec<_>>();
    if seeds.is_empty() {
        seeds = vec![42, 191, 170219];
    }
    let version = std::env::var("POTTERY_VERSION")
        .ok()
        .map(|v| v.parse().unwrap())
        .unwrap_or(worldgen::regional::REGION_GENERATOR_VERSION);
    let fmt = |p: Point| format!("{},{}", p.x, p.y);
    println!(
        "seed\tbank\tprogram\tshop\twork_level\twork_area\twheel_pairs\tkiln_pieces\tbench\tsink_cases\tretail_bays\tlow_bays\tcheckout_cases\tstockroom_shelves\tgrade_retail_area\tgrade_indoor_area\tstreet_edge\tstair\tplant\tboard\tnear50\tnear150\troad_gap\tparking_gap\town_bays\tbank_to_sidewalk_steps\tstreets\tjunctions\ttrunk_length\ttrunk_hits_road\ttrunk_start\ttrunk_end\tnew_merchants\tnew_nonpottery_goods\tversion\tentrance_table_pairs\ttall_straight_run\tisland_straight_run\tcheckout_straight_run\toccupied_sales_squares\ttall_facing"
    );
    for seed in seeds {
        let w = RegionalWorld::with_version(seed, version).unwrap();
        for p in w.pottery_shops() {
            let t = w.settlement_tract_at(p.entrance).unwrap();
            let b = t
                .parcels
                .iter()
                .find(|r| r.id == p.building)
                .and_then(|r| r.plan())
                .unwrap();
            let floors = b.resolved_storeys.as_ref().unwrap();
            let area = |z, room| {
                floors
                    .floor(z)
                    .unwrap()
                    .cells
                    .iter()
                    .filter(|c| c.kind == FloorCellKind::Room(room))
                    .count()
            };
            let mut goods = BTreeMap::<ShopGoods, u32>::new();
            let mut new_merchants = 0;
            for r in &t.parcels {
                if (t.min.x..t.max.x).contains(&r.id.x) && (t.min.y..t.max.y).contains(&r.id.y) {
                    continue;
                }
                new_merchants += 1;
                if w.pottery_shop(r.id).is_none()
                    && r.plan()
                        .is_some_and(|b| b.kind == worldgen::BuildingKind::Shop)
                {
                    *goods.entry(ShopGoods::at(seed, r.id)).or_default() += 1;
                }
            }
            let d = district(&w, &b);
            let bank = w.bank_branch(p.bank).unwrap();
            let steps = pavement_walk(
                &w,
                t,
                bank.street_to_door[0],
                p.street_to_door[p.street_to_door.len() - 2],
            )
            .unwrap();
            let main = &t.commercial_streets[0];
            let length = main.end.x.abs_diff(main.start.x) + main.end.y.abs_diff(main.start.y);
            println!(
                "{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                seed,
                fmt(p.bank),
                p.program,
                fmt(p.entrance),
                p.level,
                area(p.level, RoomKind::Workshop),
                p.wheels.len(),
                p.kiln.iter().flatten().count(),
                p.bench.len(),
                p.sink_run.len(),
                p.wares.len(),
                p.retail_island.len(),
                p.checkout_run.len(),
                p.reserve.len(),
                area(0, RoomKind::Retail),
                indoor(&b).len(),
                fmt(p.street_to_door[0]),
                floors.stairs.len(),
                p.checkout_plant.is_some(),
                p.sample_board.is_some(),
                d.near,
                d.all,
                d.road,
                d.parking.map_or_else(|| "-".into(), |d| format!("{d:.2}")),
                d.own_bays,
                steps,
                t.commercial_streets.len(),
                t.commercial_streets
                    .iter()
                    .filter(|s| s.joined_existing_road)
                    .count(),
                length,
                main.joined_existing_road,
                fmt(main.start),
                fmt(main.end),
                new_merchants,
                goods,
                version,
                p.entrance_tables.len(),
                longest_run(p.wares.iter().filter(|s| !p.retail_island.contains(s))),
                longest_run(&p.retail_island),
                longest_run(&p.checkout_run),
                floors
                    .floor(0)
                    .unwrap()
                    .props
                    .iter()
                    .filter(|s| floors.floor(0).unwrap().cell(s.point)
                        == Some(FloorCellKind::Room(RoomKind::Retail)))
                    .map(|s| s.point)
                    .collect::<BTreeSet<_>>()
                    .len(),
                p.display.facing
            );
        }
    }
}
