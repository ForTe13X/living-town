//! Player-visible joinery mounted on the signed interior bay of a landing.
use super::*;
use worldgen::design::DesignSchool;
use worldgen::furnishing::domestic::{LandingDisplay, LandingPropKind};
use worldgen::storeys::FloorEdgeKind;

pub(super) const CATALOG: &str = "kits/models/landing213-bay.glb";
const EMITTER_DEPTH: f32 = 0.157;
const EMITTER_DROP: f32 = 0.023;

#[derive(Clone, Copy)]
enum Piece {
    Print = 0,
    Sconce = 6,
    Ledge = 12,
    Ceramics = 18,
    Books = 24,
    SmallPlant = 30,
}

impl Piece {
    fn model(self, server: &AssetServer, school: DesignSchool, variant: u8) -> Handle<WorldAsset> {
        let school = match school {
            DesignSchool::ArtsAndCrafts => 0,
            DesignSchool::ArtDeco => 1,
            DesignSchool::Bauhaus => 2,
        };
        let scene = self as usize + 2 * school + usize::from(variant % 2);
        server.load(GltfAssetLabel::Scene(scene).from_asset(CATALOG))
    }
}

fn metres(mm: i16) -> f32 {
    f32::from(mm) * 0.001
}

fn socket([lateral, height]: [i16; 2]) -> Vec3 {
    Vec3::new(metres(lateral), metres(height), 0.)
}

fn wall_pose(display: &LandingDisplay, floor: &FloorPlan, room_base: Vec3) -> Option<Transform> {
    let [dx, dz] = [
        display.wall.x - display.inside.x,
        display.wall.y - display.inside.y,
    ];
    if SIDES.get(usize::from(display.facing)) != Some(&(-dx, -dz)) {
        return None;
    }
    let depth = match floor
        .edge_between(display.inside, display.wall)
        .map(|edge| edge.kind)
    {
        // Match the near plaster face of the row-edge wall, including the
        // inward shift for an exterior edge. Tile walls start at the cell seam.
        Some(FloorEdgeKind::Wall) if floor.cell(display.wall).is_none() => 0.421,
        Some(FloorEdgeKind::Wall) => 0.461,
        None if floor.cell(display.wall) == Some(FloorCellKind::Wall) => 0.500,
        _ => return None,
    };
    let outward = f32::from((display.facing + 2) % 4);
    let rotation = Quat::from_rotation_y(-FRAC_PI_2 * outward);
    let face = room_base + Vec3::new(dx as f32, 0., dz as f32) * depth;
    Some(Transform::from_translation(face).with_rotation(rotation))
}

/// Keep the emission point clear of the opal shade and on the occupied side,
/// independently of which way the player has turned the camera.
pub(in crate::assembly_view) fn emitter(
    display: &LandingDisplay,
    floor: &FloorPlan,
    room_base: Vec3,
) -> Option<Vec3> {
    let pose = wall_pose(display, floor, room_base)?;
    let local = socket(display.sconce.center_mm) + Vec3::new(0., -EMITTER_DROP, EMITTER_DEPTH);
    Some(pose.transform_point(local))
}

pub(super) struct View<'a> {
    pub root: Entity,
    pub section: inhabited::Section,
    pub kind: BuildingKind,
    pub assets: &'a ViewAssets,
    pub meshes: &'a mut Assets<Mesh>,
    pub server: &'a AssetServer,
    pub visible: &'a mut Vec<(Point, Entity)>,
}

impl View<'_> {
    pub(super) fn place(
        &mut self,
        commands: &mut Commands,
        floor: &FloorPlan,
        display: &LandingDisplay,
    ) {
        let room_base = self.section.base(
            StoreyPosition {
                point: display.inside,
                level: floor.level,
            },
            self.kind,
        );
        let Some(pose) = wall_pose(display, floor, room_base) else {
            return;
        };
        let occupancy = commands
            .spawn((pose, Visibility::Hidden, ChildOf(self.root)))
            .id();
        self.visible.push((display.inside, occupancy));
        let mount = commands
            .spawn((
                Transform::IDENTITY,
                ExteriorDetailFacing(pose.rotation * Vec3::Z),
                ChildOf(occupancy),
            ))
            .id();
        let [width, height] = display.art.size_mm.map(|mm| f32::from(mm) * 0.001);
        let art = Transform::from_translation(socket(display.art.center_mm))
            .with_scale(Vec3::new(width, height, 1.));
        let mut place = |piece: Piece, variant, transform| {
            commands.spawn((
                WorldAssetRoot(piece.model(self.server, display.school, variant)),
                transform,
                ChildOf(mount),
            ));
        };
        place(Piece::Print, display.variant, art);
        place(
            Piece::Sconce,
            display.variant,
            Transform::from_translation(socket(display.sconce.center_mm)),
        );
        if let Some(ledge) = &display.ledge {
            let top = f32::from(ledge.height_mm) * 0.001;
            let width = f32::from(ledge.width_mm) * 0.001;
            let depth = f32::from(ledge.depth_mm) * 0.001;
            place(
                Piece::Ledge,
                display.variant,
                Transform::from_xyz(0., top, 0.).with_scale(Vec3::new(width, 1., depth)),
            );
            for prop in &ledge.props {
                let piece = match prop.kind {
                    LandingPropKind::Ceramics => Piece::Ceramics,
                    LandingPropKind::Books => Piece::Books,
                    LandingPropKind::SmallPlant => Piece::SmallPlant,
                };
                let [x, z] = prop.offset_mm.map(metres);
                place(piece, prop.variant, Transform::from_xyz(x, top + 0.001, z));
            }
        }
        panel(display.school).spawn(commands, self.meshes, self.assets, mount);
    }
}

