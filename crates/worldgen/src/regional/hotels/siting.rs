use super::*;
use crate::{
    district::{Block, BuildingLot, District, Ground},
    sample,
};
const HOTEL_BLOCK: u64 = 0x934f_599f_d3e4_8c21;
const CARDINALS: [Point; 4] = [
    Point::new(0, 1),
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(-1, 0),
];

pub(super) fn expand(r: Rect, n: i32) -> Rect {
    Rect {
        min: Point::new(r.min.x - n, r.min.y - n),
        max: Point::new(r.max.x + n, r.max.y + n),
    }
}
pub(super) fn enclosing(a: Point, b: Point) -> Rect {
    exclusive_corner(
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x), a.y.max(b.y)),
    )
}
pub(super) fn conflicts(r: Rect, obstacles: &[Rect]) -> bool {
    obstacles.iter().any(|o| r.intersects(o.min, o.max))
}
pub(super) fn previous_properties_in(w: &RegionalWorld, bounds: Rect) -> Vec<Rect> {
    w.public_courts()
        .iter()
        .map(|s| (s.min, s.max))
        .chain(w.industrial_sites().iter().map(|s| (s.min, s.max)))
        .chain(w.civic_sites().iter().map(|s| (s.min, s.max)))
        .chain(w.fringe_sites().iter().map(|s| (s.min, s.max)))
        .chain(w.employment_estates().iter().map(|s| (s.min, s.max)))
        .chain(w.settlement_tracts().iter().map(|s| (s.min, s.max)))
        .chain(w.urban_districts().iter().map(|s| (s.min, s.max)))
        .chain(w.motels().iter().map(|b| b.parcel_bounds()))
        .filter(|&(min, max)| bounds.intersects(min, max))
        .map(|(min, max)| Rect { min, max })
        .collect()
}
pub(super) fn ordinary_reservations(
    w: &RegionalWorld,
    d: District,
    b: Block,
    s: Settlement,
) -> Vec<Rect> {
    let mut reserved = vec![];
    // The pre-transfer inventory includes every original plot, even a now-vacant donor.
    for lot in w.lots_in(d, b, s, b.rect.min, b.rect.max) {
        reserved.push(expand(lot.rect(), 1));
        let last = (1..=24)
            .map(|i| lot.outward_from_door(i))
            .take_while(|&p| d.ground(b, p) == Ground::Yard)
            .last()
            .unwrap_or(lot.door);
        reserved.push(enclosing(lot.door, last));
        if let Some(shop) = w
            .accessible_shop(lot, s)
            .or_else(|| w.shop_front_crossing(lot, s))
        {
            reserved.extend(shop.resident_approach.into_iter().map(|p| enclosing(p, p)));
        }
    }
    if let Some(pair) = w.housing_mix_fit(d, b, s) {
        reserved.extend(
            pair.description
                .street_route()
                .into_iter()
                .map(|p| enclosing(p, p)),
        );
    }
    reserved
}

