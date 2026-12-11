//! Interior finishes follow the native wall, door and window edges and cut away with their normals.
use super::*;
use worldgen::storeys::FloorEdgeKind;

struct Finish {
    wall: Tint,
    skirt: Tint,
    rail: Tint,
    bath: bool,
    striped: bool,
}

impl Finish {
    fn new(style: usize) -> Self {
        let (wall, skirt, rail) = match style {
            0 => (
                [0.733, 0.741, 0.638],
                [0.569, 0.640, 0.549],
                [0.388, 0.397, 0.301],
            ),
            1 => (
                [0.803, 0.746, 0.639],
                [0.669, 0.559, 0.469],
                [0.427, 0.302, 0.224],
            ),
            _ => (
                [0.809, 0.839, 0.791],
                [0.655, 0.750, 0.701],
                [0.400, 0.568, 0.527],
            ),
        };
        Self {
            wall: color(wall, 1.),
            skirt: color(skirt, 1.),
            rail: color(rail, 1.),
            bath: style == 2,
            striped: style == 1,
        }
    }
    fn edge(&self, batch: &mut Batch, at: Vec3, turn: Quat, edge: FloorEdgeKind) {
        let mut block =
            |p: Vec3, size: Vec3, tint| batch.oriented_box(at + turn * p, size, turn, tint);
        let jamb = Vec3::new(0.068, 2.14, 0.102);
        if matches!(edge, FloorEdgeKind::Door { .. }) {
            for x in [-0.467, 0.467] {
                block(Vec3::new(x, 1.07, 0.483), jamb, self.rail);
            }
            block(
                Vec3::new(0., 2.107, 0.483),
                Vec3::new(1., 0.075, 0.102),
                self.rail,
            );
            block(
                Vec3::new(0., 2.262, 0.493),
                Vec3::new(1., 0.228, 0.073),
                self.wall,
            );
            return;
        }
        block(
            Vec3::new(0., 0.452, 0.493),
            Vec3::new(1., 0.904, 0.074),
            self.skirt,
        );
        block(
            Vec3::new(0., 0.078, 0.480),
            Vec3::new(1., 0.136, 0.107),
            self.rail,
        );
        block(
            Vec3::new(0., 0.900, 0.480),
            Vec3::new(1., 0.045, 0.094),
            self.rail,
        );
        if self.bath {
            for h in [0.296, 0.586] {
                block(
                    Vec3::new(0., h, 0.453),
                    Vec3::new(1., 0.010, 0.008),
                    self.wall,
                );
            }
            for x in [-0.49, -0.17, 0.16] {
                block(
                    Vec3::new(x, 0.510, 0.453),
                    Vec3::new(0.008, 0.750, 0.007),
                    self.wall,
                );
            }
        }
        if edge == FloorEdgeKind::Window {
            let glass = color([0.442, 0.584, 0.594], 1.);
            for sign in [-1., 1.] {
                block(
                    Vec3::new(sign * 0.458, 1.516, 0.493),
                    Vec3::new(0.084, 1.204, 0.085),
                    self.wall,
                );
            }
            block(
                Vec3::new(0., 1.504, 0.502),
                Vec3::new(0.846, 1.173, 0.025),
                glass,
            );
            block(
                Vec3::new(0., 1.501, 0.455),
                Vec3::new(0.030, 1.194, 0.054),
                self.rail,
            );
            block(
                Vec3::new(0., 1.505, 0.451),
                Vec3::new(0.854, 0.030, 0.056),
                self.rail,
            );
            block(
                Vec3::new(0., 0.909, 0.445),
                Vec3::new(1., 0.063, 0.169),
                self.rail,
            );
            block(
                Vec3::new(0., 2.242, 0.493),
                Vec3::new(1., 0.276, 0.074),
                self.wall,
            );
        } else {
            block(
                Vec3::new(0., 1.640, 0.493),
                Vec3::new(1., 1.475, 0.074),
                self.wall,
            );
            if self.striped {
                for x in [-0.400, -0.200, 0., 0.200, 0.400] {
                    block(
                        Vec3::new(x, 1.633, 0.455),
                        Vec3::new(0.061, 1.425, 0.004),
                        color([0.747, 0.667, 0.579], 1.),
                    );
                    block(
                        Vec3::new(x + 0.044, 1.633, 0.455),
                        Vec3::new(0.011, 1.425, 0.004),
                        color([0.858, 0.777, 0.675], 1.),
                    );
                }
            }
        }
        block(
            Vec3::new(0., 2.353, 0.480),
            Vec3::new(1., 0.048, 0.097),
            self.rail,
        );
    }
}

pub(super) fn line(
    visitor: &mut Visitor,
    cmd: &mut Commands,
    parent: Entity,
    anchor: Point,
    cells: &BTreeSet<Point>,
    style: usize,
) {
    let finish = Finish::new(style);
    for (facing, (dx, dz)) in SIDES.into_iter().enumerate() {
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * facing as f32);
        let mut walls = Batch::default();
        for &p in cells {
            let against = Point::new(p.x - dx, p.y - dz);
            if let Some(edge) = visitor.floor.edge_between(p, against) {
                let at = Vec3::new((p.x - anchor.x) as f32, 0., (p.y - anchor.y) as f32);
                finish.edge(&mut walls, at, turn, edge.kind);
            }
        }
        if !walls.positions.is_empty() {
            let mount = cmd
                .spawn((
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ExteriorDetailFacing(turn * Vec3::NEG_Z),
                    ChildOf(parent),
                ))
                .id();
            walls.spawn(cmd, visitor.meshes, visitor.assets, mount);
        }
    }
}
