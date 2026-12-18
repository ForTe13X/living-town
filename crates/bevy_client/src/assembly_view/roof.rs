//! Roof profile, chimney stacks, rooftop exhausts, and flat parapets.
use super::*;

pub(super) struct RoofProfile<'a> {
    pub(super) cover: Surface,
    pub(super) plant_anchor: Point,
    pub(super) wall_finish: Surface,
    pub(super) chimney: Option<Point>,
    pub(super) ridge: f32,
    pub(super) half_span: f32,
    pub(super) eave: f32,
    pub(super) pitch: f32,
    pub(super) wall_top: f32,
    pub(super) wall_tint: Tint,
    pub(super) roof_tint: [f32; 3],
    pub(super) style: &'a Style,
}

impl<'a> RoofProfile<'a> {
    pub(super) fn from_plan(
        plan: &BuildingPlan,
        kit: &'a Kit,
        facade: Option<&RegionalFacade>,
    ) -> Self {
        let min = plan
            .tiles
            .iter()
            .map(|point| point.x)
            .min()
            .unwrap_or(plan.door.x);
        let max = plan
            .tiles
            .iter()
            .map(|point| point.x)
            .max()
            .unwrap_or(plan.door.x);
        let wall = kit.style(Role::Wall);
        let style = kit.style(Role::Roof);
        let wall_top = facade.map_or(wall.size[1], RegionalFacade::wall_top);
        let (pitch, roof_tint, wall_tint) =
            facade.map_or((0.25, style.color, color(wall.color, 0.82)), |facade| {
                let (pitch, shade) = match facade.kind {
                    BuildingKind::House => (0.40, [0.34, 0.33, 0.32]),
                    BuildingKind::Workshop => (0.24, [0.48, 0.51, 0.51]),
                    _ => (0.0, [0.38, 0.39, 0.37]),
                };
                let tint = std::array::from_fn(|i| style.color[i] * 0.55 + shade[i] * 0.45);
                (pitch, tint, color(facade.skin, 0.82))
            });
        Self {
            cover: if plan.kind == BuildingKind::Workshop {
                Surface::Sheet
            } else if (plan.id.x ^ plan.id.y) & 1 == 0 {
                Surface::Slate
            } else {
                Surface::RoofTile
            },
            wall_finish: facade.map_or(Surface::Concrete, |f| f.finish),
            plant_anchor: plan.id,
            chimney: if plan.kind == BuildingKind::House {
                chimney_tile(plan.tiles.iter().copied(), plan.id)
            } else {
                None
            },
            ridge: (min + max) as f32 * 0.5,
            half_span: (max - min + 1) as f32 * 0.5,
            eave: if pitch == 0.0 {
                wall_top
            } else {
                wall_top + style.size[1] * 0.72
            },
            pitch,
            wall_top,
            wall_tint,
            roof_tint,
            style,
        }
    }

    pub(super) fn height(&self, x: f32) -> f32 {
        self.eave + (self.half_span - (x - self.ridge).abs()) * self.pitch
    }

