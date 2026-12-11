//! Surface the lane's swept body inside each chunk's signed paving.
use bevy::prelude::{Vec2, Vec3};
use worldgen::{
    ChunkCoord, Point, Terrain,
    regional::{CoachBay, CoachBaySurface, RegionalWorld},
};

use super::super::{
    Batch, ChunkGeometry, Kit, Lod, Role, Surface, Tint, color, ground, unit, visual_sample,
};

// The same padded body envelope used when the bay reserves its swept cells.
const HALF_LENGTH: f32 = 3.19;
const HALF_WIDTH: f32 = 1.13;
const STEP: f32 = 0.25;
const ASPHALT_HEIGHT: f32 = 0.026;
const GRAVEL_WIDTH: f32 = 0.21;
const ASPHALT_EDGE: f32 = 0.13;

struct Frame {
    origin_mm: [i32; 2],
    forward: Vec2,
    right: Vec2,
}

impl Frame {
    fn new(bay: &CoachBay) -> Self {
        let forward = Vec2::from_array(bay.forward.map(|axis| axis as f32));
        let start = bay.joins[0];
        Self {
            origin_mm: [start.x * 1000, start.y * 1000],
            forward,
            right: Vec2::new(-forward.y, forward.x),
        }
    }

    fn local(&self, mm: [i32; 2]) -> Vec2 {
        let delta = Vec2::new(
            (mm[0] - self.origin_mm[0]) as f32 / 1000.,
            (mm[1] - self.origin_mm[1]) as f32 / 1000.,
        );
        Vec2::new(delta.dot(self.forward), delta.dot(self.right))
    }

    fn origin_in(&self, chunk: Point) -> Vec2 {
        Vec2::new(
            (self.origin_mm[0] - chunk.x * 1000) as f32 / 1000.,
            (self.origin_mm[1] - chunk.y * 1000) as f32 / 1000.,
        )
    }
}

/// The transverse interval cut from each body rectangle by a station line.
fn section(station: f32, position: Vec2, direction: Vec2) -> Option<[f32; 2]> {
    let delta = station - position.x;
    let mut interval = [f32::NEG_INFINITY, f32::INFINITY];
    for (half, offset, rate) in [
        (HALF_LENGTH, delta * direction.x, direction.y),
        (HALF_WIDTH, -delta * direction.y, direction.x),
    ] {
        if rate.abs() < 1e-6 {
            if offset.abs() > half {
                return None;
            }
            continue;
        }
        let a = (-half - offset) / rate;
        let b = (half - offset) / rate;
        interval[0] = interval[0].max(a.min(b));
        interval[1] = interval[1].min(a.max(b));
    }
    (interval[0] <= interval[1]).then(|| interval.map(|v| v + position.y))
}

struct Sweep {
    first: i32,
    sections: Vec<Option<[f32; 2]>>,
}

impl Sweep {
    fn from_lane(lane: &[Vec2]) -> Self {
        let margin = (HALF_LENGTH.hypot(HALF_WIDTH) / STEP).ceil() as i32;
        let first = (lane[0].x / STEP).floor() as i32 - margin;
        let last = (lane[lane.len() - 1].x / STEP).ceil() as i32 + margin;
        let poses: Vec<_> = lane
            .iter()
            .enumerate()
            .map(|(i, &position)| {
                let next = lane[(i + 1).min(lane.len() - 1)];
                let previous = lane[i.saturating_sub(1)];
                (position, (next - previous).normalize_or_zero())
            })
            .collect();
        let sections = (first..=last)
            .map(|index| {
                let station = index as f32 * STEP;
                poses
                    .iter()
                    .filter_map(|&(position, direction)| section(station, position, direction))
                    .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
            })
            .collect();
        Self { first, sections }
    }

    fn at(&self, index: i32) -> Option<[f32; 2]> {
        self.sections
            .get((index - self.first) as usize)
            .copied()
            .flatten()
    }
}

pub(super) fn draw(
    geom: &mut ChunkGeometry,
    region: &RegionalWorld,
    bay: &CoachBay,
    coord: ChunkCoord,
    lod: Lod,
    kit: &Kit,
) {
    let mut cells = bay.surfaces_in_chunk(coord).peekable();
    if cells.peek().is_none() {
        return;
    }
    let frame = Frame::new(bay);
    let origin = coord.origin();
    let pavement_origin = frame.origin_in(origin);
    let lane: Vec<_> = bay.lane_mm.iter().map(|&pose| frame.local(pose)).collect();
    let sweep = Sweep::from_lane(&lane);
    for (point, surface) in cells {
        let noise = unit(visual_sample(region.seed(), point));
        if surface == CoachBaySurface::Drive {
            if super::backing_terrain(region, point).is_none() {
                let turf = color(kit.style(Role::Grass).color, 0.90 + 0.11 * noise);
                let base = ground(point) - ground(origin);
                finish(geom, Surface::Grass).horizontal(base, Vec2::ONE, turf);
            }
            let center = frame.local([point.x * 1000, point.y * 1000]);
            draw_asphalt(geom, &frame, pavement_origin, &sweep, center);
        } else if surface == CoachBaySurface::Crossing
            && lod != Lod::Far
            && region.tile(point).terrain == Terrain::Road
        {
            // Two signed cells across the walking width become two continuous bars.
            let stripe = frame.forward.abs() * 0.28 + frame.right.abs();
            geom.decor.horizontal(
                ground(point) - ground(origin) + Vec3::Y * 0.036,
                stripe,
                color([0.84, 0.81, 0.72], 0.88 + 0.10 * noise),
            );
        }
    }
}

