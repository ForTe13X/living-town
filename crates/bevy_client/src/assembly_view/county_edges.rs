//! Project the rural survey grid as one continuous asphalt and gravel surface.

use std::collections::BTreeMap;

use bevy::math::DVec2;
use bevy::prelude::{Vec2, Vec3};
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    region::{CountyRoadSegment, RegionAtlas, RoadClass},
};

use super::{
    Batch, ChunkGeometry, Kit, Lod, Role, Surface, TerrainSurface, Tint, color, mix_color,
};

const STEPS: usize = 4;
const HALF_WIDTH: f64 = RoadClass::Local.half_width_metres() as f64;
const SHOULDER: f64 = HALF_WIDTH + 0.24;
pub(super) const SHOULDER_FEATHER: f64 = 0.16;
const CORNER_REACH: f64 = std::f64::consts::FRAC_1_SQRT_2;
const ASPHALT_Y: f32 = 0.014;
const GRAVEL_Y: f32 = 0.008;
const PAINT_Y: f32 = ASPHALT_Y + 0.006;
const DASH_SPACING: f64 = 8.0;
const DASH_LENGTH: f64 = 2.8;
const DASH_HALF_WIDTH: f64 = 0.047;

pub(super) struct ChunkCountyEdges {
    origin: Point,
    axes: Vec<Axis>,
    backing: BTreeMap<Point, Terrain>,
    asphalt: Tint,
    gravel: Tint,
}

impl ChunkCountyEdges {
    pub(super) fn new(
        atlas: &RegionAtlas,
        coord: ChunkCoord,
        kit: &Kit,
        substrate: impl FnMut(Point) -> Option<Terrain>,
    ) -> Self {
        let origin = coord.origin();
        let axes: Vec<_> = atlas
            .county_segments_in_chunk(coord)
            .into_iter()
            .map(Axis::from)
            .collect();
        let backing = backing_cells(origin, &axes, substrate);
        Self {
            origin,
            axes,
            backing,
            asphalt: mix_color(kit.style(Role::Road).color, [0.32, 0.33, 0.33], 0.73),
            gravel: color([0.41, 0.395, 0.36], 1.0),
        }
    }

    pub(super) fn backing_terrain(&self, point: Point) -> Option<Terrain> {
        self.backing.get(&point).copied()
    }

    pub(super) fn draw_tile(&self, geom: &mut ChunkGeometry, point: Point, lod: Lod) -> bool {
        if !self.backing.contains_key(&point) {
            return false;
        }
        let center = to_vec(point);
        let origin = to_vec(self.origin);
        let distance = distance_to_axes(&self.axes, center);
        let grade = geom.relief.as_deref().filter(|surface| {
            surface.has_county_grade() && tile_has_grade(surface, center - origin)
        });
        let graded = grade.is_some();
        if lod != Lod::Far && distance < CORNER_REACH + DASH_HALF_WIDTH {
            for axis in &self.axes {
                axis.paint(&mut geom.decor, center, origin, grade);
            }
        }
        if distance + CORNER_REACH <= HALF_WIDTH {
            fill_tile(
                batch(geom, Surface::Asphalt),
                center - origin,
                ASPHALT_Y,
                self.asphalt,
                graded,
            );
            return true;
        }
        let field = TileField::sample(center, &self.axes);
        if !field.reaches(SHOULDER) {
            return false;
        }
        field.draw_gravel_surface(geom, origin, SHOULDER, GRAVEL_Y, self.gravel, graded);
        field.draw_surface(
            batch(geom, Surface::Asphalt),
            origin,
            HALF_WIDTH,
            ASPHALT_Y,
            self.asphalt,
            graded,
        );
        true
    }
}

fn tile_has_grade(surface: &TerrainSurface, center: DVec2) -> bool {
    surface.base_cm() != 0
        || [-0.5, 0.0, 0.5].into_iter().any(|z| {
            [-0.5, 0.0, 0.5]
                .into_iter()
                .any(|x| surface.height(center.x as f32 + x, center.y as f32 + z) != 0.0)
        })
}

fn fill_tile(batch: &mut Batch, center: DVec2, elevation: f32, tint: Tint, graded: bool) {
    let at = Vec3::new(center.x as f32, elevation, center.y as f32);
    if graded {
        batch.ground_patch(at, [tint; 9]);
    } else {
        batch.horizontal(at, Vec2::ONE, tint);
    }
}