    pub(super) fn tile(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        outer: [bool; 4],
        lod: Lod,
    ) {
        if self.pitch == 0.0 {
            self.flat_tile(batch, point, base, outer, lod);
            return;
        }
        let [north, east, south, west] = outer;
        let eave = 0.12;
        let x0: f32 = if west { -0.5 - eave } else { -0.5 };
        let x1: f32 = if east { 0.5 + eave } else { 0.5 };
        let z0: f32 = if north { -0.5 - eave } else { -0.5 };
        let z1: f32 = if south { 0.5 + eave } else { 0.5 };
        let tile_x = point.x as f32;
        let at = |x, z| base + Vec3::new(x, self.height(tile_x + x), z);
        let middle = (self.ridge - tile_x).clamp(x0, x1);
        let panel = color(
            self.roof_tint,
            if (point.x + point.y) & 1 == 0 {
                1.0
            } else {
                0.95
            },
        );
        if self.chimney == Some(point) {
            chimney_stack(batch, at(0., 0.), self.pitch);
        }
        for [left, right] in [[x0, middle], [middle, x1]] {
            if left < right {
                let corners = [at(left, z0), at(left, z1), at(right, z1), at(right, z0)];
                batch.surface_face(corners, panel, self.cover);
                let fascia = color(self.style.accent, 0.76);
                for (edge, start, end) in [(north, 3, 0), (south, 1, 2)] {
                    if edge {
                        let a = corners[start];
                        let b = corners[end];
                        let inset = Vec3::Y * self.style.size[1];
                        batch.face([a, a - inset, b - inset, b], fascia);

                        let z = if north && start == 3 { -0.499 } else { 0.499 };
                        let a = at((a.x - base.x).clamp(-0.5, 0.5), z);
                        let b = at((b.x - base.x).clamp(-0.5, 0.5), z);
                        let bottom = |p: Vec3| Vec3::new(p.x, base.y + self.wall_top - 0.02, p.z);
                        batch.surface_face(
                            [a, bottom(a), bottom(b), b],
                            self.wall_tint,
                            self.wall_finish,
                        );
                    }
                }
            }
        }
        for (edge, x, front, rear) in [(west, x0, z0, z1), (east, x1, z1, z0)] {
            if edge {
                let a = at(x, front);
                let b = at(x, rear);
                let inset = Vec3::Y * self.style.size[1];
                let trim = color(self.style.accent, 0.84);
                batch.face([a, a - inset, b - inset, b], trim);
                if self.cover != Surface::Sheet && lod != Lod::Far {
                    let end = x.signum();
                    let g = (a + b) * 0.5 - Vec3::Y * 0.055 + Vec3::X * end * 0.038;
                    batch.surface_box(
                        g,
                        Vec3::new(0.11, 0.081, (front - rear).abs()),
                        trim,
                        Surface::Slate,
                    );
                    if south {
                        let top = g.y - base.y;
                        let down = g + Vec3::new(-end * 0.10, -top * 0.5, 0.32);
                        batch.surface_box(
                            down + Vec3::Y * 0.10,
                            Vec3::new(0.067, top - 0.20, 0.072),
                            trim,
                            Surface::Slate,
                        );
                        batch.surface_box(
                            down + Vec3::new(end * 0.045, top * 0.5 - 0.027, 0.),
                            Vec3::new(0.14, 0.06, 0.072),
                            trim,
                            Surface::Slate,
                        );
                    }
                }
            }
        }

        let ridge_offset = self.ridge - tile_x;
        if self.cover != Surface::Sheet
            && lod != Lod::Far
            && (-0.5..0.5).contains(&ridge_offset)
            && self.height(self.ridge) - self.wall_top > 0.88
        {
            for (side, edge) in [(0, north), (2, south)] {
                if !edge {
                    continue;
                }
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                let sill = self.height(self.ridge) - 0.95;
                let face = FacadeFace {
                    base: base + Vec3::new(ridge_offset, sill, 0.),
                    rotation,
                };
                let dark = color([0.22, 0.24, 0.23], 1.);
                let trim = mix_color(self.style.accent, [0.75, 0.72, 0.66], 0.72);
                face.panel(
                    batch,
                    Vec3::new(0., 0.20, -0.503),
                    Vec2::new(0.66, 0.40),
                    dark,
                );
                for x in [-0.32, 0.32] {
                    batch.surface_oriented_box(
                        face.base + rotation * Vec3::new(x, 0.20, -0.52),
                        Vec3::new(0.044, 0.43, 0.071),
                        rotation,
                        trim,
                        Surface::Slate,
                    );
                }
                for y in [0., 0.40] {
                    batch.surface_oriented_box(
                        face.base + rotation * Vec3::new(0., y, -0.52),
                        Vec3::new(0.71, 0.038, 0.08),
                        rotation,
                        trim,
                        Surface::Slate,
                    );
                }
                for blade in 1..5 {
                    let y = 0.077 * blade as f32;
                    batch.surface_oriented_box(
                        face.base + rotation * Vec3::new(0., y, -0.516),
                        Vec3::new(0.60, 0.037, 0.072),
                        rotation * Quat::from_rotation_x(-0.40),
                        trim,
                        Surface::Slate,
                    );
                }
            }
        }
    }

