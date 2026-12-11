//! Draw dry river street caps and walks from their shared signed fit.
use super::*;
use bevy::math::DVec2;
use std::collections::BTreeMap;
use worldgen::regional::RiverStreetEnd;

const SEGMENTS: usize = 24;
const CURB_WIDTH: f64 = 0.15;
const BANK_TRIM_WIDTH: f64 = 0.105;
const ASPHALT_LIFT: f32 = 0.002;
const JOIN: f64 = -0.5;

pub(super) struct ChunkEnds {
    origin: Point,
    backing: BTreeMap<Point, (Terrain, usize)>,
    plans: Vec<Plan>,
    road: [f32; 3],
    walk: Tint,
    seed: u64,
}

impl ChunkEnds {
    pub(super) fn new(world: &Sandbox, coord: ChunkCoord, kit: &Kit) -> Self {
        let origin = coord.origin();
        let road = kit.style(Role::Road);
        let mut chunk = Self {
            origin,
            backing: BTreeMap::new(),
            plans: Vec::new(),
            road: road.color,
            walk: mix_color(road.accent, [0.53, 0.54, 0.52], 0.77),
            seed: world.seed(),
        };
        let WorldSource::Region(region) = world.worldgen() else {
            return chunk;
        };
        for end in region.river_street_ends_in_chunk(coord) {
            let (min, max) = end.bounds();
            let mut touches = false;
            for y in min.y.max(origin.y - 1)..max.y.min(origin.y + CHUNK_SIZE + 1) {
                for x in min.x.max(origin.x - 1)..max.x.min(origin.x + CHUNK_SIZE + 1) {
                    let point = Point::new(x, y);
                    if end.tile_at(point).is_none() {
                        continue;
                    }
                    let natural = |terrain| {
                        matches!(terrain, Terrain::Grass | Terrain::Forest | Terrain::Sand)
                    };
                    let composed = world.tile(point).terrain;
                    let backing = if natural(composed) {
                        composed
                    } else {
                        region
                            .atlas()
                            .sample(point)
                            .map(|sample| sample.terrain)
                            .filter(|&terrain| natural(terrain))
                            .unwrap_or(Terrain::Grass)
                    };
                    chunk
                        .backing
                        .entry(point)
                        .or_insert((backing, chunk.plans.len()));
                    touches = true;
                }
            }
            if touches {
                chunk.plans.push(Plan::new(end));
            }
        }
        chunk
    }

    /// Use the natural backing for each owned tile, including the one-tile
    /// neighbor strip that contributes to the shared substrate at a seam.
    pub(super) fn backing_terrain(&self, point: Point) -> Option<Terrain> {
        self.backing.get(&point).map(|&(terrain, _)| terrain)
    }

    /// An owned tile may hold the roadway, walk, or only the restored bank.
    /// The caller draws the natural backing and skips the ordinary road,
    /// sidewalk and street-furniture pass when this returns true.
    pub(super) fn draw_tile(&self, geom: &mut ChunkGeometry, point: Point, lod: Lod) -> bool {
        let Some(&(_, index)) = self.backing.get(&point) else {
            return false;
        };
        let plan = &self.plans[index];
        let cell = Box2::tile(plan.frame.unproject(point));
        let grain = unit(visual_sample(self.seed, point) >> 5);
        let asphalt = mix_color(self.road, [0.31, 0.32, 0.31], 0.79 + 0.09 * grain);
        let station = plan.frame.translation(self.origin);
        for patch in &plan.patches {
            if !patch.bounds.overlaps(cell) {
                continue;
            }
            let clipped = patch.zone.trim(cell);
            if clipped.len < 3 {
                continue;
            }
            let (surface, height, tint) = match patch.finish {
                Finish::Road => (Surface::Asphalt, ASPHALT_LIFT, asphalt),
                Finish::Walk => (Surface::Concrete, PAVEMENT_HEIGHT, self.walk),
                Finish::Stone(tone) => (
                    Surface::ResidentialLimestone,
                    PAVEMENT_HEIGHT,
                    color([0.67, 0.62, 0.54], if lod == Lod::Far { 1. } else { tone }),
                ),
            };
            clipped.draw(county_edges::batch(geom, surface), station, height, tint);
        }
        let tile_at = |p| {
            self.backing
                .get(&p)
                .is_some_and(|&(_, owner)| owner == index)
        };
        for edge in &plan.edges {
            let Some([a, b]) = cell.trim_line(edge.from, edge.to) else {
                continue;
            };
            if shared_edge_owned_by_neighbor(plan.frame, point, [a, b], tile_at) {
                continue;
            }
            let bottom = if edge.roadside { ASPHALT_LIFT } else { 0. };
            let at = |p, y| station.point(p, y);
            county_edges::batch(geom, Surface::ResidentialLimestone).face(
                [
                    at(a, bottom),
                    at(b, bottom),
                    at(b, PAVEMENT_HEIGHT),
                    at(a, PAVEMENT_HEIGHT),
                ],
                color([0.49, 0.44, 0.37], edge.tone),
            );
        }
        true
    }
}

