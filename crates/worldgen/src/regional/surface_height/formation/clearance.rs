//! River channels are real cuts in the elevation model. A deck follows
//! the grade of its banks, with an additional clearance constraint where
//! the surveyed road crosses a channel. Never raise the water or its bed.

use super::*;
use crate::regional::BridgeSpan;
use std::collections::BTreeMap;

/// Minimum space from wet terrain to the running surface, in centimetres.
const ABOVE_BED: i32 = 120;
/// Tensor cubic B-spline controls have variance h²/3 on each axis. The
/// mean distance to the evaluation point is bounded by h * sqrt(2/3).
/// Add that possible drop to the wet constraint before smoothing, plus
/// a small allowance for centimetre rounding and the slab triangulation.
const SMOOTHING_ALLOWANCE: i32 = 144;
const CELL: i32 = 4;

pub(super) fn nearby(world: &RegionalWorld, group: ChunkCoord) -> Vec<BridgeSpan> {
    let x = group.x * SIDE;
    let z = group.y * SIDE;
    let margin = REACH as i32 + 2;
    let min = ChunkCoord::new(x - margin, z - margin).origin();
    let max = ChunkCoord::new(x + SIDE + margin, z + SIDE + margin).origin();
    world
        .surveyed_spans_in_window(min, max)
        .into_iter()
        .map(|(s, _)| s)
        .chain(world.surface_rail.spans_in_window(min, max))
        .collect()
}

/// A small cell stores the highest wet sample inside it. The distance
/// to its nearest edge is conservative at oblique crossings, and avoids
/// keeping a separate influence cone for every square metre of a river.
fn wet_cells(spans: &[BridgeSpan], atlas: &RegionAtlas) -> BTreeMap<(i32, i32), i32> {
    let mut cells = BTreeMap::new();
    for &span in spans {
        let [x, z] = span.start;
        let dx = span.end[0] - x;
        let dz = span.end[1] - z;
        let length = dx.hypot(dz);
        if length < 0.25 {
            continue;
        }
        let (ux, uz) = (dx / length, dz / length);
        let half = span.half_width.max(2.30) + 1.;
        // One-metre cells covered by the deck. Sample in the local
        // frame, so long diagonals still cost O(length * width).
        for i in -2..=length.ceil() as i32 + 2 {
            for j in -(half.ceil() as i32)..=half.ceil() as i32 {
                let (s, u) = (f64::from(i), f64::from(j));
                let p = Point::new(
                    (x + ux * s - uz * u).round() as i32,
                    (z + uz * s + ux * u).round() as i32,
                );
                if !atlas.is_open_water(p) {
                    continue;
                }
                let height = atlas.crossing_control_cm(p);
                let key = (p.x.div_euclid(CELL) * CELL, p.y.div_euclid(CELL) * CELL);
                let h = cells.entry(key).or_insert(height);
                *h = (*h).max(height);
            }
        }
    }
    cells
}

pub(super) fn raise_banks(
    grid: &mut Grid,
    owner: ChunkCoord,
    spans: &[BridgeSpan],
    atlas: &RegionAtlas,
) {
    if spans.is_empty() {
        return;
    }
    let cells = wet_cells(spans, atlas);
    let base = Group::cell(owner);
    let start = ChunkCoord::new(base.x * SIDE - 1, base.y * SIDE - 1).origin();
    let distance = |p: i32, lo: i32| f64::from((lo - p).max(p - lo - CELL + 1).max(0));
    for (iz, row) in grid.iter_mut().enumerate() {
        for (ix, target) in row.iter_mut().enumerate() {
            let x = start.x + ix as i32 * CHUNK_SIZE;
            let z = start.y + iz as i32 * CHUNK_SIZE;
            for (&(a, b), &bed) in &cells {
                let peak = bed + ABOVE_BED + SMOOTHING_ALLOWANCE;
                if peak <= *target {
                    continue;
                }
                let r = distance(x, a).hypot(distance(z, b));
                if r <= REACH as f64 * f64::from(CHUNK_SIZE) {
                    let floor = peak - (r * CM_PER_M).round() as i32;
                    *target = (*target).max(floor.min(atlas.dem_max_cm()));
                }
            }
        }
    }
}