    pub(super) fn flat_tile(
        &self,
        batch: &mut Batch,
        point: Point,
        base: Vec3,
        outer: [bool; 4],
        lod: Lod,
    ) {
        self.flat_tile_at(batch, point, base + Vec3::Y * self.eave, outer, lod);
    }

    pub(super) fn flat_tile_at(
        &self,
        batch: &mut Batch,
        point: Point,
        deck: Vec3,
        outer: [bool; 4],
        lod: Lod,
    ) {
        batch.surface_top(deck, Vec2::ONE, color(self.roof_tint, 0.92), Surface::Felt);
        let cap = color(self.style.accent, 0.88);
        for (side, edge) in outer.into_iter().enumerate() {
            if edge {
                let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
                batch.surface_oriented_box(
                    deck + rotation * Vec3::new(0.0, 0.125, -0.445),
                    Vec3::new(1.0, 0.25, 0.11),
                    rotation,
                    cap,
                    Surface::Slate,
                );
            }
        }
        if lod == Lod::Near
            && !outer.into_iter().any(|edge| edge)
            && (point.x - self.plant_anchor.x).rem_euclid(9) == 2
            && (point.y - self.plant_anchor.y).rem_euclid(8) == 3
        {
            rooftop_exhaust(batch, deck, self.style);
        }
    }
}

