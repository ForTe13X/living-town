//! Join a vehicle departure to the opposite direction of a freshly swept road.
use rustc_hash::FxHashMap;

use crate::Point;

use super::{
    super::RegionalWorld,
    road::{self, RoadEndpoint, RoadFailure, RoadFit, RoadRejection},
};

type Position = [f64; 2];

const MIN_RADIUS: f64 = 5.5;
const SAMPLE_INTERVAL: f64 = 0.25;
const GATEWAY_SEARCH_METRES: f64 = 160.;
const GATEWAY_LEAD_METRES: std::ops::RangeInclusive<f64> = 4.0..=30.0;
// Two rounded millimetre positions differ from their original chord by at
// most one millimetre on each axis. Headings are rounded at one part per million.
const CHORD_PRECISION: f64 = std::f64::consts::SQRT_2 / 1000.;
const ANGLE_PRECISION: f64 = 0.000_002;

/// Fit an exact continuous lead to a downstream sample of the reversed return.
/// The returned index is in the original, town-to-gateway direction.
pub(super) fn gateway_lead(
    world: &RegionalWorld,
    departure: RoadEndpoint,
    returned: &RoadFit,
) -> Result<(RoadFit, usize), RoadRejection> {
    let mut surface = FxHashMap::default();
    find_lead(departure, returned, |point| {
        road::read_surface(world, &mut surface, point)
    })
}