fn backing_cells(
    origin: Point,
    axes: &[Axis],
    mut substrate: impl FnMut(Point) -> Option<Terrain>,
) -> BTreeMap<Point, Terrain> {
    let mut backing = BTreeMap::new();
    if axes.is_empty() {
        return backing;
    }
    for z in -1..=CHUNK_SIZE {
        for x in -1..=CHUNK_SIZE {
            let p = Point::new(origin.x + x, origin.y + z);
            if distance_to_axes(axes, to_vec(p)) <= SHOULDER + CORNER_REACH
                && let Some(terrain) = substrate(p)
            {
                backing.insert(p, terrain);
            }
        }
    }
    backing
}

#[derive(Clone, Copy)]
struct Axis {
    from: DVec2,
    delta: DVec2,
    length_squared: f64,
}

impl Axis {
    fn paint(
        self,
        batch: &mut Batch,
        center: DVec2,
        origin: DVec2,
        grade: Option<&TerrainSurface>,
    ) {
        let length = self.length_squared.sqrt();
        let along = self.delta / length;
        let normal = DVec2::new(-along.y, along.x);
        let offset = center - self.from;
        if offset.dot(normal).abs() >= CORNER_REACH + DASH_HALF_WIDTH {
            return;
        }
        let here = offset.dot(along);
        let dash = (here / DASH_SPACING).floor();
        for period in [dash - 1., dash, dash + 1.] {
            let start = period * DASH_SPACING;
            let end = start + DASH_LENGTH;
            if start < HALF_WIDTH
                || end > length - HALF_WIDTH
                || here < start - CORNER_REACH
                || here > end + CORNER_REACH
            {
                continue;
            }
            let a = self.from + along * start;
            let b = self.from + along * end;
            let edge = normal * DASH_HALF_WIDTH;
            let stripe = [a - edge, a + edge, b + edge, b - edge];
            let clipped = clip_to_tile(stripe, center);
            if let Some(surface) = grade {
                let first = batch.positions.len();
                split_graded_paint(batch, &clipped, center, origin);
                batch.grade(surface, first);
            } else {
                paint_polygon(batch, &clipped, origin);
            }
        }
    }
}

fn paint_polygon(batch: &mut Batch, polygon: &[DVec2], origin: DVec2) {
    let first = batch.positions.len() as u32;
    let tint = color([0.71, 0.59, 0.30], 1.);
    for &point in polygon {
        let point = point - origin;
        batch
            .positions
            .push([point.x as f32, PAINT_Y, point.y as f32]);
        batch.normals.push([0., 1., 0.]);
        batch.colors.push(tint);
    }
    for index in 1..polygon.len().saturating_sub(1) as u32 {
        batch
            .indices
            .extend([first, first + index, first + index + 1]);
    }
}

fn split_graded_paint(batch: &mut Batch, polygon: &[DVec2], center: DVec2, origin: DVec2) {
    if polygon.len() < 3 {
        return;
    }
    let mut inside = Vec::with_capacity(8);
    let mut scratch = Vec::with_capacity(8);
    // Match the half-metre nodes and NW–SE diagonal of TerrainSurface.
    // Each emitted mark polygon stays on one plane of the asphalt below.
    for z in [-0.5, 0.0] {
        for x in [-0.5, 0.0] {
            let nw = center + DVec2::new(x, z);
            let sw = nw + DVec2::new(0., 0.5);
            let se = nw + DVec2::splat(0.5);
            let ne = nw + DVec2::new(0.5, 0.);
            for triangle in [[nw, sw, se], [nw, se, ne]] {
                inside.extend_from_slice(polygon);
                for (edge, start) in triangle.into_iter().enumerate() {
                    let side = triangle[(edge + 1) % 3] - start;
                    clip_paint_edge(&inside, &mut scratch, |p| (p - start).perp_dot(side));
                    std::mem::swap(&mut inside, &mut scratch);
                    scratch.clear();
                    if inside.len() < 3 {
                        break;
                    }
                }
                if inside.len() >= 3 {
                    paint_polygon(batch, &inside, origin);
                }
                inside.clear();
            }
        }
    }
}

fn clip_paint_edge(input: &[DVec2], output: &mut Vec<DVec2>, distance: impl Fn(DVec2) -> f64) {
    let mut previous = input[input.len() - 1];
    let mut a = distance(previous);
    for &current in input {
        let b = distance(current);
        if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
            output.push(previous.lerp(current, a / (a - b)));
        }
        if b >= 0.0 {
            output.push(current);
        }
        previous = current;
        a = b;
    }
}

