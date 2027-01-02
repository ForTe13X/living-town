//! Rank county road frontages and reserve each part of the airfield together.
use std::collections::BTreeMap;

use crate::{
    Point, Terrain,
    region::{RegionAtlas, Settlement, SettlementKind},
};

use super::{
    AirportBounds, AirportRunway, AirportTerminal, AirportTier, Frame, RegionalWorld, interior,
};

const SETTLEMENT_BIN: i32 = 6_000;
const FRONT_FROM_ROAD: i32 = 76;
const RUNWAY_FROM_ROAD: i32 = 172;
const RUNWAY_END_RESERVE: i32 = 45;
const RESERVED_DEPTH: (i32, i32) = (64 - FRONT_FROM_ROAD, 232 - FRONT_FROM_ROAD);
const CENTRE_REACH: i32 = 8_000;
const FRONTAGE_LIMIT: usize = 3000;
const AIRFIELD_RELIEF: u16 = 10;
const RUNWAY_RELIEF: u16 = 5;

type Centres = BTreeMap<Point, Vec<Settlement>>;

#[derive(Clone, Copy)]
struct Frontage {
    county: Point,
    inward: [i32; 2],
    municipality: u32,
    gap: i32,
}

pub(super) fn fit(world: &RegionalWorld) -> Vec<AirportTerminal> {
    use rayon::prelude::*;
    let frontages = frontages(world.atlas());
    let capped = &frontages[..frontages.len().min(FRONTAGE_LIMIT)];
    let mut accepted = Vec::<AirportTerminal>::new();
    // A rejection is permanent for this tier. Topography never changes
    // during the search and the set of occupied sites can only grow.
    // Resume after each winner, retaining the original interleaved order.
    let mut searches = [
        (AirportTier::Regional, capped),
        (AirportTier::Municipal, capped),
    ];
    for _ in 0..2 {
        for (tier, remaining) in &mut searches {
            // Keep winner order independent of scheduling. Grow each
            // search window when early sites fail, so a long unsuccessful
            // search needn't stop at a barrier every 128 frontages.
            let winner = remaining
                .par_iter()
                .enumerate()
                .by_exponential_blocks()
                .find_map_first(|(index, &frontage)| {
                    if accepted
                        .iter()
                        .any(|s| s.municipality == frontage.municipality)
                    {
                        return None;
                    }
                    let site = SiteFit::at(world, frontage, *tier)?;
                    if accepted.iter().any(|s| s.bounds.intersects(site.bounds)) {
                        return None;
                    }
                    Some((index, site))
                });
            if let Some((index, site)) = winner {
                accepted.push(site.materialize(
                    *tier,
                    remaining[index].municipality,
                    world.features().real_scale_buildings,
                ));
                *remaining = &remaining[index + 1..];
            } else {
                *remaining = &[];
            }
        }
    }
    accepted
}

fn bin(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(SETTLEMENT_BIN),
        point.y.div_euclid(SETTLEMENT_BIN),
    )
}

fn closest(point: Point, cities: &Centres) -> Option<(i32, u32)> {
    let bin = bin(point);
    (-2..=2)
        .flat_map(|x| (-2..=2).map(move |y| Point::new(bin.x + x, bin.y + y)))
        .filter_map(|key| cities.get(&key))
        .flatten()
        .filter_map(|site| {
            let dx = i64::from(site.center.x - point.x);
            let dy = i64::from(site.center.y - point.y);
            let gap = (dx * dx + dy * dy).isqrt() as i32 - site.radius;
            (1500..=CENTRE_REACH)
                .contains(&gap)
                .then_some((gap, site.id))
        })
        .min()
}

fn frontages(atlas: &RegionAtlas) -> Vec<Frontage> {
    use rayon::prelude::*;
    let mut cities = Centres::new();
    for &site in atlas
        .settlements()
        .iter()
        .filter(|site| site.kind >= SettlementKind::Regional)
    {
        cities.entry(bin(site.center)).or_default().push(site);
    }
    let edges: Vec<_> = atlas.county_segments().collect();
    let per_edge: Vec<Vec<Frontage>> = edges
        .into_par_iter()
        .map(|edge| {
            let mut local = Vec::new();
            let dx = edge.to.x - edge.from.x;
            let dy = edge.to.y - edge.from.y;
            let across = if dx.abs() >= dy.abs() { [0, 1] } else { [1, 0] };
            for quarter in [2, 1, 3] {
                let county = Point::new(
                    edge.from.x + dx * quarter / 4,
                    edge.from.y + dy * quarter / 4,
                );
                if let Some((gap, municipality)) = closest(county, &cities) {
                    local.extend([across, across.map(|axis| -axis)].map(|inward| Frontage {
                        county,
                        inward,
                        municipality,
                        gap,
                    }));
                }
            }
            local
        })
        .collect();
    let mut result: Vec<Frontage> = per_edge.into_iter().flatten().collect();
    result.sort_unstable_by_key(|site| (site.gap, site.county, site.inward, site.municipality));
    result.dedup_by_key(|site| (site.county, site.inward));
    result
}