fn find_lead(
    departure: RoadEndpoint,
    returned: &RoadFit,
    mut surface: impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<(RoadFit, usize), RoadRejection> {
    let mut rejection = reject(departure.point, RoadFailure::NoSignedRoute);
    let Some(&last) = returned.positions_mm.last() else {
        return Err(rejection);
    };
    let mut previous = metric(last);
    let mut distance = 0.;
    for (index, &point) in returned.positions_mm.iter().enumerate().rev() {
        let position = metric(point);
        distance += norm(subtract(position, previous));
        previous = position;
        if distance > GATEWAY_SEARCH_METRES {
            break;
        }
        let chord = norm(subtract(position, metric(departure.position_mm)));
        if !GATEWAY_LEAD_METRES.contains(&chord) {
            continue;
        }
        let Some(contact) = returned.contact(index, true) else {
            continue;
        };
        match bridge(departure, contact, &mut surface) {
            Ok(fit) => return Ok((fit, index)),
            Err(failure)
                if rejection.reason == RoadFailure::NoSignedRoute
                    || rejection.reason == RoadFailure::TurnRadius =>
            {
                rejection = failure
            }
            Err(_) => {}
        }
    }
    Err(rejection)
}

fn bridge(
    start: RoadEndpoint,
    finish: RoadEndpoint,
    surface: &mut impl FnMut(Point) -> Result<u16, RoadFailure>,
) -> Result<RoadFit, RoadRejection> {
    let from = metric(start.position_mm);
    let to = metric(finish.position_mm);
    let chord = subtract(to, from);
    let distance = norm(chord);
    let axis = direction(chord).ok_or(reject(start.point, RoadFailure::TurnRadius))?;
    let start_heading = direction(start.forward_mm.map(f64::from))
        .ok_or(reject(start.point, RoadFailure::TurnRadius))?;
    let end_heading = direction(finish.forward_mm.map(f64::from))
        .ok_or(reject(finish.point, RoadFailure::TurnRadius))?;
    let pull = distance / 3.;
    let controls = [
        from,
        add(from, scale(start_heading, pull)),
        subtract(to, scale(end_heading, pull)),
        to,
    ];
    let velocity: [Position; 3] =
        std::array::from_fn(|i| scale(subtract(controls[i + 1], controls[i]), 3.));
    let acceleration: [Position; 2] =
        std::array::from_fn(|i| scale(subtract(velocity[i + 1], velocity[i]), 2.));
    // The derivative curves stay inside their control hulls. Their velocity
    // projection gives a speed floor and the cross-product hull a curvature
    // ceiling between samples.
    let speed_floor = velocity
        .iter()
        .map(|&v| dot(v, axis))
        .fold(f64::INFINITY, f64::min);
    let max_cross = velocity
        .iter()
        .copied()
        .flat_map(|v| acceleration.into_iter().map(move |a| cross(v, a).abs()))
        .fold(0., f64::max);
    if speed_floor <= 0. || max_cross * MIN_RADIUS > speed_floor.powi(3) {
        return Err(reject(finish.point, RoadFailure::TurnRadius));
    }
    let steps = (velocity.into_iter().map(norm).fold(0., f64::max) / SAMPLE_INTERVAL).ceil() as u32;
    let (positions, forwards): (Vec<_>, Vec<_>) = (0..=steps)
        .map(|i| {
            let t = f64::from(i) / f64::from(steps);
            (evaluate(controls, t), evaluate(velocity, t))
        })
        .unzip();
    road::fit_sampled_turn(&positions, &forwards, surface)
}

/// Reuse a freshly swept section, including both sample indices, in the opposite direction.
/// Reversing order and tangents preserves the source curve's physical radius.
pub(super) fn reverse_span(
    world: &RegionalWorld,
    returned: &RoadFit,
    first: usize,
    last: usize,
) -> Result<RoadFit, RoadRejection> {
    let span = reverse_section(returned, first, last)?;
    // Use the ordinary join verifier to re-sweep all reversed poses on the
    // composed road, including the grade window across the common sample.
    let middle = span.positions_mm.len() / 2;
    let before = section(&span.positions_mm[..=middle], &span.headings[..=middle]);
    let after = section(&span.positions_mm[middle..], &span.headings[middle..]);
    road::join_fits(world, &before, &after)
}

fn reverse_section(
    returned: &RoadFit,
    first: usize,
    last: usize,
) -> Result<RoadFit, RoadRejection> {
    if first <= last
        || first >= returned.positions_mm.len()
        || returned.positions_mm.len() != returned.headings.len()
    {
        return Err(reject(Point::new(0, 0), RoadFailure::NoSignedRoute));
    }
    let poses = returned.positions_mm[last..=first]
        .iter()
        .copied()
        .rev()
        .zip(returned.headings[last..=first].iter().copied().rev());
    let mut previous = None;
    let mut positions = Vec::with_capacity(first - last + 1);
    let mut headings = Vec::with_capacity(positions.capacity());
    let mut distance = 0.;
    for (center, forward) in poses {
        let position = metric(center);
        let at = Point::new(position[0].round() as i32, position[1].round() as i32);
        if forward
            .iter()
            .any(|axis| !(-1_000_000..=1_000_000).contains(axis))
        {
            return Err(reject(at, RoadFailure::TurnRadius));
        }
        let heading = forward.map(|axis| -axis);
        let tangent =
            direction(heading.map(f64::from)).ok_or(reject(at, RoadFailure::TurnRadius))?;
        if let Some((old_position, old_tangent)) = previous {
            let chord = subtract(position, old_position);
            let length = norm(chord);
            let angle = cross(old_tangent, tangent)
                .atan2(dot(old_tangent, tangent))
                .abs();
            let limit =
                2. * ((length + CHORD_PRECISION) / (2. * MIN_RADIUS)).asin() + ANGLE_PRECISION;
            if length <= 0.
                || length > SAMPLE_INTERVAL + CHORD_PRECISION
                || dot(chord, tangent) <= 0.
                || dot(chord, old_tangent) <= 0.
                || angle > limit
            {
                return Err(reject(at, RoadFailure::TurnRadius));
            }
            distance += length;
        }
        positions.push(center);
        headings.push(heading);
        previous = Some((position, tangent));
    }
    Ok(RoadFit {
        positions_mm: positions,
        headings,
        metres: distance.round() as u32,
    })
}

fn section(positions: &[[i32; 2]], headings: &[[i32; 2]]) -> RoadFit {
    let distance = positions
        .windows(2)
        .map(|points| norm(subtract(metric(points[0]), metric(points[1]))))
        .sum::<f64>();
    RoadFit {
        positions_mm: positions.to_vec(),
        headings: headings.to_vec(),
        metres: distance.round() as u32,
    }
}

fn reject(at: Point, reason: RoadFailure) -> RoadRejection {
    RoadRejection {
        at,
        reason,
        candidate_metres: None,
    }
}

fn metric(point: [i32; 2]) -> Position {
    point.map(|axis| f64::from(axis) / 1000.)
}

fn evaluate<const N: usize>(mut controls: [Position; N], t: f64) -> Position {
    for remaining in (1..N).rev() {
        for i in 0..remaining {
            controls[i] = add(
                controls[i],
                scale(subtract(controls[i + 1], controls[i]), t),
            );
        }
    }
    controls[0]
}

fn direction(vector: Position) -> Option<Position> {
    let length = norm(vector);
    (length > 0.).then(|| scale(vector, 1. / length))
}

fn norm([x, y]: Position) -> f64 {
    x.hypot(y)
}

fn dot([x, y]: Position, [a, b]: Position) -> f64 {
    x * a + y * b
}

fn cross([x, y]: Position, [a, b]: Position) -> f64 {
    x * b - y * a
}

fn add([x, y]: Position, [a, b]: Position) -> Position {
    [x + a, y + b]
}

fn subtract([x, y]: Position, [a, b]: Position) -> Position {
    [x - a, y - b]
}

fn scale([x, y]: Position, factor: f64) -> Position {
    [x * factor, y * factor]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(position_mm: [i32; 2], forward_mm: [i32; 2]) -> RoadEndpoint {
        let [x, y] = metric(position_mm);
        RoadEndpoint {
            point: Point::new(x.round() as i32, y.round() as i32),
            position_mm,
            forward_mm,
        }
    }

    #[test]
    fn fractional_gateway_bridge_keeps_exact_contacts_and_rejects_occupied_sweep() {
        let start = endpoint([41, 70], [2, 1000]);
        let finish = endpoint([110, 14_000], [5, 1000]);
        let fit = bridge(start, finish, &mut |_| Ok(90)).unwrap();
        assert_eq!(fit.positions_mm[0], start.position_mm);
        assert_eq!(fit.positions_mm.last(), Some(&finish.position_mm));
        assert_eq!(fit.headings[0], [2000, 999998]);
        assert_eq!(fit.headings.last(), Some(&[5000, 999988]));
        let blockage = Point::new(1, 6);
        let err = bridge(start, finish, &mut |point| {
            if point == blockage {
                Err(RoadFailure::Obstruction)
            } else {
                Ok(90)
            }
        })
        .unwrap_err();
        assert_eq!(err.at, blockage);
        assert_eq!(err.reason, RoadFailure::Obstruction);
    }

    #[test]
    fn reversing_a_minimum_radius_section_preserves_quantized_contacts() {
        let returned = road::fit_turn(&[[0., 0.], [12., 0.], [12., 18.]], |_| Ok(92)).unwrap();
        let reversed = reverse_section(&returned, returned.positions_mm.len() - 1, 0).unwrap();
        assert_eq!(reversed.positions_mm[0], [12_000, 18_000]);
        assert_eq!(reversed.positions_mm.last(), Some(&[0, 0]));
        assert_eq!(reversed.headings[0], [0, -1_000_000]);
        assert_eq!(reversed.headings.last(), Some(&[-1_000_000, 0]));
        assert_eq!(reversed.metres, returned.metres);
        let mut corrupted = returned;
        corrupted.headings[1] = [0, 1_000_000];
        let err = reverse_section(&corrupted, corrupted.positions_mm.len() - 1, 0).unwrap_err();
        assert_eq!(err.reason, RoadFailure::TurnRadius);
    }
}
