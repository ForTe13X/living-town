use super::super::corridors::Search;
use super::*;
use crate::sample;
use geometry::{enclosing, expand, overlaps_studio};

const MARKET: u64 = 0x496e_6e52_6f61_6401;

impl HallHotelAtlas {
    pub(in crate::regional) fn new(w: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        // Reserve disjoint approach zones, including every earlier hotel precinct.
        // No previous search needs to be evaluated during statewide initialization.
        let mut previous: Vec<_> = w.hotels.precincts.iter().map(|p| p.bounds).collect();
        for (program, class, budget) in [
            (HallHotelProgram::Compact32, RoadClass::Highway, 10),
            (HallHotelProgram::Dining34, RoadClass::Collector, 16),
        ] {
            let mut hosts: Vec<_> = w
                .atlas
                .settlements()
                .iter()
                .filter(|s| match program {
                    HallHotelProgram::Compact32 => {
                        matches!(s.kind, SettlementKind::Regional | SettlementKind::Metro)
                    }
                    HallHotelProgram::Dining34 => s.kind == SettlementKind::Town,
                })
                .collect();
            hosts.sort_unstable_by_key(|s| sample(w.seed, MARKET, s.center.x, s.center.y));
            let mut admitted = 0;
            for &host in hosts {
                if admitted == budget {
                    break;
                }
                let mut links: Vec<_> = w
                    .atlas
                    .roads()
                    .iter()
                    .filter(|r| r.class == class)
                    .filter_map(|r| {
                        if r.from == host.id {
                            Some(r.to)
                        } else if r.to == host.id {
                            Some(r.from)
                        } else {
                            None
                        }
                    })
                    .collect();
                links.sort_unstable_by_key(|&other| {
                    sample(w.seed, MARKET, host.id as i32, other as i32)
                });
                for other in links {
                    let (inside, outside) = match program {
                        HallHotelProgram::Compact32 => (800, 140),
                        HallHotelProgram::Dining34 => (175, 420),
                    };
                    let Some((bounds, corridor)) =
                        Corridor::survey(w, host, other, class, inside, outside, 11)
                    else {
                        continue;
                    };
                    if geometry::conflicts(bounds, &previous) {
                        continue;
                    }
                    previous.push(bounds);
                    let idx = atlas.markets.len();
                    for cell in points(exclusive_corner(bin(bounds.min), bin(last(bounds)))) {
                        atlas.bins.entry(cell).or_default().push(idx);
                    }
                    atlas.markets.push(Market {
                        settlement: host,
                        program,
                        bounds,
                        corridor,
                        result: Default::default(),
                    });
                    admitted += 1;
                    break;
                }
            }
        }
        atlas
    }
}

