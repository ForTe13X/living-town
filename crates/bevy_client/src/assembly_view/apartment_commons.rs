//! Finishes and fittings specific to a shared apartment landing or hallway.
use super::*;
use worldgen::{design::DesignSchool, storeys::FloorEdgeKind};

#[path = "apartment_commons/fit.rs"]
mod fit;
#[path = "apartment_commons/fixtures.rs"]
mod fixtures;

use fit::{Fixture, Placement};
use surfaces::SurfaceBatches;

pub(super) struct Commons {
    cells: Vec<Point>,
    fixtures: Vec<Placement>,
    school: DesignSchool,
    level: i8,
    door: Point,
    dwellings: usize,
}

impl Commons {
    pub(super) fn new(world: &Sandbox, plan: &BuildingPlan, level: i8) -> Option<Self> {
        if !fitted_apartment_facade(world, plan) {
            return None;
        }
        let cells = fit::common_cells(plan, level);
        (!cells.is_empty()).then(|| Self {
            cells,
            fixtures: fit::layout(plan, level, world.seed()),
            school: design::school(world, plan.id),
            level,
            door: plan.door,
            dwellings: plan.dwellings.len(),
        })
    }

    pub(super) fn contains(&self, point: Point) -> bool {
        self.cells.binary_search(&point).is_ok()
    }

    pub(super) fn intersects(&self, chunk: ChunkCoord) -> bool {
        self.cells.iter().any(|p| p.chunk() == chunk)
    }

    pub(super) fn skin(&self) -> Skin {
        Skin::for_school(self.school)
    }

    pub(super) fn floors(
        &self,
        out: &mut SurfaceBatches,
        floor: &FloorPlan,
        origin: Point,
        elevation: f32,
        visible: impl Fn(Point) -> bool,
    ) {
        let skin = self.skin();
        let translation = Vec3::Y * (elevation + room_floors::FINISH_HEIGHT) - ground(origin);
        let mesh = out.with(Surface::ApartmentLobbyTerrazzo);
        for &point in self.cells.iter().filter(|&&p| visible(p)) {
            let at = ground(point) + translation;
            let perimeter = Perimeter::fit(floor, point);
            let field = skin.field(self.level);
            mesh.horizontal(at, Vec2::ONE, field);
            for (side, (x, z)) in SIDES.into_iter().enumerate() {
                if let Some(depth) = perimeter.depths[side] {
                    shoulder(mesh, at, side, depth, 1.0, field);
                    perimeter.finish_corner(mesh, at, side, field);
                    skin.border(mesh, at, side, depth, &perimeter);
                } else if self.level == 0 && Point::new(point.x + x, point.y + z) == self.door {
                    shoulder(mesh, at, side, 1.23, 0.78, field);
                }
            }
        }
    }

    pub(super) fn dress(
        &self,
        mesh: &mut Batch,
        floor: &FloorPlan,
        origin: Point,
        elevation: f32,
        visible: impl Fn(Point) -> bool,
    ) {
        let translation = Vec3::Y * elevation - ground(origin);
        let skin = self.skin();
        for &point in self.cells.iter().filter(|&&p| visible(p)) {
            let at = ground(point) + translation;
            let perimeter = Perimeter::fit(floor, point);
            for (side, (x, z)) in SIDES.into_iter().enumerate() {
                let next = Point::new(point.x + x, point.y + z);
                if let Some(depth) = perimeter.depths[side] {
                    skin.plinth(mesh, at, side, depth, &perimeter);
                }
                if self.level == 0 && next == self.door {
                    entrance_mat(mesh, at, side, skin);
                }
            }
        }
        for placement in &self.fixtures {
            if visible(placement.anchor) {
                fixtures::draw(
                    mesh,
                    mount_anchor(floor, placement, ground(placement.anchor) + translation),
                    placement.side,
                    self.school,
                    placement.fixture,
                    self.level,
                    self.dwellings,
                );
            }
        }
    }