fn panel(school: DesignSchool) -> Batch {
    // Retain only this signed wall bay above the section cut. The opaque
    // backing shares the real wall's contact plane and keeps art from floating.
    let (plaster, timber) = match school {
        DesignSchool::ArtsAndCrafts => ([0.82, 0.75, 0.63], [0.44, 0.32, 0.24]),
        DesignSchool::ArtDeco => ([0.75, 0.70, 0.60], [0.38, 0.31, 0.28]),
        DesignSchool::Bauhaus => ([0.80, 0.78, 0.69], [0.39, 0.40, 0.37]),
    };
    let mut batch = Batch::default();
    batch.box_at(
        Vec3::new(0., 1.110, -0.031),
        Vec3::new(0.996, 2.220, 0.064),
        color(plaster, 1.),
    );
    batch.box_at(
        Vec3::new(0., 0.061, 0.010),
        Vec3::new(0.996, 0.122, 0.020),
        color(timber, 1.),
    );
    batch.box_at(
        Vec3::new(0., 2.219, -0.029),
        Vec3::new(0.996, 0.028, 0.066),
        color(timber, 1.),
    );
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge};

    #[test]
    fn mount_hugs_both_signed_wall_representations_and_emits_into_the_hall() {
        let inside = Point::new(21, -48);
        let base = Vec3::new(-3., 6.125, 7.);
        for (facing, (dx, dz)) in SIDES.into_iter().enumerate() {
            let wall = Point::new(inside.x + dx, inside.y + dz);
            let display = LandingDisplay {
                inside,
                wall,
                facing: (facing as u8 + 2) % 4,
                school: DesignSchool::ArtsAndCrafts,
                variant: 0,
                art: worldgen::furnishing::domestic::LandingArt {
                    center_mm: [140, 1490],
                    size_mm: [460, 390],
                },
                sconce: worldgen::furnishing::domestic::LandingSconce {
                    center_mm: [-288, 1740],
                },
                ledge: None,
            };
            let mut floor = FloorPlan {
                level: 1,
                cells: vec![
                    FloorCell {
                        point: inside,
                        kind: FloorCellKind::Room(RoomKind::Circulation),
                    },
                    FloorCell {
                        point: wall,
                        kind: FloorCellKind::Wall,
                    },
                ],
                edges: Vec::new(),
                props: Vec::new(),
            };
            floor.cells.sort_by_key(|cell| cell.point);
            let outward = Vec3::new(dx as f32, 0., dz as f32);
            let wall_side = wall_pose(&display, &floor, base).unwrap();
            assert!(((wall_side.translation - base).dot(outward) - 0.500).abs() < 0.0001);
            assert!((wall_side.rotation * Vec3::Z + outward).length() < 0.0001);
            let light = emitter(&display, &floor, base).unwrap();
            assert!(((light - base).dot(outward) - (0.500 - EMITTER_DEPTH)).abs() < 0.0001);
            assert!((light.y - base.y - (1.740 - EMITTER_DROP)).abs() < 0.0001);
            floor.edges.push(FloorEdge {
                a: inside.min(wall),
                b: inside.max(wall),
                kind: FloorEdgeKind::Wall,
            });
            assert!(
                ((wall_pose(&display, &floor, base).unwrap().translation - base).dot(outward)
                    - 0.461)
                    .abs()
                    < 0.0001
            );
            floor.edges[0].kind = FloorEdgeKind::Door { anchor: wall };
            assert!(emitter(&display, &floor, base).is_none());
        }
    }
}
