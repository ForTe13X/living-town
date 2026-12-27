//! Convex clipping in the terrain's own triangles. Every cut preserves
//! the interpolants used by contact_local, including over the diagonal.
use super::{
    CELLS, GUTTER_WIDTH, HALF, PavingKind, PavingVertex, Profile, ROAD_Y, STRIDE, StreetSurface,
};

#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pub x: f32,
    pub z: f32,
    pub p: Profile,
}

impl Vertex {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            x: self.x + (b.x - self.x) * t,
            z: self.z + (b.z - self.z) * t,
            p: self.p.mix(b.p, t),
        }
    }

    fn at(self, height_m: f32) -> PavingVertex {
        PavingVertex {
            x: self.x,
            z: self.z,
            height_m,
        }
    }

    fn same(self, b: Self) -> bool {
        (self.x - b.x).abs() < 1e-6 && (self.z - b.z).abs() < 1e-6
    }
}

// A triangle gains at most one vertex per half-plane. The longest
// path is three surface constraints plus the four sides of a marking.
const MAX_VERTS: usize = 12;

#[derive(Clone, Copy, Default)]
pub(super) struct Polygon {
    vertices: [Vertex; MAX_VERTS],
    n: usize,
}

impl Polygon {
    fn triangle(a: Vertex, b: Vertex, c: Vertex) -> Self {
        let mut poly = Self {
            n: 3,
            ..Self::default()
        };
        poly.vertices[..3].copy_from_slice(&[a, b, c]);
        poly
    }
    fn push(&mut self, v: Vertex) {
        if self.n == 0 || !self.vertices[self.n - 1].same(v) {
            self.vertices[self.n] = v;
            self.n += 1;
        }
    }

    /// Keep the non-negative half-plane. Shared edges have a consistent
    /// interpolation direction, even when visited in opposing windings.
    pub fn clipped(&self, distance: impl Fn(Vertex) -> f32) -> Self {
        if self.n < 3 {
            return Self::default();
        }
        let input = &self.vertices[..self.n];
        if input.iter().all(|&v| distance(v) >= 0.) {
            return *self;
        }
        let mut result = Self::default();
        let mut a = input[self.n - 1];
        let mut da = distance(a);
        for &b in input {
            let db = distance(b);
            if da < 0. && db > 0. {
                result.push(a.mix(b, da / (da - db)));
            } else if da > 0. && db < 0. {
                result.push(b.mix(a, db / (db - da)));
            }
            if db >= 0. {
                result.push(b);
            }
            a = b;
            da = db;
        }
        if result.n > 1 && result.vertices[0].same(result.vertices[result.n - 1]) {
            result.n -= 1;
        }
        result
    }

    /// A lattice triangle can lie entirely on a band boundary. Assign
    /// such plateaus to one owner, including the inside corners of a
    /// junction where all three nearest points are on a road edge.
    fn partition(&self, field: impl Fn(Vertex) -> f32) -> (Self, Self) {
        let verts = &self.vertices[..self.n];
        if verts.iter().all(|&v| field(v) >= 0.) {
            (*self, Self::default())
        } else if verts.iter().all(|&v| field(v) <= 0.) {
            (Self::default(), *self)
        } else {
            (self.clipped(&field), self.clipped(|v| -field(v)))
        }
    }