#[derive(Clone, Copy)]
struct Frame {
    tangent: Point,
    right: DVec2,
    forward: DVec2,
}

impl Frame {
    fn unproject(self, point: Point) -> DVec2 {
        let d = DVec2::new(
            f64::from(point.x - self.tangent.x),
            f64::from(point.y - self.tangent.y),
        );
        DVec2::new(d.dot(self.right), d.dot(self.forward))
    }

    fn translation(self, origin: Point) -> RenderFrame {
        RenderFrame {
            base: Vec3::new(
                (self.tangent.x - origin.x) as f32,
                0.,
                (self.tangent.y - origin.y) as f32,
            ),
            right: Vec3::new(self.right.x as f32, 0., self.right.y as f32),
            forward: Vec3::new(self.forward.x as f32, 0., self.forward.y as f32),
        }
    }
}

#[derive(Clone, Copy)]
struct RenderFrame {
    base: Vec3,
    right: Vec3,
    forward: Vec3,
}

impl RenderFrame {
    fn point(self, coord: DVec2, height: f32) -> Vec3 {
        self.base + self.right * coord.x as f32 + self.forward * coord.y as f32 + Vec3::Y * height
    }
}

struct Plan {
    frame: Frame,
    patches: Vec<Patch>,
    edges: Vec<Fascia>,
}

impl Plan {
    fn new(end: RiverStreetEnd) -> Self {
        let [dx, dy] = end.forward.map(f64::from);
        let frame = Frame {
            tangent: end.tangent,
            right: DVec2::new(dy, -dx),
            forward: DVec2::new(dx, dy),
        };
        let r = f64::from(end.road_radius_mm) * 0.001;
        let w = f64::from(end.walk_radius_mm) * 0.001;
        let [inner, outer] = [r + CURB_WIDTH, w - BANK_TRIM_WIDTH];
        let mut result = Self {
            frame,
            patches: Vec::with_capacity(4 * SEGMENTS + 7),
            edges: Vec::with_capacity(2 * SEGMENTS + 4),
        };
        let mut patch = |poly: &[DVec2], finish| result.patches.push(Patch::new(poly, finish));
        let v = DVec2::new;
        patch(
            &[v(-r, JOIN), v(-r, 0.), v(r, 0.), v(r, JOIN)],
            Finish::Road,
        );
        for (lo, hi, finish) in [
            (-w, -outer, Finish::Stone(0.98)),
            (-outer, -inner, Finish::Walk),
            (-inner, -r, Finish::Stone(1.04)),
            (r, inner, Finish::Stone(1.04)),
            (inner, outer, Finish::Walk),
            (outer, w, Finish::Stone(0.98)),
        ] {
            patch(&[v(lo, JOIN), v(lo, 0.), v(hi, 0.), v(hi, JOIN)], finish);
        }
        for (part, chord) in cap_chords().windows(2).enumerate() {
            let [a, b] = [chord[0], chord[1]];
            let pale = [0.98, 1.04, 1.0, 1.06, 0.95, 1.03][part % 6];
            patch(&[DVec2::ZERO, a * r, b * r], Finish::Road);
            for (lo, hi, finish) in [
                (r, inner, Finish::Stone(pale)),
                (inner, outer, Finish::Walk),
                (outer, w, Finish::Stone(pale * 0.95)),
            ] {
                patch(&[a * lo, b * lo, b * hi, a * hi], finish);
            }
            result.edges.push(Fascia {
                from: a * r,
                to: b * r,
                roadside: true,
                tone: pale,
            });
            result.edges.push(Fascia {
                from: b * w,
                to: a * w,
                roadside: false,
                tone: pale,
            });
        }
        for (from, to, roadside) in [
            (v(r, JOIN), v(r, 0.), true),
            (v(-r, 0.), v(-r, JOIN), true),
            (v(w, 0.), v(w, JOIN), false),
            (v(-w, JOIN), v(-w, 0.), false),
        ] {
            result.edges.push(Fascia {
                from,
                to,
                roadside,
                tone: 1.,
            });
        }
        result
    }
}