    pub(super) fn lamps(
        &self,
        floor: &FloorPlan,
        center: impl Fn(Point) -> Vec3,
    ) -> Vec<(Point, Vec3, PointLight)> {
        let skin = self.skin();
        self.fixtures
            .iter()
            .filter(|placement| placement.fixture == Fixture::Sconce)
            .map(move |placement| {
                (
                    placement.anchor,
                    fixtures::emitter(
                        mount_anchor(floor, placement, center(placement.anchor)),
                        placement.side,
                    ),
                    PointLight {
                        color: Color::srgb(skin.light[0], skin.light[1], skin.light[2]),
                        intensity: if self.level == 0 { 72_000. } else { 60_000. },
                        radius: 0.22,
                        range: 4.5,
                        ..default()
                    },
                )
            })
            .collect()
    }
}

struct Perimeter {
    depths: [Option<f32>; 4],
    /// Corner shared by this side and the next clockwise side.
    joined: [bool; 4],
}

impl Perimeter {
    fn fit(floor: &FloorPlan, point: Point) -> Self {
        let depths = SIDES.map(|(x, z)| partition_depth(floor, point, x, z));
        let joined = std::array::from_fn(|side| {
            let clockwise = (side + 1) % 4;
            let (Some(a), Some(b)) = (depths[side], depths[clockwise]) else {
                return false;
            };
            let (x, z) = SIDES[side];
            let (u, v) = SIDES[clockwise];
            let diagonal = Point::new(point.x + x + u, point.y + z + v);
            a <= 0.5 || b <= 0.5 || floor.cell(diagonal) == Some(FloorCellKind::Wall)
        });
        Self { depths, joined }
    }

    fn ends(&self, side: usize, trim: f32) -> (f32, f32) {
        let left = (side + 3) % 4;
        let right = (side + 1) % 4;
        let reach = |neighbor: usize, joined: bool| {
            if joined {
                self.depths[neighbor].unwrap_or(0.5) - trim
            } else {
                0.5
            }
        };
        (
            -reach(left, self.joined[left]),
            reach(right, self.joined[side]),
        )
    }

    fn finish_corner(&self, mesh: &mut Batch, at: Vec3, side: usize, tint: Tint) {
        if !self.joined[side] {
            return;
        }
        let clockwise = (side + 1) % 4;
        let a = self.depths[side].unwrap_or(0.5) - 0.5;
        let b = self.depths[clockwise].unwrap_or(0.5) - 0.5;
        if a <= 0. || b <= 0. {
            return;
        }
        let axis = |s: usize| {
            let (x, z) = SIDES[s];
            Vec3::new(x as f32, 0., z as f32)
        };
        let e = axis(side);
        let f = axis(clockwise);
        let offset = e * (0.5 + a * 0.5) + f * (0.5 + b * 0.5);
        let span = e.abs() * a + f.abs() * b;
        mesh.horizontal(at + offset, Vec2::new(span.x, span.z), tint);
    }
}

fn partition_depth(floor: &FloorPlan, point: Point, x: i32, z: i32) -> Option<f32> {
    let next = Point::new(point.x + x, point.y + z);
    match floor.edge_between(point, next).map(|edge| edge.kind) {
        Some(FloorEdgeKind::Wall) => Some(0.50),
        Some(_) => None,
        // A wall cell contains the cutaway shell. Its interior face is beyond
        // the shared cell boundary, even though circulation stops at that boundary.
        None if floor.cell(next) == Some(FloorCellKind::Wall) => {
            let beyond = Point::new(next.x + x, next.y + z);
            Some(if floor.cell(beyond).is_none() {
                1.31
            } else {
                0.91
            })
        }
        None => None,
    }
}

