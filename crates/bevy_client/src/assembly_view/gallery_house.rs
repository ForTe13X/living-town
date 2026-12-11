//! Street and courtyard construction for the three flats above a working shop.
use super::*;

#[path = "gallery_house/furnishings.rs"]
mod furnishings;
#[path = "gallery_house/rooms.rs"]
mod rooms;
pub(super) use rooms::{doorway_glimpse, interior};

#[derive(Clone, Copy)]
pub(super) struct Finish {
    pub(super) brick: Tint,
    stone: Tint,
    paint: Tint,
    metal: Tint,
    glass: Tint,
    doors: [Tint; 3],
}

pub(super) struct GalleryHouse {
    pub(super) finish: Finish,
    door: Point,
    windows: HashSet<(Point, usize)>,
    hall_windows: HashSet<(Point, usize)>,
    vents: HashSet<Point>,
}

struct Face<'a> {
    mesh: &'a mut Batch,
    at: Vec3,
    turn: Quat,
}

impl Face<'_> {
    fn block(&mut self, at: [f32; 3], size: [f32; 3], tint: Tint) {
        self.mesh.oriented_box(
            self.at + self.turn * Vec3::from(at),
            Vec3::from(size),
            self.turn,
            tint,
        );
    }
}

impl GalleryHouse {
    pub(super) fn new(plan: &BuildingPlan, seed: u64) -> Option<Self> {
        if plan.kind != BuildingKind::Shop || plan.dwellings.len() != 3 {
            return None;
        }
        let floor = plan.resolved_storeys.as_ref()?.floor(1)?;
        // The gallery shell models three flats on the same landing.
        if plan.dwellings.iter().any(|u| u.entrance.level != 1)
            && plan
                .resolved_storeys
                .as_ref()?
                .upper_home
                .values()
                .flatten()
                .any(|r| r.frontage.is_some())
        {
            return None;
        }
        let phase = (visual_sample(seed, plan.id) % 3) as usize;
        let tones = [[0.22, 0.46, 0.44], [0.66, 0.29, 0.18], [0.26, 0.39, 0.56]];
        let finish = Finish {
            brick: color(
                [[0.65, 0.36, 0.27], [0.62, 0.51, 0.37], [0.52, 0.33, 0.28]][phase],
                1.0,
            ),
            paint: color(tones[phase], 1.0),
            stone: color([0.87, 0.83, 0.70], 1.0),
            metal: color([0.23, 0.29, 0.28], 1.0),
            glass: color([0.46, 0.62, 0.65], 1.0),
            doors: std::array::from_fn(|i| color(tones[(phase + i) % 3], 1.0)),
        };
        let mut windows = HashSet::new();
        for cell in floor.cells.iter().filter(|c| c.kind == FloorCellKind::Wall) {
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                let outside = Point::new(cell.point.x + dx, cell.point.y + dy);
                let inside = Point::new(cell.point.x - dx, cell.point.y - dy);
                let along = if dx == 0 {
                    cell.point.x - plan.door.x
                } else {
                    cell.point.y - plan.door.y
                };
                if along.rem_euclid(4) < 2
                    && floor.cell(outside).is_none()
                    && matches!(
                        floor.cell(inside),
                        Some(FloorCellKind::Room(
                            RoomKind::Living | RoomKind::Rest | RoomKind::Kitchen
                        ))
                    )
                {
                    windows.insert((cell.point, side));
                }
            }
        }
        let mut hall_windows = HashSet::new();
        for edge in &floor.edges {
            if edge.kind != worldgen::storeys::FloorEdgeKind::Window {
                continue;
            }
            let (p, q) = if floor.cell(edge.a).is_some() {
                (edge.a, edge.b)
            } else {
                (edge.b, edge.a)
            };
            if floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation))
                && floor.cell(q).is_none()
                && let Some(side) = SIDES
                    .iter()
                    .position(|&(dx, dy)| p.x + dx == q.x && p.y + dy == q.y)
            {
                hall_windows.insert((p, side));
            }
        }
        let vents = floor
            .props
            .iter()
            .filter(|slot| {
                slot.role == PropRole::Counter
                    && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Kitchen))
            })
            .map(|slot| slot.point)
            .collect();
        Some(Self {
            finish,
            door: plan.door,
            windows,
            hall_windows,
            vents,
        })
    }

    pub(super) fn upper_bay(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        point: Point,
        side: usize,
        height: f32,
        lod: Lod,
    ) {
        let f = self.finish;
        if self.hall_windows.contains(&(point, side)) {
            self.hall_sash(batch, face.base + Vec3::Y * height, side, true);
            return;
        }
        face.wall_finish(batch, height, height * 2.0, f.brick, super::Surface::Brick);
        let mut b = Face {
            mesh: batch,
            at: face.base + Vec3::Y * height,
            turn: face.rotation,
        };
        b.block([0., 0.11, -0.515], [1., 0.22, 0.16], f.stone);
        b.block([0., height - 0.12, -0.55], [1., 0.14, 0.24], f.stone);
        b.block([0., height - 0.23, -0.52], [1., 0.075, 0.16], f.metal);
        let axis = if side.is_multiple_of(2) {
            point.x - self.door.x
        } else {
            point.y - self.door.y
        };
        if self.windows.contains(&(point, side)) {
            b.block([0., 1.42, -0.526], [0.91, 1.62, 0.11], f.stone);
            b.block([0., 1.42, -0.585], [0.76, 1.46, 0.045], f.metal);
            for (y, h) in [(1.05, 0.61), (1.74, 0.64)] {
                b.block([0., y, -0.612], [0.65, h, 0.023], f.glass);
            }
            b.block([0., 0.61, -0.59], [0.98, 0.105, 0.29], f.stone);
            if lod != Lod::Far {
                b.block([0., 1.75, -0.632], [0.033, 0.65, 0.033], f.stone);
                b.block([0., 2.28, -0.53], [0.99, 0.145, 0.17], f.brick);
            }
        } else if axis.rem_euclid(4) == 2 {
            b.block([0., 1.47, -0.52], [0.25, 2.50, 0.14], f.brick);
            b.block([0., 2.55, -0.57], [0.37, 0.15, 0.21], f.stone);
        }
        if lod == Lod::Near {
            for i in 0..12 {
                let y = 0.33 + i as f32 * 0.19;
                if self.windows.contains(&(point, side)) && (0.54..2.37).contains(&y) {
                    continue;
                }
                let mortar = color([0.70, 0.56, 0.46], 1.0);
                face.panel(
                    b.mesh,
                    Vec3::new(0., height + y, -0.502),
                    Vec2::new(1., 0.012),
                    mortar,
                );
                for x in if i % 2 == 0 {
                    [-0.25, 0.25]
                } else {
                    [-0.49, 0.01]
                } {
                    face.panel(
                        b.mesh,
                        Vec3::new(x, height + y + 0.094, -0.503),
                        Vec2::new(0.012, 0.18),
                        mortar,
                    );
                }
            }
        }
    }

    fn hall_sash(&self, mesh: &mut Batch, at: Vec3, side: usize, tall: bool) {
        let mut b = Face {
            mesh,
            at,
            turn: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
        };
        let f = self.finish;
        let sill = if tall { 0.84 } else { 0.40 };
        b.block([0., sill * 0.5, -0.46], [1., sill, 0.08], f.brick);
        b.block([0., sill, -0.47], [1., 0.09, 0.21], f.stone);
        if tall {
            for x in [-0.47, 0.47] {
                b.block([x, 1.52, -0.46], [0.06, 1.31, 0.10], f.metal);
            }
            b.block([0., 1.89, -0.46], [0.96, 0.045, 0.085], f.metal);
            b.block([0., 2.03, -0.46], [0.037, 0.26, 0.078], f.metal);
            b.block([0., 2.18, -0.46], [1., 0.12, 0.14], f.stone);
            b.block([0., 2.56, -0.46], [1., 0.64, 0.09], f.brick);
        }
    }

    pub(super) fn shopfront(
        &self,
        batch: &mut Batch,
        face: &FacadeFace,
        point: Point,
        height: f32,
        door: bool,
        canvas: bool,
    ) {
        let mut b = Face {
            mesh: batch,
            at: face.base,
            turn: face.rotation,
        };
        let f = self.finish;
        let dx = point.x - self.door.x;
        let glass = color([0.35, 0.52, 0.55], 1.05);
        if !door {
            b.block([0., 0.28, -0.515], [1., 0.55, 0.14], f.paint);
            b.block([0., 1.36, -0.525], [1., 1.62, 0.11], f.metal);
            b.block([0., 1.37, -0.59], [0.90, 1.27, 0.031], glass);
            b.block([0., 2.05, -0.59], [0.90, 0.14, 0.031], f.glass);
            b.block([0., 0.59, -0.6], [1., 0.11, 0.28], f.stone);
            if dx.rem_euclid(4) == 2 {
                b.block([0., 1.28, -0.58], [0.19, 2.55, 0.28], f.paint);
            }
        }
        // The shop entrance gets a recessed gap in the canvas and its own projecting hood.
        b.block([0., height - 0.31, -0.57], [1., 0.42, 0.24], f.paint);
        for y in [height - 0.51, height - 0.085] {
            b.block([0., y, -0.64], [1., 0.06, 0.18], f.stone);
        }
        if !canvas {
            return;
        }
        let depth = if dx.abs() <= 1 { 0.95 } else { 0.58 };
        let canvas = if dx.abs() <= 1 {
            f.paint
        } else {
            color([0.83, 0.64, 0.39], 1.)
        };
        let anchor = b.at + b.turn * Vec3::new(0., height - 0.61, -0.49 - depth * 0.5);
        b.mesh.oriented_box(
            anchor,
            Vec3::new(1., 0.07, depth),
            b.turn * Quat::from_rotation_x(-0.16),
            canvas,
        );
        b.block([0., height - 0.68, -0.49 - depth], [1., 0.13, 0.06], canvas);
    }

    pub(super) fn roof(&self, batch: &mut Batch, p: Point, deck: Vec3, outer: [bool; 4], lod: Lod) {
        let f = self.finish;
        let felt = color([0.41, 0.43, 0.40], 1.);
        batch.surface_top(deck, Vec2::ONE, felt, super::Surface::Felt);
        if lod != Lod::Far && (p.x - self.door.x).rem_euclid(3) == 0 {
            batch.horizontal(
                deck + Vec3::new(-0.43, 0.004, 0.),
                Vec2::new(0.03, 1.),
                f.metal,
            );
        }
        for (side, _) in outer.into_iter().enumerate().filter(|(_, edge)| *edge) {
            let mut b = Face {
                mesh: batch,
                at: deck,
                turn: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
            };
            let front = p.y == self.door.y;
            let parapet = if front && (p.x - self.door.x).abs() <= 2 {
                0.68
            } else if front {
                0.44
            } else {
                0.28
            };
            b.block([0., parapet * 0.5, -0.43], [1., parapet, 0.16], f.brick);
            b.block([0., parapet, -0.45], [1., 0.085, 0.26], f.stone);
        }
        if self.vents.contains(&p) {
            batch.box_at(deck + Vec3::Y * 0.34, Vec3::new(0.58, 0.68, 0.5), f.brick);
            batch.box_at(deck + Vec3::Y * 0.68, Vec3::new(0.70, 0.10, 0.63), f.stone);
            batch.box_at(deck + Vec3::Y * 0.80, Vec3::new(0.32, 0.18, 0.29), f.metal);
        }
    }

    pub(super) fn portal(
        &self,
        batch: &mut Batch,
        at: Vec3,
        side: usize,
        index: Option<usize>,
        open: bool,
    ) {
        let f = self.finish;
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let mut b = Face {
            mesh: batch,
            at,
            turn,
        };
        let paint = index.map_or(f.metal, |i| f.doors[i]);
        for x in [-0.46, 0.46] {
            b.block([x, 1.08, -0.45], [0.082, 2.16, 0.20], f.stone);
        }
        b.block([0., 2.16, -0.45], [1., 0.10, 0.22], f.stone);
        b.block([0., 2.53, -0.45], [1., 0.70, 0.15], f.brick);
        b.block([0., 2.56, -0.54], [1., 0.095, 0.34], f.stone);
        b.block([0., 2.32, -0.57], [0.32, 0.16, 0.17], f.metal);
        b.block(
            [0., 2.32, -0.675],
            [0.23, 0.09, 0.05],
            color([1., 0.88, 0.62], 1.2),
        );
        b.block([0., 0.018, -0.45], [0.91, 0.036, 0.26], f.stone);
        let mut leaf = Face {
            mesh: b.mesh,
            at: at + turn * Vec3::new(-0.416, 0., -0.46),
            turn: turn * Quat::from_rotation_y(if open { -FRAC_PI_2 } else { 0. }),
        };
        leaf.block([0.409, 1.07, 0.], [0.815, 2.08, 0.07], paint);
        let glass_height = if index.is_none() { 1.25 } else { 0.50 };
        for z in [-0.046, 0.046] {
            leaf.block([0.41, 1.43, z], [0.56, glass_height, 0.029], f.stone);
            leaf.block(
                [0.41, 1.43, z * 1.40],
                [0.47, glass_height - 0.08, 0.014],
                f.glass,
            );
            if index.is_none() {
                leaf.block([0.41, 1.39, z * 1.67], [0.47, 0.045, 0.022], f.metal);
            } else {
                leaf.block([0.41, 0.60, z], [0.58, 0.62, 0.035], paint);
                leaf.block([0.41, 0.89, z * 1.62], [0.29, 0.052, 0.035], f.stone);
            }
            leaf.block([0.71, 1.02, z * 1.69], [0.16, 0.045, 0.064], f.metal);
        }
    }
}