fn cap_chords() -> [DVec2; SEGMENTS + 1] {
    let mut chord = std::array::from_fn(|index| {
        let (z, x) = (std::f64::consts::PI * index as f64 / SEGMENTS as f64).sin_cos();
        DVec2::new(x, z)
    });
    chord[0] = DVec2::X;
    chord[SEGMENTS] = DVec2::NEG_X;
    chord
}

struct Fascia {
    from: DVec2,
    to: DVec2,
    roadside: bool,
    tone: f32,
}

#[derive(Clone, Copy)]
enum Finish {
    Road,
    Walk,
    Stone(f32),
}

struct Patch {
    zone: Polygon,
    finish: Finish,
    bounds: Box2,
}

impl Patch {
    fn new(points: &[DVec2], finish: Finish) -> Self {
        let bounds = Box2 {
            min: points
                .iter()
                .copied()
                .fold(DVec2::splat(f64::INFINITY), DVec2::min),
            max: points
                .iter()
                .copied()
                .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max),
        };
        Self {
            zone: Polygon::from(points),
            finish,
            bounds,
        }
    }
}

#[derive(Clone, Copy)]
struct Box2 {
    min: DVec2,
    max: DVec2,
}

impl Box2 {
    fn tile(center: DVec2) -> Self {
        Self {
            min: center - DVec2::splat(0.5),
            max: center + DVec2::splat(0.5),
        }
    }

    fn overlaps(self, other: Self) -> bool {
        self.min.cmplt(other.max).all() && self.max.cmpgt(other.min).all()
    }

    fn trim_line(self, a: DVec2, b: DVec2) -> Option<[DVec2; 2]> {
        let span = b - a;
        let mut low = 0.0_f64;
        let mut high = 1.0_f64;
        for i in 0..2 {
            if span[i].abs() < 1e-9 {
                if !(self.min[i]..=self.max[i]).contains(&a[i]) {
                    return None;
                }
                continue;
            }
            let t0 = (self.min[i] - a[i]) / span[i];
            let t1 = (self.max[i] - a[i]) / span[i];
            low = low.max(t0.min(t1));
            high = high.min(t0.max(t1));
        }
        (high - low > 1e-8).then(|| [a + span * low, a + span * high])
    }
}

fn shared_edge_owned_by_neighbor(
    frame: Frame,
    cell: Point,
    edge: [DVec2; 2],
    owned: impl Fn(Point) -> bool,
) -> bool {
    let center = frame.unproject(cell);
    [frame.right, frame.forward]
        .into_iter()
        .enumerate()
        .any(|(axis, direction)| {
            let sign = if direction.x + direction.y > 0.0 {
                1.
            } else {
                -1.
            };
            // A straight curb on an exact cell boundary is owned by the
            // positive signed cell when that cell is part of the same fit.
            edge.iter()
                .all(|p| (p[axis] - center[axis] - sign * 0.5).abs() < 1e-8)
                && owned(Point::new(
                    cell.x + (sign * direction.x) as i32,
                    cell.y + (sign * direction.y) as i32,
                ))
        })
}

// Convex triangle and quad intersections need at most eight vertices.
#[derive(Clone, Copy, Default)]
struct Polygon {
    points: [DVec2; 8],
    len: usize,
}

impl Polygon {
    fn from(points: &[DVec2]) -> Self {
        let mut result = Self {
            len: points.len(),
            ..default()
        };
        result.points[..result.len].copy_from_slice(points);
        result
    }

