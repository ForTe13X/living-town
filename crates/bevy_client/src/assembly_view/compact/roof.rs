//! Continuous pitched surfaces built over the signed compact-house floor masks.

use super::{Batch, Point, ResidentialRoof, RoofBounds, RoofForm, RoofFrame, Surface, Tint, color};
use bevy::prelude::*;

const OVERHANG: f32 = 0.23;
const FASCIA: f32 = 0.10;
const RIDGE_HALF: f32 = 0.095;
const EPSILON: f32 = 0.000_01;

pub(super) struct RoofTile<'a> {
    pub(super) frame: &'a RoofFrame,
    pub(super) spec: ResidentialRoof,
    pub(super) point: Point,
    pub(super) base: Vec3,
    pub(super) cap_bounds: RoofBounds,
    pub(super) wall: f32,
    pub(super) wall_tint: Tint,
    pub(super) wall_finish: Surface,
    pub(super) outer: [bool; 4],
    pub(super) lower: bool,
    pub(super) overhang: bool,
    pub(super) chimney: bool,
}

impl RoofTile<'_> {
    pub(super) fn draw(self, batch: &mut Batch) {
        let (a, b) = self.frame.local(self.point);
        let field = Field::new(
            self.cap_bounds,
            Vec2::new(a as f32, b as f32),
            self.spec,
            self.lower,
        );
        let plain = PatchRect::TILE;
        let rim = if self.overhang {
            plain.extend(self.outer)
        } else {
            plain
        };
        let tint = color(self.spec.tint, if self.lower { 0.91 } else { 1.0 });
        let trim = color(self.spec.trim, 1.0);
        let at = |p: Vec2| self.world(p, field.height(p));
        if self.chimney && !self.lower {
            super::super::chimney_stack(batch, at(Vec2::ZERO), self.spec.pitch);
        }

        field.patches(rim, |face, patch| {
            surface(batch, patch, at, tint, self.spec.cover, false);
            for (start, end) in patch.edges() {
                let [a, b] = [at(start), at(end)];
                if rim.side(start, end).is_some_and(|edge| self.outer[edge]) {
                    batch.face([a, a - FASCIA * Vec3::Y, b - FASCIA * Vec3::Y, b], trim);
                }
                if !self.lower && field.seam(face, start, end) {
                    self.cap_joint(batch, &field, start, end, tint);
                }
            }
        });

        if self.outer.into_iter().any(|shown| shown) {
            field.patches(plain, |_, patch| {
                for (start, end) in patch.edges() {
                    if plain.side(start, end).is_some_and(|edge| self.outer[edge]) {
                        let [a, b] = [at(start), at(end)];
                        let below = |p| self.world(p, 0.0);
                        batch.surface_face(
                            [a, below(start), below(end), b],
                            self.wall_tint,
                            self.wall_finish,
                        );
                    }
                }
            });
        }

        for band in rim.soffits() {
            if band.has_area() {
                field.patches(band, |_, patch| {
                    surface(
                        batch,
                        patch,
                        |p| at(p) - FASCIA * Vec3::Y,
                        color(self.spec.trim, 0.88),
                        self.wall_finish,
                        true,
                    );
                });
            }
        }
    }

    fn world(&self, p: Vec2, y: f32) -> Vec3 {
        let [ax, az] = self.frame.across;
        let [bx, bz] = self.frame.depth;
        self.base
            + Vec3::new(
                ax as f32 * p.x + bx as f32 * p.y,
                self.wall + y,
                az as f32 * p.x + bz as f32 * p.y,
            )
    }

    fn cap_joint(&self, batch: &mut Batch, field: &Field, a: Vec2, b: Vec2, tint: Tint) {
        let lateral = (b - a).perp().normalize_or_zero() * RIDGE_HALF;
        let crest = |p| self.world(p, field.height(p) + 0.040);
        let apron = |p: Vec2| {
            let p = p.clamp(field.outer.min, field.outer.max);
            self.world(p, field.height(p) + 0.012)
        };
        for sign in [-1.0, 1.0] {
            let mut panel = [
                crest(a),
                crest(b),
                apron(b + sign * lateral),
                apron(a + sign * lateral),
            ];
            if (panel[1] - panel[0]).cross(panel[2] - panel[0]).y < 0.0 {
                panel.swap(1, 3);
            }
            batch.surface_face(panel, tint, self.spec.cover);
        }
    }
}