    pub fn emit(
        &self,
        kind: PavingKind,
        height: impl Fn(Profile) -> f32,
        emit: &mut impl FnMut(PavingKind, &[PavingVertex]),
    ) {
        if self.n < 3 {
            return;
        }
        let mut output = [PavingVertex::default(); MAX_VERTS];
        let vertices = &self.vertices[..self.n];
        let mut area = 0.;
        let start = vertices[0];
        let mut prev = start;
        for (i, &v) in vertices.iter().enumerate() {
            output[i] = v.at(height(v.p));
            area += (prev.x - start.x) * (v.z - start.z) - (prev.z - start.z) * (v.x - start.x);
            prev = v;
        }
        if area >= -1e-8 {
            return;
        }
        emit(kind, &output[..self.n]);
        if !matches!(
            kind,
            PavingKind::Curb
                | PavingKind::Sidewalk
                | PavingKind::Alley
                | PavingKind::Asphalt
                | PavingKind::Gutter
        ) {
            return;
        }
        // Close only the exposed outer edge. A chunk seam, paint boundary
        // or internal subdivision never creates a wall across the street.
        let mut j = self.n - 1;
        for i in 0..self.n {
            let a = vertices[j];
            let b = vertices[i];
            let on = |x: f32, y: f32| x.abs() < 1e-5 && y.abs() < 1e-5;
            let rim = match kind {
                PavingKind::Sidewalk | PavingKind::Curb => on(a.p.apron, b.p.apron),
                PavingKind::Alley => on(a.p.lane, b.p.lane) && a.p.apron + b.p.apron > 0.,
                _ => false,
            };
            if rim || on(a.p.clear, b.p.clear) {
                emit(
                    PavingKind::Edge,
                    &[output[j], a.at(-0.004), b.at(-0.004), output[i]],
                );
            }
            j = i;
        }
    }
}

impl StreetSurface {
    pub(super) fn triangles(&self, bounds: [f32; 4], mut visit: impl FnMut(Polygon)) {
        if self.profiles.is_empty() {
            return;
        }
        let node = |i: usize, j: usize| Vertex {
            x: i as f32 * HALF - HALF,
            z: j as f32 * HALF - HALF,
            p: self.profiles[i + j * STRIDE],
        };
        let index = |value: f32| ((value + HALF) * 2.).clamp(0., CELLS as f32);
        for j in index(bounds[1]).floor() as usize..index(bounds[3]).ceil() as usize {
            for i in index(bounds[0]).floor() as usize..index(bounds[2]).ceil() as usize {
                let nw = node(i, j);
                let ne = node(i + 1, j);
                let sw = node(i, j + 1);
                let se = node(i + 1, j + 1);
                if [nw, ne, sw, se]
                    .iter()
                    .all(|v| v.p.lane > 0. && v.p.apron > 0.)
                {
                    continue;
                }
                for t in [Polygon::triangle(nw, se, ne), Polygon::triangle(nw, sw, se)] {
                    let free = t.clipped(|v| v.p.clear);
                    if free.n >= 3 {
                        visit(free);
                    }
                }
            }
        }
    }

    /// Emit clockwise convex faces in chunk-local x/z and metres above
    /// ground. No face spans multiple terrain triangles or chunk owners.
    pub fn visit_paving(&self, mut emit: impl FnMut(PavingKind, &[PavingVertex])) {
        self.triangles([-HALF, -HALF, super::HIGH, super::HIGH], |tri| {
            let verts = &tri.vertices[..tri.n];
            let asphalt = |_: Profile| ROAD_Y;
            if verts
                .iter()
                .all(|v| v.p.lane < -GUTTER_WIDTH && v.p.main <= 0.)
            {
                tri.emit(PavingKind::Asphalt, asphalt, &mut emit);
                return;
            }
            let (road, verge) = tri.partition(|v| -v.p.lane);
            if road.n >= 3 {
                let (paved, alley) = road.partition(|v| -v.p.main);
                alley.emit(PavingKind::Alley, asphalt, &mut emit);
                let (gutter, interior) = paved.partition(|v| v.p.lane + GUTTER_WIDTH);
                interior.emit(PavingKind::Asphalt, asphalt, &mut emit);
                gutter.emit(PavingKind::Gutter, asphalt, &mut emit);
            }
            if verge.n >= 3 {
                let walk = verge.clipped(|v| -v.p.apron);
                let (slabs, curb) = walk.partition(|v| v.p.curb());
                curb.emit(PavingKind::Curb, Profile::walk_height, &mut emit);
                slabs.emit(PavingKind::Sidewalk, Profile::walk_height, &mut emit);
            }
        });
    }
}