fn finish(geom: &mut ChunkGeometry, surface: Surface) -> &mut Batch {
    if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    }
}

fn draw_asphalt(
    geom: &mut ChunkGeometry,
    frame: &Frame,
    origin: Vec2,
    sweep: &Sweep,
    center: Vec2,
) {
    let first = ((center.x - 0.5) / STEP).round() as i32;
    for index in first..first + (1. / STEP) as i32 {
        let (Some(a), Some(b)) = (sweep.at(index), sweep.at(index + 1)) else {
            continue;
        };
        let from = index as f32 * STEP;
        let to = from + STEP;
        let materials = [
            (Surface::Gravel, [0.43, 0.405, 0.344], 0.012),
            (Surface::Asphalt, [0.36, 0.34, 0.31], ASPHALT_HEIGHT),
            (Surface::Asphalt, [0.36, 0.38, 0.38], ASPHALT_HEIGHT),
            (Surface::Asphalt, [0.36, 0.34, 0.31], ASPHALT_HEIGHT),
            (Surface::Gravel, [0.43, 0.405, 0.344], 0.012),
        ];
        let band_edges = |[near, far]: [f32; 2]| {
            [
                near - GRAVEL_WIDTH,
                near,
                near + ASPHALT_EDGE,
                far - ASPHALT_EDGE,
                far,
                far + GRAVEL_WIDTH,
            ]
        };
        let edges_a = band_edges(a);
        let edges_b = band_edges(b);
        for (band, (surface, tint, height)) in materials.into_iter().enumerate() {
            let [a0, a1] = [edges_a[band], edges_a[band + 1]];
            let [b0, b1] = [edges_b[band], edges_b[band + 1]];
            let polygon = [
                Vec2::new(from, a0),
                Vec2::new(from, a1),
                Vec2::new(to, b1),
                Vec2::new(to, b0),
            ];
            let mut clipped = [Vec2::ZERO; 6];
            let count = cut(&polygon, &mut clipped, center.y - 0.5, 1.);
            let mut tile = [Vec2::ZERO; 6];
            let count = cut(&clipped[..count], &mut tile, center.y + 0.5, -1.);
            let batch = finish(geom, surface);
            append_polygon(
                batch,
                &tile[..count],
                frame,
                origin,
                height,
                color(tint, 1.),
            );
        }
    }
}

/// Trim a convex strip at a tile boundary while keeping the shared edge exact.
fn cut(input: &[Vec2], output: &mut [Vec2; 6], edge: f32, sign: f32) -> usize {
    let Some(&last) = input.last() else { return 0 };
    let mut previous = last;
    let mut count = 0;
    for &vertex in input {
        let a = (previous.y - edge) * sign;
        let b = (vertex.y - edge) * sign;
        if (a < 0. && b > 0.) || (a > 0. && b < 0.) {
            let (lo, hi) = if previous.y < vertex.y {
                (previous, vertex)
            } else {
                (vertex, previous)
            };
            let x = lo.x + (hi.x - lo.x) * ((edge - lo.y) / (hi.y - lo.y));
            output[count] = Vec2::new(x, edge);
            count += 1;
        }
        if b >= 0. {
            output[count] = vertex;
            count += 1;
        }
        previous = vertex;
    }
    count
}

fn append_polygon(
    batch: &mut Batch,
    vertices: &[Vec2],
    frame: &Frame,
    origin: Vec2,
    height: f32,
    tint: Tint,
) {
    if vertices.len() < 3 {
        return;
    }
    let first = batch.positions.len() as u32;
    for &v in vertices {
        let at = origin + frame.forward * v.x + frame.right * v.y;
        batch.positions.push([at.x, height, at.y]);
        batch.normals.push(Vec3::Y.to_array());
        batch.colors.push(tint);
    }
    for i in 1..vertices.len() as u32 - 1 {
        batch.indices.extend([first, first + i, first + i + 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_sweeps_cover_the_measured_body_without_a_tile_margin() {
        let lane = [Vec2::new(0., 2.), Vec2::new(0.25, 2.), Vec2::new(0.5, 2.)];
        let sweep = Sweep::from_lane(&lane);
        assert_eq!(sweep.at(1), Some([2. - HALF_WIDTH, 2. + HALF_WIDTH]));
        assert_eq!(sweep.at(14), Some([2. - HALF_WIDTH, 2. + HALF_WIDTH]));
        assert_eq!(sweep.at(15), None);
    }

    #[test]
    fn oblique_paving_gets_the_same_boundary_inside_each_cell() {
        let band = [
            Vec2::new(0., -0.1),
            Vec2::new(0., 0.3),
            Vec2::new(STEP, 0.9),
            Vec2::new(STEP, 0.5),
        ];
        let mut left = [Vec2::ZERO; 6];
        let mut right = left;
        let count_left = cut(&band, &mut left, 0.5, -1.);
        let count_right = cut(&band, &mut right, 0.5, 1.);
        let boundary = |points: &[Vec2]| {
            let mut shared: Vec<_> = points.iter().filter(|v| v.y == 0.5).map(|v| v.x).collect();
            shared.sort_by(f32::total_cmp);
            shared
        };
        let shared = boundary(&left[..count_left]);
        assert_eq!(shared.len(), 2);
        assert_eq!(shared, boundary(&right[..count_right]));
    }
}