fn surface(
    batch: &mut Batch,
    patch: Polygon,
    world: impl Fn(Vec2) -> Vec3,
    tint: Tint,
    cover: Surface,
    underside: bool,
) {
    let corners = patch.vertices();
    if let [a, b, c, d] = corners
        && (b - a).perp_dot(c - a).abs() > EPSILON
    {
        let order = if underside {
            [*a, *d, *c, *b]
        } else {
            [*a, *b, *c, *d]
        };
        batch.surface_face(order.map(world), tint, cover);
        return;
    }
    for triple in corners[1..].windows(2) {
        let [a, mut b, mut c] = [corners[0], triple[0], triple[1]];
        if (b - a).perp_dot(c - a).abs() <= EPSILON {
            continue;
        }
        if underside {
            std::mem::swap(&mut b, &mut c);
        }
        batch.surface_face([a, b, c, c].map(&world), tint, cover);
    }
}

#[derive(Clone, Copy)]
struct PatchRect {
    min: Vec2,
    max: Vec2,
}

impl PatchRect {
    const TILE: Self = Self {
        min: Vec2::splat(-0.5),
        max: Vec2::splat(0.5),
    };

    fn extend(self, [north, east, south, west]: [bool; 4]) -> Self {
        Self {
            min: self.min - OVERHANG * Vec2::new(u8::from(west) as f32, u8::from(north) as f32),
            max: self.max + OVERHANG * Vec2::new(u8::from(east) as f32, u8::from(south) as f32),
        }
    }

    fn side(self, a: Vec2, b: Vec2) -> Option<usize> {
        let same =
            |x: f32, y: f32, edge: f32| (x - edge).abs() <= EPSILON && (y - edge).abs() <= EPSILON;
        [
            same(a.y, b.y, self.min.y),
            same(a.x, b.x, self.max.x),
            same(a.y, b.y, self.max.y),
            same(a.x, b.x, self.min.x),
        ]
        .into_iter()
        .position(|on| on)
    }

    fn has_area(self) -> bool {
        self.min.x < self.max.x && self.min.y < self.max.y
    }

    fn soffits(self) -> [Self; 4] {
        let tile = Self::TILE;
        [
            Self {
                min: self.min,
                max: Vec2::new(self.max.x, tile.min.y),
            },
            Self {
                min: Vec2::new(tile.max.x, tile.min.y),
                max: Vec2::new(self.max.x, tile.max.y),
            },
            Self {
                min: Vec2::new(self.min.x, tile.max.y),
                max: self.max,
            },
            Self {
                min: Vec2::new(self.min.x, tile.min.y),
                max: Vec2::new(tile.min.x, tile.max.y),
            },
        ]
    }
}

#[derive(Clone, Copy)]
struct Polygon {
    points: [Vec2; 12],
    length: usize,
}

impl Polygon {
    fn rect(rect: PatchRect) -> Self {
        let mut patch = Self {
            points: [Vec2::ZERO; 12],
            length: 4,
        };
        patch.points[..4].copy_from_slice(&[
            rect.min,
            Vec2::new(rect.min.x, rect.max.y),
            rect.max,
            Vec2::new(rect.max.x, rect.min.y),
        ]);
        patch
    }

    fn vertices(&self) -> &[Vec2] {
        &self.points[..self.length]
    }

    fn edges(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        let corners = self.vertices();
        corners
            .iter()
            .copied()
            .zip(corners.iter().copied().cycle().skip(1))
    }

