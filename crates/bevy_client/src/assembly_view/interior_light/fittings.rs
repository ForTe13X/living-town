//! Retain the signed divider bay under a wall luminaire in the room cutaway.
use super::*;
use worldgen::furnishing::{
    civic_wall::{self, WallBay},
    dressing::{DressingMount, RoomDressing},
};

#[derive(Clone, Copy)]
enum Finish {
    Opal,
    Guarded,
}

pub(super) struct Mount {
    pub(super) point: Point,
    bay: WallBay,
    face: Vec3,
    turn: Quat,
    finish: Finish,
}

const MOUNT_HEIGHT: f32 = 1.74;

impl Mount {
    pub(super) fn fit(
        floor: &FloorPlan,
        (building, room): (BuildingKind, RoomKind),
        focal: Point,
        marks: &[RoomDressing],
        center: impl Fn(Point) -> Vec3,
    ) -> Option<Self> {
        let finish = match (building, room) {
            (BuildingKind::Shop, RoomKind::Retail) => Finish::Opal,
            (BuildingKind::Workshop, RoomKind::Workshop | RoomKind::Service)
            | (BuildingKind::Hospital, RoomKind::Examination | RoomKind::Nursing) => {
                Finish::Guarded
            }
            _ => return None,
        };
        let bay = civic_wall::fit_with(floor, room, focal, |here, wall| {
            !marks.iter().any(|mark| {
                let direction = SIDES[usize::from(mark.facing)];
                mark.mount == DressingMount::Wall
                    && direction == (wall.x - here.x, wall.y - here.y)
                    && mark.anchor.x.abs_diff(here.x) + mark.anchor.y.abs_diff(here.y) <= 2
            })
        })?;
        let dx = bay.wall_cell.x - bay.room_cell.x;
        let dz = bay.wall_cell.y - bay.room_cell.y;
        let side = SIDES.iter().position(|&offset| offset == (dx, dz))?;
        let mid = (center(bay.room_cell) + center(bay.end_room_cell)) * 0.5;
        let wall = Vec3::new(dx as f32, 0., dz as f32);
        let depth = if floor.cell(bay.wall_cell) == Some(FloorCellKind::Wall) {
            0.440
        } else {
            0.393
        };
        Some(Self {
            point: bay.room_cell,
            bay,
            face: mid + wall * depth,
            turn: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
            finish,
        })
    }

    pub(super) fn emitter(&self) -> Vec3 {
        let height = match self.finish {
            Finish::Opal => MOUNT_HEIGHT - 0.052,
            Finish::Guarded => MOUNT_HEIGHT,
        };
        self.face + self.turn * Vec3::new(0., height, 0.225)
    }

    pub(super) fn lamp(&self, intensity: f32) -> PointLight {
        PointLight {
            color: match self.finish {
                Finish::Opal => Color::srgb(1., 0.91, 0.75),
                Finish::Guarded => Color::srgb(0.94, 0.98, 1.),
            },
            intensity,
            range: 3.65,
            radius: 0.13,
            ..default()
        }
    }

    pub(super) fn spawn(
        &self,
        luminaire: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        server: &AssetServer,
    ) {
        debug!(target: "grounded_lighting", room = ?self.point, wall = ?self.bay.wall_cell,
            span = self.bay.span_cells, origin = ?self.face, "Mounted a supported room luminaire");
        let parent = commands
            .spawn((
                Transform::from_translation(self.face - self.emitter()).with_rotation(self.turn),
                ExteriorDetailFacing(self.turn * Vec3::Z),
                ChildOf(luminaire),
            ))
            .id();
        let (paint, skirt, model) = match self.finish {
            Finish::Opal => ([0.72, 0.70, 0.63], [0.45, 0.34, 0.23], "opal"),
            Finish::Guarded => ([0.69, 0.74, 0.70], [0.35, 0.42, 0.40], "guarded"),
        };
        let width = f32::from(self.bay.span_cells) - 0.06;
        let mut lining = Batch::default();
        // Front face is the actual attachment plane. The back meets the signed divider.
        lining.box_at(
            Vec3::new(0., 1.08, -0.05),
            Vec3::new(width, 2.16, 0.10),
            color(paint, 1.),
        );
        lining.box_at(
            Vec3::new(0., 0.08, 0.004),
            Vec3::new(width, 0.14, 0.018),
            color(skirt, 1.),
        );
        lining.box_at(
            Vec3::new(0., 2.16, -0.041),
            Vec3::new(width, 0.035, 0.123),
            color(skirt, 0.95),
        );
        lining.spawn(commands, meshes, assets, parent);
        commands.spawn((
            WorldAssetRoot(server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("kits/models/wall155-{model}.glb")),
            )),
            Transform::from_xyz(0., MOUNT_HEIGHT, 0.),
            Visibility::Inherited,
            ChildOf(parent),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge};

    fn room(turn: u8) -> (FloorPlan, Point) {
        let rotate = |x, y| match turn {
            0 => Point::new(x, y),
            1 => Point::new(-y, x),
            2 => Point::new(-x, -y),
            _ => Point::new(y, -x),
        };
        let mut cells = vec![];
        let mut edges = vec![];
        for x in 0..5 {
            for y in -1..3 {
                cells.push(FloorCell {
                    point: rotate(x, y),
                    kind: FloorCellKind::Room(if y == -1 {
                        RoomKind::Storage
                    } else {
                        RoomKind::Retail
                    }),
                });
            }
            let (a, b) = (rotate(x, -1), rotate(x, 0));
            edges.push(FloorEdge {
                a: a.min(b),
                b: a.max(b),
                kind: FloorEdgeKind::Wall,
            });
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        edges.sort_unstable();
        (
            FloorPlan {
                level: 1,
                cells,
                edges,
                props: vec![],
            },
            rotate(2, 1),
        )
    }

    #[test]
    fn supported_luminaire_follows_an_upper_opaque_bay_in_each_orientation() {
        for turn in 0..4 {
            let (mut floor, focal) = room(turn);
            let center = |point| ground(point) + Vec3::Y * 2.98;
            let find = |floor: &FloorPlan| {
                Mount::fit(
                    floor,
                    (BuildingKind::Shop, RoomKind::Retail),
                    focal,
                    &[],
                    center,
                )
            };
            let mount = find(&floor).expect("signed divider supports a lamp");
            let wallward = (center(mount.bay.wall_cell) - center(mount.point)).normalize();
            assert!(wallward.dot(mount.turn * Vec3::Z) < -0.999);
            assert!((mount.face.y - 2.98).abs() < 1e-6);
            assert!((mount.emitter() - mount.face).dot(wallward) < -0.22);

            for replacement in [FloorEdgeKind::Window, FloorEdgeKind::Door { anchor: focal }] {
                for edge in &mut floor.edges {
                    edge.kind = replacement;
                }
                assert!(find(&floor).is_none());
            }
        }
    }
}