struct Frontage {
    site: HotelSite,
    street: Point,
    skirt: Rect,
    walk: Rect,
}
fn frontages(d: District, b: Block, normal: Point, metro: bool, version: u32) -> Vec<Frontage> {
    let along = Point::new(normal.y.abs(), normal.x.abs());
    let base = Point::new(
        if normal.x < 0 {
            b.rect.max.x
        } else {
            b.rect.min.x
        },
        if normal.y < 0 {
            b.rect.max.y
        } else {
            b.rect.min.y
        },
    );
    let len = (b.rect.max.x - b.rect.min.x) * along.x + (b.rect.max.y - b.rect.min.y) * along.y;
    let mid = slide(base, along, len / 2);
    let Some(first_yard) = (1..12).find(|&i| d.ground(b, slide(mid, normal, i)) == Ground::Yard)
    else {
        return vec![];
    };
    let mut frontages = vec![];
    let setbacks = if metro {
        (1..=42).collect()
    } else {
        vec![1, 4, 9, 15, 22, 30, 38]
    };
    for setback in setbacks {
        for t in (first_yard..len - first_yard).step_by(2) {
            let street = slide(base, along, t);
            let entrance = slide(street, normal, first_yard + setback);
            let site = HotelSite {
                version,
                entrance,
                inward: normal,
            };
            let (min, max) = site.bounds();
            let skirt = expand(Rect { min, max }, 1);
            if ![skirt.min, last(skirt)]
                .into_iter()
                .all(|p| b.rect.contains(p) && d.ground(b, p) == Ground::Yard)
            {
                continue;
            }
            // Two adjacent walking lanes between the existing public sidewalk and our front apron.
            let walk = enclosing(
                slide(street, normal, first_yard),
                slide(slide(entrance, normal, -1), along, 1),
            );
            frontages.push(Frontage {
                site,
                street,
                skirt,
                walk,
            });
        }
    }
    frontages
}
fn clean_surface_cached(
    w: &RegionalWorld,
    p: Point,
    owner: u32,
    cache: &mut FxHashMap<Point, Option<(Terrain, u16)>>,
) -> Option<(Terrain, u16)> {
    *cache.entry(p).or_insert_with(|| {
        let s = w.atlas.sample(p)?;
        if s.settlement?.id != owner || s.water || w.site_tile(p, s.elevation_m).is_some() {
            return None;
        }
        let t = w.compose(p, s, None);
        t.feature.is_none().then_some((t.terrain, s.elevation_m))
    })
}
fn check_ground(
    w: &RegionalWorld,
    f: &Frontage,
    s: Settlement,
    cache: &mut FxHashMap<Point, Option<(Terrain, u16)>>,
) -> Option<u16> {
    let n = f.site.inward;
    for p in [
        f.skirt.min,
        last(f.skirt),
        Point::new(f.skirt.max.x - 1, f.skirt.min.y),
        Point::new(f.skirt.min.x, f.skirt.max.y - 1),
    ] {
        clean_surface_cached(w, p, s.id, cache)
            .filter(|(t, _)| matches!(t, Terrain::Grass | Terrain::Field))?;
    }
    let along = Point::new(n.y.abs(), n.x.abs());
    for lane in 0..2 {
        let start = slide(f.street, along, lane);
        let (terrain, mut height) = clean_surface_cached(w, start, s.id, cache)?;
        if terrain != Terrain::Road {
            return None;
        }
        let mut has_sidewalk = false;
        let mut at = start;
        while at != slide(f.site.entrance, along, lane) {
            let (t, h) = clean_surface_cached(w, at, s.id, cache)?;
            if h.abs_diff(height) > 1
                || !matches!(
                    t,
                    Terrain::Grass | Terrain::Field | Terrain::Road | Terrain::Pavement
                )
            {
                return None;
            }
            if f.walk.contains(at) && !matches!(t, Terrain::Grass | Terrain::Field) {
                return None;
            }
            has_sidewalk |= t == Terrain::Pavement;
            height = h;
            at = slide(at, n, 1);
        }
        if !has_sidewalk {
            return None;
        }
    }
    let (mut low, mut high) = (u16::MAX, 0u16);
    for p in points(f.skirt) {
        let (_, h) = clean_surface_cached(w, p, s.id, cache)
            .filter(|(t, _)| matches!(t, Terrain::Grass | Terrain::Field))?;
        low = low.min(h);
        high = high.max(h);
        if high - low > 2 {
            return None;
        }
    }
    Some(high - low)
}
pub(super) fn overlaps_studio(w: &RegionalWorld, r: Rect) -> bool {
    // A reserve includes the studio's separate front approach.
    let broad = expand(r, 12);
    let lo = bin_chunk(broad.min);
    let hi = bin_chunk(last(broad));
    points(exclusive_corner(lo, hi)).any(|q| {
        let c = ChunkCoord::new(q.x, q.y);
        w.studios
            .in_chunk(w, c)
            .into_iter()
            .chain(w.transfers.in_chunk(w, c))
            .any(|b| {
                let (min, max) = b.site.bounds();
                let access = enclosing(b.street, b.site.entrance);
                r.intersects(min, max) || r.intersects(access.min, access.max)
            })
    })
}
fn bin_chunk(p: Point) -> Point {
    let c = p.chunk();
    Point::new(c.x, c.y)
}
fn neighbor_count(w: &RegionalWorld, s: Settlement, d: District, p: Point) -> usize {
    let around = expand(enclosing(p, p), 150);
    let keys = exclusive_corner(d.block_at(around.min).key, d.block_at(last(around)).key);
    points(keys)
        .map(|k| {
            let b = d.block(k);
            // This earlier catalogue is lazily resolved and owns its original
            // neighbors even after later versions have fitted open yards.
            w.retained_lots_in(d, b, s, b.rect.min, b.rect.max)
                .filter(|lot: &BuildingLot| {
                    super::super::distance_squared(lot.door, p) <= 150 * 150
                })
                .count()
        })
        .sum()
}
pub(super) fn select(
    w: &RegionalWorld,
    precinct: &Precinct,
) -> (Option<HotelBuilding>, HotelSitingStats) {
    let mut stats = HotelSitingStats::default();
    let s = precinct.settlement;
    let d = w.district(s);
    let protected = previous_properties_in(w, expand(precinct.bounds, 128));
    let mut keys: Vec<_> = points(precinct.blocks).collect();
    // Select nearer real streets first, with a seeded order inside 4-block distance bands.
    keys.sort_by_key(|p| {
        (
            p.x.abs().max(p.y.abs()) / 4,
            sample(w.seed ^ u64::from(s.id), HOTEL_BLOCK, p.x, p.y),
        )
    });
    let mut surface_cache: FxHashMap<Point, Option<(Terrain, u16)>> = FxHashMap::default();
    for key in keys {
        let b = d.block(key);
        stats.blocks_examined += 1;
        let mut faces = CARDINALS;
        faces.rotate_left((sample(w.seed, HOTEL_BLOCK, key.x, key.y) % 4) as usize);
        let mut ordinary = None;
        surface_cache.clear();
        let b_pad = expand(b.rect, 2);
        let block_protected: Vec<Rect> = protected
            .iter()
            .copied()
            .filter(|o| b_pad.intersects(o.min, o.max))
            .collect();
        let block_has_farm = w
            .farmsteads
            .as_ref()
            .is_some_and(|farms| farms.overlaps(b_pad));
        for normal in faces {
            for f in frontages(
                d,
                b,
                normal,
                s.kind == SettlementKind::Metro,
                w.version()
                    .min(crate::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION),
            ) {
                stats.frontages_examined += 1;
                if [f.skirt, f.walk].into_iter().any(|r| {
                    conflicts(r, &block_protected)
                        || (block_has_farm
                            && w.farmsteads.as_ref().is_some_and(|farms| farms.overlaps(r)))
                }) {
                    stats.blocked_by_property += 1;
                    continue;
                }
                let lots = ordinary.get_or_insert_with(|| ordinary_reservations(w, d, b, s));
                if conflicts(f.skirt, lots) || conflicts(f.walk, lots) {
                    stats.blocked_by_property += 1;
                    continue;
                }
                let Some(height) = check_ground(w, &f, s, &mut surface_cache) else {
                    stats.blocked_by_ground += 1;
                    continue;
                };
                if overlaps_studio(w, f.skirt) || overlaps_studio(w, f.walk) {
                    stats.blocked_by_property += 1;
                    continue;
                }
                let neighbors = neighbor_count(w, s, d, f.site.entrance);
                if neighbors < 12 {
                    stats.blocked_by_neighbors += 1;
                    continue;
                }
                stats.sites = 1;
                return (
                    Some(HotelBuilding {
                        frontage: None,
                        site: f.site,
                        street: f.street,
                        sidewalk: slide(f.site.entrance, normal, -1),
                        tier: s.kind,
                        settlement: s.id,
                        block: key,
                        neighboring_entrances: neighbors,
                        grade_variation_metres: height,
                        skirt: f.skirt,
                        walk: f.walk,
                        version: w.version(),
                        seed: w.seed,
                        plan: Default::default(),
                        service_landing: Default::default(),
                    }),
                    stats,
                );
            }
        }
    }
    (None, stats)
}