struct SiteFit {
    frame: Frame,
    bounds: AirportBounds,
    terminal: AirportBounds,
    road_join: Point,
    public_walk: Vec<Point>,
    drives: Vec<AirportBounds>,
    forecourt: AirportBounds,
    curb: AirportBounds,
    walks: Vec<AirportBounds>,
    apron: AirportBounds,
    stands: Vec<Point>,
    taxiway: AirportBounds,
    runway: AirportRunway,
}

impl SiteFit {
    fn at(world: &RegionalWorld, candidate: Frontage, tier: AirportTier) -> Option<Self> {
        if !world.atlas().county_road(candidate.county) {
            return None;
        }
        let frame = Frame {
            origin: Frame {
                origin: candidate.county,
                inward: candidate.inward,
            }
            .at(0, FRONT_FROM_ROAD),
            inward: candidate.inward,
        };
        let real_scale = world.features().real_scale_transit;
        let real_buildings = world.features().real_scale_buildings;
        let (length, width) = tier.runway_for(real_scale);
        let reserve = (
            -length / 2 - RUNWAY_END_RESERVE,
            length / 2 + RUNWAY_END_RESERVE - 1,
        );
        let (runway_from_road, reserved_depth_hi) = if real_buildings {
            match tier {
                // Leaves a 50 m ADG-II (11 m wide) stub for Municipal and 51 m ADG-III (15 m wide) stub for Regional.
                AirportTier::Municipal => (224, 186),
                AirportTier::Regional => (248, 216),
            }
        } else if real_scale {
            (188, 180)
        } else {
            (RUNWAY_FROM_ROAD, RESERVED_DEPTH.1)
        };
        let runway_axis = runway_from_road - FRONT_FROM_ROAD;
        let strip = (runway_axis - width / 2, runway_axis + width / 2 - 1);
        let runway = AirportRunway {
            bounds: frame.bounds((-length / 2, length / 2 - 1), strip),
            start: frame.at(-length / 2, runway_axis),
            end: frame.at(length / 2 - 1, runway_axis),
            width_metres: width,
        };
        // Check the runway thresholds first. A long strip often rules out
        // a site on grade alone. Keep these samples inside the exact
        // runway footprint, and include them in the later survey.
        let mut coarse_runway = (u16::MAX, 0u16);
        for x in [-length / 2, length / 2 - 1, 0, -length / 4, length / 4] {
            for z in [runway_axis, strip.0, strip.1] {
                let h = pasture(world.atlas(), frame.at(x, z))?;
                coarse_runway = (coarse_runway.0.min(h), coarse_runway.1.max(h));
                if coarse_runway.1 - coarse_runway.0 > RUNWAY_RELIEF {
                    return None;
                }
            }
        }
        let mut coarse_field = coarse_runway;
        for x in (reserve.0..=reserve.1).step_by(24).chain([reserve.1]) {
            let in_runway_x = (-length / 2..length / 2).contains(&x);
            for z in (RESERVED_DEPTH.0..=reserved_depth_hi)
                .step_by(24)
                .chain([reserved_depth_hi])
            {
                let h = pasture(world.atlas(), frame.at(x, z))?;
                coarse_field = (coarse_field.0.min(h), coarse_field.1.max(h));
                if in_runway_x && (strip.0..=strip.1).contains(&z) {
                    coarse_runway = (coarse_runway.0.min(h), coarse_runway.1.max(h));
                }
                if coarse_field.1 - coarse_field.0 > AIRFIELD_RELIEF
                    || coarse_runway.1.saturating_sub(coarse_runway.0) > RUNWAY_RELIEF
                {
                    return None;
                }
            }
        }
        if world.tile(candidate.county).terrain != Terrain::Road {
            return None;
        }
        let half = tier.half_width_for(real_buildings);
        let depth = tier.depth_for(real_buildings);
        let mut drives = Vec::new();
        for x in (-12..=-8).chain(8..=12) {
            let road_edge = approach(world, frame, x)?;
            drives.push(frame.bounds((x, x), (road_edge + 1, -8)));
        }
        let mut walks = Vec::new();
        for x in -1..=1 {
            let road_edge = approach(world, frame, x)?;
            walks.push(frame.bounds((x, x), (road_edge + 1, -1)));
        }
        let road_edge = approach(world, frame, 0)?;
        let road_join = frame.at(0, road_edge);
        let public_walk = (road_edge..=0).map(|z| frame.at(0, z)).collect();
        if !clear_field(world, frame, reserve, strip, length, reserved_depth_hi) {
            return None;
        }
        let (apron_half, apron_depth, taxiway_half) = if real_buildings {
            match tier {
                AirportTier::Municipal => (44, 52, 5),
                AirportTier::Regional => (58, 58, 7),
            }
        } else if real_scale {
            match tier {
                AirportTier::Municipal => (40, 46, 4),
                AirportTier::Regional => (56, 56, 4),
            }
        } else {
            (half + 12, 38, 4)
        };
        let apron = frame.bounds((-apron_half, apron_half), (depth + 1, depth + apron_depth));
        let stands = if real_buildings {
            match tier {
                // Nose sits ~8.9 m clear of z=30 terminal wall; tail ~10.9 m inside z=82 apron.
                AirportTier::Municipal => vec![frame.at(0, depth + 25)],
                // 48 m stand pitch inside 105 m frontage; nose ~9.0 m clear of z=40 wall.
                AirportTier::Regional => [-24, 24].map(|x| frame.at(x, depth + 29)).to_vec(),
            }
        } else if real_scale {
            match tier {
                AirportTier::Municipal => vec![frame.at(0, depth + 23)],
                // 48 m stand pitch fits two 35.79 m-span Boeing 737-800s with 12.2 m wingtip clearance.
                AirportTier::Regional => [-24, 24].map(|x| frame.at(x, depth + 28)).to_vec(),
            }
        } else {
            match tier {
                AirportTier::Municipal => vec![frame.at(-8, depth + 19)],
                AirportTier::Regional => [-15, 15].map(|x| frame.at(x, depth + 19)).to_vec(),
            }
        };
        Some(Self {
            frame,
            bounds: frame.bounds(reserve, (-90, reserved_depth_hi)),
            terminal: frame.bounds((-half, half), (0, depth)),
            road_join,
            public_walk,
            drives,
            forecourt: frame.bounds((-half, half), (-3, -1)),
            curb: frame.bounds((-half, half), (-8, -4)),
            walks,
            apron,
            stands,
            taxiway: frame.bounds(
                (-taxiway_half, taxiway_half),
                (depth + apron_depth + 1, strip.0 - 1),
            ),
            runway,
        })
    }