fn drive(
    w: &RegionalWorld,
    scan: &mut Search<'_>,
    site: HallHotelSite,
    plate: Rect,
    link: [u32; 2],
    side: i32,
) -> Option<Parking> {
    let n = site.inward;
    let across = Point::new(n.y.abs() * side, n.x.abs() * side);
    let width = if n.x == 0 {
        plate.max.x - plate.min.x
    } else {
        plate.max.y - plate.min.y
    };
    let first_outside = if side > 0 {
        width - width / 2
    } else {
        width / 2 + 1
    };
    // The measured clearance to parking was one metre for the compact program
    // and two for the dining program. Both retain a separate five-metre aisle.
    let clearance = match site.program {
        HallHotelProgram::Compact32 => 1,
        HallHotelProgram::Dining34 => 2,
    };
    let start = first_outside + clearance;
    let origin = slide(slide(site.entrance, across, start), n, 2);
    let spaces = match site.program {
        HallHotelProgram::Compact32 => 6,
        HallHotelProgram::Dining34 => 5,
    };
    let court = enclosing(origin, slide(slide(origin, across, 9), n, spaces * 3 - 1));
    if !scan.vacant(court, court) || scan.grade(court).is_none() || overlaps_studio(w, court) {
        return None;
    }
    let mut lanes = [(origin, origin); 5];
    for (i, lane) in lanes.iter_mut().enumerate() {
        let aisle = slide(origin, across, 5 + i as i32);
        let mut previous_height = scan.surface(aisle)?.1;
        let mut found = false;
        for step in 1..=70 {
            let p = slide(aisle, n, -step);
            let (t, h) = scan.surface(p)?;
            if previous_height.abs_diff(h) > 1 {
                return None;
            }
            if t == Terrain::Road {
                if !w.road_link_covers(link[0], link[1], p) {
                    return None;
                }
                let strip = enclosing(slide(p, n, 1), aisle);
                if !scan.vacant(strip, strip) || overlaps_studio(w, strip) {
                    return None;
                }
                *lane = (p, aisle);
                found = true;
                break;
            }
            if !matches!(t, Terrain::Pavement | Terrain::Field | Terrain::Grass) {
                return None;
            }
            previous_height = h;
        }
        if !found {
            return None;
        }
    }
    Some(Parking {
        origin,
        across,
        inward: n,
        spaces,
        court,
        lanes,
    })
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FitRank {
    misses_corner: bool,
    deviation: usize,
    setback: i32,
    entrance: Point,
    inward: Point,
}

pub(super) fn fit(w: &RegionalWorld, m: &Market) -> (Option<HallHotelBuilding>, HotelSitingStats) {
    let mut scan = Search::new(w, m.settlement, m.bounds);
    let mut stats = HotelSitingStats::default();
    let arms = if m.program == HallHotelProgram::Compact32 {
        super::turns::along_market(w, m, &mut scan)
    } else {
        Vec::new()
    };
    let mut best: Option<(FitRank, HallHotelBuilding)> = None;
    let (target_close, target_area, target_road, road_radius, gaps): (_, _, _, _, &[i32]) =
        match m.program {
            HallHotelProgram::Compact32 => (10, 59, 4, 12, &[4, 6, 9, 13, 18]),
            HallHotelProgram::Dining34 => (1, 5, 21, 32, &[14, 18, 21, 24, 29, 34]),
        };
    let link = m.corridor.link;
    for sample in &m.corridor.samples {
        let street = sample.axis;
        for n in [
            sample.normal,
            Point::new(-sample.normal.x, -sample.normal.y),
        ] {
            stats.road_faces += 1;
            let along = Point::new(n.y.abs(), n.x.abs());
            let Some(curb) = scan.curb(street, n, link) else {
                stats.unsuitable_curbs += 1;
                continue;
            };
            if scan.curb(slide(street, along, 1), n, link) != Some(curb) {
                stats.unsuitable_curbs += 1;
                continue;
            }
            let curb_point = slide(street, n, curb);
            for &gap in gaps {
                stats.frontages_examined += 1;
                let entrance = slide(curb_point, n, gap + 1);
                let sidewalk = slide(entrance, n, -1);
                let site = HallHotelSite {
                    entrance,
                    inward: n,
                    program: m.program,
                };
                let (lo, hi) = site.bounds();
                let plate = Rect { min: lo, max: hi };
                let skirt = expand(plate, 1);
                let walk = enclosing(slide(curb_point, n, 1), slide(sidewalk, along, 1));
                if !scan.vacant(skirt, walk) {
                    stats.blocked_by_property += 1;
                    continue;
                }
                let (close, area, _) = scan.neighbors(plate, entrance);
                let density_ok = match m.program {
                    HallHotelProgram::Compact32 => {
                        (3..=19).contains(&close) && (28..=90).contains(&area)
                    }
                    HallHotelProgram::Dining34 => close <= 5 && (1..=19).contains(&area),
                };
                if !density_ok {
                    stats.blocked_by_neighbors += 1;
                    continue;
                }
                let density = 4 * close.abs_diff(target_close) + area.abs_diff(target_area);
                let corner =
                    if close.abs_diff(target_close) <= 4 && area.abs_diff(target_area) <= 14 {
                        super::turns::corner(&arms, plate, n)
                    } else {
                        None
                    };
                if best.as_ref().is_some_and(|(rank, _)| {
                    (rank.misses_corner, rank.deviation) < (corner.is_none(), density)
                }) {
                    stats.lower_rank += 1;
                    continue;
                }
                let Some(distance) = scan.road_distance(plate, link, road_radius) else {
                    stats.blocked_by_ground += 1;
                    continue;
                };
                let corner = corner.filter(|_| distance <= 8 * 8);
                let rank = FitRank {
                    misses_corner: corner.is_none(),
                    deviation: density
                        + 2 * distance.isqrt().abs_diff(target_road) as usize
                        + corner.map_or(0, |(_, lane)| lane.isqrt().abs_diff(5) as usize),
                    setback: gap,
                    entrance,
                    inward: n,
                };
                if best.as_ref().is_some_and(|(old, _)| *old <= rank) {
                    stats.lower_rank += 1;
                    continue;
                }
                let Some(height) = scan.grade(skirt) else {
                    stats.blocked_by_ground += 1;
                    continue;
                };
                if !(0..2).all(|lane| {
                    let start = slide(curb_point, along, lane);
                    let mut h = scan.surface(start).map(|x| x.1);
                    (1..=gap + 1).all(|i| {
                        let Some((t, next)) = scan.surface(slide(start, n, i)) else {
                            return false;
                        };
                        let valid =
                            matches!(t, Terrain::Pavement | Terrain::Grass | Terrain::Field)
                                && h.is_some_and(|h| h.abs_diff(next) <= 1);
                        h = Some(next);
                        valid
                    })
                }) {
                    stats.blocked_by_ground += 1;
                    continue;
                }
                if overlaps_studio(w, skirt) || overlaps_studio(w, walk) {
                    stats.blocked_by_property += 1;
                    continue;
                }
                let Some(parking) = [1, -1]
                    .into_iter()
                    .find_map(|side| drive(w, &mut scan, site, plate, link, side))
                else {
                    stats.blocked_by_parking += 1;
                    continue;
                };
                if best.is_some() {
                    stats.lower_rank += 1
                }
                best = Some((
                    rank,
                    HallHotelBuilding {
                        site,
                        settlement: m.settlement.id,
                        tier: m.settlement.kind,
                        street,
                        sidewalk,
                        frontage: HotelRoadFrontage {
                            link,
                            class: m.corridor.class,
                            curb: curb_point,
                            neighboring_plots_50m: close,
                            neighboring_plots_150m: area,
                            road_separation_squared: distance,
                        },
                        grade_variation_metres: height,
                        version: w.version(),
                        seed: w.seed,
                        skirt,
                        walk,
                        parking,
                        plan: Default::default(),
                    },
                ));
            }
        }
    }
    stats.blocks_examined = scan.examined_blocks();
    stats.sites = usize::from(best.is_some());
    (best.map(|(_, b)| b), stats)
}