    fn trim(self, rect: Box2) -> Self {
        let mut poly = self;
        for (i, edge, direction) in [
            (0, rect.min.x, 1.),
            (0, rect.max.x, -1.),
            (1, rect.min.y, 1.),
            (1, rect.max.y, -1.),
        ] {
            if poly.len < 3 {
                break;
            }
            let mut next = Self::default();
            let mut a = poly.points[poly.len - 1];
            let mut da = (a[i] - edge) * direction;
            for &b in &poly.points[..poly.len] {
                let db = (b[i] - edge) * direction;
                if (da < 0. && db > 0.) || (da > 0. && db < 0.) {
                    let mut crossing = a.lerp(b, da / (da - db));
                    crossing[i] = edge;
                    next.push(crossing);
                }
                if db >= 0. {
                    next.push(b);
                }
                a = b;
                da = db;
            }
            poly = next;
        }
        poly
    }

    fn push(&mut self, point: DVec2) {
        self.points[self.len] = point;
        self.len += 1;
    }

    fn draw(self, batch: &mut Batch, frame: RenderFrame, height: f32, tint: Tint) {
        let positions = &self.points[..self.len];
        let first = batch.positions.len() as u32;
        let mut triangles = [[0; 3]; 6];
        let mut count = 0;
        for i in 1..positions.len() - 1 {
            let area = (positions[i] - positions[0]).perp_dot(positions[i + 1] - positions[0]);
            if area.abs() <= 1e-9 {
                continue;
            }
            let a = first + i as u32;
            triangles[count] = if area < 0. {
                [first, a, a + 1]
            } else {
                [first, a + 1, a]
            };
            count += 1;
        }
        if count == 0 {
            return;
        }
        batch
            .positions
            .extend(positions.iter().map(|&p| frame.point(p, height).to_array()));
        batch
            .normals
            .extend(std::iter::repeat_n([0., 1., 0.], self.len));
        batch.colors.extend(std::iter::repeat_n(tint, self.len));
        batch
            .indices
            .extend(triangles[..count].iter().flatten().copied());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_ring_keeps_the_same_vertices_on_both_sides_of_a_cell_seam() {
        let [a, b] = [cap_chords()[4], cap_chords()[5]];
        let sector = Polygon::from(&[a * 2.5, a * 4.5, b * 4.5, b * 2.5]);
        let west = sector.trim(Box2 {
            min: DVec2::ZERO,
            max: DVec2::new(2.5, 5.),
        });
        let east = sector.trim(Box2 {
            min: DVec2::new(2.5, 0.),
            max: DVec2::splat(5.),
        });
        let boundary = |poly: Polygon| {
            let mut points: Vec<_> = poly.points[..poly.len]
                .iter()
                .filter(|p| p.x == 2.5)
                .map(|p| p.y)
                .collect();
            points.sort_unstable_by(f64::total_cmp);
            points
        };
        let a = boundary(west);
        let b = boundary(east);
        assert_eq!(a, b);
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn cap_error_stays_below_half_a_pixel_at_play_camera_scale() {
        let chord = cap_chords();
        assert_eq!(chord[0], DVec2::X);
        assert_eq!(chord[SEGMENTS], DVec2::NEG_X);
        for pair in chord.windows(2) {
            let midpoint = (pair[0] + pair[1]) * 0.5;
            let error = (1.0 - midpoint.length()) * 4.5;
            assert!(error < 0.010);
        }
    }

    #[test]
    fn clip_counts_just_one_owner_on_a_signed_straight_side() {
        let frame = Frame {
            tangent: Point::new(-25, -48),
            right: DVec2::NEG_X,
            forward: DVec2::NEG_Y,
        };
        let a = Point::new(-28, -48);
        let b = Point::new(-27, -48);
        let points = [DVec2::new(2.5, JOIN), DVec2::new(2.5, 0.)];
        let contains = |p| p == a || p == b;
        assert!(shared_edge_owned_by_neighbor(frame, a, points, contains));
        assert!(!shared_edge_owned_by_neighbor(frame, b, points, contains));
    }
}
