//! One signed cell owns a possible trunk. Moving a tree across a chunk
//! boundary changes the reader that returns it, never the random draw.
use super::{CANOPY, Point, TREE_SPACING, sample};
use crate::regional::PCG_V2_REGION_GENERATOR_VERSION;

const MIDDLE: i32 = TREE_SPACING / 2;
const CLEARANCE: u32 = 3;
const _: () = assert!(TREE_SPACING == 5);

fn draw_at(seed: u64, cell: Point) -> Option<u64> {
    let draw = sample(seed, CANOPY, cell.x, cell.y);
    (draw as u8 <= super::LAST_WOODLAND_DRAW).then_some(draw)
}

fn propose(cell: Point, draw: u64) -> Point {
    // Boundary proposals lose more often to competing neighbours.
    // Give the five positions weights 4, 3, 2, 3, 4 before spacing.
    let axis = |bits: u8| match bits >> 4 {
        0..=3 => 0,
        4..=6 => 1,
        7..=8 => 2,
        9..=11 => 3,
        _ => 4,
    };
    Point::new(
        cell.x * TREE_SPACING + axis((draw >> 8) as u8),
        cell.y * TREE_SPACING + axis((draw >> 16) as u8),
    )
}

pub(super) fn root(seed: u64, version: u32, cell: Point) -> Option<(Point, u64)> {
    let draw = draw_at(seed, cell)?;
    let origin = Point::new(cell.x * TREE_SPACING, cell.y * TREE_SPACING);
    if version < PCG_V2_REGION_GENERATOR_VERSION {
        let at = Point::new(
            origin.x + 1 + ((draw >> 8) % 3) as i32,
            origin.y + 1 + ((draw >> 18) % 3) as i32,
        );
        return Some((at, draw));
    }

    // A proposal can only compete with the adjoining cells on its side
    // of each centre line. Never consult terrain or a neighbour's chunk.
    let nearby = |offset| -i32::from(offset < MIDDLE)..=i32::from(offset > MIDDLE);
    let clear = |p: Point, first: bool| {
        for dy in nearby(p.y - origin.y) {
            for dx in nearby(p.x - origin.x) {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let next = Point::new(cell.x + dx, cell.y + dy);
                let Some(other) = draw_at(seed, next) else {
                    continue;
                };
                if first && (other.rotate_left(16), next) > (draw.rotate_left(16), cell) {
                    continue;
                }
                let q = propose(next, other);
                if p.x.abs_diff(q.x).max(p.y.abs_diff(q.y)) < CLEARANCE {
                    return false;
                }
            }
        }
        true
    };
    let primary = propose(cell, draw);
    if clear(primary, true) {
        return Some((primary, draw));
    }

    // Two fallback roots in adjacent central 3×3 squares are already
    // three tiles apart. They avoid *every* primary proposal, so neither
    // recursion nor a visitation order is needed. Each stride is coprime
    // to nine. The centre is always clear, even in a fully occupied stand.
    let start = ((draw >> 40) as u8 % 9) as i32;
    let stride = [1, 2, 4, 5, 7, 8][((draw >> 48) % 6) as usize];
    for i in 0..8 {
        let slot = (start + i * stride) % 9;
        let p = Point::new(origin.x + 1 + slot % 3, origin.y + 1 + slot / 3);
        if clear(p, false) {
            return Some((p, draw));
        }
    }
    Some((Point::new(origin.x + MIDDLE, origin.y + MIDDLE), draw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_stand_keeps_every_signed_owner_without_rows_or_touching_neighbours() {
        for seed in [19, 42, 99173, 554713] {
            let mut seen = BTreeSet::new();
            let mut columns = [0usize; 5];
            let mut rows = [0usize; 5];
            for y in -48..48 {
                for x in -48..48 {
                    let cell = Point::new(x, y);
                    let expected = draw_at(seed, cell);
                    let old = root(seed, 215, cell);
                    let next = root(seed, PCG_V2_REGION_GENERATOR_VERSION, cell);
                    assert_eq!(old.map(|s| s.1), expected);
                    assert_eq!(next.map(|s| s.1), expected);
                    let Some((at, draw)) = next else { continue };
                    assert_eq!(
                        old.unwrap().0,
                        Point::new(
                            x * 5 + 1 + ((draw >> 8) % 3) as i32,
                            y * 5 + 1 + ((draw >> 18) % 3) as i32,
                        )
                    );
                    assert_eq!((at.x.div_euclid(5), at.y.div_euclid(5)), (x, y));
                    columns[at.x.rem_euclid(5) as usize] += 1;
                    rows[at.y.rem_euclid(5) as usize] += 1;
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            assert!(!seen.contains(&Point::new(at.x + dx, at.y + dy)));
                        }
                    }
                    seen.insert(at);
                }
            }
            // A central-only sampler leaves two positions empty on both axes.
            for n in columns.into_iter().chain(rows) {
                assert!((15..=25).contains(&(100 * n / seen.len())), "{seed}: {n}");
            }
        }
    }
}
