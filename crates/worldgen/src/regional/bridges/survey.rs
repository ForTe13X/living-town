//! Resolve the horizontal route before a single DEM or ground-patch query.
//! Older worlds use river capsules alone. Modern surveys also consider the
//! actual irregular inland shoreline, which can include a river mouth.

use super::*;
use crate::region::{InlandWaterBody, RegionAtlas, RoadClass};
use crate::regional::RegionalWorld;
use rayon::prelude::*;
use rustc_hash::FxHashSet;

enum Water {
    Reach(Axis, f64),
    Basin(InlandWaterBody),
}

pub(super) struct Hydrography {
    features: Vec<(Bounds, Water)>,
    bins: FxHashMap<Point, Vec<usize>>,
}

impl Hydrography {
    pub(super) fn new(rivers: &[RiverSegment], bodies: &[InlandWaterBody]) -> Self {
        let mut survey = Self {
            features: Vec::new(),
            bins: FxHashMap::default(),
        };
        for river in rivers {
            let a = coordinates(river.from);
            let b = coordinates(river.to);
            let radius = f64::from(river.width_m.div_ceil(2));
            survey.add(
                Bounds::new(a, b, radius),
                Water::Reach(Axis::new(a, b), radius),
            );
        }
        for &body in bodies {
            let c = coordinates(body.center);
            // The same maximum radius used by InlandWaterBody::contains.
            survey.add(
                Bounds::new(c, c, f64::from(body.extent_m())),
                Water::Basin(body),
            );
        }
        survey
    }

    fn add(&mut self, bounds: Bounds, water: Water) {
        for bin in bounds.bins() {
            self.bins.entry(bin).or_default().push(self.features.len());
        }
        self.features.push((bounds, water));
    }

    fn intervals(&self, road: Axis, half: f64) -> Vec<Interval> {
        let bounds = Bounds::new(road.start, road.end, half);
        let mut candidates: Vec<_> = bounds
            .bins()
            .filter_map(|bin| self.bins.get(&bin))
            .flatten()
            .copied()
            .collect();
        candidates.sort_unstable();
        candidates.dedup();
        let mut channels = Vec::new();
        for i in candidates {
            let (ref area, ref water) = self.features[i];
            if !bounds.intersects(*area) {
                continue;
            }
            match *water {
                Water::Reach(axis, radius) => {
                    if capsule_interval(road, axis, radius).is_some()
                        && let Some(cross) = capsule_interval(road, axis, radius + half)
                    {
                        channels.push(cross);
                    }
                }
                Water::Basin(ref body) => trace_shore(body, road, half, &mut channels),
            }
        }
        channels.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
        merged_intervals(channels)
    }

