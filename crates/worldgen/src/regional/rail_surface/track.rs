//! Resolve collinear occupation into physical track. Passenger and freight
//! alignments often share part of a straight lead before a turnout. Key a
//! line by its primitive direction and exact signed offset, then sweep
//! endpoints once. Each running metre owns one set of sleepers and rails.
use super::{RailLineKind, RailSegment};
use crate::Point;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct TrackBuilder {
    runs: BTreeMap<(i32, i32, i64), Events>,
}
type Events = BTreeMap<Point, [i32; 2]>;

fn gcd(mut a: u32, mut b: u32) -> i32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a as i32
}

impl TrackBuilder {
    pub(super) fn add(&mut self, line: &[Point], kind: RailLineKind) {
        let mode = usize::from(kind == RailLineKind::FreightSpur);
        for pair in line.windows(2) {
            let (a, b) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
            if a == b {
                continue;
            }
            let scale = gcd(b.x.abs_diff(a.x), b.y.abs_diff(a.y));
            let (x, z) = ((b.x - a.x) / scale, (b.y - a.y) / scale);
            let offset = i64::from(x) * i64::from(a.y) - i64::from(z) * i64::from(a.x);
            let run = self.runs.entry((x, z, offset)).or_default();
            run.entry(a).or_default()[mode] += 1;
            run.entry(b).or_default()[mode] -= 1;
        }
    }

    pub(super) fn finish(self) -> impl Iterator<Item = RailSegment> {
        self.runs.into_values().flat_map(|events| {
            let mut count = [0; 2];
            let mut previous = None;
            events.into_iter().filter_map(move |(to, delta)| {
                let kind = if count[0] > 0 {
                    Some(RailLineKind::Mainline)
                } else if count[1] > 0 {
                    Some(RailLineKind::FreightSpur)
                } else {
                    None
                };
                count[0] += delta[0];
                count[1] += delta[1];
                let from = previous.replace(to)?;
                Some(RailSegment {
                    from,
                    to,
                    kind: kind?,
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_and_reversed_leads_have_one_physical_owner() {
        let p = |n: i32| Point::new(13 - 2 * n, 5 + 3 * n);
        let mut tracks = TrackBuilder::default();
        tracks.add(&[p(-1), p(5)], RailLineKind::FreightSpur);
        tracks.add(&[p(7), p(0)], RailLineKind::Mainline);
        tracks.add(&[p(7), p(7), p(9)], RailLineKind::Mainline);
        tracks.add(&[p(2), p(-2)], RailLineKind::FreightSpur);
        tracks.add(&[p(14), p(12)], RailLineKind::FreightSpur);
        let mut main = 0;
        let mut spur = 0;
        for seg in tracks.finish() {
            let metres = seg.from.x.abs_diff(seg.to.x) / 2;
            match seg.kind {
                RailLineKind::Mainline => main += metres,
                RailLineKind::FreightSpur => spur += metres,
            }
        }
        assert_eq!((main, spur), (9, 4));
    }
}
