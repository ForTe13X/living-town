//! Physical lengths of generated road axes before and after tile overlays.

use crate::{
    Point, Terrain,
    region::{REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, Settlement},
};

use super::{RegionalWorld, uses_regional_corridor};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoadLayer {
    Stitched,
    County,
    CountyApproach,
    Municipal,
}

impl RoadLayer {
    pub const ALL: [Self; 4] = [
        Self::Stitched,
        Self::County,
        Self::CountyApproach,
        Self::Municipal,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Stitched => "stitched",
            Self::County => "county",
            Self::CountyApproach => "county_approach",
            Self::Municipal => "municipal",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoadOutcome {
    Paved,
    Bridge,
    SharedWithAnotherLayer,
    DistrictClipped,
    WaterClipped,
    ExcludedRoad,
    OtherClipped,
}

impl RoadOutcome {
    pub const ALL: [Self; 7] = [
        Self::Paved,
        Self::Bridge,
        Self::SharedWithAnotherLayer,
        Self::DistrictClipped,
        Self::WaterClipped,
        Self::ExcludedRoad,
        Self::OtherClipped,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Paved => "paved",
            Self::Bridge => "bridge",
            Self::SharedWithAnotherLayer => "shared_with_another_layer",
            Self::DistrictClipped => "district_clipped",
            Self::WaterClipped => "water_clipped",
            Self::ExcludedRoad => "excluded_road",
            Self::OtherClipped => "other_clipped",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct LayerMileage {
    pub unique_spans: usize,
    /// Exact Euclidean length of the integer vector candidates for this layer.
    pub nominal_m: f64,
    pub probes: u64,
    phases: [[f64; RoadOutcome::ALL.len()]; 2],
}

impl LayerMileage {
    pub fn metres(&self, outcome: RoadOutcome) -> f64 {
        (self.phases[0][outcome as usize] + self.phases[1][outcome as usize]) / 2.0
    }

    pub fn rendered_m(&self) -> f64 {
        self.metres(RoadOutcome::Paved) + self.metres(RoadOutcome::Bridge)
    }

    /// Diagnostic phase sensitivity, in metres, without a confidence claim.
    pub fn phase_difference_m(&self) -> f64 {
        (self.rendered_for_phase(0) - self.rendered_for_phase(1)).abs()
    }

    fn rendered_for_phase(&self, phase: usize) -> f64 {
        self.phases[phase][RoadOutcome::Paved as usize]
            + self.phases[phase][RoadOutcome::Bridge as usize]
    }
}

#[derive(Clone, Debug)]
pub struct RoadInventory {
    pub max_interval_m: u32,
    layers: [LayerMileage; RoadLayer::ALL.len()],
}

impl RoadInventory {
    pub fn layer(&self, layer: RoadLayer) -> &LayerMileage {
        &self.layers[layer as usize]
    }

    pub fn rendered_m(&self) -> f64 {
        self.layers.iter().map(LayerMileage::rendered_m).sum()
    }

    pub fn phase_difference_m(&self) -> f64 {
        let sum_for_phase = |phase| {
            self.layers
                .iter()
                .map(|layer| layer.rendered_for_phase(phase))
                .sum::<f64>()
        };
        (sum_for_phase(0) - sum_for_phase(1)).abs()
    }
}

/// Measures the current four road layers. Shared samples contribute only to
/// the layer that supplies the rendered road at that point. The two quarter-
/// interval phases give a reproducible check on sub-interval surface variation.
/// Detached farm drives, paths, sidewalks and the isolated relay are excluded.
pub fn measure(world: &RegionalWorld, max_interval_m: u32) -> Option<RoadInventory> {
    let stitched = world.stitched.as_ref()?;
    if max_interval_m == 0 {
        return None;
    }
    let sources: [Vec<Span>; RoadLayer::ALL.len()] = [
        stitched
            .legs()
            .map(|leg| Span::new(leg.from, leg.to, None))
            .collect(),
        world
            .atlas
            .county_segments()
            .map(|segment| Span::new(segment.from, segment.to, None))
            .collect(),
        world
            .county_connections()
            .iter()
            .filter_map(|connection| connection.route())
            .flat_map(cardinal_spans)
            .collect(),
        world
            .atlas
            .settlements()
            .iter()
            .flat_map(|&site| municipal_spans(world, site))
            .collect(),
    ];
    let layers = std::array::from_fn(|index| {
        measure_layer(
            world,
            RoadLayer::ALL[index],
            &sources[index],
            max_interval_m,
        )
    });
    Some(RoadInventory {
        max_interval_m,
        layers,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Span {
    from: Point,
    to: Point,
    owner: Option<u32>,
}

impl Span {
    fn new(a: Point, b: Point, owner: Option<u32>) -> Self {
        Self {
            from: a.min(b),
            to: a.max(b),
            owner,
        }
    }

    fn length_m(self) -> f64 {
        f64::from(self.to.x - self.from.x).hypot(f64::from(self.to.y - self.from.y))
    }

    fn at(self, fraction: f64) -> Point {
        let coordinate = |a, b| (f64::from(a) + fraction * f64::from(b - a)).round() as i32;
        Point::new(
            coordinate(self.from.x, self.to.x),
            coordinate(self.from.y, self.to.y),
        )
    }

    fn axis(self) -> (i32, i32, i64) {
        let dx = self.to.x - self.from.x;
        let dy = self.to.y - self.from.y;
        let (mut divisor, mut remainder) = (dx.abs(), dy.abs());
        while remainder != 0 {
            (divisor, remainder) = (remainder, divisor % remainder);
        }
        let (dx, dy) = (dx / divisor, dy / divisor);
        let intercept =
            i64::from(dx) * i64::from(self.from.y) - i64::from(dy) * i64::from(self.from.x);
        (dx, dy, intercept)
    }
}

fn union_spans(spans: &[Span]) -> Vec<Span> {
    let mut keyed = spans
        .iter()
        .copied()
        .filter(|span| span.from != span.to)
        .map(|span| (span.axis(), span))
        .collect::<Vec<_>>();
    keyed.sort_unstable_by_key(|&(axis, span)| (span.owner, axis, span.from, span.to));
    let mut union: Vec<((i32, i32, i64), Span)> = Vec::new();
    for (axis, span) in keyed {
        if let Some((prior_axis, prior)) = union.last_mut()
            && *prior_axis == axis
            && prior.owner == span.owner
            && span.from <= prior.to
        {
            prior.to = prior.to.max(span.to);
        } else {
            union.push((axis, span));
        }
    }
    union.into_iter().map(|(_, span)| span).collect()
}

fn cardinal_spans(route: Vec<Point>) -> Vec<Span> {
    let mut spans = Vec::new();
    let Some(mut start) = route.first().copied() else {
        return spans;
    };
    let mut last = start;
    let mut previous = None;
    for point in route.into_iter().skip(1) {
        let direction = (point.x - last.x, point.y - last.y);
        debug_assert_eq!(direction.0.abs() + direction.1.abs(), 1);
        if previous.is_some_and(|heading| direction != heading) {
            spans.push(Span::new(start, last, None));
            start = last;
        }
        previous = Some(direction);
        last = point;
    }
    if start != last {
        spans.push(Span::new(start, last, None));
    }
    spans
}

fn municipal_spans(world: &RegionalWorld, site: Settlement) -> Vec<Span> {
    let district = world.district(site);
    let range = |delta: i32| Point::new(site.center.x + delta, site.center.y + delta);
    let first = district.block_at(range(-site.radius)).key;
    let last = district.block_at(range(site.radius)).key;
    let radius_squared = i64::from(site.radius).pow(2);
    let mut spans = Vec::new();
    for x in first.x..=last.x {
        let coordinate = district.block(Point::new(x, 0)).rect.min.x;
        let remaining = radius_squared - i64::from(coordinate - site.center.x).pow(2);
        if remaining <= 0 || !(REGION_MIN_X..REGION_MIN_X + REGION_WIDTH).contains(&coordinate) {
            continue;
        }
        let extent = remaining.isqrt() as i32;
        let start = (site.center.y - extent).max(REGION_MIN_Y);
        let end = (site.center.y + extent).min(REGION_MIN_Y + REGION_HEIGHT - 1);
        spans.push(Span::new(
            Point::new(coordinate, start),
            Point::new(coordinate, end),
            Some(site.id),
        ));
    }
    for y in first.y..=last.y {
        let coordinate = district.block(Point::new(0, y)).rect.min.y;
        let remaining = radius_squared - i64::from(coordinate - site.center.y).pow(2);
        if remaining <= 0 || !(REGION_MIN_Y..REGION_MIN_Y + REGION_HEIGHT).contains(&coordinate) {
            continue;
        }
        let extent = remaining.isqrt() as i32;
        let start = (site.center.x - extent).max(REGION_MIN_X);
        let end = (site.center.x + extent).min(REGION_MIN_X + REGION_WIDTH - 1);
        spans.push(Span::new(
            Point::new(start, coordinate),
            Point::new(end, coordinate),
            Some(site.id),
        ));
    }
    spans
}

fn measure_layer(
    world: &RegionalWorld,
    layer: RoadLayer,
    spans: &[Span],
    max_interval_m: u32,
) -> LayerMileage {
    let unique = union_spans(spans);
    let mut measurement = LayerMileage {
        unique_spans: unique.len(),
        ..LayerMileage::default()
    };
    for span in unique {
        let length = span.length_m();
        measurement.nominal_m += length;
        let steps = (length / f64::from(max_interval_m)).ceil() as u32;
        let weight = length / f64::from(steps);
        measurement.probes += u64::from(steps) * 2;
        for (phase, offset) in [(0, 0.25), (1, 0.75)] {
            for index in 0..steps {
                let point = span.at((f64::from(index) + offset) / f64::from(steps));
                let outcome = at(world, point, layer, span.owner);
                measurement.phases[phase][outcome as usize] += weight;
            }
        }
    }
    measurement
}

fn at(
    world: &RegionalWorld,
    point: Point,
    requested: RoadLayer,
    owner: Option<u32>,
) -> RoadOutcome {
    let Some(sample) = world.atlas.sample(point) else {
        return RoadOutcome::OtherClipped;
    };
    if (requested == RoadLayer::County && sample.settlement.is_some())
        || (requested == RoadLayer::Municipal && sample.settlement.map(|site| site.id) != owner)
    {
        return RoadOutcome::DistrictClipped;
    }
    let lot = sample
        .settlement
        .and_then(|anchor| world.lot_at(point, anchor));
    let rendered = world.compose(point, sample, lot).terrain;
    match rendered {
        Terrain::Water => return RoadOutcome::WaterClipped,
        Terrain::Road | Terrain::Bridge => {}
        _ => return RoadOutcome::OtherClipped,
    }

    // Preserve the composition order. Use the actual terrain first so mixed
    // cells with houses, water or paved paths cannot masquerade as a road.
    let realized = if world
        .farmsteads
        .as_ref()
        .is_some_and(|farms| farms.tile(point).is_some())
    {
        return RoadOutcome::ExcludedRoad;
    } else if uses_regional_corridor(world.stitched.as_ref(), point, sample) {
        RoadLayer::Stitched
    } else if sample.settlement.is_none() && world.atlas.county_road(point) {
        RoadLayer::County
    } else if world
        .county_joins
        .as_ref()
        .is_some_and(|joins| joins.covers(point))
    {
        RoadLayer::CountyApproach
    } else if point == world.relay || sample.settlement.is_none() {
        return RoadOutcome::ExcludedRoad;
    } else {
        RoadLayer::Municipal
    };
    if realized != requested {
        RoadOutcome::SharedWithAnotherLayer
    } else if rendered == Terrain::Bridge {
        RoadOutcome::Bridge
    } else {
        RoadOutcome::Paved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_uses_vector_distance_and_collinear_unions() {
        let first = Span::new(Point::new(-3, -4), Point::new(3, 4), None);
        let second = Span::new(Point::new(9, 12), Point::new(0, 0), None);
        let crossing = Span::new(Point::new(0, -2), Point::new(0, 2), None);
        assert_eq!(first.length_m(), 10.0);
        let unique = union_spans(&[first, second, crossing, first]);
        assert_eq!(unique.len(), 2);
        assert_eq!(unique.iter().map(|span| span.length_m()).sum::<f64>(), 24.0);
        assert!(unique.contains(&crossing));
    }

    #[test]
    fn county_approach_uses_its_designed_orthogonal_bend() {
        let spans = cardinal_spans(vec![
            Point::new(-2, 0),
            Point::new(-1, 0),
            Point::new(0, 0),
            Point::new(0, -1),
            Point::new(0, -2),
        ]);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans.iter().map(|span| span.length_m()).sum::<f64>(), 4.0);
    }
}