    pub(super) fn compile(&self, roads: Vec<(Axis, f64)>) -> BridgeIndex {
        let spans: Vec<_> = roads
            .into_par_iter()
            .map(|(road, half_width)| {
                self.intervals(road, half_width)
                    .into_iter()
                    .filter(|interval| interval.end - interval.start >= 0.5)
                    .map(|i| BridgeSpan {
                        start: road.at(i.start),
                        end: road.at(i.end),
                        half_width,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut index = BridgeIndex::default();
        for span in spans.into_iter().flatten() {
            for bin in span.bounds().bins() {
                index.bins.entry(bin).or_default().push(span);
            }
        }
        index
    }
}

/// Walk the shore within the bounding disc of each inland pool. Sample each
/// metre on both track edges as well as the centre, extending only to the
/// next dry bearing line. Keep islands separated when both ramps fit.
fn trace_shore(body: &InlandWaterBody, road: Axis, half: f64, out: &mut Vec<Interval>) {
    let center = coordinates(body.center);
    let Some(range) = capsule_interval(
        road,
        Axis::new(center, center),
        f64::from(body.extent_m()) + half,
    ) else {
        return;
    };
    let [ux, uz] = road.direction;
    let mut first = None;
    let margin = half + 1.;
    let last = range.end.ceil() as i32;
    for m in range.start.floor() as i32..=last {
        let s = f64::from(m);
        let [x, z] = road.at(s);
        let wet = [0., half, -half].into_iter().any(|u| {
            body.contains(Point::new(
                (x - uz * u).round() as i32,
                (z + ux * u).round() as i32,
            ))
        });
        if wet {
            first.get_or_insert(s);
        }
        if (!wet || m == last)
            && let Some(start) = first.take()
        {
            out.push(Interval {
                start: (start - margin).max(0.),
                end: (s + margin).min(road.length),
            });
        }
    }
}

impl Bounds {
    fn bins(self) -> impl Iterator<Item = Point> {
        let min = bin_at(Point::new(
            self.min[0].floor() as i32,
            self.min[1].floor() as i32,
        ));
        let max = bin_at(Point::new(
            self.max[0].ceil() as i32,
            self.max[1].ceil() as i32,
        ));
        (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| Point::new(x, y)))
    }
}

fn county(atlas: &RegionAtlas, h: &Hydrography) -> BridgeIndex {
    let half = f64::from(RoadClass::Local.half_width_metres()) + 0.10;
    // Only road bins actually touching a channel or inland basin can
    // contribute a span. Never depend on hash iteration for overlap order.
    let mut bins: Vec<_> = h.bins.keys().copied().collect();
    bins.sort_unstable();
    let mut seen = FxHashSet::default();
    let roads = bins
        .into_iter()
        .flat_map(|b| atlas.county_segments_in_road_bin(b))
        .filter(|s| seen.insert((s.from, s.to)))
        .map(|s| (Axis::new(coordinates(s.from), coordinates(s.to)), half))
        .collect();
    h.compile(roads)
}

impl RegionalWorld {
    pub(in crate::regional) fn fit_transport_crossings(&mut self) {
        let hydro = Hydrography::new(self.atlas.rivers(), self.atlas.inland_water_bodies());
        let rail = self
            .surface_rail
            .tracks()
            .iter()
            .map(|s| (Axis::new(coordinates(s.from), coordinates(s.to)), 2.45))
            .collect();
        self.surface_rail.set_crossings(hydro.compile(rail));
        let mut seen = FxHashSet::default();
        let mut axes = Vec::new();
        let mut add = |a: [f64; 2], b: [f64; 2], half: f64| {
            let (x, z) = (a.map(f64::to_bits), b.map(f64::to_bits));
            let width = (half + 0.10).max(2.30);
            if seen.insert((x.min(z), x.max(z), width.to_bits())) {
                axes.push((Axis::new(a, b), width));
            }
        };
        if let Some(roads) = &self.stitched {
            for leg in roads.all_legs() {
                add(
                    coordinates(leg.from),
                    coordinates(leg.to),
                    f64::from(leg.half_width),
                );
            }
        }
        for gateway in self.town_gateways() {
            for pair in gateway.points.windows(2) {
                add(pair[0], pair[1], f64::from(gateway.tier.half_width_m()));
            }
        }
        for town in self.non_grid_towns() {
            for edge in &town.edges {
                for pair in edge.points.windows(2) {
                    add(pair[0], pair[1], f64::from(edge.tier.half_width_m()));
                }
            }
        }
        let (local, trunk) = rayon::join(|| county(&self.atlas, &hydro), || hydro.compile(axes));
        self.county_bridges = local;
        if let Some(roads) = self.stitched.as_mut() {
            roads.set_crossings(trunk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::contact_chunk};

    #[test]
    fn follow_the_retained_county_alignment_across_the_whole_inland_pool() {
        for seed in [42, 573114, 99173] {
            let w = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
            let atlas = w.atlas();
            let mut tested = FxHashSet::default();
            let (mut crossings, mut wet, mut seams, mut worst) = (0, 0, 0, 0_f32);
            'sample: for body in atlas.inland_water_bodies() {
                let c = coordinates(body.center);
                let r = f64::from(body.extent_m());
                for bin in Bounds::new(c, c, r).bins() {
                    for seg in atlas.county_segments_in_road_bin(bin) {
                        if !tested.insert((seg.from, seg.to, body.id)) {
                            continue;
                        }
                        let road = Axis::new(coordinates(seg.from), coordinates(seg.to));
                        let Some(candidate) = capsule_interval(road, Axis::new(c, c), r) else {
                            continue;
                        };
                        let sample = |l: f64| {
                            let [x, z] = road.at(l);
                            Point::new(x.round() as i32, z.round() as i32)
                        };
                        let a = candidate.start.ceil() as i32;
                        let b = candidate.end.floor() as i32;
                        if !(a..=b)
                            .step_by(8)
                            .any(|i| body.contains(sample(f64::from(i))))
                        {
                            continue;
                        }
                        let mut last = None;
                        for i in (a - 6).max(0)..=(b + 6).min(road.length.floor() as i32) {
                            let t = f64::from(i);
                            let p = sample(t);
                            let [x, z] = road.at(t);
                            let coord = contact_chunk(x, z);
                            let decks = w.road_decks_in_chunk(coord);
                            let hit = decks
                                .iter()
                                .filter_map(|d| d.contact(x, z))
                                .max_by(|h, g| h.motor_margin_m.total_cmp(&g.motor_margin_m));
                            if atlas.is_inland_water(p) {
                                let top = hit
                                    .unwrap_or_else(|| panic!("{seed} missing {seg:?} at {p:?}"));
                                assert!(top.motor_margin_m > 1.2, "{seed} {p:?} {top:?}");
                                let stage = atlas.crossing_control_cm(p) as f32 * 0.01;
                                assert!(
                                    top.height_m - stage >= 1.18,
                                    "{seed} buried at {p:?} {stage} {top:?}"
                                );
                                wet += 1;
                            }
                            if let Some(hit) = hit {
                                if let Some((chunk, h)) = last {
                                    let step: f32 = hit.height_m - h;
                                    assert!(step.abs() < 0.115, "{seed} {p:?} {seg:?} step {step}");
                                    worst = worst.max(step.abs());
                                    seams += usize::from(chunk != coord);
                                }
                                last = Some((coord, hit.height_m));
                            } else {
                                last = None;
                            }
                        }
                        crossings += 1;
                        if crossings >= 14 {
                            break 'sample;
                        }
                    }
                }
            }
            assert!(crossings >= 4 && seams > 10 && wet > 200);
            eprintln!(
                "{seed} {crossings} inland crossings {wet} wet, {seams} joins, worst on deck {worst:.3}m"
            );
        }
    }
}