    fn materialize(
        self,
        tier: AirportTier,
        municipality: u32,
        real_buildings: bool,
    ) -> AirportTerminal {
        let terminal = interior::fit(self.frame, tier, real_buildings);
        let doors = terminal
            .building
            .resolved_storeys
            .as_deref()
            .and_then(|storeys| storeys.floor(0))
            .into_iter()
            .flat_map(|floor| &floor.cells)
            .filter(|cell| cell.kind == crate::storeys::FloorCellKind::Door)
            .map(|cell| cell.point)
            .collect();
        AirportTerminal {
            id: self.frame.origin,
            terminal: terminal.building,
            tier,
            municipality,
            inward: self.frame.inward,
            road_join: self.road_join,
            public_walk: self.public_walk,
            check_in: terminal.check_in,
            gate: terminal.gate,
            claim: terminal.claim,
            arrival: terminal.arrival,
            doors,
            fixtures: terminal.fixtures,
            apron: self.apron,
            stands: self.stands,
            runway: self.runway,
            bounds: self.bounds,
            terminal_bounds: self.terminal,
            drives: self.drives,
            curb: self.curb,
            forecourt: self.forecourt,
            walks: self.walks,
            taxiway: self.taxiway,
            blocked: terminal.blocked,
        }
    }
}

fn pasture(atlas: &RegionAtlas, point: Point) -> Option<u16> {
    atlas.sample_pasture_elevation(point)
}