fn clip_to_tile(stripe: [DVec2; 4], center: DVec2) -> Vec<DVec2> {
    let mut polygon = stripe.to_vec();
    let mut clipped = Vec::with_capacity(8);
    for direction in [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y] {
        if polygon.is_empty() {
            break;
        }
        clip_paint_edge(&polygon, &mut clipped, |point| {
            0.5 - (point - center).dot(direction)
        });
        std::mem::swap(&mut polygon, &mut clipped);
        clipped.clear();
    }
    polygon
}

impl From<CountyRoadSegment> for Axis {
    fn from(segment: CountyRoadSegment) -> Self {
        let from = to_vec(segment.from);
        let delta = to_vec(segment.to) - from;
        Self {
            from,
            delta,
            length_squared: delta.length_squared(),
        }
    }
}

fn to_vec(p: Point) -> DVec2 {
    DVec2::new(f64::from(p.x), f64::from(p.y))
}

fn distance_to_axes(axes: &[Axis], point: DVec2) -> f64 {
    axes.iter()
        .map(|axis| {
            let offset = point - axis.from;
            let along = (offset.dot(axis.delta) / axis.length_squared).clamp(0.0, 1.0);
            (offset - along * axis.delta).length_squared()
        })
        .fold(f64::INFINITY, f64::min)
        .sqrt()
}

#[derive(Clone, Copy)]
struct Sample {
    point: DVec2,
    distance: f64,
}

pub(super) struct TileField([[Sample; STEPS + 1]; STEPS + 1]);

impl TileField {
    fn sample(center: DVec2, axes: &[Axis]) -> Self {
        Self::from_distance(center, |point| distance_to_axes(axes, point))
    }

    pub(super) fn from_distance(center: DVec2, distance: impl Fn(DVec2) -> f64) -> Self {
        let base = center - DVec2::splat(0.5);
        Self(std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                let point = base + DVec2::new(x as f64, z as f64) / STEPS as f64;
                Sample {
                    point,
                    distance: distance(point),
                }
            })
        }))
    }

    pub(super) fn reaches(&self, width: f64) -> bool {
        self.0.iter().flatten().any(|s| s.distance < width)
    }

    pub(super) fn draw(&self, batch: &mut Batch, origin: DVec2, width: f64, y: f32, tint: Tint) {
        self.draw_surface(batch, origin, width, y, tint, false);
    }

    fn draw_surface(
        &self,
        batch: &mut Batch,
        origin: DVec2,
        width: f64,
        y: f32,
        tint: Tint,
        graded: bool,
    ) {
        if !self.reaches(width) {
            return;
        }
        if self.0.iter().flatten().all(|s| s.distance <= width) {
            let center = self.0[0][0].point + DVec2::splat(0.5) - origin;
            fill_tile(batch, center, y, tint, graded);
            return;
        }
        self.draw_range(batch, origin, [f64::NEG_INFINITY, width], y, |_| tint);
    }

    pub(super) fn draw_gravel(
        &self,
        geom: &mut ChunkGeometry,
        origin: DVec2,
        width: f64,
        y: f32,
        tint: Tint,
    ) {
        self.draw_gravel_surface(geom, origin, width, y, tint, false);
    }

    fn draw_gravel_surface(
        &self,
        geom: &mut ChunkGeometry,
        origin: DVec2,
        width: f64,
        y: f32,
        tint: Tint,
        graded: bool,
    ) {
        if !geom.blended_road_shoulders {
            self.draw_surface(batch(geom, Surface::Gravel), origin, width, y, tint, graded);
            return;
        }
        let inner = width - SHOULDER_FEATHER;
        self.draw_surface(batch(geom, Surface::Gravel), origin, inner, y, tint, graded);
        self.draw_feather(batch(geom, Surface::ShoulderGravel), origin, width, y, tint);
    }

    fn draw_feather(&self, batch: &mut Batch, origin: DVec2, width: f64, y: f32, tint: Tint) {
        let inner = width - SHOULDER_FEATHER;
        if !self.reaches(width) || self.0.iter().flatten().all(|s| s.distance <= inner) {
            return;
        }
        self.draw_range(batch, origin, [inner, width], y, |distance| {
            shoulder_tint(tint, (width - distance) / SHOULDER_FEATHER)
        });
    }

    fn draw_range(
        &self,
        batch: &mut Batch,
        origin: DVec2,
        [inner, outer]: [f64; 2],
        y: f32,
        tint: impl Fn(f64) -> Tint,
    ) {
        for z in 0..STEPS {
            for x in 0..STEPS {
                let [a, b, c, d] = [
                    self.0[z][x],
                    self.0[z + 1][x],
                    self.0[z + 1][x + 1],
                    self.0[z][x + 1],
                ];
                for triangle in [[a, b, c], [a, c, d]] {
                    let mut inside = [triangle[0]; 5];
                    let count = clip(&triangle, outer, true, &mut inside);
                    if count < 3 {
                        continue;
                    }
                    let mut band = [triangle[0]; 5];
                    let polygon = if inner.is_finite() {
                        let count = clip(&inside[..count], inner, false, &mut band);
                        &band[..count]
                    } else {
                        &inside[..count]
                    };
                    if polygon.len() < 3 {
                        continue;
                    }
                    let first = batch.positions.len() as u32;
                    for sample in polygon {
                        let p = sample.point - origin;
                        batch.positions.push([p.x as f32, y, p.y as f32]);
                        batch.normals.push([0.0, 1.0, 0.0]);
                        batch.colors.push(tint(sample.distance));
                    }
                    for i in 1..polygon.len() as u32 - 1 {
                        batch.indices.extend([first, first + i, first + i + 1]);
                    }
                }
            }
        }
    }
}

