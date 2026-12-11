//! Continue a swept inbound trunk into the town bay on its signed street.
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

use crate::Point;

use super::{
    CoachBay, RegionalWorld,
    road::{self, RoadFit},
};

type Position = [f64; 2];

// The lane shift begins after the full 5.5 m turn and a short tangent.
const CORNER_RUN: f64 = 6.5;
const MERGE_LEAD: f64 = 4.;
const STREET_REACH: u32 = 80;
const TRUNK_TAIL_SAMPLES: usize = 3200;
const MIN_TRUNK_APPROACH: f64 = 15.;
const MAX_TRUNK_APPROACH: f64 = 105.;

/// Join the true eastbound or rotated ingress to an eligible approach on an
/// already swept, reversed trunk. No atlas cells are added or relabelled.
pub(super) fn fit(world: &RegionalWorld, bay: &CoachBay, reversed: &RoadFit) -> Option<RoadFit> {
    let district = world
        .urban_districts()
        .iter()
        .find(|district| district.id == bay.bus)?;
    let frame = StreetFrame {
        mouth: bay.joins[0],
        along: bay.forward,
        inward: [bay.forward[1], -bay.forward[0]],
    };
    let signed: BTreeSet<_> = district.street_centerline().into_iter().collect();
    let street_center = (0..=6).map(f64::from).find(|&offset| {
        (-4..=4).all(|along| signed.contains(&frame.point([f64::from(along), offset])))
    })?;
    let minimum_reach = (CORNER_RUN + MERGE_LEAD).ceil();
    let corners: Vec<_> = (1..=STREET_REACH)
        .map(|distance| -f64::from(distance))
        .take_while(|&along| signed.contains(&frame.point([along, street_center])))
        .filter(|&along| {
            -along >= minimum_reach
                && (1..=12).all(|row| {
                    signed.contains(&frame.point([along, street_center + f64::from(row)]))
                })
        })
        .collect();
    let mut elevations = FxHashMap::default();
    for index in (1..reversed.positions_mm.len())
        .rev()
        .take(TRUNK_TAIL_SAMPLES)
        .step_by(8)
    {
        let contact = reversed.contact(index, false)?;
        let start = contact.position_mm.map(|axis| f64::from(axis) / 1000.);
        let heading = contact.forward_mm.map(f64::from);
        let length = heading[0].hypot(heading[1]);
        if length <= f64::EPSILON {
            continue;
        }
        let heading = heading.map(|axis| axis / length);
        // The branch must be entering the near-side street from inside the
        // district. Reject wrong-way trunk poses and lane crossings that
        // would have to happen before the join.
        if project(heading, frame.inward) > -0.995 {
            continue;
        }
        let [across, depth] = frame.local(start);
        if !(MIN_TRUNK_APPROACH..=MAX_TRUNK_APPROACH).contains(&depth) {
            continue;
        }
        for &corner in &corners {
            if (across - corner).abs() > 1.25 {
                continue;
            }
            let exact_tangent =
                std::array::from_fn(|axis| start[axis] + heading[axis] * MERGE_LEAD);
            let shift = corner + CORNER_RUN;
            let spine = [
                start,
                exact_tangent,
                frame.position([corner, street_center]),
                frame.position([shift, street_center]),
            ];
            let Ok(turn) = road::fit_turn(&spine, |point| {
                road::read_surface(world, &mut elevations, point)
            }) else {
                continue;
            };
            let Some(approach) = merge(&frame, shift, street_center, |point| {
                road::read_surface(world, &mut elevations, point)
            }) else {
                continue;
            };
            let Ok(branch) = road::join_fits(world, &turn, &approach) else {
                continue;
            };
            let prefix = reversed.portion(0..=index)?;
            if let Ok(joined) = road::join_fits(world, &prefix, &branch) {
                return Some(joined);
            }
        }
    }
    None
}

fn merge(
    frame: &StreetFrame,
    from: f64,
    offset: f64,
    surface: impl FnMut(Point) -> Result<u16, road::RoadFailure>,
) -> Option<RoadFit> {
    let distance = -from;
    // Cubic smoothstep gives exact tangents at both ends. Bound curvature
    // by the largest second derivative of the lateral shift.
    if 6. * offset * 5.5 > distance * distance {
        return None;
    }
    let steepest = 1.5 * offset / distance;
    let steps = (distance * steepest.hypot(1.) / 0.24).ceil() as u32;
    let mut positions = Vec::new();
    let mut headings = Vec::new();
    for step in 0..=steps {
        let t = f64::from(step) / f64::from(steps);
        let lateral = offset * (1. - t * t * (3. - 2. * t));
        let slope = -6. * offset * t * (1. - t) / distance;
        positions.push(frame.position([from + t * distance, lateral]));
        headings.push(std::array::from_fn(|axis| {
            f64::from(frame.along[axis]) + slope * f64::from(frame.inward[axis])
        }));
    }
    road::fit_sampled_turn(&positions, &headings, surface).ok()
}

struct StreetFrame {
    mouth: Point,
    along: [i32; 2],
    inward: [i32; 2],
}

impl StreetFrame {
    fn position(&self, [along, inward]: Position) -> Position {
        let origin = [self.mouth.x, self.mouth.y].map(f64::from);
        std::array::from_fn(|axis| {
            origin[axis]
                + along * f64::from(self.along[axis])
                + inward * f64::from(self.inward[axis])
        })
    }

    fn point(&self, local: Position) -> Point {
        let [x, y] = self.position(local);
        Point::new(x.round() as i32, y.round() as i32)
    }

    fn local(&self, position: Position) -> Position {
        let relative = [
            position[0] - f64::from(self.mouth.x),
            position[1] - f64::from(self.mouth.y),
        ];
        [
            project(relative, self.along),
            project(relative, self.inward),
        ]
    }
}

fn project([x, y]: Position, [u, v]: [i32; 2]) -> f64 {
    x * f64::from(u) + y * f64::from(v)
}