fn mount_anchor(floor: &FloorPlan, placement: &Placement, at: Vec3) -> Vec3 {
    if matches!(placement.fixture, Fixture::Bench | Fixture::Planter) {
        return at;
    }
    let (x, z) = SIDES[placement.side];
    let back = partition_depth(floor, placement.anchor, x, z).unwrap_or(0.5);
    at + Vec3::new(x as f32, 0., z as f32) * (back - 0.50)
}

fn shoulder(mesh: &mut Batch, at: Vec3, side: usize, depth: f32, span: f32, tint: Tint) {
    let extension = depth - 0.50;
    if extension <= 0. {
        return;
    }
    let (x, z) = SIDES[side];
    let direction = Vec3::new(x as f32, 0., z as f32);
    let size = if x == 0 {
        Vec2::new(span, extension)
    } else {
        Vec2::new(extension, span)
    };
    mesh.horizontal(at + direction * (0.50 + extension * 0.5), size, tint);
}

#[derive(Clone, Copy)]
pub(super) struct Skin {
    field: [f32; 3],
    rim: [f32; 3],
    bead: [f32; 3],
    plinth: [f32; 3],
    rail: [f32; 3],
    light: [f32; 3],
}

impl Skin {
    fn for_school(school: DesignSchool) -> Self {
        let [field, rim, bead, plinth, rail, light] = match school {
            DesignSchool::ArtsAndCrafts => [
                [0.75, 0.70, 0.61],
                [0.37, 0.41, 0.33],
                [0.71, 0.52, 0.30],
                [0.30, 0.24, 0.18],
                [0.30, 0.27, 0.21],
                [1.0, 0.91, 0.79],
            ],
            DesignSchool::ArtDeco => [
                [0.77, 0.72, 0.65],
                [0.36, 0.30, 0.29],
                [0.74, 0.60, 0.39],
                [0.36, 0.29, 0.25],
                [0.27, 0.28, 0.26],
                [1.0, 0.94, 0.85],
            ],
            DesignSchool::Bauhaus => [
                [0.71, 0.73, 0.72],
                [0.34, 0.39, 0.42],
                [0.58, 0.47, 0.39],
                [0.30, 0.34, 0.35],
                [0.28, 0.32, 0.33],
                [0.93, 0.97, 1.0],
            ],
        };
        Self {
            field,
            rim,
            bead,
            plinth,
            rail,
            light,
        }
    }

    fn field(self, level: i8) -> Tint {
        color(self.field, if level == 0 { 1.0 } else { 0.88 })
    }

    fn border(self, mesh: &mut Batch, at: Vec3, side: usize, depth: f32, perimeter: &Perimeter) {
        const WIDTH: f32 = 0.122;
        let even = side.is_multiple_of(2);
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let (left, right) = perimeter.ends(side, if even { 0. } else { WIDTH });
        let strip = |mesh: &mut Batch, z, width, height, tone| {
            let center = at + turn * Vec3::new((left + right) * 0.5, height, z);
            let span = right - left;
            let size = if even {
                Vec2::new(span, width)
            } else {
                Vec2::new(width, span)
            };
            mesh.horizontal(center, size, tone);
        };
        strip(
            mesh,
            -depth + WIDTH * 0.5,
            WIDTH,
            0.002,
            color(self.rim, 1.),
        );
        strip(
            mesh,
            -depth + WIDTH - 0.013,
            0.021,
            0.003,
            color(self.bead, 1.),
        );
    }

    fn plinth(self, mesh: &mut Batch, at: Vec3, side: usize, depth: f32, perimeter: &Perimeter) {
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
        let (left, right) = perimeter.ends(side, if side.is_multiple_of(2) { 0. } else { 0.023 });
        for (y, z, h, depth, tint) in [
            (
                0.063,
                -depth + 0.008,
                0.080,
                0.027,
                color(self.plinth, 0.99),
            ),
            (
                0.107,
                -depth + 0.012,
                0.015,
                0.031,
                color(self.plinth, 1.28),
            ),
        ] {
            mesh.oriented_box(
                at + turn * Vec3::new((left + right) * 0.5, y, z),
                Vec3::new(right - left - 0.004, h, depth),
                turn,
                tint,
            );
        }
    }