/// Choose one tile on the real roof plate. The setback is measured from its
/// bounds, independent of chunk iteration order and world coordinate sign.
pub(in crate::assembly_view) fn chimney_tile(
    tiles: impl Iterator<Item = Point> + Clone,
    id: Point,
) -> Option<Point> {
    let key = visual_sample(0x51bca, id);
    if key.is_multiple_of(5) {
        return None;
    }
    let first = tiles.clone().next()?;
    let (lo, hi) = tiles.clone().fold((first, first), |(lo, hi), p| {
        (
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    });
    if hi.x - lo.x < 3 || hi.y - lo.y < 3 {
        return None;
    }
    let target = Point::new(
        lo.x + (hi.x - lo.x) / 2 + if key & 1 == 0 { 1 } else { -1 },
        if key & 2 == 0 { lo.y + 2 } else { hi.y - 2 },
    );
    tiles.min_by_key(|p| ((p.x - target.x).abs() + (p.y - target.y).abs(), p.x, p.y))
}

pub(in crate::assembly_view) fn chimney_stack(batch: &mut Batch, roof: Vec3, pitch: f32) {
    let mortar = color([0.69, 0.65, 0.56], 1.);
    let brick = color([0.60, 0.36, 0.26], 1.);
    let metal = color([0.36, 0.40, 0.40], 1.);
    // The low end of the flashing intersects both faces on a pitched ridge.
    let foot = roof - Vec3::Y * (0.30 * pitch);
    batch.surface_box(
        foot + Vec3::Y * 0.11,
        Vec3::new(0.66, 0.22, 0.58),
        metal,
        Surface::Sheet,
    );
    for side in 0..4 {
        let rot = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let (w, z) = if side % 2 == 0 {
            (0.52, 0.22)
        } else {
            (0.44, 0.26)
        };
        let at = |x, y| foot + rot * Vec3::new(x, y, -z);
        batch.surface_face(
            [
                at(w / 2., 0.14),
                at(-w / 2., 0.14),
                at(-w / 2., 1.07),
                at(w / 2., 1.07),
            ],
            brick,
            Surface::Brick,
        );
    }
    batch.surface_box(
        foot + Vec3::Y * 1.095,
        Vec3::new(0.58, 0.08, 0.51),
        mortar,
        Surface::Slate,
    );
    let pot = color([0.62, 0.35, 0.24], 1.);
    let dark = color([0.17, 0.16, 0.15], 0.73);
    let center = foot + Vec3::Y * 1.13;
    for n in 0..12 {
        let ring = |radius: f32, up: f32, vertex: i32| {
            let a = vertex as f32 * std::f32::consts::TAU / 12.;
            center + Vec3::new(a.cos() * radius, up, a.sin() * radius)
        };
        let p = |r, h| ring(r, h, n);
        let q = |r, h| ring(r, h, n + 1);
        batch.face(
            [q(0.135, 0.), p(0.135, 0.), p(0.14, 0.21), q(0.14, 0.21)],
            pot,
        );
        batch.face(
            [q(0.14, 0.21), p(0.14, 0.21), p(0.10, 0.21), q(0.10, 0.21)],
            pot,
        );
        batch.face(
            [p(0.10, 0.21), p(0.10, 0.), q(0.10, 0.), q(0.10, 0.21)],
            dark,
        );
    }
}

/// A flashed curb, four open vent faces and a weather cap.
fn rooftop_exhaust(batch: &mut Batch, deck: Vec3, style: &Style) {
    let zinc = mix_color(style.color, [0.57, 0.60, 0.59], 0.83);
    let dark = color([0.22, 0.26, 0.26], 0.75);
    let at = |x, y, z| deck + Vec3::new(x, y, z);
    batch.surface_box(
        at(0., 0.022, 0.),
        Vec3::new(0.83, 0.044, 0.75),
        zinc,
        Surface::Sheet,
    );
    batch.surface_box(
        at(0., 0.15, 0.),
        Vec3::new(0.58, 0.25, 0.50),
        zinc,
        Surface::Sheet,
    );
    batch.surface_box(
        at(0., 0.40, 0.),
        Vec3::new(0.56, 0.30, 0.48),
        dark,
        Surface::Slate,
    );
    for y in [0.30, 0.37, 0.44, 0.51] {
        batch.surface_box(
            at(0., y, 0.),
            Vec3::new(0.62, 0.024, 0.54),
            zinc,
            Surface::Sheet,
        );
    }
    batch.surface_box(
        at(0., 0.565, 0.),
        Vec3::new(0.74, 0.075, 0.66),
        zinc,
        Surface::Sheet,
    );
}

pub(super) fn low_wall(batch: &mut Batch, base: Vec3, outer: [bool; 4], style: &Style) {
    let wall_tint = color(style.color, 0.88);
    let poche_cap = color([0.17, 0.18, 0.20], 1.0);
    let skirt_tint = color([0.64, 0.49, 0.33], 1.0);
    // Full-cell floor seal beneath slimmed cutaway walls (0 foundation gaps).
    batch.surface_box(
        base + Vec3::Y * 0.018,
        Vec3::new(1.0, 0.036, 1.0),
        color(style.color, 0.62),
        Surface::Concrete,
    );
    if !outer.into_iter().any(|edge| edge) {
        batch.surface_box(
            base + Vec3::Y * 0.36,
            Vec3::new(1.0, 0.72, 0.11),
            wall_tint,
            Surface::Slate,
        );
        batch.surface_box(
            base + Vec3::Y * 0.052,
            Vec3::new(1.0, 0.105, 0.128),
            skirt_tint,
            Surface::Oak,
        );
        batch.surface_box(
            base + Vec3::Y * 0.741,
            Vec3::new(1.0, 0.042, 0.124),
            poche_cap,
            Surface::Concrete,
        );
        return;
    }
    for (side, edge) in outer.into_iter().enumerate() {
        if edge {
            let rotation = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
            let width = if side % 2 == 0 { 1.0 } else { 0.98 };
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, 0.36, -0.40),
                Vec3::new(width, 0.72, 0.20),
                rotation,
                wall_tint,
                Surface::Slate,
            );
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, 0.052, -0.292),
                Vec3::new(width, 0.105, 0.018),
                rotation,
                skirt_tint,
                Surface::Oak,
            );
            batch.surface_oriented_box(
                base + rotation * Vec3::new(0.0, 0.741, -0.40),
                Vec3::new(width, 0.042, 0.216),
                rotation,
                poche_cap,
                Surface::Concrete,
            );
        }
    }
}