pub(super) fn shoulder_tint(mut tint: Tint, coverage: f64) -> Tint {
    tint[3] *= coverage.clamp(0., 1.) as f32;
    tint
}

fn clip(input: &[Sample], width: f64, keep_below: bool, output: &mut [Sample; 5]) -> usize {
    let mut count = 0;
    let mut previous = input[input.len() - 1];
    for &current in input {
        if (previous.distance < width && current.distance > width)
            || (previous.distance > width && current.distance < width)
        {
            // Order both sides of a shared edge the same way before interpolation.
            let (lo, hi) =
                if (previous.point.x, previous.point.y) < (current.point.x, current.point.y) {
                    (previous, current)
                } else {
                    (current, previous)
                };
            let fraction = (width - lo.distance) / (hi.distance - lo.distance);
            output[count] = Sample {
                point: lo.point.lerp(hi.point, fraction),
                distance: width,
            };
            count += 1;
        }
        if current.distance == width || (current.distance < width) == keep_below {
            output[count] = current;
            count += 1;
        }
        previous = current;
    }
    count
}

pub(super) fn batch(geom: &mut ChunkGeometry, material: Surface) -> &mut Batch {
    if geom.habitat_trees {
        geom.ground_surfaces.with(material)
    } else {
        &mut geom.ground
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graded_paint_matches_asphalt_triangles_and_signed_chunk_seams() {
        fn height(point: DVec2) -> f64 {
            let grid = point * 2.0;
            let base = grid.floor();
            let local = grid - base;
            let node = |x: f64, y: f64| {
                1.0 + 0.11 * (base.x + x)
                    + 0.09 * (base.y + y)
                    + 0.19 * ((base.x + x + base.y + y).rem_euclid(2.0))
            };
            let nw = node(0., 0.);
            let se = node(1., 1.);
            if local.x >= local.y {
                let ne = node(1., 0.);
                nw + (ne - nw) * local.x + (se - ne) * local.y
            } else {
                let sw = node(0., 1.);
                nw + (se - sw) * local.x + (sw - nw) * local.y
            }
        }
        let left = Point::new(-24_001, -48_000);
        let right = Point::new(left.x + 1, left.y);
        let seam = f64::from(left.x) + 0.5;
        let a = to_vec(left) + DVec2::new(-0.36, -0.39);
        let b = to_vec(right) + DVec2::new(0.35, 0.38);
        let along = (b - a).normalize();
        let edge = DVec2::new(-along.y, along.x) * DASH_HALF_WIDTH;
        let stripe = [a - edge, a + edge, b + edge, b - edge];
        let mut seams = [Vec::new(), Vec::new()];
        for (at, edges) in [left, right].into_iter().zip(&mut seams) {
            let origin = to_vec(at.chunk().origin());
            let clipped = clip_to_tile(stripe, to_vec(at));
            let mut paint = Batch::default();
            split_graded_paint(&mut paint, &clipped, to_vec(at), origin);
            assert!(paint.indices.len() > (clipped.len() - 2) * 3);
            assert!(paint.positions.iter().all(|p| p[1] == PAINT_Y));
            let world_point = |x: f32, z: f32| origin + DVec2::new(f64::from(x), f64::from(z));
            let positions: Vec<_> = paint
                .positions
                .iter()
                .map(|&[x, _, z]| {
                    let world = world_point(x, z);
                    let point = world - to_vec(left);
                    let top = height(point) + f64::from(PAINT_Y);
                    if world.x == seam {
                        edges.push((world.y.to_bits(), top.to_bits()));
                    }
                    (point, top)
                })
                .collect();
            let mut area = 0.0;
            for triangle in paint.indices.chunks_exact(3) {
                let [(a, ay), (b, by), (c, cy)] =
                    [triangle[0], triangle[1], triangle[2]].map(|i| positions[i as usize]);
                area += (b - a).perp_dot(c - a).abs() * 0.5;
                for [u, v, w] in [[0.2, 0.3, 0.5], [0.1, 0.8, 0.1], [0.7, 0.2, 0.1]] {
                    let point = a * u + b * v + c * w;
                    let asphalt = height(point) + f64::from(ASPHALT_Y);
                    let clearance = ay * u + by * v + cy * w - asphalt;
                    assert!((clearance - 0.006).abs() <= 0.002);
                }
            }
            let station = clipped[0];
            let clip_area = clipped[1..]
                .windows(2)
                .map(|edge| (edge[0] - station).perp_dot(edge[1] - station).abs() * 0.5)
                .sum::<f64>();
            assert!((area - clip_area).abs() < 0.000_01);
            edges.sort_unstable();
            edges.dedup();
        }
        assert!(seams[0].len() >= 2);
        assert_eq!(seams[0], seams[1]);
    }

    #[test]
    fn filled_county_surfaces_use_half_metre_nodes_only_on_grade() {
        let center = DVec2::new(-24_001., -48_000.);
        let tile = TileField::from_distance(center, |_| 0.);
        for (graded, vertices, triangles) in [(false, 4, 2), (true, 9, 8)] {
            let mut batch = Batch::default();
            tile.draw_surface(&mut batch, center, HALF_WIDTH, ASPHALT_Y, [1.; 4], graded);
            assert_eq!(batch.positions.len(), vertices);
            assert_eq!(batch.indices.len(), triangles * 3);
            assert!(batch.positions.iter().all(|p| p[1] == ASPHALT_Y));
        }
    }

    #[test]
    fn feather_meets_opaque_gravel_and_keeps_original_outline_across_tiles() {
        let left = DVec2::new(-24001., -48000.);
        let right = left + DVec2::X;
        let seam = left.x + 0.5;
        let distance = |p: DVec2| (p.y - left.y) + 0.52 * (p.x - seam);
        let mut edges = [Vec::new(), Vec::new()];
        for (center, edge) in [left, right].into_iter().zip(&mut edges) {
            let field = TileField::from_distance(center, distance);
            let mut gravel = Batch::default();
            let width = 0.24;
            field.draw_feather(&mut gravel, center, width, GRAVEL_Y, [0.4, 0.3, 0.2, 1.]);
            let mut coverage_bounds = [1.0_f32, 0.0_f32];
            for (&[x, y, z], &tint) in gravel.positions.iter().zip(&gravel.colors) {
                let point = center + DVec2::new(f64::from(x), f64::from(z));
                let expected = ((width - distance(point)) / SHOULDER_FEATHER).clamp(0., 1.);
                assert_eq!(y, GRAVEL_Y);
                assert_eq!(tint[..3], [0.4, 0.3, 0.2]);
                assert!((f64::from(tint[3]) - expected).abs() < 1e-6);
                coverage_bounds[0] = coverage_bounds[0].min(tint[3]);
                coverage_bounds[1] = coverage_bounds[1].max(tint[3]);
                if point.x == seam {
                    edge.push((z.to_bits(), tint[3].to_bits()));
                }
            }
            assert!(!gravel.indices.is_empty());
            assert_eq!(coverage_bounds, [0., 1.]);
            edge.sort_unstable();
            edge.dedup();
        }
        assert!(edges[0].len() >= 2);
        assert_eq!(edges[0], edges[1]);
    }

    fn axes(atlas: &RegionAtlas, origin: Point) -> Vec<Axis> {
        atlas
            .county_segments_in_chunk(origin.chunk())
            .into_iter()
            .map(Axis::from)
            .collect()
    }

    #[test]
    fn county_road_has_round_join_and_preserves_lattice_road_width() {
        for (seed, center) in [
            (42, Point::new(-95_185, -12_668)),
            (731, Point::new(-93_789, -23_460)),
        ] {
            let atlas = RegionAtlas::with_connected_lakes(seed);
            let local = axes(&atlas, center);
            assert_eq!(local.len(), 2);
            for dz in -5..=5 {
                for dx in -5..=5 {
                    let point = Point::new(center.x + dx, center.y + dz);
                    let exact = distance_to_axes(&local, to_vec(point));
                    assert_eq!(atlas.county_road(point), exact <= HALF_WIDTH + 1e-9);
                }
            }
            let outward = local
                .iter()
                .map(|axis| {
                    let delta = if axis.from == to_vec(center) {
                        axis.delta
                    } else {
                        -axis.delta
                    };
                    -delta.normalize()
                })
                .sum::<DVec2>()
                .normalize();
            let start = to_vec(center);
            assert!(
                (distance_to_axes(&local, start + outward * HALF_WIDTH) - HALF_WIDTH).abs() < 1e-8
            );
            assert!(distance_to_axes(&local, start + outward * (HALF_WIDTH + 0.05)) > HALF_WIDTH);
            let protected = Point::new(center.x + 1, center.y);
            let backing = backing_cells(center.chunk().origin(), &local, |p| {
                (p != protected).then_some(Terrain::Grass)
            });
            assert_eq!(backing.get(&center), Some(&Terrain::Grass));
            assert_eq!(backing.get(&protected), None);
        }
    }

    #[test]
    fn county_road_edges_share_interpolated_vertices_at_signed_chunk_seams() {
        let atlas = RegionAtlas::with_connected_lakes(42);
        let bend = Point::new(-95_185, -12_668);
        let origin = bend.chunk().origin();
        let centerline = axes(&atlas, origin);
        for (axis, split) in [
            (0, origin.x + CHUNK_SIZE - 1),
            (1, origin.y + CHUNK_SIZE - 1),
        ] {
            let [along_x, along_z] = if axis == 0 { [0, 1] } else { [1, 0] };
            let [cross_x, cross_z] = [along_z, along_x];
            let neighbor = Point::new(
                origin.x + cross_x * CHUNK_SIZE,
                origin.y + cross_z * CHUNK_SIZE,
            );
            let neighbor_axes = axes(&atlas, neighbor);
            let mut asphalt_crossings = 0;
            for i in 0..CHUNK_SIZE {
                let first = Point::new(
                    origin.x + along_x * i + cross_x * (CHUNK_SIZE - 1),
                    origin.y + along_z * i + cross_z * (CHUNK_SIZE - 1),
                );
                let second = Point::new(first.x + cross_x, first.y + cross_z);
                let first_field = TileField::sample(to_vec(first), &centerline);
                let second_field = TileField::sample(to_vec(second), &neighbor_axes);
                // Compare seam crossings by removing uniform quarter-metre samples.
                // Filled faces can omit intermediate points on their straight edge.
                for width in [HALF_WIDTH, SHOULDER] {
                    let seam = |field: TileField, chunk_origin: Point| {
                        let mut batch = Batch::default();
                        field.draw(&mut batch, to_vec(chunk_origin), width, 0.0, [1.0; 4]);
                        let mut result: Vec<_> = batch
                            .positions
                            .iter()
                            .filter_map(|&[x, _, z]| {
                                let p = [
                                    f64::from(chunk_origin.x) + f64::from(x),
                                    f64::from(chunk_origin.y) + f64::from(z),
                                ];
                                let station = p[1 - axis];
                                (p[axis] == f64::from(split) + 0.5
                                    && (station * STEPS as f64).fract() != 0.0)
                                    .then_some(station)
                            })
                            .collect();
                        result.sort_by(f64::total_cmp);
                        result.dedup();
                        result
                    };
                    let outgoing = seam(TileField(first_field.0), origin);
                    let incoming = seam(TileField(second_field.0), neighbor);
                    assert_eq!(outgoing, incoming, "axis {axis}, {first:?}, width {width}");
                    if width == HALF_WIDTH {
                        asphalt_crossings += outgoing.len();
                    }
                }
            }
            assert!(
                asphalt_crossings > 0,
                "axis {axis} lacked a clipped road edge"
            );
        }
    }
}