    fn push(&mut self, p: Vec2) {
        if self
            .vertices()
            .last()
            .is_none_or(|q| q.distance_squared(p) > EPSILON * EPSILON)
        {
            self.points[self.length] = p;
            self.length += 1;
        }
    }

    fn clip(self, signed: impl Fn(Vec2) -> f32) -> Self {
        let mut patch = Self { length: 0, ..self };
        for (a, b) in self.edges() {
            let (da, db) = (signed(a), signed(b));
            if (da < 0.0) != (db < 0.0) {
                patch.push(a.lerp(b, da / (da - db)));
            }
            if db >= 0.0 {
                patch.push(b);
            }
        }
        if patch.length > 1
            && patch.points[0].distance_squared(patch.points[patch.length - 1]) <= EPSILON * EPSILON
        {
            patch.length -= 1;
        }
        patch
    }
}

#[derive(Clone, Copy)]
struct Plane {
    slope: Vec2,
    base: f32,
}

impl Plane {
    fn height(self, p: Vec2) -> f32 {
        self.slope.dot(p) + self.base
    }
}

struct Field {
    planes: [Plane; 5],
    count: usize,
    floor: Option<f32>,
    outer: PatchRect,
}

impl Field {
    fn new(bounds: RoofBounds, tile: Vec2, roof: ResidentialRoof, lower: bool) -> Self {
        let min = Vec2::new(bounds.a_min, bounds.b_min) - tile;
        let max = Vec2::new(bounds.a_max, bounds.b_max) - tile;
        let pitch = if lower { 0.046 } else { roof.pitch };
        let eave = if lower { 0.32 } else { 0.19 };
        let plane = |slope: Vec2, offset| Plane {
            slope: pitch * slope,
            base: eave + pitch * offset,
        };
        Self {
            planes: [
                plane(Vec2::X, -min.x),
                plane(Vec2::NEG_X, max.x),
                plane(Vec2::Y, -min.y),
                plane(Vec2::NEG_Y, max.y),
                plane(Vec2::ZERO, 0.0),
            ],
            count: if lower {
                5
            } else if roof.form == RoofForm::Hip {
                4
            } else {
                2
            },
            floor: lower.then_some(0.10),
            outer: PatchRect {
                min: min - Vec2::splat(OVERHANG),
                max: max + Vec2::splat(OVERHANG),
            },
        }
    }

    fn height(&self, p: Vec2) -> f32 {
        self.planes[..self.count]
            .iter()
            .map(|plane| plane.height(p))
            .fold(f32::INFINITY, f32::min)
            .max(self.floor.unwrap_or(f32::NEG_INFINITY))
    }

    fn patches(&self, rect: PatchRect, mut draw: impl FnMut(usize, Polygon)) {
        let tile = Polygon::rect(rect);
        for (i, plane) in self.planes[..self.count].iter().enumerate() {
            let mut patch = tile;
            for (j, other) in self.planes[..self.count].iter().enumerate() {
                if i != j {
                    patch = patch.clip(|p| other.height(p) - plane.height(p));
                }
                if patch.length < 3 {
                    break;
                }
            }
            if patch.length < 3 {
                continue;
            }
            if let Some(floor) = self.floor {
                let low = patch.clip(|p| floor - plane.height(p));
                patch = patch.clip(|p| plane.height(p) - floor);
                if low.length >= 3 {
                    draw(i, low);
                }
            }
            if patch.length >= 3 {
                draw(i, patch);
            }
        }
    }

