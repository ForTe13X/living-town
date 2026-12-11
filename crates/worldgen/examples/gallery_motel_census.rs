//! Registered exterior galleries in one seed; optional x/y add source-comparable setting measurements.
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    ChunkCoord, Point, Terrain,
    furnishing::lodging::{GuestAdornment, guest_rooms},
    regional::{MotelBuilding, RegionalWorld},
};

fn gap(a: i32, b: i32) -> u32 {
    a.abs_diff(b).saturating_sub(1)
}
struct Footprint {
    rows: BTreeMap<i32, Vec<(i32, i32)>>,
    lo: Point,
    hi: Point,
}
impl Footprint {
    fn new(b: &MotelBuilding) -> Self {
        let mut cells = BTreeMap::<i32, Vec<i32>>::new();
        for &(p, _) in &b.plan().room_tiles {
            cells.entry(p.y).or_default().push(p.x);
        }
        let mut rows = BTreeMap::new();
        let mut xmin = i32::MAX;
        let mut xmax = i32::MIN;
        for (y, mut xs) in cells {
            xs.sort_unstable();
            let mut spans = Vec::new();
            let mut a = xs[0];
            let mut prev = a;
            for &x in &xs[1..] {
                if x > prev + 1 {
                    spans.push((a, prev));
                    a = x;
                }
                prev = x;
            }
            spans.push((a, prev));
            xmin = xmin.min(xs[0]);
            xmax = xmax.max(prev);
            rows.insert(y, spans);
        }
        let lo = Point::new(xmin, *rows.first_key_value().unwrap().0);
        let hi = Point::new(xmax, *rows.last_key_value().unwrap().0);
        Self { rows, lo, hi }
    }
    fn distance2(&self, p: Point) -> u32 {
        self.rows
            .iter()
            .map(|(&y, spans)| {
                let dx = spans
                    .iter()
                    .map(|&(a, b)| gap(p.x, p.x.clamp(a, b)))
                    .min()
                    .unwrap();
                dx * dx + gap(p.y, y).pow(2)
            })
            .min()
            .unwrap()
    }
}
fn setting(w: &RegionalWorld, b: &MotelBuilding) {
    let base = Footprint::new(b);
    let mut road = u32::MAX;
    let mut parking = u32::MAX;
    for y in base.lo.y - 30..=base.hi.y + 30 {
        for x in base.lo.x - 30..=base.hi.x + 30 {
            let p = Point::new(x, y);
            let d = base.distance2(p);
            if d < road && matches!(w.tile(p).terrain, Terrain::Road | Terrain::Bridge) {
                road = d;
            }
        }
    }
    for (a, z) in b.parking_bays() {
        for x in a.x..z.x {
            for y in a.y..z.y {
                parking = parking.min(base.distance2(Point::new(x, y)));
            }
        }
    }
    let ca = Point::new(base.lo.x - 151, base.lo.y - 151).chunk();
    let cz = Point::new(base.hi.x + 151, base.hi.y + 151).chunk();
    let mut visited = BTreeSet::from([b.site.entrance]);
    let mut counts = [0; 2];
    for y in ca.y..=cz.y {
        for x in ca.x..=cz.x {
            for plan in w.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if !visited.insert(plan.id) {
                    continue;
                }
                let Some(d) = plan
                    .room_tiles
                    .iter()
                    .map(|(p, _)| base.distance2(*p))
                    .min()
                else {
                    continue;
                };
                counts[0] += usize::from(d <= 50 * 50);
                counts[1] += usize::from(d <= 150 * 150);
            }
        }
    }
    println!(
        "setting\t{}\t{}\t{}\t{:?}\t{:?}\t{:.3}\t{:.3}\t{}\t{}\t{}",
        w.seed(),
        b.site.entrance.x,
        b.site.entrance.y,
        b.context,
        b.road_class,
        f64::from(road).sqrt(),
        f64::from(parking).sqrt(),
        counts[0],
        counts[1],
        b.parking_bays().count()
    );
}
fn main() {
    let mut a = std::env::args().skip(1);
    let seed: u64 = a.next().expect("seed").parse().expect("integer seed");
    let w = RegionalWorld::with_version(seed, 58).unwrap();
    if let Some(x) = a.next() {
        let at = Point::new(
            x.parse().unwrap(),
            a.next().expect("y coordinate").parse().unwrap(),
        );
        let b = w.motel_building_at(at).expect("registered property");
        assert!(b.gallery().is_some());
        setting(&w, b);
        return;
    }
    println!(
        "seed\tx\ty\tcontext\troad\tsettlement_tier\treception\tfinish\twood\tground\tupper\tfront\tside\tdeck\trails\tstair_lanes\tposts\tsconces\tdeck_chairs\tprogram\tbeds\twide\tdrawers\tbed_lamps\tdesk_lamps\tdesks\tchairs\ttvs\tprints\tbookshelves\tpottery\tbonsai\twatersets\tparking_stalls\tprevious_ordinary_entrances_within150"
    );
    for b in w.motels() {
        let Some(g) = b.gallery() else { continue };
        let rooms = guest_rooms(b.plan(), 1);
        let side = g.guests.iter().filter(|r| r.row == 1).count();
        let count = |get: fn(&worldgen::furnishing::lodging::GuestRoom) -> bool| {
            rooms.iter().filter(|r| get(r)).count()
        };
        let deco = |kind| {
            rooms
                .iter()
                .filter(|r| r.adornment.is_some_and(|(_, d)| d == kind))
                .count()
        };
        println!(
            "{seed}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{}\t{}\t{}\t{side}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            b.site.entrance.x,
            b.site.entrance.y,
            b.context,
            b.road_class,
            b.tier,
            g.reception,
            g.finish,
            g.board_species,
            guest_rooms(b.plan(), 0).len(),
            rooms.len(),
            rooms.len() - side,
            g.deck.len(),
            g.rails.len(),
            g.stairs.len(),
            g.posts.len(),
            g.wall_lights.len(),
            g.deck_chairs.len(),
            rooms[0].style,
            rooms.iter().map(|r| r.beds.len()).sum::<usize>(),
            rooms
                .iter()
                .flat_map(|r| &r.beds)
                .filter(|b| b.companion.is_some())
                .count(),
            count(|r| r.nightstand.is_some()),
            count(|r| r.has_lamp),
            count(|r| r.desk_lamp),
            count(|r| r.desk.is_some()),
            count(|r| r.chair.is_some()),
            count(|r| r.television.is_some()),
            count(|r| r.painting.is_some()),
            count(|r| r.bookshelf.is_some()),
            deco(GuestAdornment::Pottery),
            deco(GuestAdornment::MiniatureTree),
            deco(GuestAdornment::WaterSet),
            b.parking_bays().count(),
            b.nearby_ordinary
                .map_or_else(|| "-".into(), |n| n.to_string())
        );
    }
    eprintln!(
        "seed={seed} registered_motels={} gallery_properties={}",
        w.motels().len(),
        w.motels().iter().filter(|b| b.gallery().is_some()).count()
    );
}