fn unobstructed(world: &RegionalWorld, point: Point) -> bool {
    let grade = world.tile(point);
    grade.terrain == Terrain::Grass
        && grade.feature.is_none()
        && world.building_id_at(point).is_none()
        && !world.ground_detail_blocks_at(point)
}

fn approach(world: &RegionalWorld, frame: Frame, x: i32) -> Option<i32> {
    let road = (-89..=-63).rev().find(|&z| {
        let p = frame.at(x, z);
        world.atlas().county_road(p) && world.tile(p).terrain == Terrain::Road
    })?;
    let mut previous = world.atlas().sample(frame.at(x, road))?.elevation_m;
    for z in road + 1..=RESERVED_DEPTH.0 {
        let p = frame.at(x, z);
        let height = pasture(world.atlas(), p)?;
        if height.abs_diff(previous) > 1 || !unobstructed(world, p) {
            return None;
        }
        previous = height;
    }
    Some(road)
}

fn clear_field(
    world: &RegionalWorld,
    frame: Frame,
    across: (i32, i32),
    strip: (i32, i32),
    length: i32,
    depth_hi: i32,
) -> bool {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Quick 8 m stride pre-filter on both relief and obstruction (strict subset of full grid -> 100% bit-exact).
    let mut mid_field = (u16::MAX, 0u16);
    let mut mid_runway = (u16::MAX, 0u16);
    for x in (across.0..=across.1).step_by(8) {
        let in_runway_x = (-length / 2..length / 2).contains(&x);
        for z in (RESERVED_DEPTH.0..=depth_hi).step_by(8) {
            let point = frame.at(x, z);
            let Some(height) = pasture(world.atlas(), point) else {
                return false;
            };
            mid_field = (mid_field.0.min(height), mid_field.1.max(height));
            if in_runway_x && (strip.0..=strip.1).contains(&z) {
                mid_runway = (mid_runway.0.min(height), mid_runway.1.max(height));
            }
            if mid_field.1 - mid_field.0 > AIRFIELD_RELIEF
                || mid_runway.1.saturating_sub(mid_runway.0) > RUNWAY_RELIEF
                || !unobstructed(world, point)
            {
                return false;
            }
        }
    }

    let cancelled = AtomicBool::new(false);
    let ranges: Option<((u16, u16), (u16, u16))> = (across.0..=across.1)
        .into_par_iter()
        .map(|x| {
            if cancelled.load(Ordering::Relaxed) {
                return None;
            }
            let in_runway_x = (-length / 2..length / 2).contains(&x);
            let mut field = (u16::MAX, 0u16);
            let mut runway = (u16::MAX, 0u16);
            for z in RESERVED_DEPTH.0..=depth_hi {
                let point = frame.at(x, z);
                let Some(height) = pasture(world.atlas(), point) else {
                    cancelled.store(true, Ordering::Relaxed);
                    return None;
                };
                field = (field.0.min(height), field.1.max(height));
                if in_runway_x && (strip.0..=strip.1).contains(&z) {
                    runway = (runway.0.min(height), runway.1.max(height));
                }
                if field.1 - field.0 > AIRFIELD_RELIEF
                    || runway.1.saturating_sub(runway.0) > RUNWAY_RELIEF
                {
                    cancelled.store(true, Ordering::Relaxed);
                    return None;
                }
            }
            Some((field, runway))
        })
        .try_reduce(
            || ((u16::MAX, 0u16), (u16::MAX, 0u16)),
            |(f1, r1), (f2, r2)| {
                let f = (f1.0.min(f2.0), f1.1.max(f2.1));
                let r = (r1.0.min(r2.0), r1.1.max(r2.1));
                if f.1.saturating_sub(f.0) > AIRFIELD_RELIEF
                    || r.1.saturating_sub(r.0) > RUNWAY_RELIEF
                {
                    cancelled.store(true, Ordering::Relaxed);
                    None
                } else {
                    Some((f, r))
                }
            },
        );
    let Some((field, runway)) = ranges else {
        return false;
    };
    if field.1.saturating_sub(field.0) > AIRFIELD_RELIEF
        || runway.1.saturating_sub(runway.0) > RUNWAY_RELIEF
    {
        return false;
    }
    (across.0..=across.1)
        .into_par_iter()
        .all(|x| (RESERVED_DEPTH.0..=depth_hi).all(|z| unobstructed(world, frame.at(x, z))))
}