    fn seam(&self, plane: usize, a: Vec2, b: Vec2) -> bool {
        let source = self.planes[plane];
        self.planes[plane + 1..self.count].iter().any(|other| {
            let on = |p| (source.height(p) - other.height(p)).abs() <= EPSILON;
            on(a) && on(b)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roof(form: RoofForm) -> ResidentialRoof {
        ResidentialRoof {
            form,
            pitch: 0.35,
            cover: Surface::Slate,
            tint: [0.52, 0.36, 0.26],
            trim: [0.72, 0.70, 0.60],
        }
    }

    #[test]
    fn roof_planes_cover_signed_tiles_without_overlap() {
        let bounds = RoofBounds {
            a_min: -29.5,
            a_max: -20.5,
            b_min: -36.5,
            b_max: -13.5,
        };
        for (lower, form) in [
            (false, RoofForm::Hip),
            (false, RoofForm::StreetGable),
            (true, RoofForm::SideGable),
        ] {
            for y in -39..=-11 {
                for x in -32..=-18 {
                    let point = Vec2::new(x as f32, y as f32);
                    let field = Field::new(bounds, point, roof(form), lower);
                    let right = Field::new(bounds, point + Vec2::X, roof(form), lower);
                    let next = Field::new(bounds, point + Vec2::Y, roof(form), lower);
                    for lateral in [-0.5, -0.25, 0.0, 0.25, 0.5] {
                        let a = field.height(Vec2::new(0.5, lateral));
                        let b = right.height(Vec2::new(-0.5, lateral));
                        let c = field.height(Vec2::new(lateral, 0.5));
                        let d = next.height(Vec2::new(lateral, -0.5));
                        assert!((a - b).abs() < EPSILON && (c - d).abs() < EPSILON);
                    }
                    let mut covered = 0.0;
                    field.patches(PatchRect::TILE, |_, patch| {
                        let area = patch.edges().map(|(a, b)| a.perp_dot(b)).sum::<f32>() * -0.5;
                        assert!(area >= -EPSILON);
                        covered += area;
                    });
                    assert!(
                        (covered - 1.0).abs() < EPSILON,
                        "{form:?} at {x},{y}: {covered}"
                    );
                }
            }
        }
    }

    #[test]
    fn split_roof_and_soffit_have_their_own_normal_directions() {
        let bounds = RoofBounds {
            a_min: -0.5,
            a_max: 4.5,
            b_min: -0.5,
            b_max: 7.5,
        };
        let field = Field::new(bounds, Vec2::ZERO, roof(RoofForm::Hip), false);
        let rim = PatchRect::TILE.extend([true, false, false, true]);
        let place = |p: Vec2| Vec3::new(p.x, field.height(p), p.y);
        let mut top = Batch::default();
        let mut underside = Batch::default();
        field.patches(rim, |_, patch| {
            surface(&mut top, patch, place, [1.0; 4], Surface::Slate, false);
            surface(
                &mut underside,
                patch,
                place,
                [1.0; 4],
                Surface::Siding,
                true,
            );
        });
        assert!(top.surface_quads.len() > 1);
        assert_eq!(top.positions.len(), underside.positions.len());
        assert!(top.normals.iter().all(|p| p[1] > 0.8));
        assert!(underside.normals.iter().all(|p| p[1] < -0.8));
    }

    #[test]
    fn hip_ridge_and_gable_peak_span_the_supported_plate() {
        let bounds = RoofBounds {
            a_min: -3.5,
            a_max: 3.5,
            b_min: -6.5,
            b_max: 6.5,
        };
        let center = Vec2::ZERO;
        let hip = Field::new(bounds, center, roof(RoofForm::Hip), false);
        let gable = Field::new(bounds, center, roof(RoofForm::StreetGable), false);
        assert!((hip.height(center) - gable.height(center)).abs() < EPSILON);
        assert!((hip.height(Vec2::Y * 3.0) - hip.height(center)).abs() < EPSILON);
        assert!((hip.height(Vec2::Y * 6.5) - 0.19).abs() < EPSILON);
        assert!((gable.height(Vec2::Y * 6.5) - gable.height(center)).abs() < EPSILON);
        assert!((hip.height(Vec2::X * 3.5) - 0.19).abs() < EPSILON);
    }
}