    pub(super) fn stair_tread(
        self,
        mesh: &mut Batch,
        center: Vec3,
        along: Vec3,
        across: Vec3,
        depth: f32,
    ) {
        let at = |u, v| center + across * u + along * v;
        mesh.surface_face(
            [
                at(-0.38, -depth * 0.5),
                at(-0.38, depth * 0.5),
                at(0.38, depth * 0.5),
                at(0.38, -depth * 0.5),
            ],
            self.field(1),
            Surface::ApartmentLobbyTerrazzo,
        );
    }

    pub(super) fn stair_riser(self) -> Tint {
        color(self.field, 0.72)
    }

    pub(super) fn rail(self) -> Tint {
        color(self.rail, 1.)
    }
}

fn entrance_mat(mesh: &mut Batch, at: Vec3, side: usize, skin: Skin) {
    let turn = Quat::from_rotation_y(-FRAC_PI_2 * side as f32);
    let center = at + turn * Vec3::new(0., 0.031, -0.122);
    mesh.oriented_box(
        center,
        Vec3::new(0.81, 0.013, 0.64),
        turn,
        color(skin.rim, 0.65),
    );
    for j in -5..=5 {
        mesh.oriented_box(
            center + turn * Vec3::new(0., 0.009, j as f32 * 0.050),
            Vec3::new(0.76, 0.005, 0.014),
            turn,
            color(skin.rim, 0.94),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge};

    #[test]
    fn shoulders_reach_wall_faces_and_keep_the_door_out_of_the_border() {
        let point = Point::new(0, 0);
        let room = FloorCellKind::Room(RoomKind::Circulation);
        let mut cells = vec![
            FloorCell { point, kind: room },
            FloorCell {
                point: Point::new(-1, 0),
                kind: room,
            },
            FloorCell {
                point: Point::new(0, -1),
                kind: FloorCellKind::Wall,
            },
            FloorCell {
                point: Point::new(0, 1),
                kind: FloorCellKind::Door,
            },
            FloorCell {
                point: Point::new(1, 0),
                kind: FloorCellKind::Wall,
            },
            FloorCell {
                point: Point::new(2, 0),
                kind: room,
            },
        ];
        cells.sort_by_key(|cell| cell.point);
        let floor = FloorPlan {
            level: 0,
            cells,
            props: Vec::new(),
            edges: vec![FloorEdge {
                a: Point::new(-1, 0),
                b: point,
                kind: FloorEdgeKind::Wall,
            }],
        };
        let depths = SIDES.map(|(x, z)| partition_depth(&floor, point, x, z));
        assert_eq!(depths, [Some(1.31), Some(0.91), None, Some(0.50)]);
        let mount = |fixture| {
            mount_anchor(
                &floor,
                &Placement {
                    anchor: point,
                    side: 1,
                    fixture,
                },
                Vec3::ZERO,
            )
        };
        assert!(mount(Fixture::Sconce).abs_diff_eq(Vec3::X * 0.41, 0.00001));
        assert_eq!(mount(Fixture::Bench), Vec3::ZERO);
        assert!(!Perimeter::fit(&floor, point).joined[0]);
        let mut floor = floor;
        floor.cells.push(FloorCell {
            point: Point::new(1, -1),
            kind: FloorCellKind::Wall,
        });
        floor.cells.sort_by_key(|cell| cell.point);
        let perimeter = Perimeter::fit(&floor, point);
        assert!(perimeter.joined[0]);
        let mut corner = Batch::default();
        perimeter.finish_corner(&mut corner, Vec3::ZERO, 0, [1.; 4]);
        assert_eq!(corner.positions.len(), 4);
        assert!(
            corner
                .positions
                .iter()
                .all(|[x, _, z]| *x >= 0.499 && *z <= -0.499)
        );
    }
}
